//! The right controller as a laser pointer on the title's weapon wheel, which it draws in the
//! middle of its HUD. The title takes a slot for the way the right stick is pushed, so what the
//! laser points at becomes that.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::openxr::{XrPosef, XrQuaternionf};
use super::{q_conj, q_norm, q_rotate, quad_ray_uv};

/// How far the slots are from the middle, in parts of the HUD's width.
const SLOTS: f32 = 0.14;
/// Between these many times that far a slot is pointed at.
const NEAR: f32 = 0.40;
const FAR: f32 = 1.75;
/// The hand turns this far first (its cosine, 3 degrees), or the wheel would open with a choice.
const TURNS: f32 = 0.9986;

/// The way the stick would be pushed, to the right and up.
static AT: Mutex<Option<([f32; 2], Instant)>> = Mutex::new(None);
pub fn wheel_pointed() -> Option<[f32; 2]> {
    let at = *AT.lock().unwrap_or_else(|e| e.into_inner());
    at.filter(|(_, when)| when.elapsed() < Duration::from_millis(100)).map(|(way, _)| way)
}

#[derive(Default)]
pub(super) struct WheelPointer {
    /// Where the hand pointed when the wheel opened.
    first: Option<[f32; 3]>,
    moved: bool,
}

impl WheelPointer {
    /// `hud`: the panel with the wheel on it and its size, while the wheel is open and the hand is
    /// seen. Where the laser meets the panel.
    pub(super) fn step(&mut self, hand: [f32; 3], aim: XrQuaternionf, hud: Option<(XrPosef, f32, f32)>) -> Option<[f32; 3]> {
        let Some((pose, w, h)) = hud else {
            if self.first.is_some() {
                *self = Self::default();
                *AT.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            return None;
        };
        let way = q_rotate(q_norm(aim), [0.0, 0.0, -1.0]);
        let first = *self.first.get_or_insert(way);
        self.moved |= (0..3).map(|i| first[i] * way[i]).sum::<f32>() < TURNS;
        let [u, v] = quad_ray_uv(hand, way, pose, w, h)?;
        let [x, y] = [(u - 0.5) * w, (0.5 - v) * h];
        *AT.lock().unwrap_or_else(|e| e.into_inner()) = push(x, y, w).filter(|_| self.moved).map(|p| (p, Instant::now()));
        let on = q_rotate(q_norm(pose.orientation), [x, y, 0.0]);
        Some([pose.position.x + on[0], pose.position.y + on[1], pose.position.z + on[2]])
    }
}

/// `at` from the middle of the wheel, on a panel `w` wide.
fn push(x: f32, y: f32, w: f32) -> Option<[f32; 2]> {
    let far = x.hypot(y);
    (NEAR * SLOTS * w..FAR * SLOTS * w).contains(&far).then(|| [x / far, y / far])
}

/// Seen from the head: for the shader.
pub(super) fn in_head(at: [f32; 3], eyes: [f32; 3], head: XrQuaternionf) -> [f32; 3] {
    q_rotate(q_conj(q_norm(head)), std::array::from_fn(|i| at[i] - eyes[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vr::openxr::XrVector3f;

    fn turn(yaw: f32, pitch: f32) -> XrQuaternionf {
        let ((sy, cy), (sp, cp)) = ((yaw.to_radians() * 0.5).sin_cos(), (pitch.to_radians() * 0.5).sin_cos());
        XrQuaternionf { x: cy * sp, y: sy * cp, z: -sy * sp, w: cy * cp }
    }

    #[test]
    fn a_slot_is_chosen_once_the_hand_has_moved_and_points_at_it() {
        let pose = XrPosef { orientation: turn(0.0, 0.0), position: XrVector3f { x: 0.0, y: 0.0, z: -2.0 } };
        let hud = Some((pose, 2.4, 1.35));
        let mut p = WheelPointer::default();
        // Opened with the hand already on a slot: nothing yet, but the laser is there.
        let at = p.step([0.0; 3], turn(-9.5, 0.0), hud).unwrap();
        assert!((at[0] - 0.3347).abs() < 0.01 && (at[2] + 2.0).abs() < 1e-4);
        assert_eq!(wheel_pointed(), None);
        // Up, then to the right: yaw turns to the left.
        p.step([0.0; 3], turn(0.0, 9.5), hud);
        let up = wheel_pointed().unwrap();
        assert!(up[0].abs() < 0.01 && up[1] > 0.99);
        p.step([0.0; 3], turn(-9.5, 0.0), hud);
        assert!(wheel_pointed().unwrap()[0] > 0.99);
        // The middle, and past the wheel: what was chosen stays the title's.
        p.step([0.0; 3], turn(0.0, 0.0), hud);
        assert_eq!(wheel_pointed(), None);
        p.step([0.0; 3], turn(-24.0, 0.0), hud);
        assert_eq!(wheel_pointed(), None);
        // Closed, and open again: from the start.
        p.step([0.0; 3], turn(0.0, 9.5), hud);
        assert!(p.step([0.0; 3], turn(0.0, 9.5), None).is_none() && wheel_pointed().is_none());
        p.step([0.0; 3], turn(0.0, 9.5), hud);
        assert_eq!(wheel_pointed(), None);
    }
}
