//! Doors moved by hand (LarpCity VR, `hand_doors`): a grip closed on a door takes hold of it, and
//! the door follows the hand about its hinges. An open hand that pushes one opens it too, and it
//! swings on a little. The title only opens them as the body walks into them.
//!
//! Ported from gta6-vr's vivr/src/door.rs (GPL-3.0-or-later): how a door is told by its shape, its
//! number and record in the title's door system, and the commands.
//!
//! A door's entity stays as if closed. How far it stands open, -1 to 1 for a quarter turn each way,
//! is in its record, more than 0 counterclockwise from above, and set with the title's own command,
//! which keeps to what the door can do and turned the sign round for the one measured ([`Ways`]). A
//! locked one is let be. One that does not move though it says it is not locked has to be broken
//! open: a hard hit does what the title offers there.
//!
//! The record also says of what kind a door is. One that slides has its opening from 0 to 1 and goes
//! along its own X; how far and to which end is read from where the title draws it ([`Way`]).
use super::*;

/// A door's number from its entity; how far it stands open; whether it is locked.
pub(super) const DOOR_ID: (u64, usize) = (0x00D3_1BCE_4663_9701, 0x03CD_1AA0);
const DOOR_SET: (u64, usize) = (0x63A4_C87D_28A7_8ABD, 0x03CD_6F80);
const DOOR_STATE: (u64, usize) = (0xC450_2554_656C_40E2, 0x03CD_19D0);
pub(super) const COMMANDS: [(u64, usize); 3] = [DOOR_ID, DOOR_SET, DOOR_STATE];
/// Whether a door is closed: finds its record by its number, and reads how far it stands open.
const CLOSED: usize = 0x03CE_1310;

/// How far the palm may be from a door to take it, and to push it (m).
const REACH: f32 = 0.17;
const TOUCH: f32 = 0.09;
/// The hand has left the place it took by this much: let go (m).
const LOST: f32 = 0.55;
/// A held door turns at most this fast (rad/s), and slides so (m/s).
const FAST: f32 = 9.0;
const RUNS: f32 = 5.0;
/// A hand slower than this into the door only touches it (m/s).
const PUSH: f32 = 0.30;
/// And from here on it is a hit.
const HIT: f32 = 1.8;
/// Asked to stand open this far (rad), a door that is still shut after this long (s) does not open.
const ASKED: f32 = 0.15;
const REFUSED: f32 = 0.15;
/// Nearer to the hinges than this a hand has no hold (m).
const ARM: f32 = 0.15;
/// How much of its swing a door let go of loses in a second, and when it stands still (rad/s).
const DRAG: f32 = 2.2;
const STILL: f32 = 0.15;
/// A quarter turn: the door wide open.
const WIDE: f32 = std::f32::consts::FRAC_PI_2;
/// A hand this near to the end of a sliding door can push it along (m).
const END: f32 = 0.12;
/// One that slides is as good as closed (m).
const AJAR: f32 = 0.02;
/// The kinds of door in its record that slide to the side: seen with the one to the terrace at home, 3.
/// 1 is on hinges, and 0 does nothing when it is told to open.
const SLIDES: [u16; 2] = [2, 3];

/// Whether a model of this box may be a door: as tall as a person, and thin. Whether it is wide
/// along Y, not X.
fn leaf(lo: V, hi: V) -> Option<bool> {
    let d = sub(hi, lo);
    if !d.iter().all(|x| x.is_finite()) || !(1.7..=3.4).contains(&d[2]) {
        return None;
    }
    let (wide, thin) = if d[1] > d[0] { (1, 0) } else { (0, 1) };
    ((0.5..=1.8).contains(&d[wide]) && d[thin] <= 0.45).then_some(wide == 1)
}
/// One on hinges has its own point at an edge.
fn hinged(lo: V, hi: V) -> bool {
    leaf(lo, hi).is_some_and(|y| {
        let (lo, hi) = (lo[usize::from(y)], hi[usize::from(y)]);
        lo.abs().min(hi.abs()) <= (hi - lo) * 0.15
    })
}

