//! Where the player's right hand finds a weapon: at the hips, behind the shoulders, at the chest.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use super::openxr::XrQuaternionf;
use super::{holsters, q_norm, q_rotate};

/// The right hip, the left hip, behind the right shoulder, behind the left one, the chest.
pub const HOLSTER_PLACES: usize = 5;
pub const HOLSTER_CHEST: usize = 4;
/// Where the hand finds the last weapon while no place has its own.
const USUAL: u32 = 0b00101;

static REACHED: AtomicU32 = AtomicU32::new(0);
static WORTH: AtomicU32 = AtomicU32::new(USUAL);

/// The place the right hand is at now, of those where it has something to do.
pub fn holster_reached() -> Option<usize> {
    (REACHED.load(Relaxed) as usize).checked_sub(1)
}

/// The places (one bit each) where the right hand has something to do, once each weapon has its
/// own. `None`: they have not.
pub fn set_holsters_worth(places: Option<u32>) {
    WORTH.store(places.unwrap_or(USUAL), Relaxed);
}

/// Where the player put weapons away: the weapon's hash and the place.
static KEPT: Mutex<Vec<(u32, usize)>> = Mutex::new(Vec::new());

pub fn holster_kept() -> Vec<(u32, usize)> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn set_holster_kept(kept: Vec<(u32, usize)>) {
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = kept;
}

/// From now on that weapon belongs there, and no other.
pub fn keep_in_holster(weapon: u32, place: usize) {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|k| k.0 != weapon && k.1 != place);
    if weapon != 0 && place < HOLSTER_PLACES {
        kept.push((weapon, place));
    }
}

pub(super) fn kept_text() -> String {
    holster_kept().iter().map(|(weapon, place)| format!("{weapon:08x}:{place}")).collect::<Vec<_>>().join(",")
}

pub(super) fn read_kept(text: &str) {
    for (weapon, place) in text.split(',').filter_map(|k| k.trim().split_once(':')) {
        if let (Ok(weapon), Ok(place)) = (u32::from_str_radix(weapon, 16), place.parse()) {
            keep_in_holster(weapon, place);
        }
    }
}

/// How long the controller buzzes once the hand gets there.
const BUZZ_MS: u64 = 60;

#[derive(Default)]
pub(super) struct Reach {
    since: Option<(usize, u64)>,
}

impl Reach {
    /// `hand`: from the middle of the eyes, while there is one to follow. The buzz's strength.
    pub(super) fn step(&mut self, hand: Option<[f32; 3]>, head: XrQuaternionf, now_ms: u64) -> f32 {
        let worth = if holsters() == 2 { WORTH.load(Relaxed) } else { USUAL };
        self.reach(hand, head, worth, now_ms)
    }

    fn reach(&mut self, hand: Option<[f32; 3]>, head: XrQuaternionf, worth: u32, now_ms: u64) -> f32 {
        let place = hand.and_then(|hand| at(hand, head, self.since.map(|s| s.0))).filter(|p| worth & 1 << p != 0);
        REACHED.store(place.map_or(0, |p| p as u32 + 1), Relaxed);
        self.since = place.map(|p| self.since.filter(|s| s.0 == p).unwrap_or((p, now_ms)));
        if self.since.is_some_and(|(_, since)| now_ms.saturating_sub(since) < BUZZ_MS) { 0.35 } else { 0.0 }
    }
}

/// `was`: the hand is there already and has a little more room before it has left.
fn at(hand: [f32; 3], head: XrQuaternionf, was: Option<usize>) -> Option<usize> {
    // The body faces the way the head does, seen from above. The head's right hand side stays level
    // when the player looks down at the hip.
    let right = q_rotate(q_norm(head), [1.0, 0.0, 0.0]);
    let long = right[0].hypot(right[2]);
    if long < 0.3 {
        return None;
    }
    let (x, z) = (right[0] / long, right[2] / long);
    let hand = [hand[0] * x + hand[2] * z, hand[1], hand[0] * z - hand[2] * x];
    let inside = |place: usize, room: f32| (0..3).all(|i| hand[i] > SPACE[place][i][0] - room && hand[i] < SPACE[place][i][1] + room);
    was.filter(|&p| inside(p, 0.04)).or_else(|| (0..HOLSTER_PLACES).find(|&p| inside(p, 0.0)))
}

/// Each place's room from the middle of the eyes: to the right, up, ahead. The right hand reaches
/// across the body for the left ones and not as far back.
const SPACE: [[[f32; 2]; 3]; HOLSTER_PLACES] = [
    [[0.08, 0.42], [-0.95, -0.50], [-0.30, 0.12]],
    [[-0.42, -0.08], [-0.95, -0.50], [-0.30, 0.20]],
    [[0.02, 0.38], [-0.32, 0.12], [-0.45, -0.04]],
    [[-0.40, -0.10], [-0.32, 0.12], [-0.45, 0.06]],
    [[-0.12, 0.12], [-0.55, -0.32], [-0.05, 0.17]],
];

#[test]
fn the_places_turn_with_the_head() {
    let turn = |axis: usize, degrees: f32| {
        let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
        let mut q = XrQuaternionf { x: 0.0, y: 0.0, z: 0.0, w: c };
        if axis == 0 { q.x = s } else { q.y = s }
        q
    };
    // Right, up, back: at each place, then aiming, at rest in front, and on a wheel.
    let hands = [
        [0.22, -0.65, 0.05], [-0.22, -0.65, -0.05], [0.18, -0.12, 0.15], [-0.18, -0.12, 0.05], [0.02, -0.42, -0.08],
        [0.15, -0.15, -0.5], [0.15, -0.4, -0.3], [-0.05, -0.35, -0.4],
    ];
    for yaw in [0.0, 90.0, -130.0] {
        let found = hands.map(|hand| at(q_rotate(turn(1, yaw), hand), turn(1, yaw), None));
        assert_eq!(found, [Some(0), Some(1), Some(2), Some(3), Some(4), None, None, None], "{yaw}");
    }
    // Looking down at the hip.
    assert_eq!(at(hands[0], turn(0, -60.0), None), Some(0));
    let mut reach = Reach::default();
    let ahead = turn(0, 0.0);
    assert_eq!([(Some(hands[5]), 0), (Some(hands[0]), 10), (Some(hands[0]), 60), (Some(hands[0]), 80), (None, 90), (Some(hands[0]), 100), (Some(hands[2]), 180), (Some(hands[1]), 300)]
        .map(|(hand, ms)| reach.reach(hand, ahead, USUAL, ms)), [0.0, 0.35, 0.35, 0.0, 0.0, 0.35, 0.35, 0.0]);
}

#[test]
fn a_weapon_put_away_elsewhere_stays_there() {
    KEPT.lock().unwrap().clear();
    read_kept("1b06d571:0,2be6766b:3, junk, 5:9");
    assert_eq!(holster_kept(), [(0x1b06d571, 0), (0x2be6766b, 3)]);
    keep_in_holster(0x2be6766b, 0);
    assert_eq!(kept_text(), "2be6766b:0");
    KEPT.lock().unwrap().clear();
}
