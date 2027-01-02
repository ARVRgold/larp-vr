//! Fishing by hand (LarpCity VR, `hand_fishing`). The title takes the rod from the right hand into the
//! left one, its crank on the right, and wants the left trigger held, the right one held and let go of
//! to cast and to hook, and the right stick turned to reel. Here the rod is in the left hand all the
//! time. Its trigger is held, the arm swings, and the line flies when the trigger is let go of on the
//! way or the swing is fast enough. A jerk hooks the fish, and the right hand turns the crank itself. A
//! fish nibbles first, one short shake, and is gone if it is pulled at then. Only a jerk while it has the
//! hook, with the rod bent and the shaking going on, gets to the title. While it fights, the title wants
//! the left stick to the other side than the fish goes: that is the side the rod leans to. The landing is
//! a scene of the title's, which breaks off in first person: the title has the view from shortly before
//! it until it is over.
//!
//! The crank turns as far as the stick does, whichever way. It is steered to where the hand is, so
//! that its knob stays in the palm.
use super::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

/// In the rod's own axes the tip is along the third, the reel beside the first, and its crank turns
/// about the second.
const BONES: [&str; 2] = ["spinninghandle_01", "spinningreel_knob"];
const MODEL: u64 = 0x5944_26ED_32AB_3961;
/// The point of the rod whose speed counts, from its own (m).
const TIP: f32 = 1.2;
/// So fast it goes forward to cast by itself, forward to cast when the trigger is let go of, and back to
/// hook (m/s).
const CAST: f32 = 2.6;
const FLINGS: f32 = 1.1;
const JERK: f32 = 1.9;
/// A rod that leans so much farther to a side than it was held before the bite begins to pull a fish
/// that way, and so far it pulls with all it has: sines again.
const ASIDE: [f32; 2] = [0.09, 0.34];
/// How fast a new way to hold it counts, each tick.
const HELD: f32 = 0.015;
/// The title draws the rod back while its right trigger is held, farther and farther, and lets the line
/// out half a second after that was pulled, or 0.2 s after it was let go of; the longer it was held, the
/// later. So it is pulled as soon as the rod moves that fast any way (m/s), and for so long at least.
const STIRS: f32 = 0.8;
const HOLDS: Duration = Duration::from_millis(200);
/// It would be a weak cast. So the lure gets its speed from the swing: that much for the rod that much
/// (both m/s, straight in between), so steeply up, and at most so far to the side of the view (sines).
const SWINGS: [f32; 2] = [2.5, 12.0];
const SENDS: [f32; 2] = [11.0, 27.0];
const UP: f32 = 0.40;
const BESIDE: f32 = 0.64;
/// The lure hangs this near to the rod's tip, is no larger, and is on its way once it is that much
/// farther off than it hung (m).
const HANGS: f32 = 1.8;
const LURE: f32 = 0.35;
const LEAVES: f32 = 0.45;
/// The trigger is let go of up to so long after the fastest moment of a swing, or before it.
const LATER: Duration = Duration::from_millis(350);
const SOONER: Duration = Duration::from_millis(300);
/// So long the title may take to let the line out. One time in six it does not hear the trigger: so
/// long after that it is pulled once more.
const FLIES: Duration = Duration::from_millis(4000);
const ONCE_MORE: Duration = Duration::from_millis(650);
/// To cast nothing its left trigger goes first, and the right one so long after it.
const DROPS: Duration = Duration::from_millis(150);
/// A line has to be in the water for so long before a fish can have it.
const SETTLES: Duration = Duration::from_millis(1200);
/// The title has the rod in its right hand until its left trigger is held with the line out.
const CHANGES: Duration = Duration::from_millis(2500);
const HOOKS: Duration = Duration::from_millis(250);
const AGAIN: Duration = Duration::from_millis(900);
/// How near the palm comes to the knob to take it, and how far from it the hand lets go (m).
const REACH: f32 = 0.12;
const SLIPS: f32 = 0.30;
/// Nearer to the axis than that the hand turns nothing (m).
const MIDDLE: f32 = 0.015;
/// How much of what the crank is behind the hand goes into the stick each time, and at most (radians).
const PULLS: f32 = 0.2;
const MOST: f32 = 0.25;
const FRESH: Duration = Duration::from_millis(250);

/// The rod as it was drawn last: the hand that has it here and the one the title has it in, its rows,
/// and where it sits seen from that wrist.
#[derive(Clone, Copy)]
struct Rod {
    side: usize,
    titles: usize,
    entity: usize,
    handle: u32,
    rows: Matrix,
    sits: [V; 4],
    when: Instant,
}
static ROD: Mutex<Option<Rod>> = Mutex::new(None);
/// The palm of the right hand as the controller has it, in the world.
static PALM: Mutex<Option<(V, Instant)>> = Mutex::new(None);
/// Where the knob is in the rod's axes while the hand has it.
static KNOB: Mutex<Option<(V, Instant)>> = Mutex::new(None);

/// What the title gets instead of the hands' own.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Given {
    /// Its left trigger is held, its right one is.
    pub ready: bool,
    pub pulls: bool,
    pub stick: Option<[f32; 2]>,
    /// The left stick to the side, as the rod leans, with a fish on the line.
    pub leans: Option<f32>,
}
static GIVEN: Mutex<Option<(Given, Instant)>> = Mutex::new(None);
pub fn given() -> Option<Given> {
    GIVEN.lock().unwrap_or_else(|e| e.into_inner()).filter(|g| g.1.elapsed() < FRESH).map(|g| g.0)
}

/// The title's shaking of the pad that counts, and the longest gap in it.
const STRONG: f32 = 0.24;
const GAP_MS: u64 = 250;
/// A nibble and the lure's splash are over sooner; a fish with the hook shakes for well over a second.
const NIBBLES_MS: u64 = 120;
/// When the strong shaking began that was felt last, and when that was ([`now_ms`], 0 never).
static SHAKEN: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
/// A thumb spins the stick two or three times as fast as a hand turns a crank, and without that no
/// fish is ever landed: the reel's gear while one is on the line.
const GEAR: f32 = 2.5;
/// The title keeps its trigger so long after the fight, for the fish to be taken out.
const LANDS: Duration = Duration::from_millis(4000);
/// The crank as the hand has it while the title's own turns faster: its rod, bones and angle.
static GEARED: Mutex<Option<(usize, gunplay::Bones, f32, Instant)>> = Mutex::new(None);
static GEARED_ON: AtomicUsize = AtomicUsize::new(0);
/// The callbacks wherever the title has made a skeleton's pose, and round the drawing of a weapon.
pub(super) fn show(skeleton: usize) {
    if skeleton == 0 || skeleton != GEARED_ON.load(Relaxed) {
        return;
    }
    let geared = GEARED.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, bones, angle, _)) = geared.as_ref().filter(|g| g.3.elapsed() < FRESH) else { return };
    let Some((middle, knob)) = bones.place(0).zip(bones.place(1)) else { return };
    let by = round(sub(knob, middle)).map_or(0.0, |there| wrapped(angle - there));
    if by.abs() > 0.002 {
        bones.turn(turn_about([0.0, 1.0, 0.0], by.to_degrees()), middle);
    }
}
pub(super) fn show_on(entity: usize) {
    let skeleton = GEARED_ON.load(Relaxed);
    if skeleton != 0 && GEARED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|g| g.0 == entity) {
        show(skeleton);
    }
}

