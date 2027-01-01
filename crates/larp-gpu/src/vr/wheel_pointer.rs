//! The right controller as a laser pointer on the title's weapon wheel, which it draws in the
//! middle of its HUD. The title takes a slot for the way the right stick is pushed, so what the
//! laser points at becomes that. A radio's stations stand in a row above the middle of the same HUD.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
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

/// In a radio's row of five: how far they are apart, how high above the middle and how large, in
/// parts of the HUD's width. To their right, at this height, is the volume.
const APART: f32 = 0.0643;
const ROW: f32 = 0.236;
const HALF: f32 = 0.036;
const VOLUME: [f32; 2] = [0.21, 0.223];

/// What of a radio the laser is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Station {
    /// One so many to the right of the one in the middle.
    Row(i32),
    Volume,
}
static STATIONS: AtomicBool = AtomicBool::new(false);
static STATION: Mutex<Option<(Station, Instant)>> = Mutex::new(None);
/// What is open is a radio's row, not the weapon wheel.
pub fn set_stations_open(on: bool) {
    STATIONS.store(on, Ordering::Relaxed);
}
pub fn station_pointed() -> Option<Station> {
    let at = *STATION.lock().unwrap_or_else(|e| e.into_inner());
    at.filter(|(_, when)| when.elapsed() < Duration::from_millis(100)).map(|(station, _)| station)
}

/// `at` from the middle of the HUD, in parts of its width.
fn station(x: f32, y: f32) -> Option<Station> {
    let k = (x / APART).round();
    if k.abs() <= 2.0 && (y - ROW).abs() < HALF {
        Some(Station::Row(k as i32))
    } else {
        ((x - VOLUME[0]).abs() < 0.045 && (y - VOLUME[1]).abs() < 0.012).then_some(Station::Volume)
    }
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
        let row = STATIONS.load(Ordering::Relaxed);
        *AT.lock().unwrap_or_else(|e| e.into_inner()) = push(x, y, w).filter(|_| self.moved && !row).map(|p| (p, Instant::now()));
        *STATION.lock().unwrap_or_else(|e| e.into_inner()) = station(x / w, y / w).filter(|_| row).map(|s| (s, Instant::now()));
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

    #[test]
    fn a_radios_stations_are_where_the_title_shows_them() {
        // Measured in a picture of it.
        for (x, k) in [(-0.129, -2), (-0.064, -1), (-0.001, 0), (0.064, 1), (0.128, 2)] {
            assert!([0.215, 0.236, 0.26].iter().all(|&y| station(x, y) == Some(Station::Row(k))));
        }
        assert_eq!(station(0.201, 0.223), Some(Station::Volume));
        assert!(station(0.0, 0.18).is_none() && station(0.0, 0.0).is_none() && station(0.3, 0.236).is_none());
    }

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
