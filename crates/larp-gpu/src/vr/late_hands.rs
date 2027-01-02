//! Late Hands (`late_hands`): with Late Head Warp the hands and what they hold are shown where the
//! controllers are now, not where they were when the picture was drawn.
//!
//! The arm code says for each camera which controller poses it drew the hands for and which boxes
//! they, the weapon and the forearms fill. That travels with the picture. At every refresh the
//! shader looks through the boxes, moved along with the controllers since, into the drawn depth,
//! and where a hand has left it carries on what is around it. The forearm goes along as a straight
//! bone: its elbow is where an arm of that length has it for the wrist's place now, unless it can be
//! seen, for then it stays at the upper arm, as the picture shows it.
//!
//! In the boxes may be more than that: the player's own leg, somebody else. Once the title has posed
//! the skeleton for that camera, the arm code says along which lines the fingers, the palms and the
//! forearms lie, and the rest of the body: only what is on the former goes along (`Skin`).
use super::crosshair;
use super::view_tilt;
use super::{XrQuaternionf, q_conj, q_mul, q_norm, q_rotate, q_to_mat3, world_scale};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type V = [f32; 3];
type Q = XrQuaternionf;

/// A box in the axes of the wrist (ahead, up, right; m): its middle, its axes and half its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crate {
    pub at: V,
    pub axes: [V; 3],
    pub half: V,
}

/// Whom a hand goes with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goes {
    /// Its own controller.
    Free,
    /// The other hand: it is on the weapon there.
    WithOther,
}

/// What the arm code drew, in the axes of the title's camera (right, ahead, up; the title's metres).
#[derive(Clone, Copy, Debug)]
pub struct LateHand {
    /// The controller it was read from, in the room.
    pub grip: (V, [f32; 4]),
    pub wrist: V,
    /// Ahead, up and right of the wrist.
    pub axes: [V; 3],
    pub elbow: V,
    pub hand: Crate,
    pub thing: Option<Crate>,
    pub goes: Goes,
    /// It aims: the trembling of the hand is held back.
    pub calm: bool,
    /// It holds a bottle, whose glass the title's depth does not have: it stands along the box's last axis.
    pub glass: bool,
}

/// A bone with the flesh around it: its ends, and how thick it is there (m).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limb {
    pub ends: [V; 2],
    pub thick: [f32; 2],
}
/// The player's skeleton as it was drawn, in the axes of the body (the title's metres).
#[derive(Clone, Debug, Default)]
pub struct Skin {
    /// Fingers, palm and forearm; left and right.
    pub hands: [Vec<Limb>; 2],
    /// The rest of the body.
    pub body: Vec<Limb>,
}
/// The player's body seen from the title's camera, as [`LateHand`]: its place and its axes.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    pub at: V,
    pub axes: [V; 3],
}

/// A place and a turn: columns.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    at: V,
    m: [V; 3],
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn times(a: V, k: f32) -> V {
    a.map(|x| x * k)
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn length(a: V) -> f32 {
    dot(a, a).sqrt()
}
impl Pose {
    const STILL: Self = Self { at: [0.0; 3], m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] };
    fn of(at: V, q: Q) -> Self {
        let m = q_to_mat3(q);
        Self { at, m: std::array::from_fn(|c| [m[c], m[3 + c], m[6 + c]]) }
    }
    fn way(&self, v: V) -> V {
        std::array::from_fn(|i| self.m[0][i] * v[0] + self.m[1][i] * v[1] + self.m[2][i] * v[2])
    }
    fn put(&self, v: V) -> V {
        add(self.at, self.way(v))
    }
    fn then(&self, first: &Self) -> Self {
        Self { at: self.put(first.at), m: first.m.map(|c| self.way(c)) }
    }
    fn back(&self) -> Self {
        let m: [V; 3] = std::array::from_fn(|c| std::array::from_fn(|r| self.m[r][c]));
        let turned = Self { at: [0.0; 3], m };
        Self { at: times(turned.way(self.at), -1.0), m }
    }
    fn turn(&self) -> Q {
        // The largest of the four parts is worked out first.
        let [x, y, z] = self.m;
        let (a, b, c) = (x[0], y[1], z[2]);
        let q = if a + b + c > 0.0 {
            Q { w: 1.0 + a + b + c, x: y[2] - z[1], y: z[0] - x[2], z: x[1] - y[0] }
        } else if a > b && a > c {
            Q { x: 1.0 + a - b - c, w: y[2] - z[1], y: x[1] + y[0], z: z[0] + x[2] }
        } else if b > c {
            Q { y: 1.0 + b - a - c, w: z[0] - x[2], x: x[1] + y[0], z: y[2] + z[1] }
        } else {
            Q { z: 1.0 + c - a - b, w: x[1] - y[0], x: z[0] + x[2], y: y[2] + z[1] }
        };
        q_norm(q)
    }
    fn between(a: &Self, b: &Self, t: f32) -> Self {
        let at = std::array::from_fn(|i| a.at[i] + (b.at[i] - a.at[i]) * t);
        Self::of(at, super::q_nlerp(a.turn(), b.turn(), t))
    }
}

/// The same in the room (real metres).
#[derive(Clone, Copy, Debug)]
struct Drawn {
    grip: Pose,
    wrist: Pose,
    elbow: V,
    /// Known once the skeleton is.
    shoulder: Option<V>,
    /// Of the hand and of what it holds, in the wrist's axes.
    boxes: [Option<Crate>; 2],
    goes: Goes,
    calm: bool,
    /// What it holds is a bottle: the glass is not in the title's depth.
    glass: bool,
}
/// Left and right, and the number their skin goes by. Travels with the pose tag of its camera.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Hands([Option<Drawn>; 2], u32);
impl Hands {
    pub(super) const NONE: Self = Self([None; 2], 0);
}

const FRESH: Duration = Duration::from_millis(100);
static NOTED: Mutex<Option<(Instant, Hands)>> = Mutex::new(None);

/// The player's bodies of the last cameras: from their axes (and the title's metres) into the room.
static BODIES: Mutex<VecDeque<(u32, Pose, f32)>> = Mutex::new(VecDeque::new());
/// Their skin, in the room.
static SKINS: Mutex<VecDeque<(u32, Arc<Skin>)>> = Mutex::new(VecDeque::new());
/// More cameras than are ever on their way to the headset.
const KEPT: usize = 16;

/// Called when the title has posed the skeleton for the camera that `note_late_hands` gave this number.
pub fn note_late_skin(number: u32, mut skin: Skin) {
    let bodies = BODIES.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, body, scale)) = bodies.iter().find(|b| b.0 == number).copied() else { return };
    drop(bodies);
    let [left, right] = &mut skin.hands;
    for limb in left.iter_mut().chain(right).chain(&mut skin.body) {
        limb.ends = limb.ends.map(|v| body.put(times(v, 1.0 / scale)));
        limb.thick = limb.thick.map(|r| r / scale);
    }
    let mut skins = SKINS.lock().unwrap_or_else(|e| e.into_inner());
    skins.retain(|s| s.0 != number);
    skins.push_back((number, Arc::new(skin)));
    while skins.len() > KEPT {
        skins.pop_front();
    }
}
/// The skin of that camera, or of one right beside it: the title does not pose the skeleton for each.
fn skin_of(number: u32) -> Option<Arc<Skin>> {
    let skins = SKINS.lock().unwrap_or_else(|e| e.into_inner());
    let near = skins.iter().filter(|s| number != 0 && s.0.abs_diff(number) <= 2).min_by_key(|s| s.0.abs_diff(number));
    near.map(|s| s.1.clone())
}

