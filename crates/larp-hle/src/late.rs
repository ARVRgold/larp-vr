//! For Late Hands (`larp-gpu` `vr/late_hands.rs`): which controller poses the hands of this camera
//! were worked out from, and which boxes they, what they hold and the forearms fill. Only of hands
//! that go with their controller, or are on the weapon in the other hand: one on a wheel, a door or
//! a person stays where the title draws it.

use super::*;
use vr::{Crate, Goes, LateHand};

/// Further than this from the controller (m, radians) a hand was put somewhere.
const PUT: (f32, f32) = (0.05, 0.35);
/// The boxes reach this far past what they hold (m).
const ROUND: f32 = 0.025;

pub(super) struct Hands {
    pub room: [Option<vr::RoomPose>; 2],
    /// As the controllers are held.
    pub held: [Option<Target>; 2],
    /// After what puts a hand somewhere, before what only calms it down.
    pub placed: [Option<Target>; 2],
    pub shown: [Option<Target>; 2],
    pub supported: bool,
    pub busy: bool,
}

fn put_elsewhere(held: Target, placed: Target) -> bool {
    let turn = qnorm(qmul(placed.rotation, conj(held.rotation)));
    let angle = 2.0 * length([turn[0], turn[1], turn[2]]).atan2(turn[3].abs());
    length(sub(placed.wrist, held.wrist)) > PUT.0 || angle > PUT.1
}

/// A box in the wrist's axes, from its least and its greatest corner.
fn from_to(least: V, most: V) -> Crate {
    Crate {
        at: scale(add(least, most), 0.5),
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        half: scale(sub(most, least), 0.5),
    }
}

/// The weapon's, which sits in the hand turned and may be drawn larger.
fn weapon(c: &Carried) -> Option<Crate> {
    let [x, y, z, _, a, b, d] = read::<usize>(c.entity.checked_add(0x20)?).and_then(model_bounds)?;
    let (mut middle, mut least) = ([x, y, z], [a, b, d]);
    let size = c.hold.size;
    if gunplay::is_gun(c.handle) && !gunplay::is_pistol(c.handle) {
        // Its stock, sight and what is on the muzzle are models of their own.
        let most = sub(scale(middle, 2.0), least);
        // A stock folded over the top stands up furthest.
        let most = [most[0] + 0.08, most[1], most[2].max(0.17)];
        least = [least[0].min(-0.36), least[1], least[2].min(-0.10)];
        middle = scale(add(least, most), 0.5);
    }
    let mut half = sub(middle, least).map(|v| v * size + ROUND);
    if gunplay::is_pistol(c.handle) {
        // It may be spinning on the finger.
        half = [half[0].max(half[2]); 3];
    }
    Some(Crate {
        at: add(c.hold.origin, qrot(c.hold.turn, scale(middle, size))),
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| qrot(c.hold.turn, v)),
        half,
    })
}

pub(super) fn note(hands: Hands, carried: Option<&Carried>, body: Matrix, cam: Matrix) {
    if vr::late_hands() == 0 {
        return;
    }
    let (Some(axes), Some(view)) = (basis(body), basis(cam)) else { return vr::note_late_hands([None, None]) };
    // Of the arms posed last, as the body is drawn.
    let elbows = WRISTS.lock().unwrap_or_else(|e| e.into_inner()).each_ref().map(|w| w.as_ref().map(|w| w.motion.elbow));
    let out = |v: V| add(add(scale(axes[0], v[0]), scale(axes[1], v[1])), scale(axes[2], v[2]));
    let seen = |v: V| view.map(|a| dot(a, v));
    let from = sub(world(body[3]), world(cam[3]));
    let phone = phone_out();
    let made = [0usize, 1].map(|k| {
        let (grip, held, placed, shown) = (hands.room[k]?, hands.held[k]?, hands.placed[k]?, hands.shown[k]?);
        let goes = if k == 0 && hands.supported { Goes::WithOther } else { Goes::Free };
        if goes == Goes::Free && put_elsewhere(held, placed) || atwheel::holding(k) || grab::holds(k) || people::holds(k) {
            return None;
        }
        let gun = carried.filter(|_| k == 1);
        let thing = if let Some(c) = gun {
            weapon(c)
        } else if phone && (k == 0) == vr::phone_in_left_hand() {
            // The palm is to the other side in each hand, and the phone is turned to the eyes.
            Some(from_to([-0.02, -0.10, -0.14], [0.28, 0.24, 0.14]))
        } else if k == 0 && hands.busy {
            // A magazine or a round.
            Some(from_to([0.0, -0.15, -0.15], [0.28, 0.18, 0.15]))
        } else {
            None
        };
        let elbow = elbows[k].filter(|e| (0.1..0.45).contains(&length(sub(*e, shown.wrist))));
        let elbow = elbow.unwrap_or_else(|| sub(shown.wrist, qrot(shown.rotation, [0.26, 0.0, 0.0])));
        Some(LateHand {
            grip,
            wrist: seen(add(from, out(shown.wrist))),
            axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| seen(out(qrot(shown.rotation, v)))),
            elbow: seen(add(from, out(elbow))),
            hand: from_to([-0.03, -0.09, -0.09], [0.23, 0.12, 0.09]),
            thing,
            goes,
            calm: gun.is_some_and(|c| gunplay::is_gun(c.handle)),
        })
    });
    vr::note_late_hands(made);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_that_was_put_somewhere_stays_there() {
        let at = Target { wrist: [0.2, 0.4, 0.3], rotation: qnorm([0.1, 0.2, 0.0, 1.0]) };
        assert!(!put_elsewhere(at, at));
        assert!(!put_elsewhere(at, Target { wrist: [0.22, 0.42, 0.3], ..at }));
        assert!(put_elsewhere(at, Target { wrist: [0.2, 0.4, 0.4], ..at }));
        assert!(put_elsewhere(at, Target { rotation: qnorm(qmul([0.0, 0.0, 0.3, 1.0], at.rotation)), ..at }));
        let b = from_to([-0.03, -0.12, -0.11], [0.23, 0.12, 0.11]);
        assert!((b.at[0] - 0.10).abs() < 1e-6 && (b.half[1] - 0.12).abs() < 1e-6);
    }
}