/// How a door opens, and the units its opening is in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// About its hinges (rad, counterclockwise from above).
    Turns,
    /// To the side: from closed to fully open, in the door's own axes (m).
    Slides(V),
}
impl Way {
    /// Fully open.
    fn most(self) -> f32 {
        match self {
            Self::Turns => WIDE,
            Self::Slides(rail) => length(rail),
        }
    }
    fn within(self, a: f32) -> f32 {
        a.clamp(if self == Self::Turns { -WIDE } else { 0.0 }, self.most())
    }
    /// This far along, in the door's axes.
    fn along(self, a: f32) -> V {
        match self {
            Self::Slides(rail) => scale(rail, a / length(rail)),
            Self::Turns => [0.0; 3],
        }
    }
    /// Where a place of the door, as if closed, is when it stands open by `a`: from its own point, in
    /// the world's directions.
    fn there(self, axes: [V; 3], place: V, a: f32) -> V {
        about(out(axes, add(place, self.along(a))), if self == Self::Turns { a } else { 0.0 })
    }
    /// The other way round.
    fn place(self, axes: [V; 3], v: V, a: f32) -> V {
        let v = if self == Self::Turns { about(v, -a) } else { v };
        sub(axes.map(|x| dot(x, v)), self.along(a))
    }
    /// How much further it has to open for what is at `from` to come to `to`, at most in this time.
    fn follow(self, axes: [V; 3], from: V, to: V, dt: f32) -> f32 {
        match self {
            Self::Turns => turn_to(from, to).clamp(-FAST * dt, FAST * dt),
            Self::Slides(rail) => {
                let along = dot(out(axes, scale(rail, 1.0 / length(rail))), sub(to, from));
                if along.is_finite() { along.clamp(-RUNS * dt, RUNS * dt) } else { 0.0 }
            }
        }
    }
    /// How fast a hand going at `v` leaves it opening, if it is fast enough.
    fn swings(self, axes: [V; 3], at: V, v: V) -> Option<f32> {
        match self {
            Self::Turns => shove(at, v),
            Self::Slides(rail) => {
                let w = dot(out(axes, scale(rail, 1.0 / length(rail))), v);
                (w.is_finite() && w.abs() >= PUSH).then(|| w.clamp(-RUNS, RUNS))
            }
        }
    }
}

/// Turned about the hinges (rad, counterclockwise from above).
fn about(v: V, a: f32) -> V {
    let (s, c) = a.sin_cos();
    [v[0] * c - v[1] * s, v[0] * s + v[1] * c, v[2]]
}

/// How far a hand at `to` turns a door from where it holds it, `from` (both from the hinges, rad).
fn turn_to(from: V, to: V) -> f32 {
    let (a, b) = (from[0].hypot(from[1]), to[0].hypot(to[1]));
    if !(a >= ARM && b >= ARM) {
        return 0.0;
    }
    let e = (from[0] * to[1] - from[1] * to[0]).atan2(from[0] * to[0] + from[1] * to[1]);
    if e.is_finite() { e } else { 0.0 }
}

/// The spin a hand going at `v` gives a door at `at` (from its hinges), or none if it is too slow.
fn shove(at: V, v: V) -> Option<f32> {
    let r = at[0].hypot(at[1]);
    // Across the leaf only.
    let across = (at[0] * v[1] - at[1] * v[0]) / r;
    (r >= ARM && across.is_finite() && across.abs() >= PUSH).then(|| (across / r).clamp(-FAST, FAST))
}

/// A half float.
fn half(h: u16) -> f32 {
    let (e, m) = (i32::from((h >> 10) & 31), f32::from(h & 1023));
    let v = match e {
        0 => m * 2f32.powi(-24),
        31 => return 0.0,
        _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15),
    };
    if h & 0x8000 != 0 { -v } else { v }
}

/// The title's functions for a door's record, found in its own code: the look-up, the lock its
/// script commands take, and that lock's two functions.
#[derive(Clone, Copy)]
struct Records {
    find: usize,
    lock: usize,
    take: usize,
    give: usize,
}

