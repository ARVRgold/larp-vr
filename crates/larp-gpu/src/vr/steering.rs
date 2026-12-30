//! Steering with the hands. A grip takes the wheel where the hand is; from there up or forward is
//! right for the left hand, as on the left side of a wheel, and left for the right hand. Both
//! together turn it by what they do in the middle.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use super::openxr::XrQuaternionf;
use super::{hand_steering, q_rotate};

/// The hands that have the wheel of a car, a motorcycle or a boat while their grip is held, by bits.
static WANTED: AtomicU32 = AtomicU32::new(0);
/// How far the hand moves for all of it, in millimetres.
static FULL_MM: AtomicU32 = AtomicU32::new(CAR_MM);
/// A car's wheel is turned further than the handlebar of a motorcycle or the wheel of a boat.
const CAR_MM: u32 = 360;
const OTHER_MM: u32 = 200;
/// How far the wheel is turned, as the bits of an `f32`; `u32::MAX` while no hand is on it.
static TURNED: AtomicU32 = AtomicU32::new(u32::MAX);

pub fn set_hand_steers(hands: [bool; 2], car: bool) {
    FULL_MM.store(if car { CAR_MM } else { OTHER_MM }, Relaxed);
    WANTED.store(u32::from(hands[0]) | u32::from(hands[1]) << 1, Relaxed);
}

/// -1 to 1 for the title's left stick, while a hand has the wheel.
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

#[derive(Clone, Copy)]
struct Taken {
    /// Where the hand is while the wheel is straight.
    from: [f32; 3],
    since: u64,
    seen: u64,
}

#[derive(Default)]
pub(super) struct Wheel {
    taken: [Option<Taken>; 2],
    /// The hands that turned it last, by bits.
    by: usize,
    /// How far, in metres to the right.
    way: f32,
}

impl Wheel {
    /// `grips`: held, with nothing in the way. `ahead`: the seat's direction. The buzz's strength.
    pub(super) fn step(&mut self, grips: [bool; 2], hands: [Option<[f32; 3]>; 2], ahead: XrQuaternionf, now_ms: u64) -> [f32; 2] {
        let much = hand_steering();
        let full = FULL_MM.load(Relaxed) as f32 * 0.1 / much.max(1) as f32;
        let wanted = WANTED.load(Relaxed);
        for (k, taken) in self.taken.iter_mut().enumerate() {
            if !grips[k] || much == 0 || wanted & 1 << k == 0 {
                *taken = None;
            } else if let Some(hand) = hands[k] {
                taken.get_or_insert(Taken { from: hand, since: now_ms, seen: now_ms }).seen = now_ms;
            } else if taken.is_some_and(|t| now_ms.saturating_sub(t.seen) > LOST_MS) {
                *taken = None;
            }
        }
        // The right hand turns the wheel the other way.
        let hand = |k: usize| hands[k].map(|hand| (hand, [1.0, -1.0][k]));
        let by = (0..2).filter(|&k| self.taken[k].is_some() && hands[k].is_some()).fold(0, |all, k| all | 1 << k);
        if self.taken.iter().all(Option::is_none) {
            (self.by, self.way) = (0, 0.0);
        } else if by != 0 {
            if by != self.by {
                // Taken or let go by one, the wheel stays as it is.
                for (k, taken) in self.taken.iter_mut().enumerate() {
                    if let Some((taken, (hand, turns))) = taken.as_mut().zip(hand(k)) {
                        taken.from = [hand[0], hand[1] - turns * self.way, hand[2]];
                    }
                }
                self.by = by;
            }
            let ways = (0..2).filter_map(|k| self.taken[k].zip(hand(k))).map(|(taken, (hand, turns))| turns * way(taken.from, hand, ahead));
            self.way = ways.sum::<f32>() / by.count_ones() as f32;
        }
        TURNED.store(if self.taken.iter().any(Option::is_some) { turned(self.way, full).to_bits() } else { u32::MAX }, Relaxed);
        self.taken.map(|t| if t.is_some_and(|t| now_ms.saturating_sub(t.since) < BUZZ_MS) { 0.3 } else { 0.0 })
    }
}

/// How far the hand went up and forward.
fn way(from: [f32; 3], hand: [f32; 3], ahead: XrQuaternionf) -> f32 {
    let front = q_rotate(ahead, [0.0, 0.0, -1.0]);
    let long = front[0].hypot(front[2]).max(1e-3);
    ((hand[0] - from[0]) * front[0] + (hand[2] - from[2]) * front[2]) / long + hand[1] - from[1]
}

fn turned(way: f32, full: f32) -> f32 {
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
            turned(way(from, std::array::from_fn(|i| from[i] + by[i]), turn(yaw)), 0.20)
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
    let mut at = |grip, hand, ms| (wheel.step([grip, false], [hand, None], ahead, ms)[0], hand_steer());
    set_hand_steers([true, false], false);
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
    set_hand_steers([true, false], true);
    let car = at(true, hand(1.1), 1200).1.unwrap();
    assert!((0.50..0.60).contains(&((car - TITLE_DEAD) / (motorcycle - TITLE_DEAD))), "{car} {motorcycle}");
    // The right hand turns it the other way.
    set_hand_steers([true, true], false);
    let mut wheel = Wheel::default();
    let mut both = |grips, [left, right]: [f32; 2], ms| { wheel.step(grips, [hand(left), hand(right)], ahead, ms); hand_steer().map(|t| (t * 100.0).round()) };
    assert_eq!([both([false, true], [1.0, 1.0], 2000), both([false, true], [1.0, 1.3], 2010), both([false, true], [1.0, 0.7], 2020)], [Some(0.0), Some(-100.0), Some(100.0)]);
    assert_eq!(both([false; 2], [1.0, 1.0], 2030), None);
    // Both turn it as one wheel, and it stays where it is when one lets go or takes hold.
    let half = both([true, true], [1.0, 1.0], 2100).and_then(|_| both([true, true], [1.1, 0.9], 2110));
    assert!(half.is_some_and(|t| (55.0..65.0).contains(&t)), "{half:?}");
    assert_eq!([both([true, false], [1.1, 0.9], 2120), both([true, false], [1.1, 0.4], 2130), both([true, true], [1.1, 1.4], 2140)], [half; 3]);
    assert_eq!([both([false, true], [1.1, 1.4], 2150), both([false, true], [0.5, 1.5], 2160)], [half, Some(0.0)]);
    set_hand_steers([false; 2], true);
    assert_eq!(both([true, true], [1.0, 1.0], 2170), None);
}
