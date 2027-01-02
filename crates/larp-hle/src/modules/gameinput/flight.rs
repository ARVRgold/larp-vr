//! The title's pad of an aircraft that the hands fly (`larp_gpu::vr::hand_flight`). What a hand does
//! not do stays where the pad has it: without a grip that is everything, and X and B always turn the
//! nose. In first person the right stick does, too: the head looks round by itself, and a view turned
//! by the stick would only leave the seat. With both hands on the controls the left one has the power,
//! so the triggers are free: the right one fires, as on a real stick, and the left one aims.
use super::{B, LEFT_SHOULDER, RIGHT_SHOULDER, X};
use larp_gpu::vr::HandFlight;
use std::time::{Duration, Instant};

/// A trigger pulled this far fires or aims, or takes the power from the throttle.
const PULLED: f32 = 0.3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Flown {
    pub buttons: u32,
    pub stick: [f32; 2],
    pub triggers: [f32; 2],
}

/// `thumb`: the left stick.
pub(super) fn pad(hands: HandFlight, thumb: [f32; 2], triggers: [f32; 2]) -> Flown {
    let mut out = Flown { buttons: 0, stick: thumb, triggers };
    if let Some(stick) = hands.stick {
        out.stick = std::array::from_fn(|k| (stick[k] + thumb[k]).clamp(-1.0, 1.0));
    }
    if let Some(power) = hands.power {
        let [less, more] = &mut out.triggers;
        if hands.stick.is_some() {
            for (pulled, button) in [(&mut *less, LEFT_SHOULDER), (&mut *more, RIGHT_SHOULDER)] {
                if std::mem::take(pulled) > PULLED {
                    out.buttons |= button;
                }
            }
        }
        *more = if *less > PULLED { 0.0 } else { more.max(power) };
        *less = less.max(-power);
    }
    out
}

/// The right stick pushed this far to a side turns the nose there: the title has buttons for it.
const PEDAL: f32 = 0.4;

pub(super) fn nose(thumb: f32) -> u32 {
    match thumb {
        x if x < -PEDAL => X,
        x if x > PEDAL => B,
        _ => 0,
    }
}

/// Y has to be held this long to get out: a tap in the air would be a long way down.
const LEAVES: Duration = Duration::from_millis(600);

/// `since`: when Y went down.
pub(super) fn leaves(since: &mut Option<Instant>, down: bool, now: Instant) -> bool {
    if !down {
        *since = None;
        return false;
    }
    now.saturating_duration_since(*since.get_or_insert(now)) >= LEAVES
}

/// Held at a boat's wheel Y jumps overboard, and a tap only stands up. Into the water the player can walk.
const STANDS: Duration = Duration::from_millis(200);

/// What the title gets of Y. `since`: when it went down, and whether that was at a boat's wheel.
pub(super) fn stands(since: &mut Option<(Instant, bool)>, down: bool, boat: bool, now: Instant) -> bool {
    if !down {
        *since = None;
        return false;
    }
    let (at, boat) = *since.get_or_insert((now, boat));
    !boat || now.saturating_duration_since(at) < STANDS
}

#[test]
fn y_at_a_boats_wheel_is_a_tap() {
    let (t, mut since) = (Instant::now(), None);
    let mut at = |ms, down, boat| stands(&mut since, down, boat, t + Duration::from_millis(ms));
    // No longer at the wheel it is still the same press. Getting in may take as long as it likes.
    assert_eq!([at(0, true, true), at(150, true, true), at(250, true, true), at(900, true, false), at(950, false, false)], [true, true, false, false, false]);
    assert_eq!([at(1000, true, false), at(1900, true, true)], [true, true]);
}

#[test]
fn only_a_long_press_leaves_an_aircraft() {
    let (t, mut since) = (Instant::now(), None);
    let mut at = |ms, down| leaves(&mut since, down, t + Duration::from_millis(ms));
    assert_eq!([at(0, true), at(500, true), at(550, false), at(560, true), at(1100, true), at(1200, true)], [false, false, false, false, false, true]);
}

#[test]
fn the_right_stick_turns_the_nose_to_its_side() {
    assert_eq!([-1.0, -0.3, 0.0, 0.3, 1.0, f32::NAN].map(nose), [X, 0, 0, 0, B, 0]);
}

#[test]
fn what_a_hand_does_not_do_stays_on_the_pad() {
    let fly = |stick, power, thumb, triggers| pad(HandFlight { stick, power }, thumb, triggers);
    let is = |buttons, stick, triggers| Flown { buttons, stick, triggers };
    // Neither hand: the pad as it is.
    assert_eq!(fly(None, None, [0.7, -0.5], [0.0, 0.8]), is(0, [0.7, -0.5], [0.0, 0.8]));
    // The stick alone: the triggers are the power, and the thumb can add to the hand.
    let tilted = [0.25, 0.5];
    assert_eq!(fly(Some(tilted), None, [0.0; 2], [0.0, 0.8]), is(0, tilted, [0.0, 0.8]));
    assert_eq!(fly(Some(tilted), None, [0.25, 1.0], [0.6, 0.0]), is(0, [0.5, 1.0], [0.6, 0.0]));
    // The power alone: the thumb has the stick, and the triggers still add to it and take it away.
    assert_eq!(fly(None, Some(0.5), [0.3, 0.4], [0.0, 0.8]), is(0, [0.3, 0.4], [0.0, 0.8]));
    assert_eq!(fly(None, Some(0.5), [0.0; 2], [1.0, 0.0]).triggers, [1.0, 0.0]);
    assert_eq!(fly(None, Some(-0.5), [0.0; 2], [0.0; 2]).triggers, [0.5, 0.0]);
    // Both: the triggers aim and fire, and do nothing to the power.
    assert_eq!(fly(Some(tilted), Some(0.5), [0.0; 2], [0.0, 0.8]), is(RIGHT_SHOULDER, tilted, [0.0, 0.5]));
    assert_eq!(fly(Some(tilted), Some(-0.5), [0.0; 2], [1.0, 1.0]), is(LEFT_SHOULDER | RIGHT_SHOULDER, tilted, [0.5, 0.0]));
    assert_eq!(fly(Some(tilted), Some(0.0), [0.0; 2], [0.2, 0.2]), is(0, tilted, [0.0; 2]));
}
