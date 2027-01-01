//! Fists that hit (LarpCity VR, `hand_fists`). With nothing in the hands a fist hurts who it meets,
//! where it meets them, as much as it is fast. So does a blade or a club in the right hand
//! (`hand_blades`). The title takes the blow as damage done by the
//! player: it plays what they do about it, and whoever sees it knows who it was. Fists held up
//! before the face catch blows.
//!
//! The commands that hurt somebody and that tell their health are from VIPER (GPL-3.0-or-later).
use super::people::{Body, PARTS};
use super::*;
use std::collections::VecDeque;

/// Somebody, how much (health), the bone (-1: any), who did it, a switch, and with what.
const HURT: (u64, usize) = (0x29C0_E72B_968E_A831, 0x04BD_88B0);
const HEALTH: (u64, usize) = (0x158C_3F08_7DC9_7878, 0x03C0_9F50);
const UNARMED: u32 = 0xA271_9263;
const MOST_HEALTH: (u64, usize) = (0x17CD_B10C_B8FF_5BE9, 0x04BC_D2C0);
/// Lays somebody out: 1 knocked out. Fists do that, once no more than this share of their health is
/// left. The damage alone would kill: the title lets them die from about a quarter on.
const LAY_OUT: ([u8; 8], usize) = ([0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec], 0x01FC_7960);
const LEFT: f32 = 0.4;

/// A fist this fast hurts a little, one this fast as much as fists do (m/s), and how much both are.
const LEAST: f32 = 1.9;
const FULL: f32 = 6.0;
const HURTS: [f32; 2] = [5.0, 30.0];
/// Of that a head takes more, a limb less.
const HEAD: f32 = 1.5;
const ON_LIMB: f32 = 0.5;
/// The trigger of a hand this far down makes a fist.
const CLOSED: f32 = 0.35;
/// A blade or a club this fast hurts a little, one this fast as much as it can (m/s, where it meets
/// them), and how much both are.
const SWUNG: [f32; 2] = [2.4, 9.0];
const CUTS: [f32; 2] = [25.0, 100.0];
const BEATS: [f32; 2] = [12.0, 65.0];
/// The one of the title's hand weapons that cuts: the knife.
const BLADES: [u32; 1] = [0x6B99_2EEE];
/// The parts of it that hit, from its end in the hand on.
const BLADE: [f32; 4] = [0.45, 0.63, 0.82, 1.0];
/// How big a fist is, and how far the head goes on above its joint (m).
const FIST: f32 = 0.05;
const SKULL: f32 = 0.13;
/// The same fist hits again once it was off them this long, and no sooner than this.
const OFF: Duration = Duration::from_millis(60);
const AGAIN: Duration = Duration::from_millis(220);
const SHOVES: Duration = Duration::from_millis(700);
/// A blow also pushes them: with this much at least, and with that for each m/s (N s). An open hand
/// this fast (m/s) only does that.
const PUSHES: [f32; 2] = [20.0, 14.0];
const SHOVE: f32 = 1.6;
/// For this long after a blow, given or taken, it is a fight: the hands need not be closed for the
/// next one, and with somebody before them the fists before the face are the title's own block, too.
/// Elsewhere its button jumps.
const FIGHT: Duration = Duration::from_secs(8);
const BLOCK_MS: u64 = 120;
/// The way of a fist is looked at in steps of this (m), at most so many.
const STEP: f32 = 0.03;
const STEPS: usize = 12;

/// Whether the hands themselves hit. The title's own punch is for the X button then.
pub fn on() -> bool {
    vr::hand_fists() != 0 && vr::unarmed_fist_mode()
}

/// Whether there is a blade or a club in the hand that hits for itself.
pub(super) fn swings() -> bool {
    vr::hand_blades() != 0 && vr::melee_in_hand()
}