fn records(base: usize) -> Option<Records> {
    static FOUND: OnceLock<Option<Records>> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let code = |rva: usize| {
            let mut b = [0u8; 0x48];
            for (i, eight) in b.chunks_exact_mut(8).enumerate() {
                eight.copy_from_slice(&read::<[u8; 8]>(base + rva + 8 * i)?);
            }
            Some(b)
        };
        let to = |rva: usize, b: &[u8; 0x48], at: usize| (base + rva + at + 4).wrapping_add_signed(i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as isize);
        let (closed, id) = (code(CLOSED)?, code(DOOR_ID.1)?);
        let read_there = closed[..5] == [0x48, 0x83, 0xec, 0x28, 0xe8] && closed[14..21] == [0x0f, 0xb7, 0x80, 0xea, 0, 0, 0];
        // lea rdi, lock; mov rcx, rdi; call take; ...; jmp give.
        let locks = id[0x0f..0x12] == [0x48, 0x8d, 0x3d] && id[0x19] == 0xe8 && id[0x43] == 0xe9;
        let found = (read_there && locks).then(|| Records {
            find: to(CLOSED, &closed, 5),
            lock: to(DOOR_ID.1, &id, 0x12),
            take: to(DOOR_ID.1, &id, 0x1a),
            give: to(DOOR_ID.1, &id, 0x44),
        });
        vr::log_msg(&format!("vr: door: records found={}", found.is_some()));
        found
    })
}

/// Which way the title turns each door it is told to turn by more than 0: 1 counterclockwise.
struct Ways {
    /// Those that go the other way than most.
    other: Vec<u64>,
    /// The door that went against what was asked, and how many times in a row.
    doubt: (u64, u32),
    rails: Vec<Rail>,
    /// Counts the title's ticks: a door is looked at several times in one.
    tick: u32,
}
/// Where a door that slides goes.
struct Rail {
    id: u64,
    by: V,
    /// Seen open, not only guessed.
    seen: bool,
    /// How far open it was when that was read last, and when that was.
    last: f32,
    tick: u32,
}
impl Ways {
    const NONE: Self = Self { other: Vec::new(), doubt: (0, 0), rails: Vec::new(), tick: 1 };

    /// How this door opens. `ratio`: how far it stands open; `moved`: where the title draws it from
    /// where it is closed, in its axes. It draws it a moment later: one in motion tells the direction,
    /// and its length once it stands still.
    fn way(&mut self, id: u64, kind: u16, [lo, hi]: [V; 2], ratio: f32, moved: Option<V>) -> Way {
        if !SLIDES.contains(&kind) {
            return Way::Turns;
        }
        let wide = (hi[0] - lo[0]).max(hi[1] - lo[1]);
        let i = self.rails.iter().position(|r| r.id == id).unwrap_or_else(|| {
            self.rails.truncate(63);
            self.rails.insert(0, Rail { id, by: [if hi[0] < -lo[0] { -wide } else { wide }, 0.0, 0.0], seen: false, last: f32::NAN, tick: 0 });
            0
        });
        let rail = &mut self.rails[i];
        if rail.tick != self.tick {
            if let Some(at) = moved.filter(|m| ratio >= 0.05 && (0.02..4.0).contains(&length(*m))) {
                let whole = scale(at, 1.0 / ratio);
                let new = if (ratio - rail.last).abs() < 0.005 { whole } else { scale(whole, length(rail.by) / length(whole)) };
                if (0.2..4.0).contains(&length(new)) {
                    rail.seen = true;
                    if length(sub(new, rail.by)) > 0.05 {
                        vr::log_msg(&format!("vr: door: {id:016x} slides by {new:.2?}, not {:.2?}, at {ratio:.2}", rail.by));
                        rail.by = new;
                    }
                }
            }
            (rail.last, rail.tick) = (ratio, self.tick);
        }
        Way::Slides(rail.by)
    }
    /// A hand moves it by `by` from where it stands, `a`. To which side one goes that is closed and was
    /// never seen open, the hand that pulls it says.
    fn toward(&mut self, id: u64, way: Way, a: f32, by: f32) -> Way {
        match self.rails.iter_mut().find(|r| r.id == id) {
            Some(r) if way != Way::Turns && !r.seen && a < AJAR && a + by < -AJAR => {
                r.by = scale(r.by, -1.0);
                Way::Slides(r.by)
            }
            _ => way,
        }
    }

