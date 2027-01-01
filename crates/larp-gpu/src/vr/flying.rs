//! Flying with the hands. The right grip takes the stick and the left one the throttle of a plane or
//! the collective of a helicopter, each where the hand is: a hand is not seen on its controls, and
//! nobody has to look for them. Where the throttle is to the right of the pilot they change over. The stick springs back when it is let go; so does the collective, for
//! a helicopter hovers by itself. A plane keeps the throttle it was left with.

use std::sync::Mutex;

use super::openxr::{XrPosef, XrQuaternionf};
use super::{hand_flying, q_conj, q_mul, q_rotate};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Craft {
    Plane,
    Helicopter,
}

/// What the hands ask of an aircraft.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HandFlight {
    /// A hand has the stick: to the right and forward, -1 to 1 each, as the title's left stick.
    pub stick: Option<[f32; 2]>,
    /// The other one has the power, or left it there: -1 to 1.
    pub power: Option<f32>,
}

struct Asked {
    craft: Option<Craft>,
    /// The hand that has the stick.
    stick: usize,
    hands: [bool; 2],
    flight: HandFlight,
}
static ASKED: Mutex<Asked> = Mutex::new(Asked { craft: None, stick: 1, hands: [false; 2], flight: HandFlight { stick: None, power: None } });

/// The aircraft the player flies, and which hands have its controls. `None` keeps the aircraft: the
/// pause menu does not reset the throttle.
pub fn set_hand_flies(craft: Option<Option<Craft>>, hands: [bool; 2]) {
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(craft) = craft {
        asked.craft = craft;
    }
    asked.hands = hands;
}

/// Which hand has the stick, 0 the left one. Not while a hand has anything.
pub fn set_stick_hand(hand: usize) {
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if asked.hands == [false; 2] {
        asked.stick = hand.min(1);
    }
}
pub fn stick_hand() -> usize {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).stick
}

/// Whether the player flies an aircraft.
pub(super) fn in_craft() -> bool {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).craft.is_some()
}

pub fn hand_flight() -> HandFlight {
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).flight
}

/// How far the stick is tilted forward or back, and to the side, for all of it (degrees), and how
/// far the hand is moved for as much without a tilt (m). A real stick does both at once.
const PITCH: f32 = 32.0;
const ROLL: f32 = 35.0;
const SWAY: f32 = 0.25;
/// Helicopters answer more sharply: the same takes this much more.
const CALMER: f32 = 1.2;
/// How far the hand moves from no power to all of it (m): a throttle forward, a collective up.
const THROTTLE: f32 = 0.18;
const COLLECTIVE: f32 = 0.14;
/// This part of it does nothing: a hand is never quite still.
const STILL: f32 = 0.08;
/// The title takes no notice of a stick that is pushed less, nor of a trigger.
const TITLE_DEAD: f32 = 0.21;
const TRIGGER_DEAD: f32 = 0.10;
/// The controller buzzes this long once the hand has a control, and for a notch of the throttle (ms).
const BUZZ_MS: u64 = 40;
const NOTCH_MS: u64 = 18;
const NOTCHES: f32 = 4.0;
/// A hand the headset has lost sight of keeps its control for this long.
const LOST_MS: u64 = 500;
/// A trigger pulled this far takes the power from a throttle nobody holds.
const PULLED: f32 = 0.3;

#[derive(Clone, Copy)]
struct Stick {
    from: XrPosef,
    since: u64,
    seen: u64,
    at: [f32; 2],
}

#[derive(Clone, Copy)]
struct Lever {
    /// Where the hand is for no power (m).
    none: f32,
    since: u64,
    seen: u64,
}

#[derive(Default)]
pub(super) struct Controls {
    craft: Option<Craft>,
    stick: Option<Stick>,
    lever: Option<Lever>,
    power: Option<f32>,
    notch: (i32, u64),
}