/// What a hand hits with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum With {
    Palm,
    Fist,
    /// Which of the title's weapons.
    Club(u32),
    Blade(u32),
}
impl With {
    /// How thick it is (m), how fast it hurts a little and as much as it can (m/s), and how much
    /// both are.
    fn does(self) -> (f32, [f32; 2], [f32; 2]) {
        match self {
            With::Palm | With::Fist => (FIST, [LEAST, FULL], HURTS),
            With::Club(_) => (0.03, SWUNG, BEATS),
            With::Blade(_) => (0.015, SWUNG, CUTS),
        }
    }
    fn weapon(self) -> u32 {
        match self {
            With::Palm | With::Fist => UNARMED,
            With::Club(weapon) | With::Blade(weapon) => weapon,
        }
    }
}

/// What is swung, in the world: its end in the hand and its tip.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    ends: [V; 2],
    with: With,
}
/// The one in the right hand. It is as long as the longest side of its box.
pub(super) fn edge(frame: &Frame) -> Option<Edge> {
    let c = (*HOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|c| swings() && c.still(frame.player))?;
    let (weapon, right) = (gunplay::melee(c.handle)?, frame.targets[1]?);
    let (_, lo, hi) = grab::model_of(c.entity)?;
    let [near, tip] = ends(lo, hi, &c.hold)?;
    let axes = basis(frame.body)?;
    let out = |v: V| {
        let v = add(right.wrist, qrot(right.rotation, v));
        add(world(frame.body[3]), std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * v[k]).sum()))
    };
    Some(Edge { ends: [out(near), out(tip)], with: if BLADES.contains(&weapon) { With::Blade(weapon) } else { With::Club(weapon) } })
}
/// The ends of a weapon with this box, seen from the wrist: first the one the hand has.
fn ends(lo: V, hi: V, hold: &Hold) -> Option<[V; 2]> {
    let size = sub(hi, lo);
    let long = (0..3).max_by(|&a, &b| size[a].total_cmp(&size[b])).filter(|&i| (0.08..2.5).contains(&size[i]))?;
    let mut ends = [lo[long], hi[long]].map(|v| {
        let mut p = scale(add(lo, hi), 0.5);
        p[long] = v;
        add(hold.origin, qrot(hold.turn, scale(p, hold.size)))
    });
    let far = |p: V| length(sub(p, hold.grip));
    if far(ends[0]) > far(ends[1]) {
        ends.swap(0, 1);
    }
    Some(ends)
}

/// Fists before the face, seen from the eyes (m): how far to the side, ahead and up they may be.
const SIDE: f32 = 0.36;
const AHEAD: [f32; 2] = [0.04, 0.55];
const UP: [f32; 2] = [-0.40, 0.20];
/// They are up after this long, and down after this.
const RAISED: Duration = Duration::from_millis(80);
const LOWERED: Duration = Duration::from_millis(200);
/// What goes through them of a blow, a kick or a club, one of the title's kinds of damage.
const THROUGH: f32 = 0.2;
const MELEE: usize = 2;
/// What a person takes of each kind: set for one kind, and the part of a person that has them, by
/// their number, with where they lie (all from VIPER).
const TAKES: ([u8; 8], usize) = ([0x56, 0x48, 0x83, 0xec, 0x30, 0xc5, 0xf8, 0x29], 0x04BE_3640);
const PART_OF: ([u8; 8], usize) = ([0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d], 0x04ED_A820);
const BLOCK: usize = 0x110;
const FIRST: usize = 0xE4;

/// Both fists before the face.
fn covered(eye: &Matrix, palms: [Option<V>; 2]) -> bool {
    palms.iter().all(|p| {
        let Some(p) = p else { return false };
        let p = sub(*p, world(eye[3]));
        let [side, ahead, up] = [0, 1, 2].map(|i| dot(xyz(eye[i]), p));
        side.abs() <= SIDE && (AHEAD[0]..=AHEAD[1]).contains(&ahead) && (UP[0]..=UP[1]).contains(&up)
    })
}