    fn of(&self, id: u64) -> f32 {
        if self.other.contains(&id) { 1.0 } else { -1.0 }
    }
    /// A door meant to stand at `a` stands at `open`. On its way through closed it may be on the
    /// other side for a moment.
    fn learn(&mut self, id: u64, a: f32, open: f32) {
        if a.abs() < 0.1 || open.abs() < 0.1 || a * open > 0.0 {
            if self.doubt.0 == id {
                self.doubt.1 = 0;
            }
            return;
        }
        self.doubt = (id, if self.doubt.0 == id { self.doubt.1 + 1 } else { 1 });
        if self.doubt.1 >= 8 {
            vr::log_msg(&format!("vr: door: {id:016x} asked for {a:.2} went to {open:.2} rad: the other way from now on"));
            self.doubt.1 = 0;
            if self.other.contains(&id) {
                self.other.retain(|o| *o != id);
            } else {
                self.other.truncate(63);
                self.other.push(id);
            }
        }
    }
}

/// How far a door stands open now, -1 to 1, and its kind, if the title knows it.
fn open(base: usize, id: u64) -> Option<(f32, u16)> {
    let r = records(base)?;
    // SAFETY: found in the title's own command, which does just this; the lock is given back.
    let half_open = unsafe {
        let [take, give] = [r.take, r.give].map(|f| std::mem::transmute::<usize, extern "system" fn(usize)>(f));
        let find: extern "system" fn(u64) -> usize = std::mem::transmute(r.find);
        take(r.lock);
        let record = find(id);
        let open = if record != 0 { read::<u16>(record + 0xea).zip(read::<u16>(record + 0x20)) } else { None };
        give(r.lock);
        open
    };
    half_open.map(|(open, kind)| (half(open), kind)).filter(|o| o.0.abs() <= 1.5)
}
/// Where the title draws the moving part of a door, in the world.
fn drawn(entity: usize) -> Option<[[f32; 4]; 3]> {
    let part = [0x80, 0x110, 0x90].into_iter().try_fold(entity, |at, off| read::<usize>(at + off).filter(|p| *p != 0))?;
    read::<[[f32; 4]; 3]>(part).filter(|m| m.iter().flatten().all(|x| x.is_finite()))
}

/// Has the title open a door this far, -1 to 1.
fn set(base: usize, id: u64, ratio: f32) {
    let args = grab::Args::default().slot(id).slot(u64::from(ratio.clamp(-1.0, 1.0).to_bits())).yes(true).slot(0);
    // SAFETY: the command takes a door's number, how far, and two flags.
    unsafe { grab::run(base, DOOR_SET, args, 0) };
}

/// One door in the title's world.
#[derive(Clone, Copy, Debug)]
pub(super) struct Door {
    pub t: grab::Thing,
    id: u64,
    lo: V,
    hi: V,
}
/// A door as it is now.
#[derive(Clone, Copy)]
struct Now {
    /// Its own point, and its axes as if closed.
    at: V,
    axes: [V; 3],
    way: Way,
    /// How far it stands open.
    a: f32,
}
impl Door {
    /// The live object `t` as a door, if it is one that a hand can move.
    pub(super) fn of(base: usize, t: grab::Thing, lo: V, hi: V) -> Option<Self> {
        leaf(lo, hi)?;
        let args = grab::Args::default().entity(grab::handle(base, t.at));
        // SAFETY: a live object; the second takes the number the first gives.
        let (id, state) = unsafe {
            let id = grab::run(base, DOOR_ID, args, 1);
            (id, if id == 0 { 1 } else { grab::run(base, DOOR_STATE, grab::Args::default().slot(id), 1) as u32 })
        };
        let now = if id == 0 { None } else { open(base, id) };
        static SEEN: Mutex<Vec<u64>> = Mutex::new(Vec::new());
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if (id != 0 || hinged(lo, hi)) && seen.len() < 60 && !seen.contains(&(t.at as u64 ^ id)) {
            seen.push(t.at as u64 ^ id);
            let at = read::<[f32; 4]>(t.at + 0x70).map(world);
            vr::log_msg(&format!("vr: door: {id:016x} box={lo:.2?}..{hi:.2?} at={at:.2?} state={state} open={:.2?} kind={:?}", now.map(|n| n.0), now.map(|n| n.1)));
        }
        let known = now.is_some_and(|(_, kind)| SLIDES.contains(&kind) || hinged(lo, hi));
        (known && state == 0).then_some(Self { t, id, lo, hi })
    }
    /// How it is now, if the title still knows it.
    fn now(&self, base: usize, ways: &mut Ways) -> Option<Now> {
        let rows = read::<Matrix>(self.t.at + 0x40)?;
        let (at, axes) = (world(rows[3]), basis(rows)?);
        let (ratio, kind) = open(base, self.id)?;
        let moved = || drawn(self.t.at).map(|m| axes.map(|x| dot(x, sub(m.map(|r| r[3]), at))));
        let way = ways.way(self.id, kind, [self.lo, self.hi], ratio, if SLIDES.contains(&kind) { moved() } else { None });
        Some(Now { at, axes, way, a: ratio * way.most() })
    }
    /// Opens it that far, and learns from where it is.
    fn open_to(&self, base: usize, ways: &mut Ways, now: &Now, a: f32) {
        let ratio = a / now.way.most();
        if now.way == Way::Turns {
            ways.learn(self.id, a, now.a);
            set(base, self.id, ratio * ways.of(self.id));
        } else {
            set(base, self.id, ratio);
        }
    }
}

