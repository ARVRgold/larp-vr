//! Late Head Warp for Native Stereo.
//!
//! A picture reaches the headset several refreshes after its camera pose was read. The runtime
//! turns it to the head's newest orientation, but cannot move it: the picture carries no depth, so
//! leaning or walking around trails by the whole pipeline. Here each refresh redraws both eyes from
//! where they are now, using the depth the picture was upscaled with, and submits that pose. What
//! is left for the runtime is only its own transport delay.
//!
//! Scene motion, hands and controls keep their age. Only the head's own movement is caught up.
use super::{DepthSnapshot, XrQuaternionf, q_conj, q_mul, q_norm, q_rotate, q_to_mat3, stereo, view_tilt};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

static LATE_WARP: AtomicU32 = AtomicU32::new(0);
pub fn late_warp() -> u32 {
    LATE_WARP.load(Relaxed)
}
pub fn set_late_warp(value: u32) {
    LATE_WARP.store(value.min(1), Relaxed);
}
/// Whether the upscaler's depth is worth copying for this eye.
pub(crate) fn wants_depth() -> bool {
    late_warp() != 0 && super::native_stereo()
}

/// A head cannot cover this in one pipeline delay. Past it the track jumped (tracking loss, a
/// loading stop), and moving the picture along would smear it.
const MAX_MOVE_M: f32 = 0.30;

/// A picture narrower than this share of the view is a window in it, as in cutscenes and scopes.
const WINDOW: f32 = 0.6;
fn whole_view(c: &stereo::StereoConstants) -> bool {
    let view = [c.out_l, c.in_l, c.in_r, c.out_r].into_iter().fold(0.0, f32::max);
    let view_up = [c.top_l, c.bot_l, c.top_r, c.bot_r].into_iter().fold(0.0, f32::max);
    c.tw > WINDOW * view && c.th > WINDOW * view_up
}

/// The depth of both eyes of the pair on show.
pub(super) struct Guides {
    pub depth: [Arc<ID3D12Resource>; 2],
    render: [u32; 2],
    near: f32,
    far: f32,
    inverted: bool,
    /// How far its texels were off (texels).
    pub jitter: [[f32; 2]; 2],
}
impl Guides {
    pub(super) fn of(pair: &[Option<DepthSnapshot>; 2]) -> Option<Self> {
        let [Some(l), Some(r)] = pair else {
            return None;
        };
        let depth = [l.depth.clone()?, r.depth.clone()?];
        static LOGGED: AtomicU64 = AtomicU64::new(0);
        // SAFETY: a live texture.
        let desc = unsafe { depth[0].GetDesc() };
        let sizes = [desc.Width as u32, desc.Height, l.render[0], l.render[1]];
        let key = sizes.iter().fold(0, |k, v| k << 16 | u64::from(*v & 0xffff));
        if LOGGED.swap(key, Relaxed) != key {
            let [w, h, rw, rh] = sizes;
            super::vr_log(&format!("vr: late head warp: depth {w}x{h}, drawn {rw}x{rh}"));
        }
        (l.render == r.render
            && l.render.iter().all(|v| *v > 0)
            && l.depth_inverted == r.depth_inverted
            && l.near > 0.0
            && (l.near - r.near).abs() < 0.001)
            .then_some(Self {
                depth,
                render: l.render,
                near: l.near,
                far: l.far,
                inverted: l.depth_inverted,
                jitter: [l.jitter, r.jitter],
            })
    }
}

/// Where the head was for the pair on show and the one before it. An in-between picture shows the
/// scene from between the two.
#[derive(Default)]
pub(super) struct Track {
    now: Option<(u64, [f32; 3])>,
    before: Option<(u64, [f32; 3])>,
}
impl Track {
    pub(super) fn pair(&mut self, serial: u64, eye: Option<[f32; 3]>) {
        if self.now.is_some_and(|(s, _)| s == serial) {
            return;
        }
        let old = self.now.take();
        self.before = old.filter(|(s, _)| s.checked_add(1) == Some(serial));
        self.now = eye.map(|e| (serial, e));
    }
    /// `between`: how far an in-between picture is from the previous pair to this one.
    pub(super) fn drawn_from(&self, between: Option<f32>) -> Option<[f32; 3]> {
        let (_, now) = self.now?;
        Some(match (between, self.before) {
            (Some(t), Some((_, old))) => std::array::from_fn(|i| old[i] + (now[i] - old[i]) * t),
            _ => now,
        })
    }
}