/// Called once per camera of the title, after its hands were worked out and before its tag is made.
/// Gives the number for `note_late_skin`.
pub fn note_late_hands(hands: [Option<LateHand>; 2], body: Option<Body>) -> u32 {
    static NUMBER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let number = NUMBER.fetch_add(1, std::sync::atomic::Ordering::Relaxed).wrapping_add(1).max(1);
    let scale = world_scale().max(0.1);
    let known = hands.map(|h| {
        let h = h?;
        let room = |v: V| crosshair::in_room(v);
        let place = |v: V| crosshair::camera_place().zip(room(times(v, 1.0 / scale))).map(|(at, v)| add(at, v));
        let (at, [x, y, z, w]) = h.grip;
        let m = [room(h.axes[0])?, room(h.axes[1])?, room(h.axes[2])?];
        let small = |b: Crate| Crate { at: times(b.at, 1.0 / scale), half: times(b.half, 1.0 / scale), ..b };
        let drawn = Drawn {
            grip: Pose::of(at, Q { x, y, z, w }),
            wrist: Pose { at: place(h.wrist)?, m },
            elbow: place(h.elbow)?,
            shoulder: None,
            boxes: [Some(small(h.hand)), h.thing.map(small)],
            goes: h.goes,
            calm: h.calm,
            glass: h.glass,
        };
        let sane = m.iter().all(|v| (length(*v) - 1.0).abs() < 0.02) && length(sub(drawn.wrist.at, drawn.grip.at)) < 0.4;
        sane.then_some(drawn)
    });
    let body = body.and_then(|b| {
        let at = add(crosshair::camera_place()?, crosshair::in_room(times(b.at, 1.0 / scale))?);
        Some(Pose { at, m: [crosshair::in_room(b.axes[0])?, crosshair::in_room(b.axes[1])?, crosshair::in_room(b.axes[2])?] })
    });
    if let Some(body) = body {
        let mut bodies = BODIES.lock().unwrap_or_else(|e| e.into_inner());
        bodies.push_back((number, body, scale));
        while bodies.len() > KEPT {
            bodies.pop_front();
        }
    }
    *NOTED.lock().unwrap_or_else(|e| e.into_inner()) = known.iter().any(Option::is_some).then(|| (Instant::now(), Hands(known, number)));
    number
}
pub(super) fn noted() -> Hands {
    NOTED.lock().unwrap_or_else(|e| e.into_inner()).filter(|(at, _)| at.elapsed() < FRESH).map_or(Hands::NONE, |(_, h)| h)
}

/// The hands of the pair of pictures that is shown and of the one before it.
#[derive(Default)]
pub(super) struct Track {
    now: Option<(u64, Hands)>,
    before: Hands,
    skin: Option<Arc<Skin>>,
}
impl Track {
    pub(super) fn pair(&mut self, serial: u64, hands: Hands) {
        if self.now.is_some_and(|(s, _)| s == serial) {
            return;
        }
        self.wears(serial, hands, skin_of(hands.1));
    }
    fn wears(&mut self, serial: u64, mut hands: Hands, skin: Option<Arc<Skin>>) {
        self.before = self.now.filter(|(s, _)| s.checked_add(1) == Some(serial)).map_or(Hands::NONE, |(_, h)| h);
        // The hand's box goes by where its fingers are.
        for (hand, limbs) in hands.0.iter_mut().zip(skin.iter().flat_map(|s| &s.hands)) {
            if let Some(h) = hand {
                h.boxes[0] = bounds(limbs, &h.wrist).or(h.boxes[0]);
                // And its forearm, the first of them, by the bones: whoever noted the hand may only have
                // guessed the elbow. The skeleton may be that of the camera before or after.
                let forearm = limbs.first().map(|l| (l.ends[0], sub(h.wrist.at, l.ends[1]), length(sub(l.ends[0], l.ends[1]))));
                let forearm = forearm.filter(|(_, off, long)| length(*off) < 0.12 && (0.1..0.45).contains(long));
                h.elbow = forearm.map_or(h.elbow, |(elbow, off, _)| add(elbow, times(off, 0.5)));
                let upper = forearm.and_then(|(elbow, ..)| skin.as_ref()?.body.iter().find(|l| length(sub(l.ends[1], elbow)) < 0.03));
                h.shoulder = upper.map(|l| l.ends[0]).filter(|s| (0.1..0.45).contains(&length(sub(*s, h.elbow))));
            }
        }
        (self.now, self.skin) = (Some((serial, hands)), skin);
    }
}
/// The box around a hand's fingers and palm, in the wrist's axes, with a little room. The forearm
/// has its own, so nothing of what is behind the wrist counts.
fn bounds(limbs: &[Limb], wrist: &Pose) -> Option<Crate> {
    /// For a ring, a sleeve, the soft edge.
    const ROOM: f32 = 0.022;
    /// So far behind the wrist the hand still turns with it.
    const BACK: f32 = -0.03;
    let back = wrist.back();
    let (mut least, mut most) = ([f32::MAX; 3], [f32::MIN; 3]);
    for limb in limbs {
        for (end, thick) in limb.ends.iter().zip(limb.thick) {
            let at = back.put(*end);
            if at[0] > -0.02 {
                least = std::array::from_fn(|i| least[i].min(at[i] - thick - ROOM));
                most = std::array::from_fn(|i| most[i].max(at[i] + thick + ROOM));
            }
        }
    }
    least[0] = least[0].max(BACK);
    let half: V = std::array::from_fn(|i| 0.5 * (most[i] - least[i]));
    let sane = half[0] > 0.05 && half.iter().all(|h| (0.02..0.20).contains(h));
    sane.then(|| Crate { at: times(add(least, most), 0.5), axes: Pose::STILL.m, half })
}

/// A hand cannot get further than this in one pipeline delay (m, radians). Past it the picture
/// stays behind, but does not tear.
const FAR: f32 = 0.45;
const TURNS: f32 = 1.2;
/// So much of a movement of the hand that aims is left out: it trembles by about that.
const TREMBLE: (f32, f32) = (0.0015, 0.007);
/// The forearm's half width, and how far the boxes reach past what they hold (m).
const ARM: f32 = 0.085;
/// As far around an elbow its skin is taken for the forearm's (m).
const ELBOW: f32 = 0.08;
/// Less than this nobody sees (m, radians).
const NOTHING: (f32, f32) = (0.0004, 0.0008);

/// Leaves the first `dead` out, softly.
fn past(x: f32, dead: f32) -> f32 {
    x.hypot(dead) - dead
}

