//! People held by hand (LarpCity VR, `hand_people`). A grip closed with nothing in the hands
//!
//! * on somebody is the title's own grapple, for as long as it stays closed and they do not get away.
//!   The title has both arms then, and a swing of the free hand is its own blow in it, which also
//!   keeps them longer;
//! * on somebody knocked out: a squeeze is the title's button for them and searches them. Holding on
//!   takes that part of them into the hand ([`limp`]), or with `hand_people` 2 it is the title's
//!   button again, which lifts them to the shoulder;
//! * on who lies on the shoulder and pulled away takes them down, and a fast pull throws them.
//!
//! The title does the rest: how they are held, what they do about it, and who sees it.
//!
//! The pool per kind of entity and what the button does with empty hands: gta6-vr and VI-vr-port
//! (both GPL-3.0-or-later). The way to somebody's skeleton: VI-vr-port, `vrik_hooks.rs`.
use super::*;
use larp_gpu::vr::Presses;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel};

/// The title's people: the third of its pools by kind of entity.
pub(super) const PEOPLE: usize = 0x0ABB_E7C0 + 3 * 8;
/// How near a palm lies on somebody: how thick a body and a limb are, and what is added for one who
/// stands, who lies (a player on a chair does not reach the ground) and who is on the shoulder (m).
pub(super) const BODY: f32 = 0.17;
pub(super) const LIMB: f32 = 0.08;
const STANDS: f32 = 0.12;
const LIES: f32 = 0.36;
const ON_SHOULDER: f32 = 0.18;
/// Above who lies there distances count this much: nobody has to stoop down to the ground.
const STOOP: f32 = 0.45;
/// How near they are kept in mind (m), how many, and how often looked for.
const AROUND: f32 = 2.2;
const MOST: usize = 4;
const AGAIN: Duration = Duration::from_millis(50);

/// The joints asked for, by name, and the parts of a body between them.
const JOINTS: [&str; 20] = [
    "SKEL_Pelvis", "SKEL_Neck0", "SKEL_Head",
    "SKEL_L_UpperArm", "SKEL_L_Forearm", "SKEL_L_Hand", "SKEL_R_UpperArm", "SKEL_R_Forearm", "SKEL_R_Hand",
    "SKEL_L_Thigh", "SKEL_L_Calf", "SKEL_L_Foot", "SKEL_R_Thigh", "SKEL_R_Calf", "SKEL_R_Foot",
    "SKEL_Spine1", "SKEL_Spine4", "SKEL_Spine6", "SKEL_L_Clavicle", "SKEL_R_Clavicle",
];
/// The joint each of the parts moves with that the physics have of a person, all 28 measured on one
/// that was swung about: a back bends, so that the hips say nothing about the chest.
pub(super) const MOVES: [usize; 28] = [0, 9, 9, 12, 12, 15, 10, 11, 13, 14, 15, 16, 17, 17, 17, 18, 2, 19, 3, 3, 4, 5, 2, 2, 6, 6, 7, 8];
pub(super) const PARTS: [(usize, usize, f32); 10] = [
    (0, 1, BODY), (1, 2, LIMB), (3, 4, LIMB), (4, 5, LIMB), (6, 7, LIMB), (7, 8, LIMB), (9, 10, LIMB), (10, 11, LIMB), (12, 13, LIMB), (13, 14, LIMB),
];