/// The title shakes its pad so strongly now (0 to 1).
pub fn shaken(level: f32) {
    if level > STRONG {
        let now = now_ms();
        if now.saturating_sub(SHAKEN[1].swap(now, Relaxed)) > GAP_MS {
            SHAKEN[0].store(now, Relaxed);
        }
    }
}
/// Whether a fish has the hook: from when the shaking began until when it was felt, and now.
fn has_hook(began: u64, felt: u64, now: u64) -> bool {
    // With the shaking turned off in the title nobody can tell, and every jerk counts.
    felt == 0 || felt.saturating_sub(began) > NIBBLES_MS && now.saturating_sub(felt) < 2 * GAP_MS
}

/// Where the rod is in the left hand, seen from its wrist: its three axes and its middle (m), as the
/// title's own animation holds it there to reel.
const SITS: [V; 4] = [[0.855, -0.508, -0.104], [-0.203, -0.144, -0.968], [0.477, 0.849, -0.227], [0.080, 0.043, 0.027]];

/// Whether this is the rod, and the left hand has it whichever one the title has it in.
pub(super) fn is_rod(player: usize, entity: usize, handle: u32) -> bool {
    // Known by its looks as soon as it is there: among the player's weapons it is a moment later.
    vr::hand_fishing() != 0 && !vr::in_vehicle()
        && (grab::model_of(entity).is_some_and(|m| m.0 == MODEL) || arsenal::rod() && gunplay::hash_in_slots(player, entity, handle) == Some(arsenal::FISHING_ROD))
}

/// The rod in the left hand, whose wrist is there.
pub(super) fn in_the_left(rows: &Matrix, wrist: (V, Q), body: Matrix) -> Option<Matrix> {
    let pose = grab::Pose::new(body, wrist.0, wrist.1)?;
    let mut new = *rows;
    for (row, axis) in new.iter_mut().zip(SITS) {
        let size = length(xyz(*row));
        row[..3].copy_from_slice(&scale(pose.out(axis), size));
    }
    // The rest of the place is the title's sector.
    let moved = sub(add(pose.origin, pose.out(SITS[3])), world(rows[3]));
    new[3][..3].copy_from_slice(&add(xyz(rows[3]), moved));
    Some(new)
}

/// The lab's: how the title's own animation holds it in the left hand.
#[cfg(feature = "lab")]
pub(super) fn sits(rows: &Matrix, wrist: (V, Q), body: Matrix) {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let Some(pose) = grab::Pose::new(body, wrist.0, wrist.1).filter(|_| now_ms().saturating_sub(SAID.load(Relaxed)) > 1000) else { return };
    SAID.store(now_ms(), Relaxed);
    let [x, y, z] = [0, 1, 2].map(|i| pose.back(xyz(rows[i])));
    vr::log_msg(&format!("vr: lab: fishing: sits {x:.3?} {y:.3?} {z:.3?} {:.3?}", pose.back(sub(world(rows[3]), pose.origin))));
}

/// Whether that hand has the rod.
pub(crate) fn held_by(side: usize) -> bool {
    ROD.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|r| r.side == side && r.when.elapsed() < FRESH)
}

/// When the right hand last had nothing to do but the crank.
static CRANKS: AtomicU64 = AtomicU64::new(0);
static CASTS: AtomicU64 = AtomicU64::new(0);
/// Whether the left hand has the rod and no line is out.
pub(crate) fn casts() -> bool {
    now_ms().saturating_sub(CASTS.load(Relaxed)) < 250
}

/// Whether the right grip is for the crank alone: a line flies or is out, or the hand is right there.
pub(crate) fn cranks_next() -> bool {
    now_ms().saturating_sub(CRANKS.load(Relaxed)) < FRESH.as_millis() as u64
}

/// Whether the right hand turns the crank.
pub(super) fn cranks() -> bool {
    KNOB.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|k| k.1.elapsed() < FRESH)
}

/// This was drawn in that hand, whose wrist was there; the title has it in `titles`.
pub(super) fn drawn(side: usize, titles: usize, entity: usize, handle: u32, rows: &Matrix, wrist: (V, Q), body: Matrix) {
    if !arsenal::rod() {
        return;
    }
    let Some(pose) = grab::Pose::new(body, wrist.0, wrist.1) else { return };
    let [x, y, z] = [0, 1, 2].map(|i| pose.back(xyz(rows[i])));
    let sits = [x, y, z, pose.back(sub(world(rows[3]), pose.origin))];
    *ROD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Rod { side, titles, entity, handle, rows: *rows, sits, when: Instant::now() });
}

/// Puts the right hand on the knob while it turns that.
pub(super) fn hands(targets: &mut [Option<Target>; 2], body: Matrix) {
    let pose = |t: &Target| grab::Pose::new(body, t.wrist, t.rotation);
    let palm = targets[1].as_ref().and_then(pose).map(|p| p.palm(1));
    *PALM.lock().unwrap_or_else(|e| e.into_inner()) = palm.map(|p| (p, Instant::now()));
    let knob = KNOB.lock().unwrap_or_else(|e| e.into_inner()).filter(|k| k.1.elapsed() < FRESH).map(|k| k.0);
    let rod = ROD.lock().unwrap_or_else(|e| e.into_inner()).filter(|r| r.side == 0 && r.when.elapsed() < FRESH);
    let Some((((knob, rod), palm), (left, axes))) = knob.zip(rod).zip(palm).zip(targets[0].as_ref().and_then(pose).zip(basis(body))) else { return };
    let seen = (0..3).fold(rod.sits[3], |p, i| add(p, scale(rod.sits[i], knob[i])));
    let off = sub(add(left.origin, left.out(seen)), palm);
    if let Some(right) = targets[1].as_mut().filter(|_| length(off) < 0.5) {
        right.wrist = add(right.wrist, axes.map(|a| dot(a, off)));
    }
}