/// How the controller moved since the picture was drawn, in the room.
fn moved(h: &Drawn, now: &Pose) -> Pose {
    let way = sub(now.at, h.grip.at);
    let turn = q_norm(q_mul(now.turn(), q_conj(h.grip.turn())));
    let turn = if turn.w < 0.0 { Q { x: -turn.x, y: -turn.y, z: -turn.z, w: -turn.w } } else { turn };
    let axis = [turn.x, turn.y, turn.z];
    let (s, l) = (length(axis), length(way));
    let angle = 2.0 * s.atan2(turn.w);
    let (dead, dead_turn) = if h.calm { TREMBLE } else { (0.0, 0.0) };
    let far = past(l, dead).min(FAR);
    let by = past(angle, dead_turn).min(TURNS);
    let way = if l > 1e-6 { times(way, far / l) } else { [0.0; 3] };
    let q = if s > 1e-6 {
        let (sin, cos) = (by * 0.5).sin_cos();
        let v = times(axis, sin / s);
        Q { x: v[0], y: v[1], z: v[2], w: cos }
    } else {
        Q { x: 0.0, y: 0.0, z: 0.0, w: 1.0 }
    };
    // About the controller.
    let r = Pose::of([0.0; 3], q);
    Pose { at: sub(add(h.grip.at, way), r.way(h.grip.at)), m: r.m }
}

/// Both hands' movement. One that is on the weapon in the other goes with that, and one close to it
/// more and more: it works the slide or the magazine there.
fn movements(hands: &Hands, now: [Option<Pose>; 2]) -> [Option<Pose>; 2] {
    let own: [Option<Pose>; 2] = std::array::from_fn(|k| hands.0[k].zip(now[k]).map(|(h, now)| moved(&h, &now)));
    let mut out = own;
    for k in 0..2 {
        let (Some(h), Some(mine)) = (hands.0[k], own[k]) else {
            // Nothing of its own, but on the other's weapon.
            if hands.0[k].is_some_and(|h| h.goes == Goes::WithOther) {
                out[k] = own[1 - k];
            }
            continue;
        };
        let Some((other, theirs)) = hands.0[1 - k].zip(own[1 - k]) else { continue };
        let with = match h.goes {
            Goes::WithOther => 1.0,
            Goes::Free if other.goes == Goes::Free && !h.calm => other.boxes[1].map_or(0.0, |b| {
                let palm = h.wrist.put([0.08, 0.0, 0.0]);
                1.0 - (outside(&b, other.wrist.back().put(palm)) / 0.10).clamp(0.0, 1.0)
            }),
            Goes::Free => 0.0,
        };
        if with > 0.0 {
            // About its own wrist, or the parts of the two turns would add up.
            let (a, b) = (mine.then(&h.wrist), theirs.then(&h.wrist));
            out[k] = Some(Pose::between(&a, &b, with).then(&h.wrist.back()));
        }
    }
    out
}
/// How far a place in the same axes is outside a box.
fn outside(b: &Crate, at: V) -> f32 {
    let d = sub(at, b.at);
    length(std::array::from_fn(|i| (dot(d, b.axes[i]).abs() - b.half[i]).max(0.0)))
}

/// Room for the shader's numbers.
pub(super) const WORDS: usize = BACKDROP + 4 * super::backdrop::ROWS;
/// Where the background's numbers begin (`backdrop.rs`).
pub(super) const BACKDROP: usize = 2 * HAND + 4 * SKIN_ROWS;
/// Four words a row, as laid out in `vrstereo.hlsl`.
const HAND: usize = 4 * 62;
const ELBOW_ROW: usize = 9;
/// Whether the depth comes with the title's material classes.
pub(super) const CLASSES: usize = 4 * SHIFT_ROWS + 3;
/// So much further around a hand an in-between picture may be wrong (tangent).
const SMEARED: f32 = 0.05;
/// Further than this the hair on an arm stays behind (m, radians).
const HAIR: (f32, f32) = (0.002, 0.006);
const BEND_ROWS: usize = 10;
const CUBE_ROWS: usize = 14;
const EDGE_ROWS: usize = 50;
const SHIFT_ROWS: usize = 56;
const JITTER_ROW: usize = 58;
const BONE_ROWS: usize = 59;
/// After both hands: how many limbs of the hands and of the rest there are, which hands hold
/// something and how many limbs are the left one's, both wrists, the boxes of what they hold, bottles, then the limbs.
const SKIN_ROWS: usize = THING_ROWS + 6 + 8 + 2 * (HAND_LIMBS + BODY_LIMBS);
const THING_ROWS: usize = 3;
const HAND_LIMBS: usize = 54;
const BODY_LIMBS: usize = 20;

/// The room as the shader has it: from the head that drew the picture, in its camera's axes.
struct Seen {
    turn: Pose,
    from: V,
    scale: f32,
}
impl Seen {
    fn new((q, p): (Q, V), tilt: f32, scale: f32) -> Self {
        let back = q_conj(q_norm(q));
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| view_tilt::to_camera(q_rotate(back, v), tilt));
        Self { turn: Pose { at: [0.0; 3], m: axes }, from: p, scale }
    }
    fn place(&self, v: V) -> V {
        times(self.turn.way(sub(v, self.from)), self.scale)
    }
    /// A movement in the room.
    fn moves(&self, m: &Pose) -> Pose {
        let at = self.place(m.put(self.from));
        let turned = self.turn.then(&Pose { at: [0.0; 3], m: m.m }).then(&self.turn.back());
        Pose { at, m: turned.m }
    }
}