/// Whether the player does that: a command with its handler's first bytes, and the number of what is
/// asked about.
const DOES: ([u8; 8], usize) = ([0x56, 0x57, 0x48, 0x83, 0xec, 0x38, 0x83, 0x79], 0x044B_EC30);
/// Holding somebody: there while they are held, gone as soon as they get away.
const GRAPPLING: u64 = 288;
/// How long the title may take to begin.
const BEGINS: Duration = Duration::from_millis(600);
/// A swing of the free hand this fast hits who is held (m/s), this often, and how long the button for
/// it is pressed.
const HITS: f32 = 2.0;
const HITS_AGAIN: Duration = Duration::from_millis(450);
const HIT_MS: u64 = 120;
/// Somebody's state is a byte by their number: from the first of these on they are knocked out,
/// dying or dead. The function that reads it is VIPER's `PED_DEATH_STATE` (GPL-3.0-or-later).
const STATE: ([u8; 8], usize) = ([0x81, 0xe1, 0xff, 0xff, 0x01, 0x00, 0x81, 0xf9], 0x04E2_3950);
const STATES: usize = 0x07C3_31D8;
const DOWN_FROM: u8 = 4;
/// A grip open again this soon was a squeeze. The title searches somebody for a press shorter than
/// 0.2 s and lifts them for a long one.
const SQUEEZE: Duration = Duration::from_millis(350);
/// To take them into the hand less will do, and none once the hand pulls this far (m).
const TAKES: Duration = Duration::from_millis(230);
const TUG: f32 = 0.07;
/// How long that button is held for a lift. Not until they are up: the title would take what is left
/// of it for the car next to them.
const LIFT: Duration = Duration::from_millis(900);
const TAP_MS: u64 = 70;
/// A press that throws; how long one is kept up between two ticks; the longest that taking down takes.
const PRESS_MS: u64 = 220;
const KEEP_MS: u64 = 120;
const DOWN: Duration = Duration::from_millis(1600);
/// How far a hand pulls somebody off the shoulder (m), and how fast it throws them (m/s).
const PULL: f32 = 0.18;
const THROW: f32 = 1.5;

pub(super) fn does(base: usize, player: usize, what: u64) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    let known = *KNOWN.get_or_init(|| {
        let ok = read::<[u8; 8]>(base + DOES.1) == Some(DOES.0);
        vr::log_msg(&format!("vr: people: ready={ok}"));
        ok
    });
    // SAFETY: on the title's own thread with a live player, and the command was checked.
    known && unsafe { grab::run(base, (0, DOES.1), grab::Args::default().entity(grab::handle(base, player)).slot(what), 1) } & 0xff != 0
}

/// Notes where a scene of the title's with the player is over as soon as it began. In first person that
/// happens to one it wants its own view for, as [`super::fish`] has it at the landing.
pub(super) fn watch_scenes(base: usize, player: usize, at: V, now: Instant) {
    const SCENE: u64 = 330;
    const SHORT: Duration = Duration::from_millis(400);
    static BEGAN: Mutex<Option<Instant>> = Mutex::new(None);
    static NOTED: AtomicUsize = AtomicUsize::new(0);
    let mut began = BEGAN.lock().unwrap_or_else(|e| e.into_inner());
    if does(base, player, SCENE) {
        began.get_or_insert(now);
    } else if began.take().is_some_and(|b| now.saturating_duration_since(b) < SHORT) && NOTED.fetch_add(1, Relaxed) < 40 {
        vr::log_msg(&format!("vr: a scene broke off at {at:.1?} first_person={} in the hand={:08x}", crate::firstperson::on(), vr::current_weapon()));
    }
}

/// Whether the player has hold of somebody.
pub(super) fn held(base: usize, player: usize) -> bool {
    holds(0) || holds(1) || does(base, player, GRAPPLING)
}

/// Whether somebody is knocked out, dying or dead. Unknown is no.
pub(super) fn is_out(base: usize, entity: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    let known = *KNOWN.get_or_init(|| read::<[u8; 8]>(base + STATE.1) == Some(STATE.0));
    let state = || read::<u8>(read::<usize>(base + STATES)?.checked_add(read::<u32>(entity + 0x9c)? as usize & 0x1_ffff)?);
    known && state().is_some_and(|s| (DOWN_FROM..DOWN_FROM + 3).contains(&s))
}

/// How somebody is, as far as a hand is concerned.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Is {
    Up,
    Lying,
    Carried,
}

/// Somebody near, with where their joints were a moment ago.
pub(super) struct Body {
    pub who: grab::Thing,
    is: Is,
    pub joints: [Option<V>; JOINTS.len()],
}
impl Body {
    /// `at`: their own point; `player`: the player's. Both are a metre above the ground they stand on.
    /// `out`: knocked out; `held`: they hang from a hand.
    /// None: somebody who lies there of their own will is left alone.
    pub(super) fn new(who: grab::Thing, joints: [Option<V>; JOINTS.len()], at: V, player: V, out: bool, held: bool) -> Option<Self> {
        let off = sub(at, player);
        let is = match (joints[0], joints[2]) {
            _ if held => Is::Lying,
            _ if off[0].hypot(off[1]) < 0.5 && (0.35..0.95).contains(&off[2]) => Is::Carried,
            _ if out => Is::Lying,
            // Who sits there has the head well above the hips.
            (Some(hips), Some(head)) if hips[2] < player[2] - 0.5 && head[2] - hips[2] < 0.35 => return None,
            _ => Is::Up,
        };
        Some(Self { who, is, joints })
    }

