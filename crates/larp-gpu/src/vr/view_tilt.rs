//! View Tilt: aims the drawn picture at the middle of what the headset shows.
//!
//! A headset sees further down than up (a Quest 3 about 55 against 44 degrees), while the title
//! draws as far up as down. So part of every picture is sky that nobody sees, and the bottom of
//! the view is missing unless the whole picture is made taller. Pitching both eyes' camera down by
//! half the difference lets a lower picture cover the view: the run draws the chosen width at 5:4,
//! with the field of view that keeps the pixels as dense as they were. The projection stays
//! symmetric and the same for both eyes, so nothing that reads it changes. The warp turns the rays
//! back.
//!
//! The title makes its targets once, so the switch counts from the next start.
//! The angle travels with the pose tag, so a picture is always turned back by its own tilt.
use super::stereo::{F_VIEW_TILT, StereoConstants};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static MODE: AtomicU32 = AtomicU32::new(0);
pub fn view_tilt() -> u32 {
    MODE.load(Relaxed)
}
pub fn set_view_tilt(n: u32) {
    MODE.store(n.min(1), Relaxed);
}

/// Whether this run uses it: the switch as the title started.
fn running() -> bool {
    static AT_START: OnceLock<bool> = OnceLock::new();
    *AT_START.get_or_init(|| super::active() && view_tilt() != 0 && super::native_selected())
}

/// The share of the chosen height that this run draws (`f32` bits).
static KEPT: AtomicU32 = AtomicU32::new(1f32.to_bits());

/// At the usual 108 degrees this leaves 50 to either side of the middle: a Quest 3 shows 49.5.
fn lower((w, h): (u32, u32)) -> (u32, u32) {
    (w, h.min((w * 4 / 5).next_multiple_of(8)))
}
/// The size to draw for the one that was chosen. Asked while the title starts.
pub fn view_tilt_size(chosen: (u32, u32)) -> (u32, u32) {
    if !running() || chosen.0 == 0 || chosen.1 == 0 {
        return chosen;
    }
    let drawn = lower(chosen);
    let kept = drawn.1 as f32 / chosen.1 as f32;
    if KEPT.swap(kept.to_bits(), Relaxed) != kept.to_bits() {
        super::vr_log(&format!("vr: View Tilt draws {}x{} of {}x{}", drawn.0, drawn.1, chosen.0, chosen.1));
    }
    drawn
}

/// `vfov` (degrees) for a picture that keeps this share of its height at the same density.
fn narrowed(vfov: f32, kept: f32) -> f32 {
    // Below 55 degrees the camera counts as the title's own and is left alone.
    if kept >= 1.0 || vfov < 55.0 {
        return vfov;
    }
    (2.0 * ((0.5 * vfov.to_radians()).tan() * kept).atan()).to_degrees().max(55.0)
}
pub(super) fn vfov(chosen: f32) -> f32 {
    narrowed(chosen, f32::from_bits(KEPT.load(Relaxed)))
}

/// No headset is this far off centre. Anything past it is a bad report.
const MOST: f32 = 0.17;

/// How far below straight ahead the middle of the view lies (radians), from the `[left, right,
/// up, down]` angles of both eyes.
fn middle(fovs: [[f32; 4]; 2]) -> f32 {
    let up = 0.25 * fovs.iter().map(|f| f[2] + f[3]).sum::<f32>();
    if up.is_finite() { (-up).clamp(-MOST, MOST) } else { 0.0 }
}

/// The height (degrees) of a picture `aspect` as wide as high, pitched down by `tilt`, that covers
/// what both eyes of a headset show, by their `[left, right, up, down]` angles.
/// No more than that: every degree costs sharpness.
fn whole(fovs: [[f32; 4]; 2], aspect: f32, tilt: f32) -> Option<f32> {
    if !(0.25..8.0).contains(&aspect) || !fovs.iter().flatten().all(|a| a.is_finite() && a.abs() < 1.5) {
        return None;
    }
    let need = fovs.iter().fold(0.0f32, |most, [l, r, u, d]| {
        let side = l.abs().max(r.abs()).tan();
        most.max(u + tilt).max(-d - tilt).max((side / aspect).atan())
    });
    // Less than that is no headset.
    (need > 0.5).then(|| (2.0 * need.to_degrees() + 0.5).clamp(70.0, 115.0))
}

/// The same for the headset and the picture there are. It stays as it is for less than a degree.
pub(super) fn whole_now() -> Option<f32> {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let (w, h) = crate::dlss::output_size().filter(|s| s.0 > 1 && s.1 > 1)?;
    let fovs = super::xr_eye_fovs()?;
    let now = whole(fovs, w as f32 / h as f32, if running() { middle(fovs) } else { 0.0 })?;
    let last = f32::from_bits(LAST.load(Relaxed));
    if (now - last).abs() < 1.0 {
        return Some(last);
    }
    LAST.store(now.to_bits(), Relaxed);
    super::vr_log(&format!("vr: the whole view is {now:.1} degrees high at {w}x{h}"));
    Some(now)
}