/// The player's share of a kind of damage.
pub(super) fn share_of(base: usize, player: usize, kind: usize) -> Option<f32> {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    if !*KNOWN.get_or_init(|| [TAKES, PART_OF].iter().all(|(bytes, rva)| read::<[u8; 8]>(base + rva) == Some(*bytes))) {
        return None;
    }
    // SAFETY: on the title's own thread with a live player, and the function was checked.
    let part = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + PART_OF.1) }(read::<u32>(player + 0x9c)?);
    // Who has none takes everything.
    let some = |p: &usize| *p >= 65536;
    Some(Some(part).filter(some).and_then(|p| read::<usize>(p + BLOCK)).filter(some).and_then(|b| read::<f32>(b + FIRST + 12 * kind)).unwrap_or(1.0))
}

/// What the player takes of a blow. Gives what it was.
fn takes(base: usize, player: usize, much: impl FnOnce(f32) -> f32) -> Option<f32> {
    let was = share_of(base, player, MELEE)?;
    // SAFETY: on the title's own thread with a live player, and the function was checked just now.
    let set: extern "system" fn(usize, i32, f32) = unsafe { std::mem::transmute(base + TAKES.1) };
    set(player, MELEE as i32, much(was));
    Some(was)
}

/// Arms held up against blows.
struct Guard {
    /// Since when they are where they should be, and when they last were.
    since: Option<Instant>,
    seen: Option<Instant>,
    /// Up: who for, and what they took before.
    up: Option<(usize, f32)>,
}
impl Guard {
    const NONE: Self = Self { since: None, seen: None, up: None };

    fn wants(&mut self, there: bool, now: Instant) -> bool {
        if there {
            self.seen = Some(now);
        } else if self.seen.is_none_or(|at| now.saturating_duration_since(at) > LOWERED) {
            self.since = None;
            return false;
        }
        now.saturating_duration_since(*self.since.get_or_insert(now)) >= RAISED
    }

    /// Whether they have just come up.
    fn step(&mut self, base: usize, player: usize, there: bool, now: Instant) -> bool {
        let up = self.wants(there, now);
        match self.up {
            None if up => {
                self.up = takes(base, player, |was| was * THROUGH).map(|was| (player, was));
                self.up.is_some()
            }
            Some((who, was)) if !up || who != player => {
                if who == player {
                    takes(base, player, |_| was);
                }
                self.up = None;
                false
            }
            _ => false,
        }
    }
}

static GUARDS: AtomicU64 = AtomicU64::new(0);
/// Whether the fists are up before the face.
pub fn guards() -> bool {
    let at = GUARDS.load(Acquire);
    at != 0 && super::now_ms().saturating_sub(at) < 300
}

/// Where a fist met somebody, how fast, and what it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Blow {
    pub who: grab::Thing,
    /// One of [`PARTS`].
    pub part: usize,
    pub at: V,
    pub way: V,
    pub hurts: i32,
    pub with: With,
    /// They lie there already.
    pub lies: bool,
}

/// What something this fast does to that part.
fn strength(speed: f32, part: usize, with: With) -> Option<i32> {
    let (_, [least, full], hurts) = with.does();
    let t = ((speed - least) / (full - least)).min(1.0);
    let place = match part {
        1 => HEAD,
        0 => 1.0,
        _ => ON_LIMB,
    };
    (t >= 0.0).then(|| ((hurts[0] + (hurts[1] - hurts[0]) * t) * place).round() as i32)
}

/// The part of `body` something this thick at `p` is in.
fn touched(body: &Body, p: V, big: f32) -> Option<usize> {
    let far = |k: usize| {
        let (a, b, thick) = PARTS[k];
        let (a, mut b) = (body.joints[a]?, body.joints[b]?);
        if k == 1 {
            b = add(b, scale(unit(sub(b, a))?, SKULL));
        }
        Some(distance(p, a, b) - thick - big)
    };
    // The head first: its neck goes down into the body.
    [1, 0].into_iter().chain(2..PARTS.len()).find(|&k| far(k).is_some_and(|d| d <= 0.0))
}