/// The hand on the crank: where round its axis it was, and where the stick is.
#[derive(Clone, Copy, Debug)]
struct Crank {
    hand: f32,
    stick: f32,
    /// How far it went since it was last counted (radians).
    went: f32,
    /// Where the knob is shown while the title's own goes faster.
    shown: Option<f32>,
}
impl Crank {
    /// The hand is at `hand` now, the knob at `knob` (radians).
    fn turn(&mut self, hand: Option<f32>, knob: f32, gear: f32) {
        let hand = hand.unwrap_or(self.hand);
        let went = wrapped(hand - self.hand);
        let knob = self.shown.filter(|_| gear > 1.0).map_or(knob, |k| k + went);
        let steer = (wrapped(hand - knob) * PULLS).clamp(-MOST, MOST);
        self.shown = (gear > 1.0).then(|| wrapped(knob + steer));
        let by = if gear > 1.0 { went * gear } else { went + steer };
        self.hand = hand;
        self.went += went;
        // The title's crank goes the other way round than the stick.
        self.stick = wrapped(self.stick - by);
    }
}
fn wrapped(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
/// Where round the crank's axis something is, `None` right at it. `at` from its middle, in the rod's axes.
fn round(at: V) -> Option<f32> {
    (at[0].hypot(at[2]) > MIDDLE).then(|| at[0].atan2(at[2]))
}

/// The left stick of a rod that leans: the sine of its angle to the right of how it was held.
fn pulls_to(right: f32) -> f32 {
    ((right.abs() - ASIDE[0]) / (ASIDE[1] - ASIDE[0])).clamp(0.0, 1.0).copysign(right)
}

/// What a cast is at. The title casts when its right trigger is let go of, and only if it still has the
/// left one then: letting go of both at once, as one does in a swing, casts nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Cast {
    #[default]
    Rests,
    /// The player holds the trigger since then, and when the rod last went forward fast. Or let go of it
    /// just now, and the swing may still come.
    /// `stirs`: since when the rod moves.
    Held { since: Instant, stirs: Option<Instant>, flung: Option<Instant>, let_go: Option<Instant> },
    /// The line flies: since when, and from when until when the title's right trigger is held.
    Flies { at: Instant, from: Instant, until: Instant },
    /// Let go of without a swing.
    Drops(Instant),
}
impl Cast {
    /// Whether the title's left trigger is held, and its right one. `trigger`: the player's, `fresh`
    /// when that was just pulled; `speed`: of the tip, ahead, and any way; `waits`: the title still asks
    /// for its right trigger.
    fn step(&mut self, [trigger, fresh]: [bool; 2], [speed, any]: [f32; 2], waits: bool, now: Instant) -> [bool; 2] {
        let past = |at: Instant| now.saturating_duration_since(at);
        *self = match *self {
            Self::Rests if fresh => Self::Held { since: now, stirs: None, flung: None, let_go: None },
            Self::Held { since, stirs, flung, let_go } => {
                let stirs = stirs.or((any > STIRS).then_some(now));
                let flung = if speed > FLINGS { Some(now) } else { flung };
                let let_go = if trigger { None } else { let_go.or(Some(now)) };
                if speed > CAST || let_go.is_some() && flung.is_some_and(|at| past(at) < LATER) {
                    let from = stirs.unwrap_or(now);
                    Self::Flies { at: now, from, until: now.max(from + HOLDS) }
                } else if let_go.is_some_and(|at| past(at) > SOONER) {
                    if stirs.is_some() { Self::Drops(now) } else { Self::Rests }
                } else {
                    Self::Held { since, stirs, flung, let_go }
                }
            }
            Self::Flies { at, .. } if past(at) > FLIES => Self::Rests,
            Self::Flies { at, until, .. } if fresh && past(at) > AGAIN && now > until => Self::Held { since: now, stirs: None, flung: None, let_go: None },
            Self::Flies { at, until, .. } if waits && now > until + ONCE_MORE => Self::Flies { at, from: now, until: now + HOLDS },
            Self::Drops(at) if past(at) > DROPS => Self::Rests,
            same => same,
        };
        match *self {
            Self::Rests => [false; 2],
            Self::Held { stirs, .. } => [true, stirs.is_some()],
            Self::Flies { from, until, .. } => [true, now >= from && now < until],
            Self::Drops(_) => [false, true],
        }
    }
}

/// What the lure is sent off with after a swing: `swung` is the fastest the rod went (m/s, the title's
/// axes), `ahead` where the player looks, level.
fn sent(swung: V, ahead: V) -> V {
    let level = |v: V| [v[0], v[1], 0.0];
    let way = unit(level(swung)).unwrap_or(ahead);
    let side = [ahead[1], -ahead[0], 0.0];
    let aside = dot(way, side).clamp(-BESIDE, BESIDE);
    let way = add(scale(ahead, (1.0 - aside * aside).sqrt()), scale(side, aside));
    let k = ((dot(level(swung), way) - SWINGS[0]) / (SWINGS[1] - SWINGS[0])).clamp(0.0, 1.0);
    let speed = SENDS[0] + k * (SENDS[1] - SENDS[0]);
    add(scale(way, speed * (1.0 - UP * UP).sqrt()), [0.0, 0.0, speed * UP])
}
/// The lure on the rod, between the swing and the throw: what hangs at the tip, and how far from it.
#[derive(Default)]
struct Lure {
    swung: V,
    hangs: Vec<(grab::Thing, f32)>,
    gone: bool,
}
impl Lure {
    fn find(&mut self, base: usize, rod: usize, tip: V) {
        let (Some(pool), mut near) = (grab::Pool::objects(base), Vec::new()) else { return };
        pool.near(0..usize::MAX, &[tip], HANGS, &mut near);
        let small = |t: &grab::Thing| t.at != rod && grab::model_of(t.at).is_some_and(|(_, lo, hi)| sub(hi, lo).iter().all(|s| (0.0..LURE).contains(s)));
        self.hangs = near.into_iter().filter(small).filter_map(|t| Some((t, length(sub(place(&t)?, tip))))).collect();
    }
    /// Gives it its speed as it leaves. Once.
    fn send(&mut self, base: usize, tip: V, ahead: V) {
        let Some(pool) = grab::Pool::objects(base).filter(|_| !self.gone) else { return };
        for (t, hung) in &self.hangs {
            let Some(at) = place(t).filter(|_| pool.alive(*t)) else { continue };
            let off = sub(at, tip);
            if length(off) > hung + LEAVES && dot(off, ahead) > 0.0 {
                let v = sent(self.swung, ahead);
                self.gone = true;
                let given = grab::set_velocity(base, t.at, v);
                vr::log_msg(&format!("vr: fishing: the lure leaves at {:.1} m/s for a swing of {:.1}, given={given}", length(v), length(self.swung)));
                return;
            }
        }
    }
}