    pub(super) fn lies(&self) -> bool {
        self.is == Is::Lying
    }

    /// Not on the player's own shoulder.
    pub(super) fn apart(&self) -> bool {
        self.is != Is::Carried
    }

    /// The point of them a palm there takes hold of.
    fn hold(&self, palm: V) -> Option<V> {
        let parts = PARTS.iter().filter_map(|&(a, b, _)| Some((self.joints[a]?, self.joints[b]?)));
        let points = parts.map(|(a, b)| {
            let along = sub(b, a);
            let t = (dot(sub(palm, a), along) / dot(along, along).max(1e-6)).clamp(0.0, 1.0);
            add(a, scale(along, t))
        });
        points.min_by(|a, b| length(sub(*a, palm)).total_cmp(&length(sub(*b, palm))))
    }

    /// How far a palm is from what it can hold on to; below nothing if it is on them.
    fn away(&self, palm: V) -> f32 {
        let more = match self.is {
            Is::Up => STANDS,
            Is::Lying => LIES,
            Is::Carried => ON_SHOULDER,
        };
        let palm = match self.joints[0] {
            Some(hips) if self.is == Is::Lying && palm[2] > hips[2] => [palm[0], palm[1], hips[2] + (palm[2] - hips[2]) * STOOP],
            _ => palm,
        };
        let parts = PARTS.iter().filter_map(|&(a, b, thick)| Some(distance(palm, self.joints[a]?, self.joints[b]?) - thick - more));
        parts.filter(|d| d.is_finite()).fold(f32::INFINITY, f32::min)
    }
}

/// The title's people are in one list with its animals, and a bird's wings have a person's names. It
/// has no fingers.
const FINGER: &str = "SKEL_L_Finger30";

/// Which bones the joints are, by the skeleton's shared data. People of one kind have the same;
/// animals have none.
#[derive(Default)]
pub(super) struct Names(HashMap<usize, Option<[Option<u16>; JOINTS.len()]>>);
impl Names {
    /// Whether `entity` is a person.
    pub(super) fn person(&mut self, entity: usize) -> bool {
        let data = || read::<usize>(read::<usize>(read::<usize>(read::<usize>(entity + 0xd8)?.checked_add(0x80)?)?.checked_add(0x40)?)?.checked_add(0x18)?);
        data().and_then(|data| self.of(data)).is_some()
    }

    fn of(&mut self, data: usize) -> Option<[Option<u16>; JOINTS.len()]> {
        if let Some(known) = self.0.get(&data) {
            return *known;
        }
        let count = read::<u16>(data.checked_add(0x6c)?)?.min(1024);
        let bones = read::<usize>(data.checked_add(0x28)?)?;
        let (mut found, mut person) = ([None; JOINTS.len()], false);
        for i in 0..count {
            let Some(name) = read::<usize>(bones.checked_add(usize::from(i) * 0x50 + 0x30)?).and_then(read_name) else { continue };
            person |= name == FINGER;
            if let Some(k) = JOINTS.iter().position(|j| *j == name) {
                found[k] = Some(i);
            }
        }
        if self.0.len() >= 64 {
            self.0.clear();
        }
        let found = person.then_some(found);
        self.0.insert(data, found);
        found
    }

    /// Where the joints of `entity` are, as it is drawn.
    fn joints(&mut self, entity: usize) -> Option<[Option<V>; JOINTS.len()]> {
        let rows = read::<Matrix>(entity + 0x40)?;
        let at = world(rows[3]);
        Some(self.poses(entity)?.map(|b| b.map(|(_, b)| (0..3).fold(at, |to, i| add(to, scale(xyz(rows[i]), position(b)[i]))))))
    }

