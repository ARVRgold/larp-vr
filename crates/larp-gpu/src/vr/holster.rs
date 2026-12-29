//! Where the player's right hand finds the weapon: at the hip and behind the shoulder.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use super::openxr::XrQuaternionf;
use super::{q_norm, q_rotate};

static REACHED: AtomicBool = AtomicBool::new(false);

/// Whether the right hand is at one of them now.
pub fn holster_reached() -> bool {
    REACHED.load(Relaxed)
}

/// How long the controller buzzes once the hand gets there.
const BUZZ_MS: u64 = 60;

#[derive(Default)]
pub(super) struct Reach {
    since_ms: Option<u64>,
}

impl Reach {
    /// `hand`: from the middle of the eyes, while there is one to follow. The buzz's strength.
    pub(super) fn step(&mut self, hand: Option<[f32; 3]>, head: XrQuaternionf, now_ms: u64) -> f32 {
        let there = hand.is_some_and(|hand| at(hand, head, self.since_ms.is_some()));
        REACHED.store(there, Relaxed);
        self.since_ms = there.then(|| self.since_ms.unwrap_or(now_ms));
        if self.since_ms.is_some_and(|since| now_ms.saturating_sub(since) < BUZZ_MS) { 0.35 } else { 0.0 }
    }
}

/// `stay`: the hand is there already and has a little more room before it has left.
fn at(hand: [f32; 3], head: XrQuaternionf, stay: bool) -> bool {
    // The body faces the way the head does, seen from above. The head's right hand side stays level
    // when the player looks down at the hip.
    let right = q_rotate(q_norm(head), [1.0, 0.0, 0.0]);
    let long = right[0].hypot(right[2]);
    if long < 0.3 {
        return false;
    }
    let (x, z) = (right[0] / long, right[2] / long);
    let side = hand[0] * x + hand[2] * z;
    let ahead = hand[0] * z - hand[2] * x;
    let room = if stay { 0.04 } else { 0.0 };
    let within = |v: f32, from: f32, to: f32| v > from - room && v < to + room;
    let hip = within(side, 0.08, 0.42) && within(hand[1], -0.95, -0.50) && within(ahead, -0.30, 0.12);
    let shoulder = within(side, 0.02, 0.38) && within(hand[1], -0.32, 0.12) && within(ahead, -0.45, -0.04);
    hip || shoulder
}

#[test]
fn the_hip_and_the_shoulder_turn_with_the_head() {
    let turn = |axis: usize, degrees: f32| {
        let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
        let mut q = XrQuaternionf { x: 0.0, y: 0.0, z: 0.0, w: c };
        if axis == 0 { q.x = s } else { q.y = s }
        q
    };
    // Right, up, back: at the hip, behind the shoulder, aiming, at rest in front, the left hip.
    let hands = [[0.22, -0.65, 0.05], [0.18, -0.12, 0.15], [0.15, -0.15, -0.5], [0.15, -0.4, -0.3], [-0.22, -0.65, 0.05]];
    for yaw in [0.0, 90.0, -130.0] {
        let found = hands.map(|hand| at(q_rotate(turn(1, yaw), hand), turn(1, yaw), false));
        assert_eq!(found, [true, true, false, false, false], "{yaw}");
    }
    // Looking down at the hip.
    assert!(at(hands[0], turn(0, -60.0), false));
    let mut reach = Reach::default();
    let ahead = turn(0, 0.0);
    assert_eq!([(Some(hands[2]), 0), (Some(hands[0]), 10), (Some(hands[0]), 60), (Some(hands[0]), 80), (None, 90), (Some(hands[0]), 100)]
        .map(|(hand, ms)| reach.step(hand, ahead, ms)), [0.0, 0.35, 0.35, 0.0, 0.0, 0.35]);
}