/// One hand, or a part of what is swung. Its places count from the player's own point: walking into
/// somebody is no blow.
struct Fist {
    path: VecDeque<(Instant, V)>,
    /// When it was last on somebody, and when it last hit.
    on: Option<Instant>,
    hit: Option<Instant>,
}
impl Fist {
    const NONE: Self = Self { path: VecDeque::new(), on: None, hit: None };

    /// `palm`: where it is, if it can hit. Gives where it met whom.
    fn step(&mut self, palm: Option<V>, feet: V, around: &[Body], with: With, now: Instant) -> Option<Blow> {
        let Some(palm) = palm else {
            self.path.clear();
            return None;
        };
        let here = sub(palm, feet);
        let from = self.path.back().map(|p| p.1);
        // Further than an arm goes in one tick: it was lost and found.
        if from.is_some_and(|f| length(sub(here, f)) > 0.5) {
            self.path.clear();
        }
        self.path.push_back((now, here));
        while self.path.len() > 12 {
            self.path.pop_front();
        }
        let before = self.path.iter().rev().find(|p| now.saturating_duration_since(p.0) >= Duration::from_millis(28))?;
        let way = scale(sub(here, before.1), 1.0 / now.saturating_duration_since(before.0).as_secs_f32().max(0.001));
        let from = from.unwrap_or(here);
        let steps = ((length(sub(here, from)) / STEP).ceil() as usize).clamp(1, STEPS);
        let met = (1..=steps).find_map(|i| {
            let p = add(feet, add(from, scale(sub(here, from), i as f32 / steps as f32)));
            around.iter().filter(|b| b.apart()).find_map(|b| Some((b, touched(b, p, with.does().0)?, p)))
        });
        let was_on = self.on.is_some_and(|at| now.saturating_duration_since(at) < OFF);
        let (body, part, at) = met?;
        self.on = Some(now);
        // An open hand may lie on them first and push then.
        let (rests, soon) = if with == With::Palm { (false, SHOVES) } else { (was_on, AGAIN) };
        if rests || self.hit.is_some_and(|at| now.saturating_duration_since(at) < soon) {
            return None;
        }
        // Away from them is no blow.
        let middle = body.joints[PARTS[part].0]?;
        let speed = length(way);
        let hurts = if with == With::Palm { (speed >= SHOVE && part == 0).then_some(0) } else { strength(speed, part, with) };
        let hurts = hurts.filter(|_| dot(way, sub(middle, sub(at, scale(way, 0.03)))) > 0.0)?;
        self.hit = Some(now);
        Some(Blow { who: body.who, part, at, way, hurts, with, lies: body.lies() })
    }
}

/// What is swung in the right hand. One swing is one blow, whichever part of it meets them.
struct Swung([Fist; BLADE.len()]);
impl Swung {
    const NONE: Self = Self([const { Fist::NONE }; BLADE.len()]);

    fn step(&mut self, edge: Option<Edge>, feet: V, around: &[Body], now: Instant) -> Option<Blow> {
        let Some(Edge { ends: [near, tip], with }) = edge else {
            self.0.iter_mut().for_each(|part| part.path.clear());
            return None;
        };
        // From the tip on: that is what one strikes with.
        let blow = self.0.iter_mut().zip(BLADE).rev()
            .filter_map(|(part, at)| part.step(Some(add(near, scale(sub(tip, near), at))), feet, around, with, now))
            .reduce(|a, b| if b.hurts > a.hurts { b } else { a })?;
        self.0.iter_mut().for_each(|part| (part.hit, part.on) = (Some(now), Some(now)));
        Some(blow)
    }
}