    /// The bone of the limb at `at`, and where that is on it, in its own axes.
    fn limb(&mut self, entity: usize, at: V, part: Option<usize>) -> Option<(usize, V)> {
        let rows = read::<Matrix>(entity + 0x40)?;
        let at = basis(rows)?.map(|a| dot(a, sub(at, world(rows[3]))));
        let poses = self.poses(entity)?;
        let (bone, pose) = part.and_then(|part| poses[*MOVES.get(part)?]).or_else(|| {
            let limbs = PARTS.iter().filter_map(|&(a, b, _)| Some((poses[a]?, distance(at, position(poses[a]?.1), position(poses[b]?.1)))));
            limbs.min_by(|a, b| a.1.total_cmp(&b.1)).map(|limb| limb.0)
        })?;
        Some((usize::from(bone), qrot(conj(qnorm(orientation(pose))), sub(at, position(pose)))))
    }

    /// The bones of the joints and how they stand in the space of `entity`.
    fn poses(&mut self, entity: usize) -> Option<[Option<(u16, Bone)>; JOINTS.len()]> {
        let s = read::<usize>(read::<usize>(read::<usize>(entity + 0xd8)?.checked_add(0x80)?)?.checked_add(0x40)?)?;
        let [buffer, body] = read::<[usize; 2]>(s)?;
        let [bones, _, model] = read::<[i32; 3]>(s.checked_add(0x1d0)?)?;
        if body != entity + 0x40 || !(1..4096).contains(&bones) || !(bones..4096).contains(&model) {
            return None;
        }
        let first = buffer.checked_add(0x30 + model as usize * 48)?;
        let table = first.checked_add(model as usize * 48)?;
        let which = self.of(read::<usize>(s + 0x18)?)?;
        Some(which.map(|bone| {
            let bone = bone.filter(|b| i32::from(*b) < bones)?;
            let place = usize::try_from(read::<i16>(table + 2 * usize::from(bone))?).ok().filter(|p| *p < model as usize)?;
            Some((bone, read::<Bone>(first + place * 48).filter(|b| valid(*b))?))
        }))
    }
}

/// One hold, from the grip's closing. The title's button is let go of when they got away: with
/// nobody there it would draw a weapon and shoot.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hold {
    since: Instant,
    held: bool,
    hit: Option<Instant>,
}
impl Hold {
    /// Whether it goes on, given whether the title holds somebody.
    fn goes_on(&mut self, holds: bool, now: Instant) -> bool {
        self.held |= holds;
        if self.held { holds } else { now.saturating_duration_since(self.since) < BEGINS }
    }

    /// Whether the free hand hits them now, by how fast it was lately. Not by what it did before.
    fn hits(&mut self, speed: f32, now: Instant) -> bool {
        let hits = self.held && speed >= HITS && now.saturating_duration_since(self.hit.unwrap_or(self.since)) >= HITS_AGAIN;
        if hits {
            self.hit = Some(now);
        }
        hits
    }
}

/// What a closed grip is for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grip {
    /// The hand is open, or closed for something else.
    Open,
    Grapples,
    /// `done`: they are on the shoulder now.
    Lifts { since: Instant, done: bool },
    /// On somebody who lies there, and where: a squeeze or a hold.
    Takes { since: Instant, who: grab::Thing, palm: V, at: V },
    /// They hang from the hand.
    Holds { who: grab::Thing, hold: limp::Hold },
    /// Where the palm was from the player's own point, and when it was last near that.
    Pulls { from: V, left: Instant },
    /// It did what it closed for.
    Done,
}

/// Somebody taken off the shoulder.
fn pulled(from: V, left: &mut Instant, palm: V, now: Instant) -> Option<bool> {
    let far = length(sub(palm, from));
    if far < PULL / 3.0 {
        *left = now;
    }
    let took = now.saturating_duration_since(*left).as_secs_f32().max(0.001);
    (far >= PULL).then(|| (far - PULL / 3.0) / took >= THROW)
}

pub(super) struct Hands {
    names: Option<Names>,
    around: Vec<Body>,
    looked: Option<Instant>,
    near: [bool; 2],
    grips: [Grip; 2],
    hold: Option<Hold>,
    /// Since when somebody is being put down.
    down: Option<Instant>,
}

