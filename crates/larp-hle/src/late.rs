//! For Late Hands (`larp-gpu` `vr/late_hands.rs`): which controller poses the hands of this camera
//! were worked out from, and which boxes they, what they hold and the forearms fill. Only of hands
//! that go with their controller, or are on the weapon in the other hand: one on a wheel, a door or
//! a person stays where the title draws it. And, once the skeleton is posed, along which lines the
//! hands and the rest of the body lie.

use super::*;
use std::collections::HashMap;
use vr::{Crate, Goes, LateHand, Limb, Skin};

/// Further than this from the controller (m, radians) a hand was put somewhere.
const PUT: (f32, f32) = (0.05, 0.35);
/// The boxes reach this far past what they hold (m).
const ROUND: f32 = vr::BOTTLE_ROOM;

/// Two bones, or a place on the second (in its own axes), and how thick it is around them (m).
#[derive(Clone, Copy, Debug)]
struct Line {
    from: usize,
    to: usize,
    off: V,
    thick: [f32; 2],
}
/// The skeleton's.
#[derive(Clone, Debug, Default)]
pub(super) struct Limbs {
    hands: [Vec<Line>; 2],
    body: Vec<Line>,
}
impl Limbs {
    pub(super) fn of(map: &body::Map, fingers: &[Option<gunplay::FingerRig>; 2]) -> Self {
        let line = |from: usize, to: usize, a: f32, b: f32| Line { from, to, off: [0.0; 3], thick: [a, b] };
        // On past a bone, in the axes of the rest pose.
        let past = |from: usize, way: V, a: f32, b: f32| Line { from, to: from, off: qrot(conj(map.rest[from].0), way), thick: [a, b] };
        let hands = [0, 1].map(|side| {
            let [_, _, elbow, hand] = map.arms[side];
            let mut out = vec![line(elbow, hand, 0.058, 0.040)];
            for (f, chain) in fingers[side].iter().flat_map(|r| r.chains.iter().enumerate()) {
                let (Some(&first), Some(&last)) = (chain.first(), chain.last()) else { continue };
                let wide = if f == 0 { 0.0025 } else { 0.0 };
                out.push(line(hand, first, 0.020, 0.018));
                // The first of four lies in the palm.
                let palm = chain.len().saturating_sub(3);
                for (j, pair) in chain.windows(2).enumerate() {
                    let (a, b) = if j < palm { (0.018, 0.012) } else { (0.0115, 0.0095) };
                    out.push(line(pair[0], pair[1], a + wide, b + wide));
                }
                if let [.., before, _] = chain[..]
                    && let Some(way) = unit(sub(map.rest[last].1, map.rest[before].1))
                {
                    out.push(past(last, scale(way, 0.020), 0.0095 + wide, 0.0075 + wide));
                }
            }
            out
        });
        let mut body = Vec::new();
        let spine: Vec<usize> = std::iter::once(map.pelvis).chain(map.spine.iter().copied()).chain([map.neck]).collect();
        for pair in spine.windows(2) {
            body.push(line(pair[0], pair[1], 0.125, if pair[1] == map.neck { 0.07 } else { 0.125 }));
        }
        body.push(line(map.legs[0][0], map.legs[1][0], 0.11, 0.11));
        for side in 0..2 {
            let [clavicle, shoulder, elbow, _] = map.arms[side];
            let [thigh, knee, foot] = map.legs[side];
            body.extend([
                line(clavicle, shoulder, 0.07, 0.07), line(shoulder, elbow, 0.062, 0.052),
                line(thigh, knee, 0.095, 0.068), line(knee, foot, 0.062, 0.042), past(foot, [0.0, 0.17, -0.05], 0.045, 0.04),
            ]);
        }
        Self { hands, body }
    }
}

