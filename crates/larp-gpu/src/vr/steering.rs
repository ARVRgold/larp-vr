//! Steering with the left hand. Its grip takes the wheel wherever the hand is; from there up or
//! forward is right, as for a hand on the wheel's left side, and down or back is left.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use super::openxr::XrQuaternionf;
use super::{hand_steering, q_rotate};

/// The player has the wheel of a car, a motorcycle or a boat, and the left grip nothing else to do.
static WANTED: AtomicBool = AtomicBool::new(false);
/// How far the hand moves for all of it, in millimetres.
static FULL_MM: AtomicU32 = AtomicU32::new(CAR_MM);
/// A car's wheel is turned further than the handlebar of a motorcycle or the wheel of a boat.
const CAR_MM: u32 = 286;
const OTHER_MM: u32 = 200;
/// How far the wheel is turned, as the bits of an `f32`; `u32::MAX` while the hand is off it.
static TURNED: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn set_hand_steers(on: bool, car: bool) {
    FULL_MM.store(if car { CAR_MM } else { OTHER_MM }, Relaxed);
    WANTED.store(on, Relaxed);
}

/// -1 to 1 for the title's left stick, while the hand has the wheel.
pub fn hand_steer() -> Option<f32> {
    let bits = TURNED.load(Relaxed);
    (bits != u32::MAX).then(|| f32::from_bits(bits))
}

/// How long the controller buzzes once the hand has the wheel.
const BUZZ_MS: u64 = 40;
/// A hand the headset has lost sight of keeps the wheel where it was for this long.
const LOST_MS: u64 = 500;
/// Metres that turn nothing: a hand is never quite still.
const STILL: f32 = 0.008;
/// The title takes no notice of a stick that is pushed less.
const TITLE_DEAD: f32 = 0.21;

#[derive(Default)]
pub(super) struct Wheel {
    /// Where the hand closed, when, and when it was last seen.
    taken: Option<([f32; 3], u64, u64)>,
    turned: f32,
}

impl Wheel {
    /// `grip`: held, with nothing in the way. `ahead`: the seat's direction. The buzz's strength.
    pub(super) fn step(&mut self, grip: bool, hand: Option<[f32; 3]>, ahead: XrQuaternionf, now_ms: u64) -> f32 {
        let much = hand_steering();
        let full = FULL_MM.load(Relaxed) as f32 * 0.1 / much.max(1) as f32;
        if !grip || much == 0 || !WANTED.load(Relaxed) {
            *self = Self::default();
        } else if let Some(hand) = hand {
            let (from, since, _) = self.taken.unwrap_or((hand, now_ms, now_ms));
            self.taken = Some((from, since, now_ms));
            self.turned = turned(from, hand, ahead, full);
        } else if self.taken.is_some_and(|(_, _, seen)| now_ms.saturating_sub(seen) > LOST_MS) {
            *self = Self::default();
        }
        TURNED.store(self.taken.map_or(u32::MAX, |_| self.turned.to_bits()), Relaxed);
        if self.taken.is_some_and(|(_, since, _)| now_ms.saturating_sub(since) < BUZZ_MS) { 0.3 } else { 0.0 }
    }
}

fn turned(from: [f32; 3], hand: [f32; 3], ahead: XrQuaternionf, full: f32) -> f32 {
    let front = q_rotate(ahead, [0.0, 0.0, -1.0]);
    let long = front[0].hypot(front[2]).max(1e-3);
    let forward = ((hand[0] - from[0]) * front[0] + (hand[2] - from[2]) * front[2]) / long;
    let way = forward + hand[1] - from[1];
    let part = ((way.abs() - STILL) / (full - STILL)).clamp(0.0, 1.0);
    if part == 0.0 { 0.0 } else { (TITLE_DEAD + (1.0 - TITLE_DEAD) * part).copysign(way) }
}

#[test]
fn up_or_forward_is_right_and_back_or_down_is_left() {
    let turn = |degrees: f32| {
        let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
        XrQuaternionf { x: 0.0, y: s, z: 0.0, w: c }
    };
    let from = [-0.2, 1.1, -0.4];
    for yaw in [0.0, 90.0, -130.0] {
        let moved = |by: [f32; 3]| {
            let by = q_rotate(turn(yaw), by);
            turned(from, std::array::from_fn(|i| from[i] + by[i]), turn(yaw), 0.20)
        };
        assert_eq!([moved([0.0, 0.25, 0.0]), moved([0.0, 0.0, -0.25]), moved([0.0, -0.25, 0.0]), moved([0.0, 0.0, 0.25])], [1.0, 1.0, -1.0, -1.0], "{yaw}");
        // Sideways and a hand at rest turn nothing.
        assert_eq!([moved([0.2, 0.0, 0.0]), moved([0.0, 0.005, 0.0])].map(|t| t.abs() < 1e-3), [true, true]);
        assert!((0.55..0.65).contains(&moved([0.0, 0.104, 0.0])));
        assert!((0.21..0.23).contains(&moved([0.0, 0.009, 0.0])));
    }
}

#[test]
fn the_wheel_is_taken_where_the_hand_closes_and_let_go_with_it() {
    let (ahead, mut wheel) = (XrQuaternionf { x: 0.0, y: 0.0, z: 0.0, w: 1.0 }, Wheel::default());
    let hand = |up: f32| Some([0.0, up, 0.0]);
    let mut at = |grip, hand, ms| (wheel.step(grip, hand, ahead, ms), hand_steer());
    set_hand_steers(true, false);
    assert_eq!(at(false, hand(1.0), 0), (0.0, None));
    assert_eq!(at(true, hand(1.4), 10), (0.3, Some(0.0)));
    assert_eq!(at(true, hand(1.7), 100), (0.0, Some(1.0)));
    // Out of sight for a moment, then for good.
    assert_eq!(at(true, None, 400), (0.0, Some(1.0)));
    assert_eq!(at(true, None, 700), (0.0, None));
    assert_eq!(at(true, hand(1.7), 800).1, Some(0.0));
    assert_eq!(at(false, hand(1.7), 900).1, None);
    // A car takes a longer way for the same.
    assert_eq!(at(true, hand(1.0), 1000).1, Some(0.0));
    let motorcycle = at(true, hand(1.1), 1100).1.unwrap();
    set_hand_steers(true, true);
    let car = at(true, hand(1.1), 1200).1.unwrap();
    assert!((0.64..0.72).contains(&((car - TITLE_DEAD) / (motorcycle - TITLE_DEAD))), "{car} {motorcycle}");
    set_hand_steers(false, true);
    assert_eq!(at(true, hand(1.0), 1300).1, None);
}
