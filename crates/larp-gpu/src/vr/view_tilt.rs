//! View Tilt: aims the drawn picture at the middle of what the headset shows.
//!
//! A headset sees further down than up (a Quest 3 about 55 against 44 degrees), while the title
//! draws as far up as down. So part of every picture is sky that nobody sees, and the bottom of
//! the view is missing unless the whole picture is made taller. Pitching both eyes' camera down by
//! half the difference lets a lower picture cover the view. The projection stays symmetric and the
//! same for both eyes, so nothing that reads it changes. The warp turns the rays back.
//!
//! The angle travels with the pose tag, so a picture is always turned back by its own tilt.
use super::stereo::{F_VIEW_TILT, StereoConstants};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

static MODE: AtomicU32 = AtomicU32::new(0);
pub fn view_tilt() -> u32 {
    MODE.load(Relaxed)
}
pub fn set_view_tilt(n: u32) {
    MODE.store(n.min(1), Relaxed);
}

/// No headset is this far off centre. Anything past it is a bad report.
const MOST: f32 = 0.17;

/// How far below straight ahead the middle of the view lies (radians), from the `[left, right,
/// up, down]` angles of both eyes.
fn middle(fovs: [[f32; 4]; 2]) -> f32 {
    let up = 0.25 * fovs.iter().map(|f| f[2] + f[3]).sum::<f32>();
    if up.is_finite() { (-up).clamp(-MOST, MOST) } else { 0.0 }
}

/// How far to pitch the next picture's camera down (radians). Zero wherever the picture is a
/// window or a screen instead of the view.
pub fn view_tilt_rad() -> f32 {
    if view_tilt() == 0 || !super::native_stereo() || super::display_mode() != 0 || super::in_cutscene() {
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
