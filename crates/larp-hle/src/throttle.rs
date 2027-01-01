//! The throttle of a boat, beside its wheel (LarpCity VR, ini `hand_throttle`). A grip that closes at
//! the lever takes it: forward from there is gas, back is less of it and then astern. Let go it stays
//! where it is, as a real one does, and near the middle it falls into neutral. Whoever pulls a trigger
//! or pushes the stick drives with that again.
use super::*;
use std::sync::atomic::AtomicBool;

use atwheel::Mine;
use helm::{Helm, Shape};

/// How near the palm has to be to take it (m).
const REACH: f32 = 0.15;
/// From neutral to all of it (m).
const LONG: f32 = 0.12;
/// This part of it does nothing, and let go in twice as much it is neutral.
const STILL: f32 = 0.08;
/// The title takes no notice of a trigger that is pulled less, and this much takes the boat back.
const TRIGGER_DEAD: f32 = 0.10;
const PULLED: f32 = 0.3;
const NOTCHES: f32 = 4.0;
/// Where it is from the wheel's middle (to the right, ahead, up; m) in a boat that does not say so.
const BESIDE: V = [0.33, -0.04, -0.02];

/// That hand is at it; its grip closed there.
static NEAR: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static HOLDS: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
/// The boat, and how its lever stands.
static LEVER: Mutex<(usize, Lever)> = Mutex::new((0, Lever::NONE));

#[derive(Clone, Copy, Debug, PartialEq)]
struct Lever {
    /// -1 to 1.
    power: f32,
    /// The hand that has it, and where along its way that was last (m).
    held: Option<(usize, f32)>,
    notch: i32,
}

impl Lever {
    const NONE: Self = Self { power: 0.0, held: None, notch: 0 };

    /// A hand has it there along its way. Whether it went over a notch.
    fn step(&mut self, hand: Option<(usize, f32)>) -> bool {
        let Some((side, at)) = hand else {
            if self.held.take().is_some() && self.power.abs() < 2.0 * STILL {
                self.power = 0.0;
            }
            return false;
        };
        // Past its end it does not go along, and comes back at once with the hand.
        let from = self.held.filter(|h| h.0 == side).map_or(at, |h| h.1);
        self.power = (self.power + (at - from) / LONG).clamp(-1.0, 1.0);
        self.held = Some((side, at));
        let notch = (self.power * NOTCHES).round() as i32;
        std::mem::replace(&mut self.notch, notch) != notch
    }

    /// The title's brake and gas, besides what the player's own are. `held`: some hand has it.
    fn gives(&mut self, held: bool, [brake, gas]: [f32; 2]) -> [f32; 2] {
        if !held && brake.max(gas) > PULLED {
            self.power = 0.0;
        }
        let much = ((self.power.abs() - STILL) / (1.0 - STILL)).clamp(0.0, 1.0);
        let much = if much == 0.0 { 0.0 } else { TRIGGER_DEAD + (1.0 - TRIGGER_DEAD) * much };
        if self.power < 0.0 { [brake.max(much), gas] } else { [brake, gas.max(much)] }
    }
}

fn on() -> bool {
    vr::hand_throttle() != 0 && atwheel::on() && crate::vehicle::seat() == crate::vehicle::Seat::BoatDriver
}

/// Where it is in neutral, as the player's body sees it.
fn place(helm: &Helm) -> Option<V> {
    let beside = || (0..3).fold(helm.at, |p, k| add(p, scale(helm.sides[k], BESIDE[k])));
    (helm.shape == Shape::Wheel).then(|| helm.lever.unwrap_or_else(beside))
}

/// Which hands hold it, by the grips that nothing else has, and the grips for everything else.
pub fn claim(grips: [bool; 2], free: [bool; 2], now: Instant) -> ([bool; 2], [bool; 2]) {
    static MINE: Mutex<[Mine; 2]> = Mutex::new([Mine::NONE; 2]);
    let mut mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    let on = on();
    // Somebody out of the boat, or in the third person, where no hand is seen at it. A pause or the
    // map leaves it as it is.
    if !on && crate::vehicle::in_world() {
        LEVER.lock().unwrap_or_else(|e| e.into_inner()).1 = Lever::NONE;
    }
    let mut rest = grips;
    let holds = std::array::from_fn(|k| {
        let (holds, left) = mine[k].step(grips[k], on, free[k] && NEAR[k].load(Acquire), k == 1, now);
        rest[k] = left;
        HOLDS[k].store(holds, Release);
        holds
    });
    (holds, rest)
}