impl Controls {
    /// `grips`: held, with nothing in the way. `ahead`: the seat's direction. The buzz's strength.
    pub(super) fn step(&mut self, grips: [bool; 2], triggers: [f32; 2], hands: [Option<XrPosef>; 2], ahead: XrQuaternionf, now_ms: u64) -> [f32; 2] {
        let much = hand_flying();
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let craft = asked.craft.filter(|_| much != 0);
        if craft != self.craft {
            *self = Self { craft, ..Self::default() };
        }
        let Some(craft) = craft else {
            asked.flight = HandFlight::default();
            return [0.0; 2];
        };
        let much = much as f32 * 0.01;
        let front = q_rotate(ahead, [0.0, 0.0, -1.0]);
        let long = front[0].hypot(front[2]).max(1e-3);
        let front = [front[0] / long, 0.0, front[2] / long];

        // The stick.
        let (s, p) = (asked.stick, 1 - asked.stick);
        if !grips[s] || !asked.hands[s] {
            self.stick = None;
        } else if let Some(hand) = hands[s] {
            let stick = self.stick.get_or_insert(Stick { from: hand, since: now_ms, seen: now_ms, at: [0.0; 2] });
            let calmer = if craft == Craft::Helicopter { CALMER } else { 1.0 };
            stick.seen = now_ms;
            stick.at = pushed(tilt(stick.from, hand, front).map(|part| part * much / calmer));
        } else if self.stick.is_some_and(|s| now_ms.saturating_sub(s.seen) > LOST_MS) {
            self.stick = None;
        }

        // The power.
        let full = if craft == Craft::Helicopter { COLLECTIVE } else { THROTTLE } / much;
        let along = |hand: XrPosef| {
            let p = hand.position;
            if craft == Craft::Helicopter { p.y } else { p.x * front[0] + p.z * front[2] }
        };
        if !grips[p] || !asked.hands[p] {
            self.let_go(craft);
            let pulled = triggers[0] > PULLED || (triggers[1] > PULLED && self.stick.is_none());
            self.power = self.power.filter(|_| !pulled);
        } else if let Some(at) = hands[p].map(along) {
            let was = self.power.unwrap_or(0.0);
            let lever = self.lever.get_or_insert(Lever { none: at - was * full, since: now_ms, seen: now_ms });
            let power = ((at - lever.none) / full).clamp(-1.0, 1.0);
            // Past its end the lever does not go along, and comes back at once with the hand.
            (lever.none, lever.seen) = (at - power * full, now_ms);
            self.power = Some(power);
            let notch = (power * NOTCHES).round() as i32;
            let on_it = (power * NOTCHES - notch as f32).abs() < 0.2;
            if on_it && notch != self.notch.0 {
                self.notch = (notch, now_ms + NOTCH_MS);
            }
        } else if self.lever.is_some_and(|l| now_ms.saturating_sub(l.seen) > LOST_MS) {
            self.let_go(craft);
        }
        asked.flight = HandFlight { stick: self.stick.map(|s| s.at), power: self.power.map(powered) };

        let took = |since: Option<u64>| since.is_some_and(|since| now_ms.saturating_sub(since) < BUZZ_MS);
        let notch = if self.lever.is_none() || now_ms >= self.notch.1 { 0.0 } else if self.notch.0 == 0 { 0.4 } else { 0.2 };
        let mut buzz = [if took(self.lever.map(|l| l.since)) { 0.3 } else { notch }, if took(self.stick.map(|s| s.since)) { 0.3 } else { 0.0 }];
        if s == 0 {
            buzz.reverse();
        }
        buzz
    }

    fn let_go(&mut self, craft: Craft) {
        if self.lever.take().is_some() {
            self.power = self.power.filter(|power| craft == Craft::Plane && *power > STILL);
        }
    }
}

/// How far the stick is tilted since it was taken, to the right and forward: 1 is all of it.
fn tilt(from: XrPosef, now: XrPosef, front: [f32; 3]) -> [f32; 2] {
    let right = [-front[2], 0.0, front[0]];
    let mut d = q_mul(now.orientation, q_conj(from.orientation));
    if d.w < 0.0 {
        d = XrQuaternionf { x: -d.x, y: -d.y, z: -d.z, w: -d.w };
    }
    let sine = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt();
    // The angle over its sine, which has a value at rest, too.
    let turn = if sine > 1e-5 { 2.0 * sine.atan2(d.w) / sine } else { 2.0 }.to_degrees();
    let about = |axis: [f32; 3]| (d.x * axis[0] + d.y * axis[1] + d.z * axis[2]) * turn;
    let (a, b) = (from.position, now.position);
    let moved = |axis: [f32; 3]| (b.x - a.x) * axis[0] + (b.y - a.y) * axis[1] + (b.z - a.z) * axis[2];
    [about(front) / ROLL + moved(right) / SWAY, moved(front) / SWAY - about(right) / PITCH]
}

