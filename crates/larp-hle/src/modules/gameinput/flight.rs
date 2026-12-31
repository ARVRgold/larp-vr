//! The title's pad of an aircraft that the hands fly (`larp_gpu::vr::hand_flight`). What a hand does
//! not do stays with its thumb: without a grip it is the pad as it always is. With the stick in the
//! right hand the left thumb is free for the pedals, as on every pair of sticks for models, and for the
//! power until the left hand has that, too. Then the right trigger is the one on a real stick: it fires.
use super::{B, RIGHT_SHOULDER, X};
use larp_gpu::vr::HandFlight;

/// The title has the pedals on two buttons: the thumb presses one from here on, until it is back there.
const PEDAL: f32 = 0.40;
const PEDAL_BACK: f32 = 0.28;
/// A thumb on the pedals does not also change the power.
const LIFTS: f32 = 0.30;
/// A trigger pulled this far fires, or brakes against the throttle.
const PULLED: f32 = 0.3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Flown {
    pub buttons: u32,
    pub stick: [f32; 2],
    pub triggers: [f32; 2],
}

/// The pedal that is down: -1 the left one, 1 the right one.
#[derive(Default)]
pub(super) struct Pedals(i8);

impl Pedals {
    pub(super) const fn new() -> Self {
        Self(0)
    }

    pub(super) fn step(&mut self, hands: HandFlight, thumb: [f32; 2], triggers: [f32; 2]) -> Flown {
        let mut out = Flown { buttons: 0, stick: thumb, triggers };
        if let Some(stick) = hands.stick {
            let far = if self.0 == 0 { PEDAL } else { PEDAL_BACK };
            self.0 = if thumb[0].abs() < far { 0 } else { thumb[0].signum() as i8 };
            out.buttons = [X, 0, B][(self.0 + 1) as usize];
            out.stick = stick;
            if hands.power.is_none() {
                let lifts = ((thumb[1].abs() - LIFTS) / (1.0 - LIFTS)).clamp(0.0, 1.0);
                let side = usize::from(thumb[1] > 0.0);
                out.triggers[side] = out.triggers[side].max(lifts);
            }
        } else {
            self.0 = 0;
        }
        if let Some(power) = hands.power {
            let [less, more] = &mut out.triggers;
            if hands.stick.is_some() {
                if *more > PULLED {
                    out.buttons |= RIGHT_SHOULDER;
                }
                *more = 0.0;
            }
            // The left trigger still takes the power away.
            *more = if *less > PULLED { 0.0 } else { more.max(power) };
            *less = less.max(-power);
        }
        out
    }
}

#[test]
fn what_a_hand_does_not_do_stays_with_its_thumb() {
    let fly = |stick, power, thumb, triggers| Pedals::new().step(HandFlight { stick, power }, thumb, triggers);
    let pad = |buttons, stick, triggers| Flown { buttons, stick, triggers };
    // Neither hand: the pad as it is.
    assert_eq!(fly(None, None, [0.7, -0.5], [0.0, 0.8]), pad(0, [0.7, -0.5], [0.0, 0.8]));
    // The stick alone: pedals and power under the left thumb, and the triggers as they are.
    let tilted = [0.2, 0.6];
    assert_eq!(fly(Some(tilted), None, [0.0; 2], [0.0, 0.8]), pad(0, tilted, [0.0, 0.8]));
    assert_eq!(fly(Some(tilted), None, [-0.9, 0.2], [0.0; 2]), pad(X, tilted, [0.0; 2]));
    assert_eq!(fly(Some(tilted), None, [0.9, -0.2], [0.0; 2]), pad(B, tilted, [0.0; 2]));
    assert_eq!([1.0, -1.0].map(|y| fly(Some(tilted), None, [0.1, y], [0.0; 2]).triggers), [[0.0, 1.0], [1.0, 0.0]]);
    // The power alone: the thumb still has the stick, and the trigger can add to it.
    assert_eq!(fly(None, Some(0.5), [0.3, 0.4], [0.0, 0.8]), pad(0, [0.3, 0.4], [0.0, 0.8]));
    assert_eq!(fly(None, Some(-0.5), [0.0; 2], [0.0; 2]).triggers, [0.5, 0.0]);
    // Both: the right trigger fires, the thumb has the pedals only, and the left trigger brakes.
    assert_eq!(fly(Some(tilted), Some(0.5), [0.0, 1.0], [0.0, 0.8]), pad(RIGHT_SHOULDER, tilted, [0.0, 0.5]));
    assert_eq!(fly(Some(tilted), Some(0.5), [0.0; 2], [1.0, 0.0]).triggers, [1.0, 0.0]);
}

#[test]
fn a_pedal_does_not_flutter_under_the_thumb() {
    let mut pedals = Pedals::new();
    let hands = HandFlight { stick: Some([0.0; 2]), power: None };
    let pressed = [0.35, 0.45, 0.35, 0.25, 0.35, -0.5, -0.3, 0.0].map(|x| pedals.step(hands, [x, 0.0], [0.0; 2]).buttons);
    assert_eq!(pressed, [0, B, B, 0, 0, X, X, 0]);
}
