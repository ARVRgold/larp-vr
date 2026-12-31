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

/// What each hand holds that is no weapon, and when it was last drawn there.
static PROPS: Mutex<[Option<(Crate, Instant)>; 2]> = Mutex::new([None; 2]);

/// The model with these bounds (its middle, its least corner), drawn at `rows`, in the axes of the wrist.
fn around(middle: V, least: V, rows: &Matrix, wrist: (V, Q), body: Matrix) -> Option<Crate> {
    let axes = basis(body)?;
    let to_body = |v: V| axes.map(|a| dot(a, v));
    let to_wrist = |v: V| qrot(conj(wrist.1), v);
    let place = to_wrist(sub(to_body(sub(world(rows[3]), world(body[3]))), wrist.0));
    let ways: [V; 3] = std::array::from_fn(|i| to_wrist(to_body(xyz(rows[i]))));
    let sizes = ways.map(length);
    if sizes.iter().any(|s| !(0.2..5.0).contains(s)) {
        return None;
    }
    Some(Crate {
        at: (0..3).fold(place, |p, i| add(p, scale(ways[i], middle[i]))),
        axes: std::array::from_fn(|i| scale(ways[i], 1.0 / sizes[i])),
        half: std::array::from_fn(|i| (middle[i] - least[i]) * sizes[i] + ROUND),
    })
}

/// Called for each thing the title draws on the player's hand.
pub(super) fn prop(hand: usize, entity: usize, rows: &Matrix, wrists: &[Option<Motion>; 2], body: Matrix) {
    if vr::late_hands() == 0 {
        return;
    }
    let found = || {
        let w = &wrists[hand].as_ref()?.motion;
        let [x, y, z, _, a, b, c] = read::<usize>(entity.checked_add(0x20)?).and_then(model_bounds)?;
        around([x, y, z], [a, b, c], rows, (w.to, w.rotation), body)
    };
    // One further away than a hand reaches hangs on the arm.
    if let Some(b) = found().filter(|b| length(b.at) - length(b.half) < 0.25 && b.half.iter().all(|h| *h < 0.6)) {
        let mut props = PROPS.lock().unwrap_or_else(|e| e.into_inner());
        // The largest, if there are several.
        let size = |b: &Crate| b.half.iter().product::<f32>();
        if props[hand].is_none_or(|(old, at)| at.elapsed() > PROP_FRESH || size(&b) >= size(&old) * 0.99) {
            props[hand] = Some((b, Instant::now()));
        }
    }
}
const PROP_FRESH: Duration = Duration::from_millis(100);

fn in_hand(k: usize) -> Option<Crate> {
    PROPS.lock().unwrap_or_else(|e| e.into_inner())[k].filter(|(_, at)| at.elapsed() < PROP_FRESH).map(|(b, _)| b)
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
        } else if let Some(b) = in_hand(k) {
            Some(b)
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
    const UPRIGHT: Q = [0.0, 0.0, 0.0, 1.0];

    #[test]
    fn a_hand_that_was_put_somewhere_stays_there() {
        let at = Target { wrist: [0.2, 0.4, 0.3], rotation: qnorm([0.1, 0.2, 0.0, 1.0]) };
        assert!(!put_elsewhere(at, at));
        assert!(!put_elsewhere(at, Target { wrist: [0.22, 0.42, 0.3], ..at }));
        assert!(put_elsewhere(at, Target { wrist: [0.2, 0.4, 0.4], ..at }));
        assert!(put_elsewhere(at, Target { rotation: qnorm(qmul([0.0, 0.0, 0.3, 1.0], at.rotation)), ..at }));
        // A book in the hand, on a player who looks to the left: 20 cm ahead of the wrist, larger than its model.
        let body = [[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [5.0, 6.0, 7.0, 0.0]];
        let rows = [[0.0, 2.0, 0.0, 0.0], [-2.0, 0.0, 0.0, 0.0], [0.0, 0.0, 2.0, 0.0], [5.0 - 0.4, 6.0 + 0.3, 7.0, 0.0]];
        let axes = basis(body).unwrap();
        let at = axes.map(|a| dot(a, [-0.4, 0.3, 0.0]));
        let b = around([0.0, 0.0, 0.05], [-0.1, -0.02, -0.1], &rows, (sub(at, [0.0, 0.0, 0.2]), UPRIGHT), body).unwrap();
        assert!(length(sub(b.at, [0.0, 0.0, 0.3])) < 1e-5 && (b.half[0] - 0.2 - ROUND).abs() < 1e-5 && (b.half[2] - 0.3 - ROUND).abs() < 1e-5, "{b:?}");
        let b = from_to([-0.03, -0.12, -0.11], [0.23, 0.12, 0.11]);
        assert!((b.at[0] - 0.10).abs() < 1e-6 && (b.half[1] - 0.12).abs() < 1e-6);
    }
}