#[derive(Clone, Copy)]
struct Taken {
    door: Door,
    /// The place of it in the hand, from its own point, as if closed.
    place: V,
    /// How far it was last opened: the title's record comes to it a little later.
    a: f32,
    shut: Shut,
    /// How far off the hand it was at most.
    off: f32,
}

/// How long a door has been asked to open and has not (s).
#[derive(Clone, Copy, Default)]
struct Shut(f32);
impl Shut {
    /// Whether it does not open. Starts anew then.
    fn step(&mut self, a: f32, open: f32, dt: f32) -> bool {
        self.0 = if a.abs() >= ASKED && open.abs() < 0.02 { self.0 + dt } else { 0.0 };
        let refused = self.0 >= REFUSED;
        if refused {
            self.0 = 0.0;
        }
        refused
    }
}

/// A door that swings or slides on by itself.
#[derive(Clone, Copy)]
struct Swing {
    door: Door,
    w: f32,
    a: f32,
    /// Hit, not pushed.
    hit: bool,
    shut: Shut,
}

/// What the two hands do with doors.
pub(super) struct Hands {
    held: [Option<Taken>; 2],
    swing: [Option<Swing>; 2],
    ways: Ways,
    /// The last one that did not open.
    refused: u64,
    /// This hand felt that now; and one was hit that has to be broken open.
    pub stops: [bool; 2],
    pub breaks: bool,
}

/// A hand as it is now. `palm`: only if it is seen and has nothing else to do.
#[derive(Clone, Copy, Default)]
pub(super) struct Palm {
    pub palm: Option<V>,
    pub speed: V,
    /// How what it lets go of now flies.
    pub flung: V,
    pub closed: bool,
    pub pressed: bool,
}

impl Hands {
    pub(super) const NONE: Self = Self { held: [None; 2], swing: [None; 2], ways: Ways::NONE, refused: 0, stops: [false; 2], breaks: false };

    pub(super) fn holds(&self, k: usize) -> bool {
        self.held[k].is_some()
    }

    /// Moves what the hands hold or have pushed, `dt` seconds after the last time. `alive`: whether
    /// it is still there. Gives whether a door is in reach of each hand.
    pub(super) fn step(&mut self, base: usize, doors: &[Door], alive: impl Fn(&Door) -> bool, hands: [Palm; 2], dt: f32) -> [bool; 2] {
        (self.stops, self.breaks) = ([false; 2], false);
        self.ways.tick = self.ways.tick.wrapping_add(1);
        for k in 0..2 {
            let Some(mut w) = self.swing[k].take() else { continue };
            let Some(now) = Some(w.door).filter(|d| alive(d)).and_then(|d| d.now(base, &mut self.ways)) else { continue };
            w.a += w.w * dt;
            if w.w.abs() <= STILL || w.a != now.way.within(w.a) {
                if now.way != Way::Turns {
                    w.door.open_to(base, &mut self.ways, &now, now.way.within(w.a));
                }
                continue;
            }
            w.door.open_to(base, &mut self.ways, &now, w.a);
            w.w *= (-DRAG * dt).exp();
            if w.shut.step(w.a, now.a, dt) {
                self.refuses(base, k, w.door.id, w.hit);
            } else {
                self.swing[k] = Some(w);
            }
        }
        std::array::from_fn(|k| self.hand(base, k, doors, &alive, hands[k], dt))
    }