/// Pulling the fish out and holding it up is a scene of the title's, with these tasks. It breaks off
/// at once if the title's own view is not there by then.
const SCENE: [u64; 2] = [13, 330];
/// The title's task for a thing in the hand that is ready for use, in first person.
const READY: u64 = 443;
/// A folded rod is 0.2 m long, unfolded it is 2.1 m.
const FOLDED: f32 = 1.0;
/// At the water the title unfolds the rod in the hand, but in first person only when it takes it out, and
/// not if it was put away unfolded before: to the title it still is then. Seen from behind it unfolds a
/// folded one at any time. So now and then it is asked that way, until it begins.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Unfolds {
    /// Since when it is ready in the hand.
    ready: Option<Instant>,
    /// Since when it is asked, or when it was last.
    asks: Option<Instant>,
}
impl Unfolds {
    /// Asked sooner after it is ready the title does nothing.
    const SETTLES: Duration = Duration::from_millis(350);
    /// At most so long at a stretch: it begins after 0.1 to 0.3 s.
    const ASKS: Duration = Duration::from_millis(300);
    /// It is out 0.5 to 0.7 s after that began. Away from the water it stays folded.
    const AGAIN: Duration = Duration::from_millis(1200);

    /// `folded`: the rod still is; `begun`: the title unfolds it; `ready`: it is ready in the hand, which it is
    /// not while being asked. Whether to ask now.
    fn step(&mut self, folded: bool, begun: bool, ready: bool, now: Instant) -> bool {
        let past = |at| now.saturating_duration_since(at);
        if !folded {
            *self = Self::default();
        }
        if !folded || begun {
            return false;
        }
        if self.asks.is_some_and(|at| past(at) < Self::ASKS) {
            return true;
        }
        if !ready {
            self.ready = None;
            return false;
        }
        let asks = past(*self.ready.get_or_insert(now)) >= Self::SETTLES && self.asks.is_none_or(|at| past(at) > Self::ASKS + Self::AGAIN);
        if asks {
            self.asks = Some(now);
        }
        asks
    }
}
/// It is over once neither was there for this long.
const OVER: Duration = Duration::from_millis(400);
/// It begins with the fish about 3 m from the player. From here on (m) the title has the view and the
/// rest of the line comes in by itself, unless the fish gets away this far again or it takes too long.
const NEAR: f32 = 5.5;
const AWAY: f32 = 11.0;
const LONG: Duration = Duration::from_millis(12000);
/// The line is gone once nothing was seen of the fish for this long.
const GONE: Duration = Duration::from_millis(700);
/// How far out a fish may be, how near to its own point it has the lure, and how far below the
/// player's it is at least (m).
const LINE: f32 = 70.0;
const MOUTH: f32 = 1.0;
const BELOW: f32 = 0.4;
/// How fast a thumb spins the stick, in turns a second, and how long it rests once the fish pulls.
const SPINS: f32 = 2.6;
const RESTS_MS: u64 = 400;

fn place(t: &grab::Thing) -> Option<V> {
    read::<[f32; 4]>(t.at + 0x70).map(world)
}

/// The fish on the line: of `animals` the one with something at its mouth, and what that is.
fn hooked(base: usize, feet: V, mut animals: Vec<grab::Thing>) -> Option<[grab::Thing; 2]> {
    animals.retain(|t| place(t).is_some_and(|p| p[2] < feet[2] - BELOW));
    let places: Vec<V> = animals.iter().filter_map(place).collect();
    let (pool, mut lures) = (grab::Pool::objects(base)?, Vec::new());
    if !places.is_empty() {
        pool.near(0..pool.slots, &places, MOUTH, &mut lures);
    }
    let far = |a: &grab::Thing, b: &grab::Thing| place(a).zip(place(b)).map_or(f32::INFINITY, |(a, b)| length(sub(a, b)));
    animals.iter().flat_map(|a| lures.iter().map(move |l| [*a, *l])).min_by(|a, b| far(&a[0], &a[1]).total_cmp(&far(&b[0], &b[1])))
}

/// The title has the view for the landing.
#[derive(Clone, Copy, Debug)]
struct Lands {
    since: Instant,
    /// When the fish was seen on the line last.
    seen: Instant,
    /// Where the title's stick is.
    turns: f32,
}
impl Lands {
    /// `far`: how far away the fish is, if it is on the line; `calm`: it does not pull; `went`: seconds
    /// since the last tick.
    fn step(was: Option<Self>, far: Option<f32>, calm: bool, went: f32, now: Instant) -> Option<Self> {
        match (was, far) {
            (Some(l), Some(d)) => (d < AWAY).then(|| Self { seen: now, turns: l.turns + if calm { went * SPINS } else { 0.0 }, ..l }),
            (Some(l), None) => (now.saturating_duration_since(l.seen) < GONE).then_some(l),
            (None, far) => far.is_some_and(|d| d < NEAR).then_some(Self { since: now, seen: now, turns: 0.0 }),
        }
    }
}

/// With a fish on the line the title offers to cut it (B), and nothing else has a button then.
fn fights() -> bool {
    (3..16).all(|n| larp_game::prompts::shown(n) == (n == 5))
}

pub(super) struct Fishing {
    /// Of that rod.
    rig: Option<(usize, u32, gunplay::Bones)>,
    /// The hand the title has it in.
    titles: usize,
    path: VecDeque<(Instant, V)>,
    cast: Cast,
    /// The player's trigger was held.
    trigger: bool,
    /// Since when a line is in the water, and when that was last seen.
    out: Option<(Instant, Instant)>,
    hooked: Option<Instant>,
    /// When a fish was on the line last.
    fought: Option<Instant>,
    /// How far to the right the rod leans as it is held without a fish.
    held: Option<f32>,
    crank: Option<Crank>,
    /// The right hand is at the knob, and where that is.
    pub(super) reaches: bool,
    knob: Option<V>,
    /// The fish on the line and the lure in its mouth, and when they were looked for.
    fish: Option<[grab::Thing; 2]>,
    looked: Option<Instant>,
    lands: Option<Lands>,
    /// When its scene was there last, and the last tick.
    scene: Option<Instant>,
    ticked: Option<Instant>,
    unfolds: Unfolds,
    lure: Lure,
}

impl Fishing {
    pub(super) const NONE: Self = Self { rig: None, titles: 1, path: VecDeque::new(), cast: Cast::Rests, trigger: false, out: None, hooked: None, fought: None, held: None, crank: None, reaches: false, knob: None, fish: None, looked: None, lands: None, scene: None, ticked: None, unfolds: Unfolds { ready: None, asks: None }, lure: Lure { swung: [0.0; 3], hangs: Vec::new(), gone: false } };