/// The way from the eyes now to the eyes a picture was drawn from.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shift {
    /// Turns a direction in the head's axes now into the drawn head's axes.
    pub turn: XrQuaternionf,
    /// Each eye now, seen from the same eye as drawn, in the drawn head's axes (game metres).
    pub eyes: [[f32; 3]; 2],
}
impl Shift {
    /// `drawn` / `now`: head orientation and, where known, position. `spacing`: game metres
    /// between the eyes, `scale`: game metres per real metre.
    pub(super) fn new(
        (drawn_q, drawn_p): (XrQuaternionf, Option<[f32; 3]>),
        (now_q, now_p): (XrQuaternionf, [f32; 3]),
        spacing: f32,
        scale: f32,
    ) -> Self {
        let to_drawn = q_conj(q_norm(drawn_q));
        let turn = q_norm(q_mul(to_drawn, q_norm(now_q)));
        let Some(p) = drawn_p else {
            // The camera did not follow the head's position, so neither must the picture.
            return Self {
                turn,
                eyes: [[0.0; 3]; 2],
            };
        };
        let moved: [f32; 3] = std::array::from_fn(|i| now_p[i] - p[i]);
        let far = moved.iter().map(|v| v * v).sum::<f32>().sqrt();
        let moved = if far <= MAX_MOVE_M {
            q_rotate(to_drawn, moved)
        } else {
            [0.0; 3]
        };
        let eyes = [-0.5, 0.5].map(|side| {
            let seat = [side * spacing, 0.0, 0.0];
            let turned = q_rotate(turn, seat);
            std::array::from_fn(|i| moved[i] * scale + turned[i] - seat[i])
        });
        Self { turn, eyes }
    }

    /// The head as it `drawn` the picture and as it drew its `depth` (an in-between picture borrows
    /// the depth of the pair after it). `smeared`: near things trail over what is beside them, as in
    /// a picture that was searched for. `spacing` and `scale` as in [`Shift::new`].
    /// Alternate AER and Mono turn their pictures as well: where one is as wide as the view, its edge
    /// is carried on there, too.
    pub(super) fn carry_on(c: &mut stereo::StereoConstants) {
        if c.flags & (stereo::F_LATE | stereo::F_SCOPE) == 0 && whole_view(c) {
            c.edge_fade = -1.0 - super::ease::narrowed();
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn apply(
        &self,
        c: &mut stereo::StereoConstants,
        g: &Guides,
        (drawn_q, drawn_p): (XrQuaternionf, Option<[f32; 3]>),
        (depth_q, depth_p): (XrQuaternionf, Option<[f32; 3]>),
        smeared: bool,
        spacing: f32,
        scale: f32,
    ) {
        c.flags |= stereo::F_LATE;
        if smeared {
            c.flags |= stereo::F_LATE_BETWEEN;
        }
        if whole_view(c) {
            c.flags |= stereo::F_LATE_FILL;
            c.edge_fade = -1.0 - super::ease::narrowed();
        }
        if g.inverted {
            c.flags |= stereo::F_DEPTH_INVERTED;
        } else {
            c.flags &= !stereo::F_DEPTH_INVERTED;
        }
        // The shader turns the ray into the camera's axes itself. What it adds to that ray, and
        // the way on to the depth's axes, has to be in those axes too.
        let tilt = view_tilt::of(c);
        c.rot = q_to_mat3(self.turn);
        [c.asw_l, c.asw_r] = self.eyes.map(|e| view_tilt::to_camera(e, tilt));
        let to_depth = q_norm(q_mul(q_conj(q_norm(depth_q)), q_norm(drawn_q)));
        let [x, y, z] = view_tilt::to_camera([to_depth.x, to_depth.y, to_depth.z], tilt);
        c.asw_qr = [x, y, z, to_depth.w];
        let apart = match (drawn_p, depth_p) {
            (Some(a), Some(b)) => std::array::from_fn(|i| (a[i] - b[i]) * scale),
            _ => [0.0; 3],
        };
        [c.k, c.cap, c.conv_px] = view_tilt::to_camera(q_rotate(q_conj(q_norm(drawn_q)), apart), tilt);
        c.afw_baseline = spacing;
        c.asw_stale_eye = 2;
        [c.rw, c.rh] = g.render;
        c.sx = c.src_w as f32 / c.rw as f32;
        c.sy = c.src_h as f32 / c.rh as f32;
        c.near_z = g.near.max(0.001);
        c.far_z = g.far.max(1.0);
    }
}

/// What the warp made up for since the last log line.
#[derive(Default)]
pub(super) struct Report {
    moved_mm: Vec<f32>,
    turned_deg: Vec<f32>,
    still: u32,
}
impl Report {
    pub(super) fn add(&mut self, shift: Option<&Shift>) {
        let Some(s) = shift else {
            self.still += 1;
            return;
        };
        let len = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
        self.moved_mm.push(1000.0 * len(s.eyes[0]).max(len(s.eyes[1])));
        let t = s.turn;
        let sin = (t.x * t.x + t.y * t.y + t.z * t.z).sqrt();
        self.turned_deg.push((2.0 * sin.atan2(t.w.abs())).to_degrees());
    }
    pub(super) fn line(&mut self) -> Option<String> {
        if self.moved_mm.is_empty() {
            self.still = 0;
            return None;
        }
        let mut at = |v: fn(&mut Self) -> &mut Vec<f32>| {
            let v = v(self);
            v.sort_unstable_by(f32::total_cmp);
            let out = (v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)], v.len());
            v.clear();
            out
        };
        let (m50, m95, n) = at(|s| &mut s.moved_mm);
        let (t50, t95, _) = at(|s| &mut s.turned_deg);
        let still = std::mem::take(&mut self.still);
        Some(format!(
            "vr: late head warp: {n} images moved, {still} without depth; eyes p50 {m50:.1} mm p95 {m95:.1} mm, turn p50 {t50:.2} deg p95 {t95:.2} deg"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yaw(deg: f32) -> XrQuaternionf {
        let (y, w) = (deg.to_radians() * 0.5).sin_cos();
        XrQuaternionf { x: 0.0, y, z: 0.0, w }
    }
    fn close(a: [f32; 3], b: [f32; 3]) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5), "{a:?} != {b:?}");
    }