/// Called when the player's skin was posed for a camera: `changes` over `poses`, each bone at its `index`.
pub(super) fn skinned(frame: &Frame, changes: &[(usize, Bone)], index: impl Fn(usize) -> Option<i16>, poses: &[Bone]) {
    if vr::late_hands() == 0 || frame.late == 0 {
        return;
    }
    let cache = RIG.lock().unwrap_or_else(|e| e.into_inner());
    let Some(limbs) = cache.as_ref().map(|c| &c.limbs).filter(|l| !l.body.is_empty()) else { return };
    let moved: HashMap<usize, &Bone> = changes.iter().map(|(i, b)| (*i, b)).collect();
    let bone = |i: usize| {
        let idx = usize::try_from(index(i)?).ok()?;
        let b = *moved.get(&idx).copied().or_else(|| poses.get(idx))?;
        valid(b).then_some(b)
    };
    // The title draws the skeleton larger or smaller.
    let limb = |l: &Line| {
        let (a, b) = (bone(l.from)?, bone(l.to)?);
        let to = add(position(b), qrot(qnorm(orientation(b)), l.off));
        Some(Limb { ends: [position(a), to].map(|v| scale(v, frame.size)), thick: l.thick })
    };
    vr::note_late_skin(frame.late, Skin {
        hands: limbs.hands.each_ref().map(|h| h.iter().filter_map(limb).collect()),
        body: limbs.body.iter().filter_map(limb).collect(),
    });
}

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

/// How much higher than a closed magazine an open one is, whose pages bend (m).
const PAGES: f32 = 0.10;
/// A magazine opens beyond the box of its model: to one side by all of its width. Otherwise the page
/// over there stays behind and it tears along its middle. Gives the least corner again.
fn opened(middle: V, mut least: V) -> V {
    let size: V = std::array::from_fn(|i| 2.0 * (middle[i] - least[i]));
    if food::is_paper(size) {
        let mut by = [0, 1, 2];
        by.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
        least[by[1]] -= size[by[1]];
        least[by[2]] -= PAGES;
    }
    least
}

/// Called for each thing the title draws on the player's hand.
pub(super) fn prop(hand: usize, entity: usize, rows: &Matrix, wrists: &[Option<Motion>; 2], body: Matrix) {
    if vr::late_hands() == 0 {
        return;
    }
    let found = || {
        let w = &wrists[hand].as_ref()?.motion;
        let [x, y, z, _, a, b, c] = read::<usize>(entity.checked_add(0x20)?).and_then(model_bounds)?;
        around([x, y, z], opened([x, y, z], [a, b, c]), rows, (w.to, w.rotation), body)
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
    let pistol = gunplay::is_pistol(c.handle);
    let spins = pistol && spin::turned(c.handle).is_some();
    if gunplay::is_gun(c.handle) && !spins {
        // Its stock, sight, magazine and what is on the muzzle are models of their own.
        let mut most = sub(scale(middle, 2.0), least);
        if !pistol {
            // A stock folded over the top stands up furthest.
            most = [most[0] + 0.08, most[1], most[2].max(0.17)];
            least = [least[0].min(-0.36), least[1], least[2].min(-0.13)];
        }
        let [low, high] = gunplay::beside_model(c.handle).unwrap_or([least, most]);
        least = std::array::from_fn(|i| least[i].min(low[i]));
        let most: V = std::array::from_fn(|i| most[i].max(high[i]));
        middle = scale(add(least, most), 0.5);
    }
    let mut half = sub(middle, least).map(|v| v * size + ROUND);
    if spins {
        // It spins on the finger.
        half = [half[0].max(half[2]); 3];
    }
    Some(Crate {
        at: add(c.hold.origin, qrot(c.hold.turn, scale(middle, size))),
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| qrot(c.hold.turn, v)),
        half,
    })
}