/// Somebody lies on the player's shoulder.
static CARRIES: AtomicBool = AtomicBool::new(false);
pub fn carries() -> bool {
    CARRIES.load(Acquire)
}
/// That hand (0 left, 1 right) has somebody limp in it.
static HELD: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
pub fn holds(side: usize) -> bool {
    HELD[side].load(Acquire)
}

impl Hands {
    pub(super) const NONE: Self = Self { names: None, around: Vec::new(), looked: None, near: [false; 2], grips: [Grip::Open; 2], hold: None, down: None };

    /// That hand is on somebody, or closed on them.
    pub(super) fn busy(&self, k: usize) -> bool {
        self.near[k] || self.grips[k] != Grip::Open
    }

    /// That hand is closed on them.
    pub(super) fn holds_on(&self, k: usize) -> bool {
        self.grips[k] != Grip::Open
    }

    /// The title holds somebody, with both arms.
    pub(super) fn grapples(&self) -> bool {
        self.hold.is_some_and(|h| h.held)
    }

    /// Who is near.
    pub(super) fn around(&self) -> &[Body] {
        &self.around
    }

    fn look(&mut self, base: usize, player: usize, feet: V) {
        self.around = self.find(base, player, feet, feet);
    }

    /// Who is round `at`, the nearest first. `feet`: the player's own point.
    pub(super) fn find(&mut self, base: usize, player: usize, feet: V, at: V) -> Vec<Body> {
        let Some(pool) = grab::Pool::at(base + PEOPLE) else { return Vec::new() };
        let mut found = Vec::new();
        pool.near(0..pool.slots, &[at], AROUND, &mut found);
        let far = |t: &grab::Thing| read::<[f32; 4]>(t.at + 0x70).map_or(f32::INFINITY, |p| length(sub(world(p), at)));
        let mut found: Vec<_> = found.into_iter().filter(|t| t.at != player).map(|t| (far(&t), t)).collect();
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let names = self.names.get_or_insert_default();
        let held = self.grips.map(|g| if let Grip::Holds { who, .. } = g { Some(who) } else { None });
        found.iter().take(MOST).filter_map(|(_, t)| Body::new(*t, names.joints(t.at)?, world(read(t.at + 0x70)?), feet, is_out(base, t.at), held.contains(&Some(*t)))).collect()
    }

    /// Who is this near to `at` and no person.
    pub(super) fn animals(&mut self, base: usize, at: V, within: f32) -> Vec<grab::Thing> {
        let mut found = Vec::new();
        if let Some(pool) = grab::Pool::at(base + PEOPLE) {
            pool.near(0..pool.slots, &[at], within, &mut found);
        }
        let names = self.names.get_or_insert_default();
        found.retain(|t| names.joints(t.at).is_none());
        found
    }

    /// Somebody taken into that hand, moved with it and let go of.
    fn holds(&mut self, base: usize, k: usize, h: &door::Palm, on: bool, now: Instant) -> Option<(f32, u64)> {
        let alive = |t: grab::Thing| grab::Pool::at(base + PEOPLE).is_some_and(|p| p.alive(t)) && is_out(base, t.at);
        // From one hand to the other: that one takes them at once, and nobody flies while one holds on.
        let other = if let Grip::Holds { who, .. } = self.grips[1 - k] { Some(who) } else { None };
        let handed = matches!(self.grips[k], Grip::Takes { who, .. } if other == Some(who));
        match self.grips[k] {
            Grip::Takes { since, who, palm, at } => {
                if !on || !alive(who) {
                    self.grips[k] = Grip::Done;
                } else if !h.closed {
                    vr::press(Presses::Y, TAP_MS);
                    vr::log_msg(&format!("vr: people: side={k} searches"));
                    self.grips[k] = Grip::Open;
                } else if handed || now.saturating_duration_since(since) > TAKES || h.palm.is_some_and(|p| length(sub(p, palm)) > TUG) {
                    let hold = limp::Hold::new(base, who.at, at, self.around.iter().find(|b| b.who == who).map_or(&[None; JOINTS.len()], |b| &b.joints), now);
                    vr::log_msg(&format!("vr: people: side={k} in the hand={}", hold.is_some()));
                    self.grips[k] = hold.map_or(Grip::Done, |hold| Grip::Holds { who, hold });
                    if let Some(hold) = hold
                        && let Some((bone, on)) = self.names.get_or_insert_default().limb(who.at, hold.at, hold.part())
                    {
                        inhand::took(k, who.at, bone, on, now);
                    }
                    return hold.map(|_| (0.8, 90));
                }
            }
            Grip::Holds { who, mut hold } => {
                if h.closed && on && alive(who) {
                    let Some(palm) = h.palm else { return None };
                    let went = hold.step(base, who.at, palm, h.speed, k == 0 || other != Some(who), now);
                    #[cfg(feature = "lab")]
                    lab::average(["limp left", "limp right"][k], went.unwrap_or(0.0));
                    self.grips[k] = Grip::Holds { who, hold };
                    let Err(why) = went else { return None };
                    vr::log_msg(&format!("vr: people: side={k} lost them, {why}"));
                    self.grips[k] = Grip::Done;
                    return Some((0.5, 80));
                }
                let flies = limp::thrown(h.flung).filter(|_| on && alive(who) && other != Some(who));
                if let Some(v) = flies {
                    grab::set_velocity(base, who.at, v);
                }
                vr::log_msg(&format!("vr: people: side={k} let go of them, flies={flies:.1?}"));
                self.grips[k] = if h.closed { Grip::Done } else { Grip::Open };
                return Some((0.25, 30));
            }
            _ => {}
        }
        None
    }