/// The title's stick for that: finer near the middle.
fn pushed(part: [f32; 2]) -> [f32; 2] {
    let far = part[0].hypot(part[1]);
    let much = ((far - STILL) / (1.0 - STILL)).clamp(0.0, 1.0);
    if much == 0.0 {
        return [0.0; 2];
    }
    let much = TITLE_DEAD + (1.0 - TITLE_DEAD) * 0.5 * (much + much * much);
    part.map(|p| p / far * much)
}

/// The title's trigger for that.
fn powered(power: f32) -> f32 {
    let much = ((power.abs() - STILL) / (1.0 - STILL)).clamp(0.0, 1.0);
    if much == 0.0 { 0.0 } else { (TRIGGER_DEAD + (1.0 - TRIGGER_DEAD) * much).copysign(power) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vr::openxr::XrVector3f;

    fn about(axis: [f32; 3], degrees: f32) -> XrQuaternionf {
        let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
        XrQuaternionf { x: axis[0] * s, y: axis[1] * s, z: axis[2] * s, w: c }
    }
    fn hand(orientation: XrQuaternionf, [x, y, z]: [f32; 3]) -> XrPosef {
        XrPosef { orientation, position: XrVector3f { x, y, z } }
    }
    const UP: [f32; 3] = [0.0, 1.0, 0.0];

    #[test]
    fn tilting_the_hand_moves_the_stick_there_wherever_the_seat_looks() {
        for seat in [0.0, 90.0, -140.0] {
            let turned = about(UP, seat);
            let front = q_rotate(turned, [0.0, 0.0, -1.0]);
            // The controller is held somehow.
            let from = hand(q_mul(turned, about([0.6, 0.0, 0.8], 50.0)), [0.3, 1.0, -0.2]);
            let to = |axis: [f32; 3], degrees: f32, by: [f32; 3]| {
                let by = q_rotate(turned, by);
                let q = q_mul(about(q_rotate(turned, axis), degrees), from.orientation);
                pushed(tilt(from, hand(q, [0.3 + by[0], 1.0 + by[1], -0.2 + by[2]]), front)).map(|v| (v * 100.0).round())
            };
            let still = [0.0; 3];
            // Top of the hand forward, back, to the right, to the left.
            assert_eq!(to([1.0, 0.0, 0.0], -32.0, still), [0.0, 100.0], "{seat}");
            assert_eq!(to([1.0, 0.0, 0.0], 32.0, still), [0.0, -100.0]);
            assert_eq!(to([0.0, 0.0, 1.0], -35.0, still), [100.0, 0.0]);
            assert_eq!(to([0.0, 0.0, 1.0], 35.0, still), [-100.0, 0.0]);
            // A twist, a hand at rest and one that is lifted do nothing.
            assert_eq!([to(UP, 30.0, still), to([1.0, 0.0, 0.0], 2.0, still), to(UP, 0.0, [0.0, 0.2, 0.0])], [[0.0; 2]; 3]);
            // Moved like a stick it takes less of a tilt.
            assert!(to([1.0, 0.0, 0.0], -20.0, [0.0, 0.0, -0.07])[1] > to([1.0, 0.0, 0.0], -20.0, still)[1] + 20.0);
        }
        // Half of the way is less than half of the stick.
        let half = pushed([0.0, 0.54])[1];
        assert!((0.45..0.52).contains(&half), "{half}");
    }

    #[test]
    fn the_hands_take_the_controls_where_they_are_and_a_plane_keeps_its_throttle() {
        let (ahead, mut fly) = (XrQuaternionf { x: 0.0, y: 0.0, z: 0.0, w: 1.0 }, Controls::default());
        let at = |up: f32, front: f32| Some(hand(ahead, [0.0, up, -front]));
        let mut step = |craft, grips: [bool; 2], left, right, triggers, ms| {
            set_hand_flies(Some(craft), grips);
            let buzz = fly.step(grips, triggers, [left, right], ahead, ms);
            (hand_flight(), buzz)
        };
        let plane = Some(Craft::Plane);
        let none = [0.0; 2];
        assert_eq!(step(plane, [false; 2], at(1.0, 0.3), at(1.0, 0.3), none, 0), (HandFlight::default(), none));
        // Taking them asks for nothing yet, and buzzes.
        assert_eq!(step(plane, [true; 2], at(1.0, 0.3), at(1.0, 0.3), none, 10), (HandFlight { stick: Some(none), power: Some(0.0) }, [0.3; 2]));
        let half = step(plane, [true; 2], at(1.2, 0.39), at(1.0, 0.3), none, 100).0.power.unwrap();
        assert!((0.45..0.55).contains(&half), "{half}");
        // Let go it stays, and is taken again from there, also elsewhere.
        assert_eq!(step(plane, [false, true], at(0.4, 0.0), at(1.0, 0.3), none, 200).0.power, Some(half));
        assert_eq!(step(plane, [false, true], None, at(1.0, 0.3), [0.0, 1.0], 210).0.power, Some(half));
        let again = step(plane, [true; 2], at(1.0, 0.1), at(1.0, 0.3), none, 300).0.power.unwrap();
        assert!((again - half).abs() < 1e-3);
        // All of it, and back at once from beyond.
        assert_eq!(step(plane, [true; 2], at(1.0, 0.6), at(1.0, 0.3), none, 400).0.power, Some(1.0));
        assert!(step(plane, [true; 2], at(1.0, 0.55), at(1.0, 0.3), none, 410).0.power.unwrap() < 0.8);
        // Behind nothing it brakes, for as long as it is held.
        assert_eq!(step(plane, [true; 2], at(1.0, 0.0), at(1.0, 0.3), none, 500).0.power, Some(-1.0));
        assert_eq!(step(plane, [false; 2], at(1.0, 0.0), at(1.0, 0.3), none, 510).0, HandFlight::default());
        // The triggers take over from a throttle nobody holds.
        step(plane, [true, false], at(1.0, 0.0), None, none, 600);
        assert!(step(plane, [true, false], at(1.0, 0.1), None, none, 610).0.power.unwrap() > 0.4);
        assert_eq!(step(plane, [false; 2], None, None, [0.0, 1.0], 620).0.power, None);
        // A helicopter's goes up, and hovers without a hand.
        let helicopter = Some(Craft::Helicopter);
        assert_eq!(step(helicopter, [true, false], at(1.0, 0.0), None, none, 700).0.power, Some(0.0));
        assert_eq!(step(helicopter, [true, false], at(1.0, 0.3), None, none, 710).0.power, Some(0.0));
        assert_eq!(step(helicopter, [true, false], at(1.2, 0.3), None, none, 720).0.power, Some(1.0));
        assert_eq!(step(helicopter, [false; 2], at(1.2, 0.3), None, none, 730).0.power, None);
        // A hand out of sight keeps its control for a moment.
        step(helicopter, [true; 2], at(1.0, 0.0), at(1.0, 0.0), none, 800);
        let held = step(helicopter, [true; 2], at(1.2, 0.0), at(1.0, 0.25), none, 810).0;
        assert_eq!(step(helicopter, [true; 2], None, None, none, 1200).0, held);
        assert_eq!(step(helicopter, [true; 2], None, None, none, 1400).0, HandFlight::default());
        // The pause menu keeps the throttle, getting out does not.
        step(plane, [true, false], at(1.0, 0.0), None, none, 1500);
        step(plane, [true, false], at(1.0, 0.2), None, none, 1510);
        set_hand_flies(None, [false; 2]);
        assert_eq!(hand_flight().power, Some(1.0));
        assert_eq!(step(plane, [false; 2], None, None, none, 1600).0.power, Some(1.0));
        assert_eq!(step(None, [false; 2], None, None, none, 1610).0, HandFlight::default());
        // The throttle on the right: the hands change over, but not while one has anything.
        step(plane, [true, false], at(1.0, 0.0), None, none, 1700);
        set_stick_hand(0);
        assert_eq!(stick_hand(), 1);
        step(plane, [false; 2], None, None, none, 1710);
        set_stick_hand(0);
        assert_eq!(step(plane, [false, true], at(1.0, 0.0), at(1.0, 0.0), none, 1720), (HandFlight { stick: None, power: Some(0.0) }, [0.0, 0.3]));
        assert_eq!(step(plane, [false, true], at(1.0, 0.0), at(1.0, 0.2), none, 1800).0.power, Some(1.0));
        assert!(step(plane, [true; 2], at(1.0, 0.0), at(1.0, 0.2), none, 1810).0.stick.is_some());
        assert!(step(plane, [true; 2], at(1.0, 0.2), at(1.0, 0.2), none, 1900).0.stick.unwrap()[1] > 0.5);
        step(None, [false; 2], None, None, none, 1910);
        set_stick_hand(1);
    }
}