/// Gives the number that this camera's skin goes by (`skinned`).
pub(super) fn note(hands: Hands, carried: Option<&Carried>, body: Matrix, cam: Matrix) -> u32 {
    let eyes = world(cam[3])[2];
    vr::set_waterline(swim::waterline(eyes));
    if vr::late_hands() == 0 {
        return 0;
    }
    let (Some(axes), Some(view), false) = (basis(body), basis(cam), swim::swims(eyes)) else { return vr::note_late_hands([None, None], None) };
    // Of the arms posed last, as the body is drawn.
    let elbows = WRISTS.lock().unwrap_or_else(|e| e.into_inner()).each_ref().map(|w| w.as_ref().map(|w| w.motion.elbow));
    let out = |v: V| add(add(scale(axes[0], v[0]), scale(axes[1], v[1])), scale(axes[2], v[2]));
    let seen = |v: V| view.map(|a| dot(a, v));
    let from = sub(world(body[3]), world(cam[3]));
    let phone = phone_out();
    // The title blurs everything behind its wheel: a hand cut out of that leaves sharp edges.
    let blurred = vr::radial_wheel_open();
    // The rod and its reel are in the left hand, which stays where the picture has it.
    let rod = arsenal::rod() && fish::held_by(0);
    let made = [0usize, 1].map(|k| {
        let (grip, held, placed, shown) = (hands.room[k]?, hands.held[k]?, hands.placed[k]?, hands.shown[k]?);
        let goes = if k == 0 && hands.supported { Goes::WithOther } else { Goes::Free };
        if blurred || goes == Goes::Free && put_elsewhere(held, placed) || atwheel::holding(k) || throttle::holding(k) || paddle::holding(k) || grab::holds(k) || people::holds(k) || arsenal::rod() && (fish::held_by(k) || fish::cranks()) {
            return None;
        }
        let gun = carried.filter(|_| k == 1 && !rod);
        let thing = if let Some(c) = gun {
            weapon(c)
        } else if let Some(b) = in_hand(k).filter(|_| !rod) {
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
            glass: gun.is_none() && !rod && in_hand(k).is_some_and(|b| bottle(&b)),
        })
    });
    vr::note_late_hands(made, Some(vr::Body { at: seen(from), axes: axes.map(seen) }))
}

/// Whether a thing in the hand has the shape of a bottle, standing along the last of its axes.
fn bottle(b: &Crate) -> bool {
    let [x, y, z] = b.half.map(|h| h - ROUND);
    (0.022..0.060).contains(&x) && (x - y).abs() < 0.006 && (0.08..0.20).contains(&z) && z > 2.2 * x
}

#[cfg(test)]
mod tests {
    use super::*;
    const UPRIGHT: Q = [0.0, 0.0, 0.0, 1.0];

    #[test]
    fn a_bottle_is_told_from_a_can_and_a_book() {
        let of = |half: V| bottle(&Crate { half: half.map(|h| h + ROUND), ..from_to([0.0; 3], [0.1; 3]) });
        assert!(of([0.031, 0.031, 0.12]) && of([0.038, 0.037, 0.15]));
        assert!(!of([0.033, 0.033, 0.06]) && !of([0.07, 0.015, 0.1]) && !of([0.1, 0.1, 0.12]));
    }

    #[test]
    fn an_open_magazine_is_all_in_its_box() {
        // As the title has it: 30 cm tall, 23 cm wide.
        let (middle, least) = ([0.0, 0.1, 0.0], [-0.15, -0.015, -0.01]);
        let open = opened(middle, least);
        assert!((open[0] - least[0]).abs() < 1e-6 && (open[1] - (least[1] - 0.23)).abs() < 1e-4 && (open[2] + 0.11).abs() < 1e-6, "{open:?}");
        // A can, a bar and a board are as they are.
        for half in [[0.033, 0.033, 0.06], [0.065, 0.02, 0.01], [0.4, 0.2, 0.01]] {
            assert_eq!(opened([0.0; 3], half.map(|h: f32| -h)), half.map(|h| -h));
        }
    }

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