pub(super) struct Fists {
    hands: [Fist; 2],
    swung: Swung,
    last: Option<Instant>,
    guard: Guard,
    /// The player's own health.
    health: i32,
    #[cfg(feature = "lab")]
    trace: [Option<V>; 2],
}
impl Fists {
    pub(super) const NONE: Self = Self {
        hands: [Fist::NONE; 2],
        swung: Swung::NONE,
        last: None,
        guard: Guard::NONE,
        health: 0,
        #[cfg(feature = "lab")]
        trace: [None; 2],
    };

    /// Blows were given a moment ago.
    pub(super) fn fights(&self, now: Instant) -> bool {
        self.last.is_some_and(|at| now.saturating_duration_since(at) < FIGHT)
    }

    /// The hands are for something else.
    pub(super) fn rest(&mut self, base: usize, player: usize, now: Instant) {
        self.guard.step(base, player, false, now);
        self.hands.iter_mut().chain(&mut self.swung.0).for_each(|h| h.path.clear());
    }

    /// `palms`: the hands with nothing in them; `edge`: what the right one swings; `eye`: the
    /// camera. Gives what each hand feels.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn step(&mut self, base: usize, player: usize, feet: V, palms: [Option<V>; 2], edge: Option<Edge>, eye: &Matrix, around: &[Body], now: Instant) -> [Option<(f32, u64)>; 2] {
        let mut felt = [None; 2];
        if self.guard.step(base, player, on() && covered(eye, palms), now) {
            vr::log_msg("vr: strike: guard up");
            felt = [Some((0.25, 40)); 2];
        }
        GUARDS.store(if self.guard.up.is_some() { super::now_ms() } else { 0 }, Release);
        let faced = around.iter().any(|b| b.apart() && !b.lies());
        if faced && self.guard.up.is_some() && grab::there(base, &[HEALTH]) {
            // SAFETY: on the title's own thread with a live player, and the command was checked.
            let health = unsafe { grab::run(base, HEALTH, grab::Args::default().entity(grab::handle(base, player)), 1) } as i32;
            if health < std::mem::replace(&mut self.health, health) {
                self.last = Some(now);
            }
            if self.fights(now) {
                vr::press(vr::Presses::Blocks, BLOCK_MS);
            }
        } else {
            self.health = 0;
        }
        let closed = vr::unarmed_fist_levels().map(|l| l > CLOSED);
        let fist = closed.map(|closed| closed || self.fights(now));
        for k in 0..2 {
            #[cfg(feature = "lab")]
            if let (Some(p), Some(last)) = (palms[k], self.trace[k].replace(palms[k].unwrap_or_default())) && length(sub(p, last)) > 0.02 {
                let near = around.iter().filter_map(|b| Some((0..PARTS.len()).filter_map(|i| Some(distance(p, b.joints[PARTS[i].0]?, b.joints[PARTS[i].1]?))).fold(9.0, f32::min))).collect::<Vec<_>>();
                vr::log_msg(&format!("vr: strike: trace side={k} moved {:.3} from the eye {:.2?} closed={closed:?} on={} near={near:.2?}", length(sub(p, last)), sub(p, world(eye[3])), on()));
            }
            let palm = palms[k].filter(|_| on());
            let Some(blow) = self.hands[k].step(palm, feet, around, if fist[k] { With::Fist } else { With::Palm }, now) else { continue };
            if fist[k] {
                self.last = Some(now);
            }
            hurt(base, player, &blow);
            felt[k] = Some((0.5 + 0.5 * (blow.hurts as f32 / HURTS[1]).min(1.0), 70));
        }
        #[cfg(feature = "lab")]
        if let Some(e) = edge && let Some(tip) = self.trace[1].replace(e.ends[1]) && length(sub(e.ends[1], tip)) > 0.02 {
            let near = around.iter().filter_map(|b| Some((0..PARTS.len()).filter_map(|i| Some(distance(e.ends[1], b.joints[PARTS[i].0]?, b.joints[PARTS[i].1]?))).fold(9.0, f32::min))).collect::<Vec<_>>();
            vr::log_msg(&format!("vr: strike: trace tip moved {:.3} hilt {:.2?} tip {:.2?} from the eye, near={near:.2?}", length(sub(e.ends[1], tip)), sub(e.ends[0], world(eye[3])), sub(e.ends[1], world(eye[3]))));
        }
        if let Some(blow) = self.swung.step(edge, feet, around, now) {
            self.last = Some(now);
            hurt(base, player, &blow);
            felt[1] = Some((0.6 + 0.4 * (blow.hurts as f32 / CUTS[1]).min(1.0), 80));
        }
        felt
    }
}