    /// This door did not open for this hand.
    fn refuses(&mut self, base: usize, k: usize, id: u64, hit: bool) {
        if self.refused != id || hit {
            vr::log_msg(&format!("vr: door: side={k} {id:016x} does not open, hit={hit}"));
        }
        set(base, id, 0.0);
        self.refused = id;
        self.stops[k] = true;
        self.breaks |= hit;
    }

    fn hand(&mut self, base: usize, k: usize, doors: &[Door], alive: &impl Fn(&Door) -> bool, h: Palm, dt: f32) -> bool {
        if let Some(mut t) = self.held[k].take() {
            let Some(mut now) = Some(t.door).filter(|d| alive(d)).and_then(|d| d.now(base, &mut self.ways)) else { return false };
            let from = now.way.there(now.axes, t.place, t.a);
            let to = h.palm.map(|p| sub(p, now.at));
            match to.filter(|to| h.closed && length(sub(from, *to)) < LOST) {
                Some(to) => {
                    t.off = t.off.max(length(sub(from, to)));
                    // The title shows it with its next picture: where the hand will be then.
                    let to = add(to, scale(h.speed, dt));
                    now.way = self.ways.toward(t.door.id, now.way, t.a, now.way.follow(now.axes, from, to, dt));
                    t.a = now.way.within(t.a + now.way.follow(now.axes, from, to, dt));
                    t.door.open_to(base, &mut self.ways, &now, t.a);
                    if t.shut.step(t.a, now.a, dt) {
                        t.a = 0.0;
                        self.refuses(base, k, t.door.id, false);
                    } else if self.refused == t.door.id && now.a.abs() > ASKED {
                        self.refused = 0;
                    }
                    self.held[k] = Some(t);
                }
                None => {
                    self.swing[k] = to.and_then(|to| now.way.swings(now.axes, to, h.speed)).map(|w| Swing { door: t.door, w, a: t.a, hit: false, shut: Shut(0.0) });
                    let off = to.map(|to| length(sub(from, to)));
                    vr::log_msg(&format!("vr: door: side={k} lets go of {:016x}, {:.2} open, asked {:.2}, grip={} off={off:.2?}, at most {:.2}", t.door.id, now.a, t.a, h.closed, t.off));
                }
            }
            return true;
        }
        let Some(palm) = h.palm else { return false };
        // How far each is, where the hand is on it, and how far it stands open.
        let ways = &mut self.ways;
        let reach = doors.iter().filter(|d| alive(d)).filter_map(|d| {
            let at = read::<[f32; 4]>(d.t.at + 0x70).map(world)?;
            if length(sub(at, palm)) > 3.5 {
                return None;
            }
            let now = d.now(base, ways)?;
            let p = now.way.place(now.axes, sub(palm, now.at), now.a);
            let place = std::array::from_fn(|i| p[i].clamp(d.lo[i], d.hi[i]));
            Some((length(sub(p, place)), *d, now, p, place))
        });
        let Some((far, door, mut now, p, place)) = reach.min_by(|a, b| a.0.total_cmp(&b.0)).filter(|r| r.0 <= REACH + 0.03) else { return false };
        let others = 1 - k;
        if h.pressed {
            self.held[k] = Some(Taken { door, place, a: now.a, shut: Shut(0.0), off: 0.0 });
            self.swing[k] = None;
            // The other hand's hold or push of this door ends: two would fight over it.
            self.held[others] = self.held[others].filter(|o| o.door.id != door.id);
            self.swing[others] = self.swing[others].filter(|o| o.door.id != door.id);
            vr::log_msg(&format!("vr: door: side={k} takes {:016x}, {:.2} open, at {place:.2?}, {:?}", door.id, now.a, now.way));
        } else if !h.closed && far <= TOUCH && self.held[others].is_none_or(|o| o.door.id != door.id) {
            // Only into the door: away from it the hand leaves. One that slides is pushed at its ends.
            let into = sub(scale(add(door.lo, door.hi), 0.5), p);
            let v = now.way.place(now.axes, h.speed, if now.way == Way::Turns { now.a } else { 0.0 });
            let wide = usize::from(leaf(door.lo, door.hi).unwrap_or(false));
            let across = if now.way == Way::Turns { 1 - wide } else { wide };
            let there = now.way == Way::Turns || (p[wide] - door.lo[wide]).min(door.hi[wide] - p[wide]) < END;
            let pushed = |way: Way| way.swings(now.axes, sub(palm, now.at), h.speed).filter(|_| there && into[across] * v[across] > 0.0);
            if let Some(w) = pushed(now.way) {
                let way = self.ways.toward(door.id, now.way, now.a, w * 0.1);
                let w = if way == now.way { w } else { -w };
                now.way = way;
                let on = self.swing[k].filter(|s| s.door.id == door.id);
                if on.is_none() {
                    vr::log_msg(&format!("vr: door: side={k} pushes {:016x} at {w:.1} a second, {:.2} open", door.id, now.a));
                }
                let hit = length(h.speed) >= HIT;
                self.swing[others] = self.swing[others].filter(|o| o.door.id != door.id);
                if hit && on.is_none() && self.refused == door.id && now.a.abs() < 0.02 {
                    self.refuses(base, k, door.id, true);
                }
                self.swing[k] = Some(on.map_or(Swing { door, w, a: now.a, hit, shut: Shut(0.0) }, |s| Swing { w, hit: hit || s.hit, ..s }));
            }
        }
        // What the hand cannot open the title's button may.
        far <= REACH && self.refused != door.id
    }
}