    /// `feet`: the player's own point. Gives what each hand feels.
    pub(super) fn step(&mut self, base: usize, player: usize, feet: Option<V>, hands: [door::Palm; 2], now: Instant) -> [Option<(f32, u64)>; 2] {
        let mut felt = [None; 2];
        let on = vr::hand_people() != 0 && !vr::in_vehicle();
        // With a weapon out the button for a grapple shoots.
        let able = on && vr::current_weapon() == 0 && !fish::held_by(0);
        for k in 0..2 {
            felt[k] = self.holds(base, k, &hands[k], on, now);
            let holds = matches!(self.grips[k], Grip::Holds { .. });
            HELD[k].store(holds, Release);
            inhand::holds(k, holds, now);
            if (!hands[k].closed || !on) && !matches!(self.grips[k], Grip::Takes { .. } | Grip::Holds { .. }) {
                if let Grip::Lifts { since, done: false } = self.grips[k] {
                    // Too soon for a lift, and what was pressed for one is over.
                    let tap = on && now.saturating_duration_since(since) < SQUEEZE;
                    if tap || now.saturating_duration_since(since) < SQUEEZE + LIFT {
                        vr::press(Presses::Y, if tap { TAP_MS } else { 0 });
                    }
                    vr::log_msg(&format!("vr: people: side={k} squeezed={tap}"));
                }
                self.grips[k] = Grip::Open;
            }
        }
        // The title moves the arms while it holds them: where the palms are does not matter then.
        if let Some(mut hold) = self.hold {
            let grips = self.grips.map(|g| g == Grip::Grapples);
            let goes_on = able && grips != [false; 2] && hold.goes_on(does(base, player, GRAPPLING), now);
            if goes_on {
                vr::press(Presses::Trigger, KEEP_MS);
                if let Some(k) = (0..2).find(|k| !grips[*k] && !food::full(*k)).filter(|_| strike::on())
                    && hold.hits(vr::hand_rush(k).unwrap_or(0.0), now)
                {
                    vr::press(Presses::X, HIT_MS);
                    vr::log_msg(&format!("vr: people: side={k} hits who is held"));
                    felt[k] = Some((0.7, 70));
                }
            } else {
                vr::press(Presses::Trigger, 0);
                vr::log_msg(&format!("vr: people: over, held={} grips={grips:?} able={able}", hold.held));
                for k in (0..2).filter(|k| grips[*k]) {
                    self.grips[k] = Grip::Done;
                    felt[k] = hold.held.then_some((0.5, 80));
                }
            }
            self.hold = goes_on.then_some(hold);
        }
        if (on || strike::on() || strike::swings())
            && let Some(feet) = feet
            && self.looked.is_none_or(|at| now.saturating_duration_since(at) > AGAIN)
        {
            self.looked = Some(now);
            self.look(base, player, feet);
        }
        let carries = on && self.around.iter().any(|b| b.is == Is::Carried);
        if CARRIES.swap(carries, AcqRel) != carries {
            vr::log_msg(&format!("vr: people: on the shoulder={carries}"));
        }
        if let Some(since) = self.down {
            if carries && now.saturating_duration_since(since) < DOWN {
                vr::press(Presses::X, KEEP_MS);
            } else {
                self.down = None;
            }
        }
        let Some(feet) = feet.filter(|_| on) else {
            self.near = [false; 2];
            return felt;
        };
        for k in 0..2 {
            let h = hands[k];
            match &mut self.grips[k] {
                Grip::Lifts { since, done } if !*done => {
                    if carries {
                        *done = true;
                        felt[k] = Some((0.8, 90));
                    } else if (SQUEEZE..SQUEEZE + LIFT).contains(&now.saturating_duration_since(*since)) {
                        vr::press(Presses::Y, KEEP_MS);
                    }
                }
                Grip::Pulls { from, left } => {
                    if let Some(throws) = h.palm.and_then(|p| pulled(*from, left, sub(p, feet), now)) {
                        vr::log_msg(&format!("vr: people: side={k} off the shoulder, throws={throws}"));
                        if throws {
                            vr::press(Presses::Trigger, PRESS_MS);
                        } else {
                            self.down = Some(now);
                        }
                        self.grips[k] = Grip::Done;
                        felt[k] = Some((0.7, 60));
                    }
                }
                _ => {}
            }
            if self.grips[k] != Grip::Open {
                self.near[k] = false;
                continue;
            }
            let more = if self.near[k] { 0.05 } else { 0.0 };
            let nearest = h.palm.and_then(|p| {
                let who = self.around.iter().filter(|b| (b.is == Is::Carried) == carries && (b.is != Is::Up || able));
                who.map(|b| (b.away(p), b.is)).filter(|(d, _)| *d <= more).min_by(|a, b| a.0.total_cmp(&b.0))
            });
            if h.pressed && let (true, Some((_, is)), Some(palm)) = (self.near[k], nearest, h.palm) {
                self.grips[k] = match is {
                    Is::Up => {
                        self.hold.get_or_insert(Hold { since: now, held: false, hit: None });
                        Grip::Grapples
                    }
                    Is::Lying if vr::hand_people() == 2 => Grip::Lifts { since: now, done: false },
                    Is::Lying => {
                        let who = self.around.iter().filter(|b| b.is == Is::Lying).min_by(|a, b| a.away(palm).total_cmp(&b.away(palm)));
                        who.and_then(|b| Some(Grip::Takes { since: now, who: b.who, palm, at: b.hold(palm)? })).unwrap_or(Grip::Done)
                    }
                    Is::Carried => Grip::Pulls { from: sub(palm, feet), left: now },
                };
                vr::log_msg(&format!("vr: people: side={k} {:?}", self.grips[k]));
                self.near[k] = false;
                felt[k] = Some((0.7, 60));
                continue;
            }
            let touches = nearest.is_some() && !h.closed;
            if touches && !self.near[k] {
                felt[k] = Some((0.35, 50));
            }
            self.near[k] = touches;
        }
        felt
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHO: grab::Thing = grab::Thing::NONE;

    fn after(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }

    #[test]
    fn a_hold_ends_when_they_get_away_or_never_were_held() {
        let t = Instant::now();
        let mut h = Hold { since: t, held: false, hit: None };
        assert!(h.goes_on(false, after(t, 300)) && h.goes_on(true, after(t, 400)) && h.goes_on(true, after(t, 5000)));
        assert!(!h.goes_on(false, after(t, 5010)));
        let mut h = Hold { since: t, held: false, hit: None };
        assert!(h.goes_on(false, after(t, 500)) && !h.goes_on(false, after(t, 700)));
    }

    #[test]
    fn a_swing_of_the_free_hand_hits_who_is_held() {
        let t = Instant::now();
        let mut h = Hold { since: t, held: false, hit: None };
        // Not before they are held, and not with the swing that came before that.
        assert!(!h.hits(4.0, after(t, 100)) && h.goes_on(true, after(t, 200)) && !h.hits(4.0, after(t, 210)));
        assert!(!h.hits(1.5, after(t, 600)) && h.hits(2.5, after(t, 610)));
        // The same swing is fast for a moment longer; the next one counts.
        assert!(!h.hits(4.0, after(t, 700)) && !h.hits(4.0, after(t, 1000)) && h.hits(4.0, after(t, 1100)));
    }

    /// Hips, neck and head, and a right arm hanging down or held out.
    fn body(hips: V, neck: V, head: V, arm: [V; 3]) -> [Option<V>; JOINTS.len()] {
        let mut j = [None; JOINTS.len()];
        (j[0], j[1], j[2]) = (Some(hips), Some(neck), Some(head));
        (j[6], j[7], j[8]) = (Some(arm[0]), Some(arm[1]), Some(arm[2]));
        j
    }

    #[test]
    fn who_stands_is_held_by_body_or_arm() {
        let me = [10.0, 20.0, 4.5];
        let j = body([11.0, 20.0, 4.55], [11.0, 20.0, 5.05], [11.0, 20.0, 5.2], [[11.0, 19.8, 5.0], [11.0, 19.5, 5.0], [11.0, 19.2, 5.0]]);
        let b = Body::new(WHO, j, [11.0, 20.0, 4.5], me, false, false).unwrap();
        assert_eq!(b.is, Is::Up);
        assert!(b.away([10.75, 20.0, 4.9]) < 0.0);
        assert!(b.away([10.9, 19.3, 5.05]) < 0.0);
        assert!(b.away([10.5, 20.0, 4.9]) > 0.0);
        assert_eq!(Body::new(WHO, [None; JOINTS.len()], me, me, false, false).unwrap().away(me), f32::INFINITY);
    }

    #[test]
    fn who_lies_sits_or_is_carried() {
        let me = [10.0, 20.0, 4.5];
        let flat = body([10.8, 20.0, 3.6], [10.8, 20.5, 3.6], [10.8, 20.7, 3.65], [[10.8, 20.4, 3.6], [11.1, 20.4, 3.55], [11.3, 20.4, 3.55]]);
        let b = Body::new(WHO, flat, [10.8, 20.0, 3.62], me, true, false).unwrap();
        assert_eq!(b.is, Is::Lying);
        // On a towel in the sun.
        assert!(Body::new(WHO, flat, [10.8, 20.0, 3.62], me, false, false).is_none());
        // An arm hanging down over them reaches them, without bending down.
        assert!(b.away([10.7, 20.2, 4.35]) < 0.0 && b.away([10.4, 20.2, 4.3]) < 0.05);
        // Beside them, or with the arm bent, it does not.
        assert!(b.away([10.2, 20.2, 4.3]) > 0.0 && b.away([10.7, 20.2, 4.85]) > 0.0);
        let sits = body([10.8, 20.0, 3.65], [10.8, 20.1, 4.1], [10.8, 20.1, 4.3], [[10.8, 20.0, 4.0]; 3]);
        assert_eq!(Body::new(WHO, sits, [10.8, 20.0, 4.5], me, false, false).unwrap().is, Is::Up);
        assert_eq!(Body::new(WHO, flat, [10.0, 19.88, 5.11], me, true, false).unwrap().is, Is::Carried);
        // Out and against a wall, or hanging from the other hand.
        assert_eq!(Body::new(WHO, sits, [10.8, 20.0, 4.5], me, true, false).unwrap().is, Is::Lying);
        assert_eq!(Body::new(WHO, sits, [10.0, 19.88, 5.11], me, true, true).unwrap().is, Is::Lying);
    }

    #[test]
    fn a_pull_puts_down_and_a_fast_one_throws() {
        let t = Instant::now();
        let from = [0.1, 0.0, 0.6];
        let to = |far: f32| [0.1 + far, 0.0, 0.6];
        let mut left = t;
        assert_eq!(pulled(from, &mut left, to(0.02), after(t, 400)), None);
        assert_eq!(pulled(from, &mut left, to(0.10), after(t, 600)), None);
        assert_eq!(pulled(from, &mut left, to(0.19), after(t, 900)), Some(false));
        let mut left = t;
        assert_eq!(pulled(from, &mut left, to(0.05), after(t, 2000)), None);
        assert_eq!(pulled(from, &mut left, to(0.20), after(t, 2070)), Some(true));
    }
}