/// How much of a blow the title gets, and whether it knocks them out. `most`: their full health.
fn share(health: i32, most: i32, hurts: i32) -> (i32, bool) {
    let left = (most.clamp(1, 2000) as f32 * LEFT) as i32;
    let out = hurts > 0 && health > 0 && health - hurts <= left;
    (if out { (health - left).max(0) } else { hurts }, out)
}

/// A weapon thrown from there to there hurts whom it meets. Where it was then.
pub(super) fn thrown(base: usize, player: usize, weapon: u32, [from, to]: [V; 2], way: V, around: &[Body]) -> Option<V> {
    let blow = meets(if BLADES.contains(&weapon) { With::Blade(weapon) } else { With::Club(weapon) }, [from, to], way, around)?;
    hurt(base, player, &blow);
    Some(blow.at)
}
fn meets(with: With, [from, to]: [V; 2], way: V, around: &[Body]) -> Option<Blow> {
    let steps = ((length(sub(to, from)) / FIST).ceil() as usize).clamp(1, 40);
    (1..=steps).find_map(|i| {
        let at = add(from, scale(sub(to, from), i as f32 / steps as f32));
        let (body, part) = around.iter().find_map(|b| touched(b, at, FIST).map(|part| (b, part)))?;
        Some(Blow { who: body.who, part, at, way, hurts: strength(length(way), part, with)?, with, lies: body.lies() })
    })
}