/// From these axes to the world's.
fn out(axes: [V; 3], v: V) -> V {
    std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * v[k]).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_door_is_told_from_a_wardrobe_and_a_window() {
        assert_eq!(leaf([-0.02, -0.05, -1.1], [1.0, 0.05, 1.1]), Some(false));
        assert_eq!(leaf([-0.05, -1.2, 0.0], [0.05, 0.03, 2.2]), Some(true));
        assert!(hinged([-0.05, -1.2, 0.0], [0.05, 0.03, 2.2]) && hinged([-1.3, -0.16, 0.0], [0.01, 0.13, 2.23]));
        // Its own point in the middle: slides, or no door at all.
        assert!(!hinged([-0.5, -0.05, 0.0], [0.5, 0.05, 2.2]));
        assert_eq!(leaf([0.0, 0.0, 0.0], [1.0, 0.6, 2.0]), None);
        assert_eq!(leaf([0.0, 0.0, 0.0], [1.0, 0.05, 1.0]), None);
    }

    #[test]
    fn the_door_turns_to_the_hand_the_short_way() {
        assert!((turn_to([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]) - WIDE).abs() < 1e-5);
        assert!(turn_to([1.0, 0.0, 0.0], [1.0, -0.1, 0.0]) < 0.0);
        assert_eq!(turn_to([1.0, 0.0, 0.0], [0.01, 0.0, 0.0]), 0.0);
        assert_eq!(turn_to([1.0, 0.0, 0.0], [f32::NAN, 0.0, 0.0]), 0.0);
        let a = about([1.0, 0.0, 2.0], WIDE);
        assert!(a[0].abs() < 1e-5 && (a[1] - 1.0).abs() < 1e-5 && a[2] == 2.0);
    }

    #[test]
    fn one_that_slides_stays_in_the_hand() {
        let b = [[-1.3, -0.16, 0.0], [0.01, 0.13, 2.23]];
        let mut ways = Ways::NONE;
        assert_eq!(ways.way(5, 1, b, 0.0, None), Way::Turns);
        // Nothing seen of it yet: towards where the rest of it is, and as far as it is wide.
        let Way::Slides(rail) = ways.way(5, 3, b, 0.0, Some([0.0; 3])) else { panic!() };
        assert!((rail[0] + 1.31).abs() < 1e-5, "{rail:?}");
        // Closed, the hand that pulls says to which side; a hair or the right way says nothing.
        let guess = Way::Slides(rail);
        assert_eq!([ways.toward(5, guess, 0.0, -0.01), ways.toward(5, guess, 0.0, 0.1), ways.toward(5, guess, 0.3, -0.5), ways.toward(5, Way::Turns, 0.0, -0.1)], [guess, guess, guess, Way::Turns]);
        let other = Way::Slides([1.31, 0.0, 0.0]);
        assert_eq!((ways.toward(5, guess, 0.0, -0.05), ways.toward(5, other, 0.0, -0.05)), (other, guess));
        // It goes the other way; how far only counts once it stands, which one look does not tell.
        ways.tick += 1;
        assert_eq!(ways.way(5, 3, b, 0.2, Some([0.1, 0.0, 0.0])), other);
        assert_eq!(ways.way(5, 3, b, 0.2, Some([0.1, 0.0, 0.0])), other);
        ways.tick += 1;
        let Way::Slides(rail) = ways.way(5, 3, b, 0.2, Some([0.24, 0.0, 0.0])) else { panic!() };
        // Now that is known.
        assert_eq!(ways.toward(5, Way::Slides(rail), 0.0, -0.1), Way::Slides(rail));
        assert!((rail[0] - 1.2).abs() < 1e-5, "{rail:?}");
        // Turned by a quarter in the world, its X is the world's Y.
        let (way, axes) = (Way::Slides(rail), [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        let palm = [0.1, -0.4, 1.1];
        let place = way.place(axes, palm, 0.3);
        assert!(length(sub(way.there(axes, place, 0.3), palm)) < 1e-5);
        let to = add(palm, [0.07, 0.1, -0.05]);
        let a = way.within(0.3 + way.follow(axes, palm, to, 0.05));
        assert!((a - 0.4).abs() < 1e-5 && (way.there(axes, place, a)[1] - to[1]).abs() < 1e-5);
        assert_eq!((way.within(-0.1), way.within(1.5)), (0.0, rail[0]));
        assert_eq!((way.swings(axes, palm, [2.0, 0.1, 0.0]), way.swings(axes, palm, [0.0, -1.0, 0.0])), (None, Some(-1.0)));
        // And one on hinges the same way round.
        let place = Way::Turns.place(axes, palm, 0.3);
        assert!(length(sub(Way::Turns.there(axes, place, 0.3), palm)) < 1e-5);
    }

    #[test]
    fn only_a_real_push_opens_it() {
        assert_eq!(shove([0.8, 0.0, 0.0], [0.0, 0.1, 0.0]), None);
        assert_eq!(shove([0.8, 0.0, 0.0], [3.0, 0.0, 0.0]), None);
        assert!(shove([0.8, 0.0, 0.0], [0.0, 0.8, 0.0]).unwrap() > 0.9);
        assert!(shove([0.8, 0.0, 0.0], [0.0, -0.8, 0.0]).unwrap() < -0.9);
        assert_eq!(shove([0.0; 3], [1.0; 3]), None);
    }

    #[test]
    fn a_door_that_goes_the_other_way_is_found_out() {
        let mut ways = Ways::NONE;
        // Through closed, a little late: no doubt.
        for (a, open) in [(0.3, 0.4), (0.15, 0.3), (-0.1, 0.2), (-0.3, 0.1), (-0.4, -0.1), (-0.4, -0.3)] {
            ways.learn(7, a, open);
        }
        assert_eq!((ways.of(7), ways.doubt.1), (-1.0, 0));
        for _ in 0..8 {
            ways.learn(7, 0.5, -0.5);
        }
        assert_eq!((ways.of(7), ways.of(8)), (1.0, -1.0));
        for _ in 0..8 {
            ways.learn(7, 0.5, -0.5);
        }
        assert_eq!(ways.of(7), -1.0);
    }

    #[test]
    fn a_door_that_stays_shut_is_felt() {
        let mut shut = Shut::default();
        // One that opens, a little late.
        assert!((0..60).all(|i| !shut.step(i as f32 * 0.03, (i as f32 * 0.03 - 0.1).max(0.0), 0.02)));
        let mut shut = Shut::default();
        assert!(!shut.step(0.1, 0.0, 1.0));
        assert_eq!((0..16).filter(|_| shut.step(0.4, 0.0, 0.02)).count(), 2);
    }

    #[test]
    fn half_floats_read_right() {
        assert_eq!([0, 0x3c00, 0xbc00, 0x3800, 0x7c00].map(half), [0.0, 1.0, -1.0, 0.5, 0.0]);
    }
}