/// Rows of the map that takes a box, `b` in the axes of `on`, to the cube from -1 to 1.
fn cube(b: &Crate, on: &Pose, seen: &Seen) -> [[f32; 4]; 3] {
    let middle = seen.place(on.put(b.at));
    std::array::from_fn(|i| {
        let way = seen.turn.way(on.way(b.axes[i]));
        let k = 1.0 / (b.half[i] * seen.scale).max(1e-4);
        let r = times(way, k);
        [r[0], r[1], r[2], -dot(r, middle)]
    })
}
/// Its corners.
fn corners(b: &Crate, on: &Pose, seen: &Seen) -> [V; 8] {
    std::array::from_fn(|n| {
        let at = (0..3).fold(b.at, |p, i| add(p, times(b.axes[i], b.half[i] * if n >> i & 1 == 0 { -1.0 } else { 1.0 })));
        seen.place(on.put(at))
    })
}
/// The forearm: a box from so far behind the elbow to just past the wrist, in the room.
fn forearm(elbow: V, wrist: V, behind: f32) -> Option<Crate> {
    let way = sub(wrist, elbow);
    let long = length(way);
    if !(0.05..0.6).contains(&long) {
        return None;
    }
    let ahead = times(way, 1.0 / long);
    let side = cross(ahead, if ahead[1].abs() < 0.9 { [0.0, 1.0, 0.0] } else { [1.0, 0.0, 0.0] });
    let side = times(side, 1.0 / length(side));
    let half = 0.5 * (long + behind + 0.02);
    Some(Crate { at: add(elbow, times(ahead, half - behind)), axes: [ahead, side, cross(ahead, side)], half: [half, ARM, ARM] })
}
/// The least turn that takes one direction to another.
fn swing(from: V, to: V) -> Pose {
    let (c, [x, y, z]) = (dot(from, to), cross(from, to));
    // Right back the way it came no arm goes.
    Pose::of([0.0; 3], q_norm(Q { x, y, z, w: (1.0 + c).max(1e-3) }))
}
/// Where the elbow of an arm goes with its wrist, while the shoulder stays: its two bones keep their
/// length, and it points to the same side.
fn elbow_with(shoulder: V, elbow: V, wrist: V, now: V) -> V {
    let (was, way) = (sub(wrist, shoulder), sub(now, shoulder));
    let (upper, fore) = (length(sub(elbow, shoulder)), length(sub(wrist, elbow)));
    if length(was) < 0.05 || length(way) < 0.05 {
        return add(elbow, times(sub(now, wrist), 0.5));
    }
    let (from, to) = (times(was, 1.0 / length(was)), times(way, 1.0 / length(way)));
    let out = sub(elbow, shoulder);
    let side = swing(from, to).way(sub(out, times(from, dot(out, from))));
    let side = sub(side, times(to, dot(side, to)));
    // Past the arm's length the shoulder goes along.
    let reach = length(way).clamp((upper - fore).abs() + 0.01, 0.999 * (upper + fore));
    let shoulder = sub(now, times(to, reach));
    let along = (upper * upper + reach * reach - fore * fore) / (2.0 * reach);
    let high = (upper * upper - along * along).max(0.0).sqrt();
    let side = if length(side) > 1e-3 { times(side, high / length(side)) } else { [0.0; 3] };
    add(shoulder, add(times(to, along), side))
}
fn rows(m: &Pose) -> [[f32; 4]; 3] {
    std::array::from_fn(|r| [m.m[0][r], m.m[1][r], m.m[2][r], m.at[r]])
}
/// Rows of the map from the axes of an eye (`seat`: from the middle of the head) of one picture to those
/// of the same eye of another, for what stays where it is in the room. Each with its head and its tilt.
pub(super) fn turned_rows((from, a): ((Q, V), f32), (to, b): ((Q, V), f32), scale: f32, seat: V) -> [[f32; 4]; 3] {
    let (from, to) = (Seen::new(from, a, scale), Seen::new(to, b, scale));
    let turn = to.turn.then(&from.turn.back());
    rows(&Pose { at: sub(add(turn.way(seat), to.place(from.from)), seat), m: turn.m })
}
/// The camera so far on the way from one to another.
pub(super) fn part_way(from: &super::backdrop::Matrix, to: &super::backdrop::Matrix, t: f32) -> super::backdrop::Matrix {
    let pose = |c: &super::backdrop::Matrix| {
        let [x, y, z, at] = c.map(|v| [v[0], v[1], v[2]]);
        Pose { at, m: [x, y, z] }
    };
    let p = Pose::between(&pose(from), &pose(to), t);
    let [x, y, z] = p.m.map(|v| [v[0], v[1], v[2], 0.0]);
    [x, y, z, [p.at[0], p.at[1], p.at[2], 1.0]]
}

/// The picture has only the side of a hand and its weapon that the eyes saw. As long as another one
/// comes into sight by no more than the first of these the hand turns with the controller, and never
/// by more than both together: of a barrel seen from behind and turned across only shreds would be
/// left (radians). The next picture has the rest.
const SIDES: (f32, f32) = (0.20, 0.25);

/// Turns the hand back by what the picture has nothing for, about the controller.
fn same_side(h: &Drawn, d: &Pose, eye: V) -> Pose {
    let at = d.put(h.grip.at);
    let (saw, sees) = (d.way(sub(eye, h.grip.at)), sub(eye, at));
    let axis = cross(saw, sees);
    let s = length(axis);
    let over = s.atan2(dot(saw, sees)) - SIDES.0;
    if over <= 0.0 || s < 1e-5 {
        return *d;
    }
    let (sin, cos) = (0.5 * (over - SIDES.1 * (1.0 - (-over / SIDES.1).exp()))).sin_cos();
    let [x, y, z] = times(axis, sin / s);
    let back = Pose::of([0.0; 3], Q { x, y, z, w: cos });
    Pose { at: sub(at, back.way(at)), m: back.m }.then(d)
}

/// How each hand moved since the pair of pictures was drawn, in the room.
pub(super) struct Moves {
    hands: [Option<Pose>; 2],
    /// The one that aims.
    aims: Option<Pose>,
}
impl Moves {
    /// A shot's line that goes with the weapon: its start and its way, in the room.
    pub(super) fn aim(&self, (from, way): (V, V)) -> (V, V) {
        self.aims.map_or((from, way), |m| (m.put(from), m.way(way)))
    }
}

/// What the shader needs for one refresh.
pub(super) struct Late {
    pub words: Vec<u32>,
}

#[derive(Clone, Copy)]
pub(super) struct Picture {
    /// The head that drew it.
    pub head: (Q, V),
    /// That of the real pair, which the depth belongs to.
    pub pair: (Q, V),
    pub tilt: f32,
    pub scale: f32,
    /// Between the eyes (the title's metres).
    pub spacing: f32,
    /// Where each eye is now, seen from where it was (`late_warp::Shift`).
    pub eyes: [V; 2],
    /// The tangents to its edges, to the side and up.
    pub view: [f32; 2],
    /// An in-between picture: how far it is from the pair before to this one.
    pub between: Option<f32>,
    /// How far the texels of each eye's depth were off (texels).
    pub jitter: [[f32; 2]; 2],
    /// The background is remembered: what an in-between picture smears around a hand is replaced too.
    pub backdrop: bool,
}