/// How far to pitch the next picture's camera down (radians). Zero wherever the picture is a
/// window or a screen instead of the view.
pub fn view_tilt_rad() -> f32 {
    if !running() || !super::native_stereo() || super::display_mode() != 0 || (super::in_cutscene() && !super::life_size_cutscene()) {
        return 0.0;
    }
    super::xr_eye_fovs().map_or(0.0, middle)
}

/// A direction in the head's axes (right, up, back), seen from a camera pitched down by `tilt`.
pub(super) fn to_camera([x, y, z]: [f32; 3], tilt: f32) -> [f32; 3] {
    let (s, c) = tilt.sin_cos();
    [x, c * y - s * z, s * y + c * z]
}

pub(super) fn mark(c: &mut StereoConstants, tilt: f32) {
    if tilt != 0.0 {
        c.flags |= F_VIEW_TILT;
        // Without F_AER this is the aiming eye's share of the disparity.
        c.aim_shift = tilt;
    }
}
/// The tilt of the picture these constants are for.
pub(super) fn of(c: &StereoConstants) -> f32 {
    if c.flags & F_VIEW_TILT != 0 { c.aim_shift } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lower_picture_keeps_its_width_and_density() {
        for (chosen, drawn) in [
            ((2304, 2144), (2304, 1848)),
            ((2688, 2496), (2688, 2152)),
            ((4096, 4096), (4096, 3280)),
            ((2560, 1920), (2560, 1920)),
            ((3840, 2160), (3840, 2160)),
        ] {
            assert_eq!(lower(chosen), drawn);
            let kept = drawn.1 as f32 / chosen.1 as f32;
            for vfov in [80.0f32, 92.0, 108.0] {
                let density = |h: u32, deg: f32| h as f32 / (0.5 * deg.to_radians()).tan();
                let (was, is) = (density(chosen.1, vfov), density(drawn.1, narrowed(vfov, kept)));
                assert!((is / was - 1.0).abs() < 1e-4, "{chosen:?} at {vfov}: {was} {is}");
            }
        }
        let covered = 0.5 * narrowed(108.0, 1848.0 / 2144.0);
        assert!((49.5..50.0).contains(&covered), "{covered}");
        // Even: the title halves its targets. And never so narrow that the camera hook lets go.
        assert_eq!(lower((2856, 2440)).1 % 8, 0);
        assert_eq!((narrowed(60.0, 0.75), narrowed(0.0, 0.75)), (55.0, 0.0));
    }

    #[test]
    fn the_whole_view_is_as_large_as_the_headset_shows() {
        let rad = |v: [f32; 4]| v.map(f32::to_radians);
        let quest3 = [rad([-54.0, 40.0, 44.0, -55.0]), rad([-40.0, 54.0, 44.0, -55.0])];
        // Straight ahead its lower edge is what counts, pitched down the middle of both.
        let near = |got: Option<f32>, want: f32| assert!(got.is_some_and(|g| (g - want).abs() < 0.1), "{got:?} {want}");
        near(whole(quest3, 2304.0 / 2144.0, 0.0), 110.5);
        near(whole(quest3, 2304.0 / 1848.0, middle(quest3)), 99.5);
        // A picture higher than wide is as high as its width needs.
        near(whole(quest3, 0.9, 0.0), 2.0 * (54f32.to_radians().tan() / 0.9).atan().to_degrees() + 0.5);
        // The widest there are get what a flat picture can still show well.
        near(whole([rad([-70.0, 70.0, 50.0, -50.0]); 2], 1.0, 0.0), 115.0);
        assert_eq!(whole([[0.0; 4]; 2], 1.0, 0.0), None);
        assert_eq!(whole([[f32::NAN, 0.8, 0.8, -0.8]; 2], 1.0, 0.0), None);
    }

    #[test]
    fn the_middle_of_the_view_becomes_straight_ahead() {
        let rad = |v: [f32; 4]| v.map(f32::to_radians);
        let quest3 = [rad([-54.0, 40.0, 44.0, -55.0]), rad([-40.0, 54.0, 44.0, -55.0])];
        let tilt = middle(quest3);
        assert!((tilt.to_degrees() - 5.5).abs() < 1e-3);
        // The view's upper and lower edge end up equally far from the picture's middle.
        let edge = |deg: f32| {
            let (s, c) = deg.to_radians().sin_cos();
            let v = to_camera([0.0, s, -c], tilt);
            v[1].atan2(-v[2]).to_degrees()
        };
        assert!((edge(44.0) - 49.5).abs() < 1e-3 && (edge(-55.0) + 49.5).abs() < 1e-3);
        assert_eq!(middle([[-0.8, 0.8, 0.8, -0.8]; 2]), 0.0);
        assert_eq!(middle([[0.0, 0.0, f32::NAN, 0.0]; 2]), 0.0);
        assert_eq!(middle([[0.0, 0.0, 0.1, -1.4]; 2]), MOST);
    }
}