/// The title is told of a blow.
fn hurt(base: usize, player: usize, blow: &Blow) {
    static READY: OnceLock<bool> = OnceLock::new();
    let ready = *READY.get_or_init(|| grab::there(base, &[HURT, HEALTH, MOST_HEALTH]) && read::<[u8; 8]>(base + LAY_OUT.1) == Some(LAY_OUT.0));
    if !ready {
        vr::log_msg("vr: strike: not this build of the title");
        return;
    }
    let who = grab::handle(base, blow.who.at);
    // SAFETY: on the title's own thread, live people, and the command's own arguments.
    let ask = |command| unsafe { grab::run(base, command, grab::Args::default().entity(who), 1) } as i32;
    let health = || ask(HEALTH);
    let (before, most) = (health(), ask(MOST_HEALTH));
    // A blade kills.
    let (hurts, out) = if matches!(blow.with, With::Blade(_)) { (blow.hurts, false) } else { share(before, most, blow.hurts) };
    if hurts > 0 {
        let args = grab::Args::default().entity(who).slot(hurts as u64).slot(u64::from(u32::MAX)).entity(grab::handle(base, player)).yes(false).slot(blow.with.weapon().into());
        // SAFETY: as above.
        unsafe { grab::run(base, HURT, args, 0) };
    }
    if out && !blow.lies {
        // SAFETY: on the title's own thread, a live person who stands, and the function was checked.
        let lay_out = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32)>(base + LAY_OUT.1) };
        lay_out(blow.who.at, 1);
    }
    #[cfg(feature = "lab")]
    let [least, more] = lab::numbers("LARP_LAB_STRIKE", PUSHES);
    #[cfg(not(feature = "lab"))]
    let [least, more] = PUSHES;
    let speed = length(blow.way).min(FULL * 1.2);
    let pushed = unit(blow.way).is_some_and(|way| limp::shove(base, blow.who.at, blow.at, scale(way, least + more * speed)));
    vr::log_msg(&format!("vr: strike: {:x?} part {} at {:.1} m/s hurts {}, health {before} of {most} -> {}, out={out} pushed={pushed}", blow.with, blow.part, length(blow.way), blow.hurts, health()));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(t: Instant, ms: u64) -> Instant {
        t + Duration::from_millis(ms)
    }

    /// Somebody upright a metre ahead of the player, with the hips a metre over the ground.
    fn somebody() -> Body {
        let mut joints = [None; 20];
        joints[0] = Some([0.0, 1.0, 1.0]);
        joints[1] = Some([0.0, 1.0, 1.5]);
        joints[2] = Some([0.0, 1.0, 1.6]);
        Body::new(grab::Thing::NONE, joints, [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], false, false).unwrap()
    }

    /// A fist that goes ahead at `speed` and `height`, 11 ms a tick, the way there and back.
    fn swing(fist: &mut Fist, t: Instant, speed: f32, height: f32) -> Vec<Blow> {
        swings(fist, t, speed, height, true)
    }
    fn swings(fist: &mut Fist, t: Instant, speed: f32, height: f32, closed: bool) -> Vec<Blow> {
        let body = [somebody()];
        let ticks = (0.6 / speed / 0.011) as i32;
        let at = |i: i32| 0.35 + 0.6 * (1.0 - (i - ticks).abs() as f32 / ticks as f32);
        let with = if closed { With::Fist } else { With::Palm };
        (0..=2 * ticks).filter_map(|i| fist.step(Some([0.0, at(i), height]), [0.0, 0.0, 1.0], &body, with, after(t, 11 * i as u64))).collect()
    }

    #[test]
    fn a_thrown_knife_meets_who_is_in_its_way() {
        let (body, knife) = ([somebody()], With::Blade(BLADES[0]));
        // Half a metre from one tick to the next: they stand in between.
        let blow = meets(knife, [[0.0, 0.7, 1.3], [0.0, 1.3, 1.3]], [0.0, 17.0, 0.0], &body).unwrap();
        assert!(blow.at[1] < 1.0 && blow.hurts as f32 >= CUTS[1], "{} at {:?}", blow.hurts, blow.at);
        assert!(meets(knife, [[0.0, 0.7, 2.4], [0.0, 1.3, 2.4]], [0.0, 17.0, 0.0], &body).is_none(), "over the head");
        assert!(meets(knife, [[0.0, 0.7, 1.3], [0.0, 1.3, 1.3]], [0.0, 1.0, 0.0], &body).is_none(), "it only rolls");
    }

    #[test]
    fn a_fast_fist_hurts_more_and_a_slow_one_does_not() {
        let t = Instant::now();
        assert!(swing(&mut Fist::NONE, t, 1.0, 1.3).is_empty());
        let [jab, punch, head] = [(2.5, 1.3), (6.5, 1.3), (6.5, 1.68)].map(|(speed, height)| swing(&mut Fist::NONE, t, speed, height));
        assert!([&jab, &punch, &head].iter().all(|b| b.len() == 1), "{jab:?} {punch:?} {head:?}");
        assert!(jab[0].hurts < 10 && punch[0].hurts == 30 && head[0].hurts == 45);
        assert_eq!((punch[0].part, head[0].part), (0, 1));
    }

    #[test]
    fn one_swing_is_one_blow_and_the_next_one_counts() {
        let t = Instant::now();
        let mut fist = Fist::NONE;
        assert_eq!(swing(&mut fist, t, 4.0, 1.3).len(), 1);
        assert_eq!(swing(&mut fist, after(t, 500), 4.0, 1.3).len(), 1);
    }

    #[test]
    fn fists_knock_out_and_do_not_kill() {
        assert_eq!(share(150, 150, 45), (45, false));
        assert_eq!(share(80, 150, 45), (20, true));
        assert_eq!(share(50, 150, 45), (0, true));
        // Who is dead is not knocked out, and a shove is no blow.
        assert_eq!((share(0, 150, 45), share(20, 150, 0)), ((45, false), (0, false)));
    }

    #[test]
    fn an_open_hand_shoves_and_does_not_hurt() {
        let t = Instant::now();
        let shove = swings(&mut Fist::NONE, t, 2.6, 1.3, false);
        assert!(shove.len() == 1 && shove[0].hurts == 0);
        // Reaching out for somebody, or for their face.
        assert!(swings(&mut Fist::NONE, t, 1.3, 1.3, false).is_empty() && swings(&mut Fist::NONE, t, 2.6, 1.68, false).is_empty());
    }

    #[test]
    fn a_blade_cuts_where_it_passes_and_once_a_swing() {
        let (t, body) = (Instant::now(), [somebody()]);
        // From the player's right to the left at arm's length, 11 ms a tick: the tip goes through.
        let slash = |speed: f32, ahead: f32| {
            let mut swung = Swung::NONE;
            let ticks = (1.2 / speed / 0.011) as i32;
            (0..=ticks).filter_map(|i| {
                let x = 0.6 - 1.2 * i as f32 / ticks as f32;
                let edge = Edge { ends: [[x, ahead, 1.3], [x, ahead + 0.5, 1.3]], with: With::Blade(7) };
                swung.step(Some(edge), [0.0, 0.0, 1.0], &body, after(t, 11 * i as u64))
            }).collect::<Vec<_>>()
        };
        let [fast, slow, short] = [slash(6.0, 0.5), slash(1.5, 0.5), slash(6.0, 0.2)];
        assert!(fast.len() == 1 && fast[0].part == 0 && fast[0].hurts > 50, "{fast:?}");
        assert!(slow.is_empty() && short.is_empty(), "{slow:?} {short:?}");
    }

    #[test]
    fn the_end_far_from_the_hand_is_the_tip() {
        let still = [0.0, 0.0, 0.0, 1.0];
        let hold = Hold { turn: still, origin: [0.1, 0.0, 0.0], grip: [0.1, 0.0, 0.02], support: [0.0; 3], back: 0.0, adjust: [0; 6], size: 1.0 };
        let [near, tip] = ends([-0.02, -0.01, -0.08], [0.02, 0.01, 0.25], &hold).unwrap();
        assert!(length(sub(near, [0.1, 0.0, -0.08])) < 1e-6 && length(sub(tip, [0.1, 0.0, 0.25])) < 1e-6);
        assert!(ends([0.0; 3], [0.01; 3], &hold).is_none());
    }

    #[test]
    fn walking_into_somebody_is_no_blow() {
        let (t, body) = (Instant::now(), [somebody()]);
        let mut fist = Fist::NONE;
        let hits = (0..80).filter_map(|i| {
            let y = i as f32 * 0.03;
            fist.step(Some([0.0, y + 0.3, 1.3]), [0.0, y, 1.0], &body, With::Fist, after(t, 11 * i as u64))
        });
        assert_eq!(hits.count(), 0);
    }

    #[test]
    fn fists_before_the_face_cover_and_one_alone_does_not() {
        let eye = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 1.6, 0.0]];
        let (l, r) = ([-0.12, 0.25, 1.5], [0.12, 0.25, 1.5]);
        assert!(covered(&eye, [Some(l), Some(r)]));
        assert!(!covered(&eye, [Some(l), None]) && !covered(&eye, [Some(l), Some([0.3, 0.2, 1.0])]));
        let (t, mut g) = (Instant::now(), Guard::NONE);
        assert!(!g.wants(true, t) && !g.wants(true, after(t, 50)) && g.wants(true, after(t, 90)));
        assert!(g.wants(false, after(t, 200)) && !g.wants(false, after(t, 400)) && !g.wants(true, after(t, 410)));
    }
}