impl Track {
    /// `grips`: the controllers now, in the room.
    pub(super) fn moves(&self, grips: [Option<(V, Q)>; 2]) -> Option<Moves> {
        let (_, hands) = self.now?;
        let moves = movements(&hands, grips.map(|g| g.map(|(at, q)| Pose::of(at, q))));
        let aims = hands.0[1].filter(|h| h.calm).and(moves[1]);
        moves.iter().any(Option::is_some).then_some(Moves { hands: moves, aims })
    }
    pub(super) fn late(&self, moves: &Moves, shown: &Picture) -> Option<Late> {
        let (_, hands) = self.now?;
        let seen = Seen::new(shown.head, shown.tilt, shown.scale);
        let moves: [_; 2] = std::array::from_fn(|k| hands.0[k].zip(moves.hands[k]).map(|(h, d)| {
            // Of a hand that was only just coming into the picture there is nothing to show: it
            // stays there until the next picture has it.
            let now = d.then(&h.wrist);
            let missing = seen_of(&h, &now, &seen, shown.view) - seen_of(&h, &h.wrist, &seen, shown.view);
            let s = 1.0 - ((missing - 0.15) / 0.35).clamp(0.0, 1.0);
            let d = if s >= 1.0 { d } else { Pose::between(&h.wrist, &now, s * s * (3.0 - 2.0 * s)).then(&h.wrist.back()) };
            same_side(&h, &d, shown.head.1)
        }));
        let mut words = vec![0u32; WORDS];
        let mut any = false;
        for k in 0..2 {
            let (Some(h), Some(d)) = (hands.0[k], moves[k]) else { continue };
            // An in-between picture is made up of two, and has it halfway as well.
            let old = shown.between.zip(self.before.0[k]).filter(|(_, b)| length(sub(b.wrist.at, h.wrist.at)) < FAR);
            let drawn = old.map_or([h.wrist; 3], |(t, b)| [h.wrist, Pose::between(&b.wrist, &h.wrist, t), b.wrist]);
            let now = d.then(&h.wrist);
            // Seen from the wrist.
            let within = |p: &Pose, much: (f32, f32)| {
                let p = h.wrist.back().then(p);
                let q = p.turn();
                length(p.at) < much.0 && 2.0 * length([q.x, q.y, q.z]) < much.1
            };
            let both = |much| within(&now, much) && within(&drawn[2], much);
            if both(NOTHING) {
                continue;
            }
            let wide = if both(HAIR) { 0.0 } else { 1.0 };
            any = true;
            let word = &mut words[k * HAND..(k + 1) * HAND];
            let mut put = |row: usize, v: &[f32]| v.iter().enumerate().for_each(|(i, x)| word[4 * row + i] = x.to_bits());
            let from = |p: &Pose| h.wrist.then(&p.back());
            for (n, m) in [d.back(), from(&drawn[1]), from(&drawn[2])].iter().enumerate() {
                put(3 * n, rows(&seen.moves(m)).as_flattened());
            }
            let elbow = seen.place(h.elbow);
            put(ELBOW_ROW, &elbow);
            // The rest of the arm is as the picture has it: halfway in one between two.
            let past = old.map_or(h.elbow, |(_, b)| b.elbow);
            let shown_elbow = old.map_or(h.elbow, |(t, b)| add(times(b.elbow, 1.0 - t), times(h.elbow, t)));
            // The upper arm stays as the picture has it, so where the elbow can be seen it stays too.
            // Nor does it come into sight, for the picture has nothing of it then.
            let bends = h.shoulder.map_or(shown_elbow, |s| elbow_with(s, h.elbow, h.wrist.at, now.at));
            let to = |goes: f32| add(times(shown_elbow, 1.0 - goes), times(bends, goes));
            let goes = h.shoulder.map_or(0.0, |_| unseen(seen.place(shown_elbow), shown));
            let now_elbow = to(goes * unseen(seen.place(to(goes)), shown));
            #[cfg(test)]
            ELBOWS.with(|e| e.set(now_elbow));
            let places = [(now, now_elbow), (drawn[0], h.elbow), (drawn[1], shown_elbow), (drawn[2], past)];
            for (n, (p, elbow)) in places.iter().enumerate() {
                let way = sub(seen.place(p.at), seen.place(*elbow));
                put(BEND_ROWS + n, &times(way, 1.0 / dot(way, way).max(1e-4)));
            }
            for (n, (_, e)) in [places[0], places[2], places[3]].iter().enumerate() {
                put(BONE_ROWS + n, &sub(elbow, seen.place(*e)));
            }
            let seats = [-0.5, 0.5].map(|s| [s * shown.spacing, 0.0, 0.0]);
            let mut fill = |n: usize, boxes: [Option<(Crate, Pose)>; 4]| {
                let [Some(a), Some(b), Some(c), Some(d)] = boxes else { return 0u32 };
                let all = [a, b, c, d];
                for (i, (b, on)) in all.iter().enumerate() {
                    put(CUBE_ROWS + 12 * n + 3 * i, cube(b, on, &seen).as_flattened());
                }
                let all = all.map(|(b, on)| corners(&b, &on, &seen));
                for (e, seat) in seats.into_iter().enumerate() {
                    let mut edges = around(&all, [add(seat, shown.eyes[e]), seat]);
                    if shown.backdrop && shown.between.is_some() {
                        (0..4).for_each(|i| edges[i] += if i < 2 { -SMEARED } else { SMEARED });
                    }
                    put(EDGE_ROWS + 2 * n + e, &edges);
                }
                1 << n
            };
            // Where the forearm was ends square to where it pointed. What of that is past the end
            // of where it points now would be missing, so now it reaches further past the elbow,
            // which stays where it is.
            let arms: [_; 4] = std::array::from_fn(|n| {
                let (p, elbow) = places[n];
                forearm(elbow, p.at, if n == 0 { 0.08 } else { 0.02 }).map(|b| (b, Pose::STILL))
            });
            let mut boxes = fill(0, arms);
            for n in 0..2 {
                boxes |= fill(1 + n, places.map(|(p, _)| h.boxes[n].map(|b| (b, p))));
            }
            let cut = |from: V, to: V| {
                let [left, right] = seats.map(|seat| cut_off(sub(from, seat), sub(to, seat), shown.view));
                left + 8.0 * right
            };
            let wrist = seen.place(h.wrist.at);
            // A long weapon's ends, the stock first.
            let long = h.boxes[1].filter(|b| b.half[0] > 0.15).map_or(0.0, |b| {
                let end = |by: f32| cut(seen.place(h.wrist.put(add(b.at, times(b.axes[0], by * b.half[0])))), wrist);
                let stock = end(-1.0);
                if stock > 0.0 { stock } else { end(1.0) }
            });
            let arm = cut(elbow, wrist);
            // In the rows' last words.
            let places = if old.is_some() { 3.0 } else { 1.0 };
            let glass = f32::from(h.glass && h.boxes[1].is_some());
            for (row, x) in [(ELBOW_ROW, arm), (BEND_ROWS, long), (BEND_ROWS + 1, boxes as f32), (BEND_ROWS + 2, places), (BEND_ROWS + 3, wide), (SHIFT_ROWS + 1, glass)] {
                word[4 * row + 3] = x.to_bits();
            }
        }
        #[cfg(feature = "lab")]
        {
            static SAID: Mutex<Option<Instant>> = Mutex::new(None);
            let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
            if any && said.is_none_or(|t| t.elapsed().as_millis() > 400) {
                *said = Some(Instant::now());
                for k in 0..2 {
                    let Some(h) = hands.0[k] else { continue };
                    let bones = self.skin.as_ref().and_then(|s| s.hands[k].first().copied()).map(|l| l.ends.map(|v| Seen::new(shown.pair, shown.tilt, shown.scale).place(v)));
                    let word = |row: usize| f32::from_bits(words[k * HAND + 4 * row + 3]);
                    crate::vr::log_msg(&format!("vr: lab: late hand {k}: elbow {:.3?} wrist {:.3?} now {:.3?} bones {bones:.3?} cut {} places {} between {:?} view {:.3?} boxes {:.2?}", seen.place(h.elbow), seen.place(h.wrist.at),
                        moves[k].map(|d| seen.place(d.then(&h.wrist).at)), word(ELBOW_ROW), word(BEND_ROWS + 2), shown.between, shown.view, h.boxes.map(|b| b.map(|b| (b.at, b.half)))));
                }
            }
        }
        if any {
            self.skin_rows(&hands, &Seen::new(shown.pair, shown.tilt, shown.scale), &mut words[2 * HAND..]);
        }
        // For both hands, in the first one's rows.
        for (word, v) in words[4 * JITTER_ROW..].iter_mut().zip(shown.jitter.as_flattened()) {
            *word = v.to_bits();
        }
        any.then_some(Late { words })
    }
}
impl Track {
    /// For `CS_People`: in the axes of the camera that the depth belongs to.
    fn skin_rows(&self, hands: &Hands, seen: &Seen, word: &mut [u32]) {
        let mut put = |row: usize, v: [f32; 4]| (0..4).for_each(|i| word[4 * row + i] = v[i].to_bits());
        let mut things = 0;
        for (k, h) in hands.0.iter().enumerate() {
            let Some(h) = h else { continue };
            let [x, y, z] = seen.place(h.wrist.at);
            put(1 + k, [x, y, z, 1.0]);
            if let Some(b) = h.boxes[1] {
                things |= 1 << k;
                for (i, row) in cube(&b, &h.wrist, seen).into_iter().enumerate() {
                    put(THING_ROWS + 3 * k + i, row);
                }
                if h.glass {
                    things |= 4 << k;
                    for (i, limb) in bottle(&b).into_iter().enumerate() {
                        for e in 0..2 {
                            let [x, y, z] = seen.place(h.wrist.put(limb.ends[e]));
                            put(THING_ROWS + 6 + 4 * k + 2 * i + e, [x, y, z, limb.thick[e] * seen.scale]);
                        }
                    }
                }
            }
        }
        let (mut count, mut left) = ([0usize; 2], 0);
        if let Some(skin) = &self.skin {
            // All around an elbow goes along with the forearm, as little as that moves there: else a strip
            // of thick skin stays behind while its old place is cleared, and the arm is torn open.
            let elbows = [0, 1].map(|k| hands.0[k].filter(|_| !skin.hands[k].is_empty()).map(|h| Limb { ends: [h.elbow; 2], thick: [ELBOW; 2] }));
            // A hand that the title has put somewhere, as the one on a rod, is as the body: the other's
            // box may reach over it, and neither takes it along nor clears it.
            let goes = |k: usize| hands.0[k].is_some();
            let put_there = (0..2).filter(|k| !goes(*k)).flat_map(|k| &skin.hands[k]);
            let of = |k: usize| elbows[k].iter().chain(skin.hands[k].iter().filter(move |_| goes(k)));
            left = of(0).count().min(HAND_LIMBS);
            let hands = of(0).chain(of(1)).take(HAND_LIMBS);
            // Nor does the upper arm keep the forearm's thick skin before the elbow back: where that is
            // near, the forearm hardly moves either.
            let upper = |l: &Limb| elbows.iter().flatten().any(|e| length(sub(l.ends[1], e.ends[0])) < 0.03);
            let body = skin.body.iter().filter(|l| !upper(l)).chain(put_there);
            for (n, limb) in hands.map(|l| (0, l)).chain(body.map(|l| (1, l))).take(HAND_LIMBS + BODY_LIMBS) {
                let row = THING_ROWS + 14 + 2 * (count[0] + count[1]);
                for e in 0..2 {
                    let [x, y, z] = seen.place(limb.ends[e]);
                    put(row + e, [x, y, z, limb.thick[e] * seen.scale]);
                }
                count[n] += 1;
            }
        }
        put(0, [count[0] as f32, count[1] as f32, things as f32, left as f32]);
    }
}
/// A bottle by its box, which has `BOTTLE_ROOM` around it: its body and its neck.
fn bottle(b: &Crate) -> [Limb; 2] {
    let up = b.axes[2];
    let (tall, thick) = (b.half[2] - BOTTLE_ROOM, b.half[0].min(b.half[1]) - BOTTLE_ROOM);
    let at = |s: f32| add(b.at, times(up, s * tall));
    [
        Limb { ends: [at(-1.0), at(0.25)], thick: [thick; 2] },
        Limb { ends: [at(0.25), at(1.0)], thick: [thick * 0.95, thick * 0.42] },
    ]
}
/// How far the boxes of what is held reach past it (m).
pub const BOTTLE_ROOM: f32 = 0.025;