    /// Before [`Self::tick`], and in place of it while this is true: the title has the view to take the
    /// fish out of the water. `animals`: who is this near and no person.
    pub(super) fn catch(&mut self, base: usize, player: usize, feet: V, animals: impl FnOnce(f32) -> Vec<grab::Thing>, now: Instant) -> bool {
        let went = self.ticked.replace(now).map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32().min(0.1));
        let rod = arsenal::rod() && crate::firstperson::on() && !vr::in_vehicle();
        if (self.scene.is_some() || self.lands.is_some()) && SCENE.iter().any(|&n| people::does(base, player, n)) {
            (self.scene, self.lands, self.fish) = (Some(now), None, None);
        } else if self.scene.is_some_and(|at| now.saturating_duration_since(at) > OVER) {
            self.scene = None;
        }
        let mut far = None;
        if rod && self.scene.is_none() && fights() {
            let alive = |f: &[grab::Thing; 2]| {
                let pools = [grab::Pool::at(base + people::PEOPLE), grab::Pool::objects(base)];
                (0..2).all(|i| pools[i].as_ref().is_some_and(|p| p.alive(f[i]))) && place(&f[0]).zip(place(&f[1])).is_some_and(|(a, b)| length(sub(a, b)) < 2.0 * MOUTH)
            };
            self.fish = self.fish.filter(alive);
            if self.fish.is_none() && self.looked.is_none_or(|at| now.saturating_duration_since(at) > Duration::from_millis(500)) {
                self.looked = Some(now);
                self.fish = hooked(base, feet, animals(LINE));
                if let Some(at) = self.fish.and_then(|f| place(&f[0])) {
                    vr::log_msg(&format!("vr: fishing: a fish on the line, {:.1} m away", length(sub(at, feet))));
                }
            }
            far = self.fish.and_then(|f| place(&f[0])).map(|at| length(sub(at, feet)));
        } else if self.lands.is_none() {
            self.fish = None;
        }
        self.lands = Lands::step(self.lands, far, now_ms().saturating_sub(SHAKEN[1].load(Relaxed)) > RESTS_MS, went, now).filter(|_| self.scene.is_none());
        let lands = self.lands.filter(|l| now.saturating_duration_since(l.since) < LONG);
        if let Some(l) = lands.filter(|_| far.is_some() && vr::hand_fishing() != 0) {
            let (y, x) = (-TAU * l.turns).sin_cos();
            *GIVEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((Given { ready: true, stick: Some([x, y]), ..Given::default() }, now));
        }
        let has = lands.is_some() || self.scene.is_some();
        crate::firstperson::lend(has);
        let short = || self.rig.as_ref().and_then(|r| r.2.farthest(2)).is_some_and(|at| at[2] < FOLDED);
        let folded = rod && !has && vr::hand_fishing() != 0 && self.out.is_none() && short();
        let asked = self.unfolds.asks;
        if self.unfolds.step(folded, people::does(base, player, SCENE[1]), people::does(base, player, READY), now) {
            // SAFETY: after the title's tick, on its thread.
            unsafe { crate::firstperson::from_behind_for_a_move() };
        }
        if asked.is_none() && self.unfolds.asks.is_some() {
            vr::log_msg("vr: fishing: the rod is folded");
        } else if asked.is_some() && !folded {
            vr::log_msg(&format!("vr: fishing: the rod is out={} after {} ms", !short(), now.saturating_duration_since(asked.unwrap_or(now)).as_millis()));
        }
        has
    }

    /// After the title's tick, on its thread, of the title at `base`. `closed`: the right grip, which this may have; `view`: the
    /// camera; `feet`: the player's own point, for walking is no swing.
    pub(super) fn tick(&mut self, base: usize, closed: bool, view: Option<Matrix>, feet: V, now: Instant) {
        let rod = ROD.lock().unwrap_or_else(|e| e.into_inner()).filter(|r| vr::hand_fishing() != 0 && arsenal::rod() && !vr::in_vehicle() && now.saturating_duration_since(r.when) < FRESH);
        let rod = rod.filter(|r| read::<u32>(r.entity + 0x9c) == Some(r.handle));
        let Some((rod, [right, ahead, _])) = rod.zip(view.and_then(basis)) else {
            if self.knob.is_some() || !self.path.is_empty() {
                *GIVEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *KNOB.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *self = Self { rig: self.rig.take(), scene: self.scene, ticked: self.ticked, ..Self::NONE };
            }
            larp_game::prompts::on_the_crank(false);
            return;
        };
        if std::mem::replace(&mut self.titles, rod.titles) != rod.titles {
            self.out = self.out.map(|o| (now, o.1));
        }
        let axes = [0, 1, 2].map(|i| unit(xyz(rod.rows[i])).unwrap_or([0.0; 3]));
        let at = world(rod.rows[3]);
        let tip = add(at, scale(axes[2], TIP));
        if self.path.back().is_none_or(|last| rod.when > last.0) {
            self.path.push_back((rod.when, sub(tip, feet)));
            while self.path.len() > 30 {
                self.path.pop_front();
            }
        }
        let ahead = unit([ahead[0], ahead[1], 0.0]).unwrap_or([0.0; 3]);
        let moves = latest(&self.path);
        let speed = dot(moves, ahead);

        // With a line in the water the title offers to take it back (B); before that it does not.
        let offers = larp_game::prompts::shown;
        if offers(5) {
            if self.out.is_none() {
                // Not the swing: now and then the title lets no line out.
                outing::did(outing::Did::Casts);
            }
            self.out = Some((self.out.map_or(now, |o| o.0), now));
        } else if self.out.is_some_and(|o| now.saturating_duration_since(o.1) > Duration::from_millis(400) && (offers(12) || self.crank.is_none())) {
            self.out = None;
        }
        larp_game::prompts::on_the_crank(self.out.is_some());
        CASTS.store(if self.out.is_none() && rod.side == 0 { now_ms() } else { 0 }, Relaxed);
        let ready = vr::playing_state().left_trigger > if self.trigger { 0.2 } else { 0.4 };
        let fresh = !std::mem::replace(&mut self.trigger, ready) && ready;
        #[cfg(feature = "lab")]
        {
            static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let mask = (3..16u8).filter(|&n| offers(n)).fold(u32::from(ready), |m, n| m | 1 << n);
            if LAST.swap(mask, Relaxed) != mask {
                vr::log_msg(&format!("vr: lab: fishing: ready={ready} prompts={:?} side={}", (3..16u8).filter(|&n| offers(n)).collect::<Vec<_>>(), rod.titles));
            }
        }
        let fights = self.out.is_some() && fights();
        let mut given = Given { ready, ..Given::default() };
        if let Some((since, _)) = self.out {
            self.cast = Cast::Rests;
            let again = self.hooked.is_none_or(|h| now.saturating_duration_since(h) > AGAIN);
            let [began, felt] = [0, 1].map(|i| SHAKEN[i].load(Relaxed));
            let fish = !fights && has_hook(began, felt, now_ms());
            if speed < -JERK && again && now.saturating_duration_since(since) > SETTLES && fish {
                vr::log_msg(&format!("vr: fishing: a jerk at {speed:.1} m/s"));
                vr::pulse(rod.side, 0.5, 40);
                self.hooked = Some(now);
            }
            given.pulls = self.hooked.is_some_and(|h| now.saturating_duration_since(h) < HOOKS);
            // The title wants it held before the pull, also when the hand has left the crank for that.
            given.ready |= given.pulls || fish && felt != 0 || rod.titles == 1 && now.saturating_duration_since(since) < CHANGES;
        } else {
            self.hooked = None;
            let was = self.cast;
            [given.ready, given.pulls] = self.cast.step([ready, fresh], [speed, length(moves)], offers(12), now);
            let end = self.rig.as_ref().and_then(|r| r.2.farthest(2)).map(|t| (0..3).fold(at, |p, i| add(p, scale(axes[i], t[i]))));
            if let Some(end) = end {
                match self.cast {
                    Cast::Held { .. } => {
                        if !matches!(was, Cast::Held { .. }) {
                            self.lure = Lure::default();
                        }
                    }
                    Cast::Flies { .. } => {
                        if self.lure.hangs.is_empty() && !matches!(was, Cast::Flies { .. }) {
                            self.lure.find(base, rod.entity, end);
                        }
                        self.lure.send(base, end, ahead);
                    }
                    _ => {}
                }
            }
            if !self.lure.gone && speed > dot(self.lure.swung, ahead) {
                self.lure.swung = moves;
            }
            match (was, self.cast) {
                (Cast::Held { .. }, Cast::Held { .. }) => {}
                (_, Cast::Held { .. }) => vr::pulse(rod.side, 0.25, 30),
                (Cast::Held { since, .. }, Cast::Flies { .. }) => {
                    vr::pulse(rod.side, 0.6, 60);
                    vr::log_msg(&format!("vr: fishing: cast at {speed:.1} m/s after {} ms, trigger held={ready}", now.saturating_duration_since(since).as_millis()));
                }
                (Cast::Held { since, .. }, _) => vr::log_msg(&format!("vr: fishing: let go of without a swing after {} ms", now.saturating_duration_since(since).as_millis())),
                (Cast::Flies { from, .. }, Cast::Flies { from: again, .. }) if from != again => vr::log_msg("vr: fishing: the title lets no line out, pulled once more"),
                (Cast::Flies { .. }, Cast::Rests) => vr::log_msg("vr: fishing: no line went out"),
                _ => {}
            }
        }
        if fights {
            self.fought = Some(now);
        } else if offers(9) {
            self.fought = None;
        }
        given.ready |= self.fought.is_some_and(|at| now.saturating_duration_since(at) < LANDS);
        self.turn(&rod, axes, at, closed, if self.fought.is_some() { GEAR } else { 1.0 }, now);
        given.ready |= self.crank.is_some();
        given.stick = self.crank.map(|c| [c.stick.cos(), c.stick.sin()]);
        let right = unit([right[0], right[1], 0.0]).unwrap_or([0.0; 3]);
        let aside = dot(axes[2], right);
        if self.out.is_none() || rod.side == 1 {
            self.held = None;
        } else if !fights {
            self.held = Some(self.held.map_or(aside, |h| h + (aside - h) * HELD));
        }
        if fights {
            let leans = pulls_to(aside - self.held.unwrap_or(aside));
            given.leans = Some(leans);
            #[cfg(feature = "lab")]
            {
                static SAID: AtomicU64 = AtomicU64::new(0);
                if now_ms().saturating_sub(SAID.load(Relaxed)) > 250 {
                    SAID.store(now_ms(), Relaxed);
                    let tip = self.rig.as_ref().and_then(|r| r.2.farthest(2)).map(|t| dot((0..3).fold([0.0; 3], |p, i| add(p, scale(axes[i], t[i]))), right) - t[2] * aside);
                    vr::log_msg(&format!("vr: lab: fishing: fights, rod leans {leans:.2}, tip bends {tip:.2?} to the right"));
                }
            }
        }
        *GIVEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((given, now));
    }

    /// Where the crank waits for a hand, and whether one is there.
    pub(super) fn mark(&self) -> Option<(V, bool)> {
        self.knob.filter(|_| self.crank.is_none()).map(|at| (at, self.reaches))
    }

    /// The right hand at the crank.
    fn turn(&mut self, rod: &Rod, axes: [V; 3], at: V, closed: bool, gear: f32, now: Instant) {
        if self.rig.as_ref().is_none_or(|r| (r.0, r.1) != (rod.entity, rod.handle)) {
            self.rig = gunplay::Bones::of(rod.entity, &BONES).map(|bones| (rod.entity, rod.handle, bones));
        }
        let bones = self.rig.as_ref().and_then(|r| Some((r.2.place(0)?, r.2.place(1)?)));
        let palm = PALM.lock().unwrap_or_else(|e| e.into_inner()).filter(|p| p.1.elapsed() < FRESH).map(|p| p.0);
        let close = bones.zip(palm).is_some_and(|((_, knob), palm)| length(sub(axes.map(|a| dot(a, sub(palm, at))), knob)) < REACH);
        if close || self.out.is_some() || matches!(self.cast, Cast::Flies { .. }) {
            CRANKS.store(now_ms(), Relaxed);
        }
        let Some(((middle, knob), palm)) = bones.zip(palm).filter(|_| self.out.is_some() && rod.titles == 0) else {
            (self.crank, self.reaches, self.knob) = (None, false, None);
            GEARED_ON.store(0, Relaxed);
            *KNOB.lock().unwrap_or_else(|e| e.into_inner()) = None;
            return;
        };
        let hand = axes.map(|a| dot(a, sub(palm, at)));
        let far = length(sub(hand, knob));
        let was = self.reaches;
        self.reaches = self.crank.is_some() || far < if was { REACH * 1.25 } else { REACH };
        if self.reaches && !was {
            vr::pulse(1, 0.3, 40);
        }
        let (angle, there) = (round(sub(hand, middle)), round(sub(knob, middle)).unwrap_or(0.0));
        // Out to the side of the crank counts as away from it, not how far round it is.
        let side = (hand[1] - knob[1]).abs().max((hand[0] - middle[0]).hypot(hand[2] - middle[2]) - 0.07);
        self.crank = match self.crank.take() {
            Some(mut c) if closed && side < SLIPS => {
                c.turn(angle, there, gear);
                if c.went.abs() > TAU {
                    c.went = 0.0;
                    outing::did(outing::Did::Reels);
                }
                Some(c)
            }
            None if closed && self.reaches => {
                vr::pulse(1, 0.6, 40);
                Some(Crank { hand: angle.unwrap_or(there), stick: 0.0, went: 0.0, shown: None })
            }
            _ => None,
        };
        let shown = self.crank.and_then(|c| c.shown);
        let knob = shown.map_or(knob, |a| {
            let far = (knob[0] - middle[0]).hypot(knob[2] - middle[2]);
            [middle[0] + far * a.sin(), knob[1], middle[2] + far * a.cos()]
        });
        let geared = shown.zip(self.rig.as_ref()).map(|(a, r)| (r.0, r.2.clone(), a, now));
        GEARED_ON.store(geared.as_ref().map_or(0, |g| g.1.skeleton), Relaxed);
        *GEARED.lock().unwrap_or_else(|e| e.into_inner()) = geared;
        self.knob = Some((0..3).fold(at, |p, i| add(p, scale(axes[i], knob[i]))));
        *KNOB.lock().unwrap_or_else(|e| e.into_inner()) = self.crank.map(|_| (knob, now));
    }
}