    #[test]
    fn a_still_head_moves_nothing() {
        let q = yaw(33.0);
        let s = Shift::new((q, Some([1.0, 2.0, 3.0])), (q, [1.0, 2.0, 3.0]), 0.064, 1.0);
        close(s.eyes[0], [0.0; 3]);
        close(s.eyes[1], [0.0; 3]);
        assert!((s.turn.w - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_step_is_read_in_the_drawn_heads_axes() {
        // Facing left (+90 deg yaw looks along -X), a step along -X is a step forward (-Z).
        let q = yaw(90.0);
        let s = Shift::new((q, Some([0.0; 3])), (q, [-0.05, 0.02, 0.0]), 0.064, 2.0);
        close(s.eyes[0], [0.0, 0.04, -0.1]);
        close(s.eyes[1], [0.0, 0.04, -0.1]);
    }

    #[test]
    fn a_turn_on_the_spot_swings_the_eyes_apart() {
        let s = Shift::new((yaw(0.0), Some([0.0; 3])), (yaw(10.0), [0.0; 3]), 0.064, 1.0);
        let (sin, cos) = 10f32.to_radians().sin_cos();
        // Turning left takes the left eye back and the right eye forward.
        close(s.eyes[0], [0.032 * (1.0 - cos), 0.0, 0.032 * sin]);
        close(s.eyes[1], [-0.032 * (1.0 - cos), 0.0, -0.032 * sin]);
    }

    #[test]
    fn a_camera_that_ignored_the_head_or_a_jump_only_turns() {
        let none = Shift::new((yaw(0.0), None), (yaw(5.0), [9.0; 3]), 0.064, 1.0);
        assert_eq!(none.eyes, [[0.0; 3]; 2]);
        let jump = Shift::new((yaw(0.0), Some([0.0; 3])), (yaw(0.0), [2.0, 0.0, 0.0]), 0.064, 1.0);
        close(jump.eyes[0], [0.0; 3]);
    }

    #[test]
    fn between_two_pairs_the_head_is_between_them() {
        let mut t = Track::default();
        assert!(t.drawn_from(None).is_none());
        t.pair(7, Some([0.0; 3]));
        assert_eq!(t.drawn_from(Some(0.5)), Some([0.0; 3]));
        t.pair(8, Some([0.1, 0.0, 0.0]));
        t.pair(8, Some([9.0; 3])); // a repeat of the same pair
        close(t.drawn_from(Some(0.5)).unwrap(), [0.05, 0.0, 0.0]);
        close(t.drawn_from(None).unwrap(), [0.1, 0.0, 0.0]);
        // A gap has nothing to be between.
        t.pair(11, Some([0.2, 0.0, 0.0]));
        close(t.drawn_from(Some(0.5)).unwrap(), [0.2, 0.0, 0.0]);
        t.pair(12, None);
        assert!(t.drawn_from(None).is_none());
    }
}

#[cfg(test)]
#[path = "late_warp_gpu.rs"]
mod gpu;