/// How much of a hand with its wrist `on` there the picture has room for.
fn seen_of(h: &Drawn, on: &Pose, seen: &Seen, view: [f32; 2]) -> f32 {
    let Some(b) = h.boxes[0] else { return 1.0 };
    let mut inside = 0;
    for n in 0..27 {
        let by: V = std::array::from_fn(|i| [-0.6, 0.0, 0.6][n / 3usize.pow(i as u32) % 3]);
        let at = seen.place(on.put((0..3).fold(b.at, |p, i| add(p, times(b.axes[i], by[i] * b.half[i])))));
        inside += i32::from(at[2] < -0.02 && at[0].abs() < view[0] * -at[2] && at[1].abs() < view[1] * -at[2]);
    }
    inside as f32 / 27.0
}
/// How far a place is out of both eyes' sight: 0 well within the view, 1 past its edge.
fn unseen(at: V, shown: &Picture) -> f32 {
    const SOFT: (f32, f32) = (0.88, 1.06);
    let out = [-0.5, 0.5].map(|s| {
        let [x, y, z] = sub(at, [s * shown.spacing, 0.0, 0.0]);
        if z > -0.05 { f32::MAX } else { (x / z / shown.view[0]).abs().max((y / z / shown.view[1]).abs()) }
    });
    let k = ((out[0].min(out[1]) - SOFT.0) / (SOFT.1 - SOFT.0)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}
#[cfg(test)]
thread_local! {
    /// Where the last hand's elbow was shown.
    pub(super) static ELBOWS: std::cell::Cell<V> = const { std::cell::Cell::new([0.0; 3]) };
}
/// The edge of the picture that cuts the forearm off on its way to the elbow: 1 the bottom, 2 the
/// top, 3 the left, 4 the right, 0 none.
fn cut_off(elbow: V, wrist: V, view: [f32; 2]) -> f32 {
    /// About as thick as it is.
    const THICK: f32 = 0.06;
    /// With the wrist no further inside than this there is nothing to carry on.
    const INSIDE: f32 = 0.03;
    const STEPS: usize = 40;
    let over = |s: f32| {
        let v = add(elbow, times(sub(wrist, elbow), s));
        let over = [-v[1] + view[1] * v[2], v[1] + view[1] * v[2], -v[0] + view[0] * v[2], v[0] + view[0] * v[2]];
        over.into_iter().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, -1.0))
    };
    if over(1.0).1 > -INSIDE {
        return 0.0;
    }
    (0..=STEPS).rev().map(|n| over(n as f32 / STEPS as f32)).find(|(_, by)| *by > -THICK).map_or(0.0, |(edge, _)| 1.0 + edge as f32)
}
/// The least and the greatest tangents to the right and down that the boxes, by their corners, are
/// seen under from any of the eyes.
fn around(boxes: &[[V; 8]], eyes: [V; 2]) -> [f32; 4] {
    /// Nothing nearer is looked at.
    const NEAR: f32 = -0.06;
    let mut out = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    let mut take = |v: V| {
        for (i, t) in [v[0] / -v[2], -v[1] / -v[2]].into_iter().enumerate() {
            out[i] = out[i].min(t - 0.02);
            out[2 + i] = out[2 + i].max(t + 0.02);
        }
    };
    for (eye, corners) in eyes.iter().flat_map(|e| boxes.iter().map(move |b| (e, b))) {
        let at = corners.map(|p| sub(p, *eye));
        for (n, a) in at.iter().enumerate() {
            if a[2] <= NEAR {
                take(*a);
            }
            // Cut off where an edge comes too near.
            for b in (0..3).filter(|i| n >> i & 1 == 0).map(|i| at[n | 1 << i]) {
                if (a[2] <= NEAR) != (b[2] <= NEAR) {
                    take(add(*a, times(sub(b, *a), (NEAR - a[2]) / (b[2] - a[2]))));
                }
            }
        }
    }
    out
}