/// How fast and which way it goes now, over the last 40 ms and more.
fn latest(path: &VecDeque<(Instant, V)>) -> V {
    let Some(last) = path.back() else { return [0.0; 3] };
    let before = path.iter().rev().find(|s| last.0.saturating_duration_since(s.0) >= Duration::from_millis(40));
    let v = before.map(|b| scale(sub(last.1, b.1), 1.0 / last.0.saturating_duration_since(b.0).as_secs_f32()));
    v.filter(|v| length(*v) < 40.0).unwrap_or([0.0; 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_has_the_view_once_the_fish_is_near() {
        let t0 = Instant::now();
        let at = |ms| t0 + Duration::from_millis(ms);
        let step = |was, far, ms| Lands::step(was, far, true, 0.1, at(ms));
        assert!(step(None, Some(20.0), 0).is_none() && step(None, None, 0).is_none());
        let near = step(None, Some(5.0), 0);
        assert!(near.is_some());
        // It pulls and gets a bit farther away, and the prompts blink.
        let pulls = Lands::step(near, Some(8.0), false, 0.1, at(100));
        assert_eq!(pulls.map(|l| l.turns), Some(0.0));
        let blinks = step(pulls, None, 500);
        assert!(blinks.is_some());
        assert!(step(blinks, Some(7.0), 600).is_some_and(|l| l.turns > 0.2 && l.since == t0));
        // The line is gone, or the fish is.
        assert!(step(blinks, None, 900).is_none() && step(blinks, Some(12.0), 600).is_none());
    }

    #[test]
    fn a_folded_rod_is_asked_for_now_and_then() {
        let t0 = Instant::now();
        let mut s = Unfolds::default();
        // A while after it is ready, and then also while it is not, which it is not while being asked.
        let mut asked = false;
        let asks: Vec<usize> = (0..40)
            .filter(|&i| {
                asked = s.step(true, false, i >= 2 && !asked, t0 + Duration::from_millis(i as u64 * 100));
                asked
            })
            .collect();
        assert_eq!(asks, [6, 7, 8, 22, 23, 24, 38, 39]);
        assert!(!s.step(true, true, false, t0 + Duration::from_millis(3990)), "the title has begun");
        assert!(!s.step(false, false, true, t0 + Duration::from_millis(4000)) && s == Unfolds::default());
    }

    #[test]
    fn a_leaning_rod_pulls_the_fish() {
        assert_eq!((pulls_to(0.08), pulls_to(-0.08)), (0.0, 0.0), "about as it was held it pulls nowhere");
        assert_eq!((pulls_to(0.7), pulls_to(-0.7)), (1.0, -1.0));
        assert!((-0.6..-0.4).contains(&pulls_to(-0.22)));
    }

    #[test]
    fn a_nibble_is_no_bite() {
        // As the title shook the pad: a nibble, and 600 ms later the fish itself.
        let strong = [1000, 1033, 1600, 1634, 1665, 1700, 1731, 1899, 1934, 2300, 2700];
        let (mut began, mut felt) = (0, 0);
        let mut bites = Vec::new();
        for at in strong {
            if at - felt > GAP_MS {
                began = at;
            }
            felt = at;
            bites.push(has_hook(began, felt, at + 10));
        }
        assert_eq!(bites, [false, false, false, false, false, false, true, true, true, false, false]);
        assert!(has_hook(1600, 1899, 2300) && !has_hook(1600, 1899, 2500), "a hand is a little late");
        assert!(has_hook(0, 0, 5000), "without any shaking every jerk counts");
    }

    /// What the title gets each 20 ms of a player's trigger and the speed of the rod's tip.
    fn casts(hand: impl Fn(u64) -> (bool, f32), waits: impl Fn(u64) -> bool, until: u64) -> Vec<(u64, [bool; 2])> {
        let (t0, mut c, mut was) = (Instant::now(), Cast::Rests, false);
        let mut all: Vec<(u64, [bool; 2])> = Vec::new();
        for ms in (0..until).step_by(20) {
            let (trigger, speed) = hand(ms);
            let given = c.step([trigger, trigger && !was], [speed, speed.abs()], waits(ms), t0 + Duration::from_millis(ms));
            was = trigger;
            if all.last().is_none_or(|l| l.1 != given) {
                all.push((ms, given));
            }
        }
        all
    }

    #[test]
    fn a_swing_casts_whenever_the_trigger_is_let_go_of() {
        // Back until 900 ms, then forward for 200 ms.
        let swing = |ms: u64| if (900..1100).contains(&ms) { 2.0 } else if ms < 700 { -1.5 } else { 0.0 };
        let ends = |let_go: u64| casts(|ms| (ms < let_go, swing(ms)), |_| false, 5600);
        // In the middle of it, a little early, late, and with it.
        for let_go in [1000, 800, 1300, 1100] {
            let all = ends(let_go);
            assert_eq!([all[0], all[1]], [(0, [true, false]), (20, [true; 2])], "{let_go}");
            assert!(all[2].1 == [true, false] && (900..=1320).contains(&all[2].0), "the left trigger stays: {let_go} {all:?}");
            assert!(all[3].1 == [false; 2] && all[3].0 > 4800 && all.len() == 4, "{let_go} {all:?}");
        }
        // Never, and long before it.
        let fast = casts(|ms| (true, if ms == 900 { 3.0 } else { 0.0 }), |_| false, 2000);
        assert_eq!(fast, [(0, [true, false]), (900, [true, true]), (1100, [true, false])]);
        let none = ends(500);
        assert_eq!(none[2..], [(820, [false, true]), (980, [false; 2])], "the left one goes first: {none:?}");
        // A rod that is held still was never drawn back.
        assert_eq!(casts(|ms| (ms < 500, 0.3), |_| false, 2000), [(0, [true, false]), (820, [false; 2])]);
    }

    #[test]
    fn a_hasty_swing_is_held_long_enough_for_the_title() {
        let all = casts(|ms| (ms < 200, if ms > 100 && ms < 260 { 3.0 } else { 0.0 }), |_| false, 2000);
        assert_eq!(all, [(0, [true, false]), (120, [true, true]), (320, [true, false])]);
        // And where the title does not hear it, once more.
        let all = casts(|ms| (ms < 200, if ms > 100 && ms < 260 { 3.0 } else { 0.0 }), |ms| ms < 1500, 2000);
        assert_eq!(all[3..], [(980, [true, true]), (1180, [true, false])], "{all:?}");
    }

    #[test]
    fn the_lure_flies_as_fast_as_the_swing_was() {
        let ahead = [0.6, 0.8, 0.0];
        let go = |v: V| { let s = sent(v, ahead); (length(s), dot(s, ahead) / s[0].hypot(s[1]), s[2] / length(s)) };
        let (weak, usual, strong) = (go(scale(ahead, 2.6)), go(add(scale(ahead, 7.0), [0.0, 0.0, -4.0])), go(scale(ahead, 30.0)));
        assert!((weak.0 - 11.0).abs() < 0.5 && (17.0..21.0).contains(&usual.0) && (strong.0 - 27.0).abs() < 1e-3, "{weak:?} {usual:?} {strong:?}");
        assert!([weak, usual, strong].iter().all(|s| s.1 > 0.999 && (s.2 - UP).abs() < 1e-4));
        // To the side as the rod went, but never behind the player.
        let aside = sent([8.0, 2.0, 0.0], [0.0, 1.0, 0.0]);
        assert!(aside[0] > 0.0 && aside[1] > 0.7 * aside[0].hypot(aside[1]), "{aside:?}");
        assert!(sent([0.0; 3], ahead).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn the_rod_is_in_the_left_hand() {
        let body: Matrix = [[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [10.0, 20.0, 3.0, 0.0]];
        let wrist = ([-0.2, 0.4, 0.1], turn_about([1.0, 0.0, 0.0], 30.0f32));
        let title: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [11.0, 20.0, 3.5, 0.0]];
        let new = in_the_left(&title, wrist, body).unwrap();
        let pose = grab::Pose::new(body, wrist.0, wrist.1).unwrap();
        for i in 0..3 {
            assert!(length(sub(pose.back(xyz(new[i])), SITS[i])) < 1e-4);
        }
        assert!(length(sub(pose.back(sub(world(new[3]), pose.origin)), SITS[3])) < 1e-3, "{new:?}");
        // No mirror image.
        let [x, y, z] = [0, 1, 2].map(|i| SITS[i]);
        assert!((dot(x, [y[1] * z[2] - y[2] * z[1], y[2] * z[0] - y[0] * z[2], y[0] * z[1] - y[1] * z[0]]) - 1.0).abs() < 0.02);
    }

    /// The title's crank goes as far as the stick, the other way round, a little late.
    fn cranked(hand: impl Fn(f32) -> f32, began: f32) -> f32 {
        let mut c = Crank { hand: hand(0.0), stick: 0.0, went: 0.0, shown: None };
        let (mut knob, mut seen, mut off) = (began, VecDeque::from([0.0f32; 3]), 0.0f32);
        for i in 1..240 {
            let angle = hand(i as f32 / 60.0);
            c.turn(Some(wrapped(angle)), wrapped(knob), 1.0);
            seen.push_back(c.stick);
            let last = seen.pop_front().unwrap();
            knob -= wrapped(seen[0] - last);
            if i > 120 {
                off = off.max(wrapped(angle - knob).abs());
            }
        }
        off
    }

    #[test]
    fn the_knob_stays_in_the_hand() {
        for speed in [0.0, 1.5, 6.0, -6.0, 10.0] {
            let off = cranked(|t| speed * t, 0.4);
            assert!(off < 0.45, "{speed} rad/s: {off}");
        }
        assert!(cranked(|t| (3.0 * t).sin() * 2.0, 0.0) < 0.45);
    }

    #[test]
    fn a_fish_is_reeled_in_faster_than_the_hand_turns() {
        let mut c = Crank { hand: 0.0, stick: 0.0, went: 0.0, shown: None };
        let (mut stick, mut last) = (0.0, 0.0);
        for i in 1..=90 {
            // The title's own knob is anywhere.
            c.turn(Some(wrapped(0.14 * i as f32)), wrapped(i as f32), GEAR);
            stick += wrapped(c.stick - last);
            last = c.stick;
        }
        assert!((stick + 0.14 * 90.0 * GEAR).abs() < 0.01, "{stick}");
        assert!(wrapped(c.shown.unwrap() - 0.14 * 90.0).abs() < 0.02, "the knob shown is in the hand");
        c.turn(Some(wrapped(0.14 * 91.0)), 0.0, 1.0);
        assert!(c.shown.is_none());
        // And the bones turn the way the angles count.
        let at = qrot(turn_about([0.0, 1.0, 0.0], 40.0f32), [0.05, -0.08, -0.06]);
        let by = wrapped(round(at).unwrap() - round([0.05, -0.08, -0.06]).unwrap());
        assert!((by.to_degrees() - 40.0).abs() < 0.1, "{by}");
    }

    #[test]
    fn angles_go_the_way_the_bones_turn() {
        // The title's own poses of the crank: its turn about the second axis, and where the knob is.
        let middle = [0.104, 0.0, -0.020];
        let angle = |q: [f32; 2], knob: V| (wrapped(2.0 * q[0].atan2(q[1])), round(sub(knob, middle)).unwrap());
        let (a, b) = (angle([0.95, 0.31], [0.140, -0.081, -0.079]), angle([0.74, 0.67], [0.172, -0.081, -0.032]));
        assert!((wrapped(a.0 - b.0) - wrapped(a.1 - b.1)).abs() < 0.08, "{a:?} {b:?}");
        assert!(round([0.005, 0.3, 0.005]).is_none());
    }
}
