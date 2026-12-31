//! The fingers of a hand as the player has them on the controller: the index finger with its
//! trigger, the thumb with what it touches, the other three with the grip.
//! After gta6-vr's vivr/src/fingers.rs (GPL-3.0).

use super::gunplay::Fingers;
use larp_gpu::vr::VrTouch;

/// Pulled less than this a trigger rests.
const PULLED: f32 = 0.03;

/// A hand at rest, open, and one closed to a fist.
const OPEN: Fingers = [[14.0, 34.0, 4.0, 4.0], [3.0, 6.0, 8.0, 5.0], [0.0, 14.0, 20.0, 12.0], [-3.0, 18.0, 24.0, 14.0], [-6.0, 20.0, 26.0, 16.0]];
const SHUT: Fingers = [[46.0, -4.0, 28.0, 20.0], [1.0, 72.0, 88.0, 44.0], [0.0, 76.0, 90.0, 46.0], [-1.0, 78.0, 90.0, 46.0], [-2.0, 78.0, 88.0, 46.0]];
/// A fist with the middle finger up.
pub(super) const MIDDLE: Fingers = [SHUT[0], SHUT[1], [0.0, 4.0, 6.0, 4.0], SHUT[3], SHUT[4]];
/// A fist with the index finger out.
pub(super) const POINT: Fingers = [SHUT[0], [0.0, 3.0, 5.0, 3.0], SHUT[2], SHUT[3], SHUT[4]];
/// The thumb away from the controller while the others are closed: up.
const THUMB_UP: [f32; 4] = [10.0, 66.0, 0.0, 0.0];
/// The hand is closed before the grip counts as pressed, at a half: a light squeeze is a gesture and
/// opens no weapon wheel.
const CLOSED: f32 = 0.42;
/// How far a hand closes round what it holds.
const HOLDS: f32 = 0.68;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Controller {
    pub touch: VrTouch,
    pub trigger: f32,
    pub squeeze: f32,
    /// There is something in the hand to close round.
    pub holds: bool,
    /// The trigger alone makes a fist.
    pub fist: f32,
}

fn between(a: [f32; 4], b: [f32; 4], k: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

/// How far the index finger is bent: straight off the trigger, and round it as it is pulled.
/// A controller that does not tell a touch has it half way.
fn index(touch: Option<bool>, trigger: f32) -> f32 {
    match touch {
        _ if trigger > PULLED => 0.42 + 0.58 * trigger.min(1.0),
        Some(false) => 0.0,
        Some(true) => 0.32,
        None => 0.20,
    }
}

/// The free hand's fingers.
pub(super) fn free(c: &Controller) -> Fingers {
    let most = if c.holds { HOLDS } else { 1.0 };
    let grip = (c.squeeze / CLOSED).max(c.fist).clamp(0.0, 1.0);
    let thumb = match c.touch.thumb {
        Some(false) if c.fist < 0.3 => between(OPEN[0], THUMB_UP, grip),
        Some(false) => between(OPEN[0], SHUT[0], grip),
        // On the controller: nearer to the palm, and over the fingers once those are closed.
        _ => between(OPEN[0], SHUT[0], (0.45 + 0.55 * grip).min(most + 0.1)),
    };
    let first = if c.holds { index(c.touch.trigger, c.trigger).max(grip) } else { index(c.touch.trigger, c.trigger) };
    let curl = [first, grip, grip, grip].map(|k: f32| k.min(most));
    let finger = |f: usize| between(OPEN[f], SHUT[f], curl[f - 1]);
    [thumb, finger(1), finger(2), finger(3), finger(4)]
}

/// The index finger off the trigger of a weapon held in `grip`: straight along the frame.
pub(super) fn along_the_gun(touch: Option<bool>, trigger: f32, grip: [f32; 4]) -> [f32; 4] {
    if touch == Some(false) && trigger <= PULLED { [13.0, 9.0, 7.0, 4.0] } else { grip }
}

/// The hand round a pistol that spins on the index finger.
pub(super) fn round_the_finger(grip: Fingers, open: f32) -> Fingers {
    const ROUND: Fingers = [[8.0, 58.0, 0.0, 0.0], [2.0, 38.0, 58.0, 22.0], [0.0, 16.0, 18.0, 10.0], [-4.0, 14.0, 16.0, 10.0], [-8.0, 12.0, 14.0, 10.0]];
    std::array::from_fn(|f| between(grip[f], ROUND[f], open))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sum(f: [f32; 4]) -> f32 {
        f[1] + f[2] + f[3]
    }

    #[test]
    fn pointing_a_thumb_up_and_a_fist_are_told_apart() {
        let touch = |trigger, thumb| VrTouch { trigger: Some(trigger), thumb: Some(thumb) };
        let points = free(&Controller { touch: touch(false, true), squeeze: 1.0, ..Default::default() });
        assert!(sum(points[1]) < 25.0 && points[2..].iter().all(|f| sum(*f) > 200.0));
        let up = free(&Controller { touch: touch(true, false), trigger: 1.0, squeeze: 1.0, ..Default::default() });
        assert!(up[0][1] > 60.0 && sum(up[1]) > 200.0);
        let fist = free(&Controller { touch: touch(true, true), trigger: 1.0, squeeze: 1.0, ..Default::default() });
        assert!(fist[0][1] < 0.0 && fist[1..].iter().all(|f| sum(*f) > 200.0));
        let open = free(&Controller { touch: touch(false, false), ..Default::default() });
        assert!(open[1..].iter().all(|f| sum(*f) < 70.0));
        // Round a thing no finger closes all the way.
        let round = free(&Controller { touch: touch(false, true), squeeze: 1.0, holds: true, ..Default::default() });
        assert!(round[1..].iter().all(|f| (100.0..170.0).contains(&sum(*f))), "{round:?}");
    }

    #[test]
    fn a_finger_off_the_trigger_lies_along_the_gun() {
        let grip = [5.0, 28.4, 30.0, 17.9];
        assert!(sum(along_the_gun(Some(false), 0.0, grip)) < 25.0);
        // On it, pulled, and where the controller does not tell.
        for (touch, trigger) in [(Some(true), 0.0), (Some(false), 0.4), (None, 0.0)] {
            assert_eq!(along_the_gun(touch, trigger, grip), grip);
        }
    }
}