impl Late {
    /// Changes with what is shown.
    pub(super) fn sum(&self) -> u64 {
        self.words.iter().fold(0xcbf2_9ce4_8422_2325, |h, w| (h ^ u64::from(*w)).wrapping_mul(0x100_0000_01b3))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    const AXES: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const HAND: Crate = Crate { at: [0.09, 0.0, 0.0], axes: AXES, half: [0.09, 0.045, 0.02] };
    const PISTOL: Crate = Crate { at: [0.17, 0.07, 0.0], axes: AXES, half: [0.10, 0.025, 0.014] };
    /// Its stock reaches back to beside the eye.
    const RIFLE: Crate = Crate { at: [0.12, 0.06, 0.0], axes: AXES, half: [0.42, 0.05, 0.02] };
    const BENDS: V = [0.24, -0.38, -0.10];
    const NARROW: f32 = 0.055;

    /// A right hand with a pistol or a rifle, for the pictures.
    #[derive(Clone, Copy)]
    pub(in super::super) struct Wrist(Pose, bool, V);
    #[derive(Clone, Copy)]
    pub(in super::super) struct Map(Pose);
    impl Map {
        pub(in super::super) fn back(&self, v: V) -> V {
            self.0.back().put(v)
        }
        pub(in super::super) fn turned_back(&self, v: V) -> V {
            self.0.back().way(v)
        }
    }
    impl Wrist {
        /// The wrist's place and its yaw, pitch and roll (degrees).
        pub(in super::super) fn new(at: V, turn: V) -> Self {
            let q = |d: f32, axis: V| {
                let (s, w) = (d.to_radians() * 0.5).sin_cos();
                Q { x: axis[0] * s, y: axis[1] * s, z: axis[2] * s, w }
            };
            let q = q_mul(q_mul(q(turn[0], AXES[1]), q(turn[1], AXES[0])), q(turn[2], AXES[2]));
            // Ahead, up, right.
            let m = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]].map(|v| q_rotate(q, v));
            Self(Pose { at, m }, false, [BENDS[0].copysign(at[0]), BENDS[1], BENDS[2]])
        }
        pub(in super::super) fn rifle(self, yes: bool) -> Self {
            Self(self.0, yes, self.2)
        }
        pub(in super::super) fn bent_at(self, elbow: V) -> Self {
            Self(self.0, self.1, elbow)
        }
        fn thing(&self) -> Crate {
            if self.1 { RIFLE } else { PISTOL }
        }
        pub(in super::super) fn between(a: &Self, b: &Self, t: f32) -> Self {
            Self(Pose::between(&a.0, &b.0, t), a.1, std::array::from_fn(|i| a.2[i] + (b.2[i] - a.2[i]) * t))
        }
        /// The controller sits a little ahead of the wrist.
        pub(in super::super) fn grip(&self) -> (V, Q) {
            (self.0.put([0.07, 0.01, 0.0]), self.0.turn())
        }
        pub(in super::super) fn elbow(&self) -> V {
            self.2
        }
        pub(in super::super) fn at(&self) -> V {
            self.0.at
        }
        pub(in super::super) fn with(&self, left: &Self) -> Hands {
            Hands([left.hands().0[1], self.hands().0[1]], 0)
        }
        pub(in super::super) fn hands(&self) -> Hands {
            self.roomy(0.02)
        }
        /// Drawn as part of a skeleton, whose `body` is not the hand's.
        pub(in super::super) fn worn(&self, track: &mut Track, serial: u64, body: Vec<Limb>) {
            self.worn_beside(track, serial, Vec::new(), body);
        }
        /// And with the `left` hand, which the title has put somewhere.
        pub(in super::super) fn worn_beside(&self, track: &mut Track, serial: u64, left: Vec<Limb>, body: Vec<Limb>) {
            let palm = Limb { ends: [self.0.at, self.0.put([0.16, 0.0, 0.0])], thick: [0.045, 0.040] };
            let arm = Limb { ends: [self.elbow(), self.0.at], thick: [NARROW; 2] };
            let skin = Skin { hands: [left, vec![arm, palm]], body };
            // Whoever noted it only knew the wrist: straight back from that is not where the elbow is.
            let mut hands = self.roomy(0.06);
            hands.0[1].iter_mut().for_each(|h| h.elbow = self.0.put([-0.26, 0.0, 0.0]));
            track.wears(serial, hands, Some(Arc::new(skin)));
        }
        /// With boxes that reach `by` past what they hold.
        pub(in super::super) fn roomy(&self, by: f32) -> Hands {
            let (at, q) = self.grip();
            let wider = |b: Crate| Crate { half: b.half.map(|x| x + by), ..b };
            // A magazine's length down.
            let tall = |b: Crate| if self.1 { Crate { at: add(b.at, [0.0, -0.08, 0.0]), half: [b.half[0], b.half[1] + 0.08, b.half[2] + 0.03], ..b } } else { b };
            Hands([None, Some(Drawn {
                grip: Pose::of(at, q), wrist: self.0, elbow: self.elbow(), shoulder: None,
                boxes: [Some(wider(HAND)), Some(wider(tall(self.thing())))], goes: Goes::Free, calm: false, glass: false,
            })], 0)
        }
        /// The forearm, the hand and the pistol: from their own axes into the room, and half their size.
        pub(in super::super) fn boxes(&self) -> [(Map, V); 3] {
            let arm = forearm(self.elbow(), self.0.at, 0.02).unwrap();
            let on = |b: Crate, p: &Pose| (Map(Pose { at: p.put(b.at), m: b.axes.map(|v| p.way(v)) }), b.half);
            [on(Crate { half: [arm.half[0], NARROW, NARROW], ..arm }, &Pose::STILL), on(HAND, &self.0), on(self.thing(), &self.0)]
        }
    }
    fn close(a: V, b: V, by: f32) {
        assert!(length(sub(a, b)) < by, "{a:?} {b:?}");
    }

    #[test]
    fn a_pose_and_its_way_back_cancel_out() {
        let w = Wrist::new([0.3, 1.2, -0.4], [40.0, -25.0, 70.0]).0;
        close(w.back().put(w.put([0.1, 0.2, 0.3])), [0.1, 0.2, 0.3], 1e-5);
        close(w.then(&w.back()).put([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0], 1e-4);
        let q = Pose::of(w.at, w.turn());
        close(q.put([0.1, 0.2, 0.3]), w.put([0.1, 0.2, 0.3]), 1e-5);
    }

    #[test]
    fn an_elbow_goes_with_the_wrist() {
        let (shoulder, elbow, wrist) = ([0.18, -0.22, 0.02], [0.24, -0.45, -0.10], [0.05, -0.25, -0.30]);
        close(elbow_with(shoulder, elbow, wrist, wrist), elbow, 2e-3);
        for now in [[0.15, -0.20, -0.35], [-0.10, -0.30, -0.25], [0.05, 0.10, -0.30], [0.10, -0.2, -0.9]] {
            let e = elbow_with(shoulder, elbow, wrist, now);
            let far = length(sub(now, shoulder)) > 0.6;
            assert!((length(sub(e, now)) - length(sub(elbow, wrist))).abs() < 1e-3, "{now:?}");
            assert!(far || (length(sub(e, shoulder)) - length(sub(elbow, shoulder))).abs() < 1e-3, "{now:?}");
            assert!(far || e[1] < 0.5 * (shoulder[1] + now[1]), "{now:?} {e:?}");
        }
    }

    #[test]
    fn a_forearm_is_cut_off_at_the_edge_of_the_picture() {
        let at = |elbow| cut_off(elbow, [0.1, -0.1, -0.4], [1.4, 1.3]);
        assert_eq!(at([0.12, -0.12, -0.2]), 0.0);
        assert_eq!(at([0.12, -0.35, -0.2]), 1.0);
        assert_eq!(at([0.4, -0.12, -0.2]), 4.0);
        // Behind the eye.
        assert_eq!(at([0.2, -0.3, 0.1]), 1.0);
        // The wrist is hardly in it either.
        assert_eq!(cut_off([0.1, -0.7, -0.2], [0.1, -0.5, -0.4], [1.4, 1.3]), 0.0);
        // The wrist is 6 cm inside the lower edge: a hand that goes up from there still has an arm.
        assert_eq!(cut_off([0.141, -0.452, -0.166], [0.001, -0.314, -0.344], [1.473, 1.181]), 1.0);
    }

    #[test]
    fn a_box_beside_the_eye_does_not_fill_the_view() {
        let seen = Seen::new((Q { x: 0.0, y: 0.0, z: 0.0, w: 1.0 }, [0.0; 3]), 0.0, 1.0);
        let on = |at, half| around(&[corners(&Crate { at, axes: AXES, half }, &Pose::STILL, &seen)], [[0.0; 3]; 2]);
        let ahead = on([0.0, 0.0, -1.0], [0.1; 3]);
        assert!(ahead.iter().zip([-0.131, -0.131, 0.131, 0.131]).all(|(a, b)| (a - b).abs() < 0.001), "{ahead:?}");
        // Low on the right, from half a metre ahead to behind the eye.
        let low = on([0.2, -0.3, -0.2], [0.05, 0.05, 0.3]);
        assert!(low[0] > 0.25 && low[1] > 0.45 && low[2] > 4.0 && low[3] > 5.0, "{low:?}");
        // All behind.
        let none = on([0.0, 0.0, 0.5], [0.1; 3]);
        assert!(none[0] > none[2]);
    }

    #[test]
    fn a_hand_goes_with_its_controller() {
        let (was, now) = (Wrist::new([0.1, 1.2, -0.4], [0.0; 3]), Wrist::new([0.2, 1.3, -0.5], [30.0, 10.0, 0.0]));
        let mut track = Track::default();
        track.pair(4, was.hands());
        assert!(track.moves([None, None]).is_none());
        let m = track.moves([None, Some(now.grip())]).unwrap().hands[1].unwrap();
        close(m.put(was.0.put([0.2, 0.05, 0.0])), now.0.put([0.2, 0.05, 0.0]), 1e-4);
        // A jump of the tracking does not take it out of sight, and does not turn it away.
        let far = Wrist::new([2.0, 1.2, -0.4], [0.0; 3]);
        let m = track.moves([None, Some(far.grip())]).unwrap().hands[1].unwrap();
        close(m.put(was.0.at), add(was.0.at, [FAR, 0.0, 0.0]), 1e-3);
    }

    #[test]
    fn a_hand_shows_no_side_that_the_picture_has_not() {
        let was = Wrist::new([0.1, -0.1, -0.5], [0.0; 3]);
        let h = was.hands().0[1].unwrap();
        // How much of another side the eye sees, and how far the hand turned.
        let seen = |now: Wrist| {
            let (at, q) = now.grip();
            let d = same_side(&h, &Pose::of(at, q).then(&h.grip.back()), [0.0; 3]);
            close(d.put(h.grip.at), at, 1e-4);
            let side = |by: V, at: V| times(by, 1.0 / length(at));
            let (a, b) = (side(d.way(h.grip.at), h.grip.at), side(at, at));
            (length(cross(a, b)).atan2(dot(a, b)), 2.0 * d.turn().w.abs().min(1.0).acos())
        };
        let turned = |deg: f32| seen(Wrist::new([0.1, -0.1, -0.5], [deg, 0.0, 0.0]));
        // Small turns are all there.
        assert!((turned(10.0).1 - 10f32.to_radians()).abs() < 0.002, "{:?}", turned(10.0));
        let (small, large) = (turned(25.0).0, turned(65.0).0);
        assert!(small > 0.3 && large > small && large < SIDES.0 + SIDES.1, "{small} {large}");
        // Rolled about the line of sight it is the same side.
        let (way, half) = (times(h.grip.at, 1.0 / length(h.grip.at)), 0.6f32);
        let [x, y, z] = times(way, half.sin());
        let roll = Pose::of([0.0; 3], Q { x, y, z, w: half.cos() });
        let d = same_side(&h, &roll, [0.0; 3]);
        assert!((2.0 * d.turn().w.abs().min(1.0).acos() - 2.0 * half).abs() < 0.002);
    }

    #[test]
    fn the_hand_that_aims_does_not_tremble_and_takes_the_shot_along() {
        let was = Wrist::new([0.1, 1.2, -0.4], [0.0; 3]);
        let mut hands = was.hands();
        hands.0[1].as_mut().unwrap().calm = true;
        let mut track = Track::default();
        track.pair(1, hands);
        let after = |deg: f32| {
            let moves = track.moves([None, Some(Wrist::new([0.1, 1.2, -0.4], [deg, 0.0, 0.0]).grip())]).unwrap();
            let (_, way) = moves.aim(([0.1, 1.3, -0.6], [0.0, 0.0, -1.0]));
            (-way[0]).atan2(-way[2]).to_degrees()
        };
        assert!(after(0.15) < 0.04 && after(20.0) > 19.5, "{} {}", after(0.15), after(20.0));
    }

    #[test]
    fn the_left_hand_on_the_weapon_goes_with_the_right() {
        let (right, now) = (Wrist::new([0.1, 1.2, -0.4], [0.0; 3]), Wrist::new([0.1, 1.3, -0.4], [15.0, 0.0, 0.0]));
        let mut hands = right.hands();
        let left = Wrist::new([0.08, 1.2, -0.7], [0.0; 3]);
        let mut drawn = left.hands().0[1].unwrap();
        (drawn.goes, drawn.boxes[1]) = (Goes::WithOther, None);
        hands.0[0] = Some(drawn);
        let mut track = Track::default();
        track.pair(1, hands);
        // Whether its own controller is seen or not.
        for own in [None, Some(left.grip())] {
            let moves = track.moves([own, Some(now.grip())]).unwrap();
            let [Some(l), Some(r)] = moves.hands else { panic!() };
            close(l.put(left.0.at), r.put(left.0.at), 1e-3);
        }
        // Free and well away from the weapon it goes its own way.
        let away = Wrist::new([-0.4, 1.1, -0.3], [0.0; 3]);
        let mut free = away.hands().0[1].unwrap();
        free.boxes[1] = None;
        hands.0[0] = Some(free);
        track.pair(2, hands);
        let moves = track.moves([Some(away.grip()), Some(now.grip())]).unwrap();
        close(moves.hands[0].unwrap().put(away.0.at), away.0.at, 1e-4);
    }
}