/// The title's brake and gas with it.
pub fn gives(triggers: [f32; 2]) -> [f32; 2] {
    if on() { LEVER.lock().unwrap_or_else(|e| e.into_inner()).1.gives(holding(0) || holding(1), triggers) } else { triggers }
}

/// Whether that hand has it.
pub(super) fn holding(side: usize) -> bool {
    HOLDS[side].load(Acquire)
}

/// How far each palm is from it, if it is in reach.
pub(super) fn reached(helm: Option<&Helm>, palms: [Option<V>; 2]) -> [Option<f32>; 2] {
    let at = helm.filter(|_| on()).and_then(place);
    let far = palms.map(|palm| palm.zip(at).map(|(palm, at)| length(sub(palm, at))).filter(|far| *far < REACH));
    (0..2).for_each(|k| NEAR[k].store(far[k].is_some(), Release));
    far
}

/// Moves it with the hand that has it. Gives where that one's palm is on it.
pub(super) fn step(helm: Option<&Helm>, palms: [Option<V>; 2]) -> Option<(usize, V)> {
    let mut state = LEVER.lock().unwrap_or_else(|e| e.into_inner());
    let Some((helm, at)) = helm.filter(|_| on()).and_then(|h| Some((h, place(h)?))) else {
        state.1.step(None);
        return None;
    };
    if state.0 != helm.vehicle {
        *state = (helm.vehicle, Lever::NONE);
        vr::log_msg(&format!("vr: throttle: at {:.2?} from the wheel, known={}", helm.sides.map(|s| dot(s, sub(at, helm.at))), helm.lever.is_some()));
    }
    let hand = (0..2).find(|&k| holding(k)).and_then(|k| Some((k, dot(helm.sides[1], palms[k]?))));
    let had = state.1.held.map(|h| h.0);
    if state.1.step(hand) && had.is_some() {
        vr::pulse(hand.map_or(1, |h| h.0), if state.1.notch == 0 { 0.5 } else { 0.25 }, 20);
    }
    if had != hand.map(|h| h.0) {
        vr::log_msg(&format!("vr: throttle: hand={:?}, at {:.2}", hand.map(|h| h.0), state.1.power));
        if let Some((k, _)) = hand {
            vr::pulse(k, 0.5, 40);
        }
    }
    hand.map(|(k, _)| (k, add(at, scale(helm.sides[1], state.1.power * LONG))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_with_the_hand_and_stays_where_it_is_let_go() {
        let mut lever = Lever::NONE;
        // Taken anywhere, it starts from where it stands.
        assert!(!lever.step(Some((1, 0.40))) && lever.gives(true, [0.0; 2]) == [0.0; 2]);
        assert!(lever.step(Some((1, 0.46))) && (lever.power - 0.5).abs() < 1e-5);
        let [brake, gas] = lever.gives(true, [0.0; 2]);
        assert!(brake == 0.0 && (0.45..0.6).contains(&gas));
        // Beyond its end and back.
        lever.step(Some((1, 0.60)));
        lever.step(Some((1, 0.54)));
        assert!((lever.power - 0.5).abs() < 1e-5);
        lever.step(None);
        assert!((lever.power - 0.5).abs() < 1e-5 && lever.gives(false, [0.0, 0.2])[1] > 0.4);
        // The other hand takes it from there, all the way astern.
        lever.step(Some((0, 0.10)));
        lever.step(Some((0, -0.30)));
        assert_eq!(lever.gives(true, [0.0; 2]), [1.0, 0.0]);
        // Held it does not mind the triggers; let go it gives the boat back to them.
        assert_eq!(lever.gives(true, [0.0, 1.0]), [1.0, 1.0]);
        lever.step(None);
        assert_eq!((lever.gives(false, [0.0, 1.0]), lever.gives(false, [0.0; 2])), ([0.0, 1.0], [0.0; 2]));
        // Near the middle it falls into neutral.
        lever.step(Some((1, 0.0)));
        lever.step(Some((1, 0.018)));
        assert!(lever.power > 0.1);
        lever.step(None);
        assert_eq!(lever.power, 0.0);
    }
}
