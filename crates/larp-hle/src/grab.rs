//! Loose things picked up with a hand, held and thrown (LarpCity VR, `hand_grab`).
//!
//! The rules and the title's attach commands are from gta6-vr's vivr/src/grab.rs, how a command is
//! called and the physics calls from viper-community/viper (both GPL-3.0-or-later).
//!
//! The thing hangs from the hand's bone with the title's own attachment. Where it is drawn comes
//! from [`placed`]: it keeps its place in the hand as this mod draws it. What is fixed to the world
//! is found by a small push. [`claim`] is asked by the pad, [`tick`] runs after the title's tick.
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32};

/// The title's script commands (1.0.2.1): the hash each has near its start, and its place.
const ATTACH: (u64, usize) = (0x54F8_6920_9464_42C7, 0x03C0_5B90);
const DETACH: (u64, usize) = (0x4071_352C_9B32_1629, 0x03C0_71E0);
const ATTACHED: (u64, usize) = (0x40A6_3F48_1195_29C5, 0x03C0_DC90);
pub(super) const PLACE: (u64, usize) = (0x53E2_5C7A_DC65_CCAE, 0x03C1_36D0);
const TURN: (u64, usize) = (0x0121_BBE1_6337_CEB2, 0x03C1_4D00);
const WAKE: (u64, usize) = (0x0F1D_F8CF_8EFC_EE52, 0x044F_BB70);
const FROZEN: (u64, usize) = (0xA848_BFF0_F7C2_B682, 0x03C0_DE10);
const FREEZE: (u64, usize) = (0x294E_68AB_8261_0485, 0x03C0_8A00);
const COMMANDS: [(u64, usize); 8] = [ATTACH, DETACH, ATTACHED, PLACE, TURN, WAKE, FROZEN, FREEZE];
/// Its own functions: their first bytes, and their place.
const PHYSICS_COMPONENT: ([u8; 8], usize) = ([0xb8, 0x11, 0x05, 0x00, 0x00, 0x48, 0x8d, 0x15], 0x050B_B780);
const SET_VELOCITY: ([u8; 8], usize) = ([0x56, 0x57, 0x48, 0x83, 0xec, 0x48, 0x48, 0x8b], 0x001E_3B80);
const PICKUP_COMPONENT: ([u8; 8], usize) = ([0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d], 0x00AD_FB80);
const SCRIPT_HANDLE: ([u8; 8], usize) = ([0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec], 0x002A_6520);
const FUNCTIONS: [([u8; 8], usize); 4] = [PHYSICS_COMPONENT, SET_VELOCITY, PICKUP_COMPONENT, SCRIPT_HANDLE];
const OBJECT_POOL: usize = 0x0ABB_E2E8;

/// The middle of the palm from the wrist (ahead, up, right), left and right.
const PALM: [V; 2] = [[0.09, 0.0, 0.03], [0.09, 0.0, -0.03]];
/// How far the palm may be from a thing's box (m), and from the one already in reach.
const REACH: f32 = 0.17;
const REACH_ON: f32 = 0.21;
/// The longest side and the second one of what a hand takes, and the least of that (m).
const LONG: f32 = 1.3;
const WIDE: f32 = 0.75;
const LEAST: f32 = 0.015;
/// The same for what the title keeps frozen: goods, not furniture.
const GOODS_LONG: f32 = 0.95;
const GOODS_WIDE: f32 = 0.60;
/// What stands this near on top of something comes loose with it, this often on top of each other.
const ON_TOP: f32 = 0.05;
const STACK: usize = 4;
/// How deep in the hand its surface sits (m).
const DEEP: f32 = 0.055;
/// The push, how long it has to show, and what counts as moved (m/s, ms, m).
const PUSH: f32 = 0.7;
const PUSH_MS: u64 = 160;
const MOVED: f32 = 0.0003;
/// For how long what did not move is let be: it may have been stuck. The second time it is for good.
const FIXED: Duration = Duration::from_secs(120);
/// Hands or grips not heard of for this long: let go.
const FRESH: Duration = Duration::from_millis(400);
/// A hand not seen for less than this holds on.
const LOST: Duration = Duration::from_millis(250);
/// How much faster than the hand a thing flies, the most, and what only drops it (m/s).
const GAIN: f32 = 1.5;
const MOST: f32 = 22.0;
const SWING: f32 = 0.8;

/// An object of the title: its place in the pool, and which use of that place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Thing {
    pub at: usize,
    slot: usize,
    use_no: u32,
}

#[cfg(test)]
impl Thing {
    pub(super) const NONE: Self = Self { at: 0, slot: 0, use_no: 0 };
}

/// In a hand: the thing's rows and place, seen from the wrist.
type Sits = [V; 4];

enum Hand {
    Empty,
    /// Pushed since then, from this place. The room it took, if it was frozen.
    Pushed(Thing, Instant, V, Option<(V, V)>),
    Held(Thing),
}

/// What did not move when it was pushed.
struct Fixed {
    /// Its model, where it is, when that was, and whether for the second time.
    places: VecDeque<(u64, V, Instant, bool)>,
    /// Models that are built in wherever one was tried, and those a hand has had.
    models: Vec<u64>,
    taken: Vec<u64>,
}
impl Fixed {
    const NONE: Self = Self { places: VecDeque::new(), models: Vec::new(), taken: Vec::new() };
    fn has(&self, hash: u64, at: V, now: Instant) -> bool {
        self.models.contains(&hash) || self.places.iter().any(|f| f.0 == hash && length(sub(f.1, at)) < 0.01 && (f.3 || now.saturating_duration_since(f.2) < FIXED))
    }
    fn stuck(&mut self, hash: u64, at: V, now: Instant) {
        let here = |f: &(u64, V, Instant, bool)| f.0 == hash && length(sub(f.1, at)) < 0.01;
        if self.places.iter().any(|f| f.0 == hash && !here(f)) && !self.taken.contains(&hash) && !self.models.contains(&hash) {
            self.models.push(hash);
        }
        let again = self.places.iter().any(here);
        self.places.retain(|f| !here(f));
        if self.places.len() >= 256 {
            self.places.pop_front();
        }
        self.places.push_back((hash, at, now, again));
    }
    fn took(&mut self, hash: u64) {
        self.models.retain(|&m| m != hash);
        if !self.taken.contains(&hash) {
            self.taken.push(hash);
        }
    }
}

struct Store {
    /// The player's entity and its number, and whether the world stood still.
    player: (usize, u32),
    still: bool,
    /// When it went on again (`now_ms`).
    back: Option<u64>,
    /// When each hand was last seen.
    seen: [Option<Instant>; 2],
    hand: [Hand; 2],
    near: [Option<Thing>; 2],
    was: [bool; 2],
    /// How far the search is, what it has found, what the last one found, and how long it took.
    sweep: usize,
    found: Vec<Thing>,
    around: Vec<Thing>,
    looked: Option<Instant>,
    took: Duration,
    fixed: Fixed,
    /// Where the palms were.
    swing: [VecDeque<(Instant, V)>; 2],
    /// What has a mark.
    marked: Vec<Thing>,
    /// The doors around, and what the hands do with them.
    doors: Vec<door::Door>,
    door_hands: door::Hands,
    door_near: [bool; 2],
    people: people::Hands,
    fists: strike::Fists,
    climb: climb::Climb,
    swim: swim::Swim,
    /// When the title was last asked about a parachute.
    chute: Option<Instant>,
    food: food::Food,
    take: take::Take,
    /// The weapon on the ground that each hand could take, and the one being taken.
    guns: [Option<Thing>; 2],
    picks: take::Picks,
    /// How far each free hand is from what it could take for the title's own prompt.
    offers: [Option<f32>; 2],
    /// And how far from a radio, while the title offers to turn one on.
    radio: [Option<f32>; 2],
    /// Fingers in the front of a machine, while the title offers to use it.
    touch: [take::Touch; 2],
    throw: hurl::Throw,
    fish: fish::Fishing,
    ticked: Option<Instant>,
}
impl Store {
    const fn new(player: (usize, u32)) -> Self {
        Self {
            player,
            still: true,
            back: None,
            seen: [None; 2],
            hand: [Hand::Empty, Hand::Empty],
            near: [None; 2],
            was: [false; 2],
            sweep: 0,
            found: Vec::new(),
            around: Vec::new(),
            looked: None,
            took: Duration::ZERO,
            fixed: Fixed::NONE,
            swing: [VecDeque::new(), VecDeque::new()],
            marked: Vec::new(),
            doors: Vec::new(),
            door_hands: door::Hands::NONE,
            door_near: [false; 2],
            people: people::Hands::NONE,
            fists: strike::Fists::NONE,
            climb: climb::Climb::NONE,
            swim: swim::Swim::NONE,
            chute: None,
            food: food::Food::NONE,
            take: take::Take::NONE,
            guns: [None; 2],
            picks: take::Picks::NONE,
            offers: [None; 2],
            radio: [None; 2],
            touch: [take::Touch { before: None, on: false, new: false }; 2],
            throw: hurl::Throw::NONE,
            fish: fish::Fishing::NONE,
            ticked: None,
        }
    }
}
/// So long after somebody else is the player nobody is touched yet.
const SETTLES: Duration = Duration::from_millis(1500);

/// The world goes on, and with the same player for a while. Not in a menu, and not while a game is
/// loaded: then people and things go without a word, and the title shows somebody for a moment
/// before it is ready.
pub(super) fn settled(base: usize) -> bool {
    static IS: Mutex<((usize, u32), Option<Instant>)> = Mutex::new(((0, 0), None));
    if !crate::vehicle::in_world() {
        return false;
    }
    let is = player_is(base);
    let mut last = IS.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 != is {
        *last = (is, Some(Instant::now()));
    }
    is.0 != 0 && last.1.is_some_and(|at| at.elapsed() > SETTLES)
}
/// The player's entity, and its number.
pub(super) fn player_is(base: usize) -> (usize, u32) {
    let player = read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536).unwrap_or(0);
    (player, read::<u32>(player + 0x9c).filter(|_| player != 0).unwrap_or(0))
}
static STORE: Mutex<Store> = Mutex::new(Store::new((0, 0)));

/// What each hand holds, how it sits there, and where it was last drawn.
static HOLDS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
static SITS: Mutex<[Option<Sits>; 2]> = Mutex::new([None; 2]);
static SHOWN: Mutex<[Option<(Instant, Matrix)>; 2]> = Mutex::new([None; 2]);
/// Something is in reach of the hand; its grip is closed for that; it could take something.
static NEAR: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static CLOSED: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static FREE: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
/// What the marks are on, in the world, and a bit for each in reach.
static MARKS: Mutex<(Vec<(V, bool)>, Option<Instant>)> = Mutex::new((Vec::new(), None));
/// Something the title picks up itself lies at the feet of the player.
static PICKUP: AtomicBool = AtomicBool::new(false);
static GUN_NEAR: AtomicBool = AtomicBool::new(false);
static ASKED: AtomicU64 = AtomicU64::new(0);
static TICKED: AtomicU64 = AtomicU64::new(0);

fn since(at: &AtomicU64) -> Duration {
    let at = at.load(Acquire);
    if at == 0 { Duration::MAX } else { Duration::from_millis(super::now_ms().saturating_sub(at)) }
}

/// Whether that hand (0 left, 1 right) holds something.
pub fn holds(side: usize) -> bool {
    HOLDS[side].load(Acquire) != 0
}

/// Whether the title has something there for its own button, a weapon on the ground for one.
pub fn pickup_near() -> bool {
    PICKUP.load(Acquire) && since(&TICKED) < FRESH
}

/// Whether the right hand, with something in it, reaches for a weapon on the ground.
pub fn gun_near() -> bool {
    GUN_NEAR.load(Acquire) && since(&TICKED) < FRESH
}

/// The grips as the title may have them. One that closes with something in reach is for that, until
/// it opens. `free`: that hand has nothing else to do.
pub fn claim(grips: [bool; 2], free: [bool; 2]) -> [bool; 2] {
    static MINE: Mutex<[Option<bool>; 2]> = Mutex::new([None; 2]);
    let live = (vr::hand_grab() != 0 || vr::hand_take() != 0 || vr::hand_doors() != 0 || vr::hand_people() != 0) && since(&TICKED) < FRESH;
    let mut mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    ASKED.store(super::now_ms(), Release);
    std::array::from_fn(|k| {
        FREE[k].store(free[k], Release);
        // With a line in the water the right one is the crank's, also when it closes on the way there.
        mine[k] = grips[k].then(|| mine[k].unwrap_or(live && (free[k] && NEAR[k].load(Acquire) || k == 1 && fish::cranks_next())));
        CLOSED[k].store(mine[k] == Some(true), Release);
        grips[k] && mine[k] != Some(true)
    })
}

/// They are all where they were.
fn known(base: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| {
        // SAFETY: only read, where the memory is.
        let code = |rva: usize, len: usize| region(base + rva, len, false).then(|| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) });
        let commands = COMMANDS.iter().chain(&door::COMMANDS).filter(|(hash, rva)| code(*rva, 0x400).is_some_and(|c| c.windows(8).any(|w| w == hash.to_le_bytes()))).count();
        let functions = FUNCTIONS.iter().filter(|(bytes, rva)| code(*rva, 8).is_some_and(|c| c == bytes)).count();
        let all = COMMANDS.len() + door::COMMANDS.len();
        let ok = commands == all && functions == FUNCTIONS.len();
        vr::log_msg(&format!("vr: grab: {commands} of {} commands and {functions} of {} functions in place, ready={ok}", all, FUNCTIONS.len()));
        ok
    })
}

/// Whether all of these commands are where they were: each has its hash near its start.
pub(super) fn there(base: usize, commands: &[(u64, usize)]) -> bool {
    commands.iter().all(|(hash, rva)| {
        // SAFETY: only read, where the memory is.
        region(base + rva, 0x100, false) && unsafe { ((base + rva) as *const [u8; 0x100]).read() }.windows(8).any(|w| w == hash.to_le_bytes())
    })
}

/// The argument slots of a command: numbers take one, vectors and entities two.
#[derive(Default)]
pub(super) struct Args(Vec<u64>);
impl Args {
    pub(super) fn slot(mut self, v: u64) -> Self {
        self.0.push(v);
        self
    }
    pub(super) fn yes(self, v: bool) -> Self {
        self.slot(u64::from(v))
    }
    pub(super) fn vector(self, v: V) -> Self {
        self.slot(u64::from(v[0].to_bits()) | u64::from(v[1].to_bits()) << 32).slot(u64::from(v[2].to_bits()))
    }
    pub(super) fn entity(self, h: [u64; 2]) -> Self {
        self.slot(h[0]).slot(h[1])
    }
}

/// Calls one of [`COMMANDS`]. Its first result.
///
/// # Safety
/// [`known`], after the title's tick, with the arguments of that command and live entities.
pub(super) unsafe fn run(base: usize, command: (u64, usize), args: Args, results: u32) -> u64 {
    #[repr(C)]
    struct Context {
        args: *mut u64,
        result: *mut u64,
        arg_count: u32,
        result_count: u32,
    }
    #[repr(C, align(16))]
    struct Slots<const N: usize>([u64; N]);
    let (mut a, mut r) = (Slots([0u64; 32]), Slots([0u64; 8]));
    a.0[..args.0.len()].copy_from_slice(&args.0);
    let mut context = Context { args: a.0.as_mut_ptr(), result: r.0.as_mut_ptr(), arg_count: args.0.len() as u32, result_count: results };
    // SAFETY: the caller's; the handler takes this context alone.
    let handler: extern "system" fn(*mut Context) = unsafe { std::mem::transmute(base + command.1) };
    handler(&mut context);
    r.0[0]
}

/// What the title's commands know an entity by.
pub(super) fn handle(base: usize, entity: usize) -> [u64; 2] {
    let mut out = [0u64; 2];
    // SAFETY: a live entity, and the function was checked.
    let of: extern "system" fn(usize, *mut [u64; 2], i32) = unsafe { std::mem::transmute(base + SCRIPT_HANDLE.1) };
    of(entity, &mut out, 2);
    out
}

/// The part of it that moves, 0 for what has none.
fn physics(base: usize, entity: usize) -> usize {
    // SAFETY: as in `handle`; what has no physics gives 0.
    let of = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + PHYSICS_COMPONENT.1) };
    read::<u32>(entity + 0x9c).map_or(0, |id| of(id))
}

pub(super) fn set_velocity(base: usize, entity: usize, v: V) -> bool {
    #[repr(C, align(16))]
    struct Four([f32; 4]);
    let physics = physics(base, entity);
    if physics == 0 {
        return false;
    }
    let v = Four([v[0], v[1], v[2], 0.0]);
    // SAFETY: that component, of a live entity.
    let set = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, *const Four)>(base + SET_VELOCITY.1) };
    set(physics, &v);
    true
}

/// Whether the title keeps it where it is.
fn frozen(base: usize, t: Thing) -> bool {
    // SAFETY: takes the entity and gives a yes or no.
    unsafe { run(base, FROZEN, Args::default().entity(handle(base, t.at)), 1) as u32 != 0 }
}
fn freeze(base: usize, t: Thing, on: bool) {
    // SAFETY: a live object and a yes or no.
    unsafe { run(base, FREEZE, Args::default().entity(handle(base, t.at)).yes(on), 0) };
}

/// The room something takes that is small enough to be taken.
fn room(t: Thing) -> Option<(V, V)> {
    let (_, lo, hi) = model(t).filter(|m| goods(m.1, m.2))?;
    spans(&read::<Matrix>(t.at + 0x40)?, lo, hi)
}

/// Lets loose what stood on something that was taken away, and what stands on that.
fn topple(base: usize, pool: &Pool, around: &[Thing], t: Thing, from: (V, V)) {
    let near: Vec<_> = around.iter().filter(|o| **o != t && pool.alive(**o)).filter_map(|&o| Some((o, room(o)?))).filter(|o| length(sub(o.1.0, from.0)) < 2.5).collect();
    let up = stands_on(&near.iter().map(|o| o.1).collect::<Vec<_>>(), from);
    let gone = up.into_iter().map(|i| near[i].0).filter(|&o| loose(base, o) && frozen(base, o)).inspect(|&o| {
        freeze(base, o, false);
        push(base, o, 0.0);
    }).count();
    if gone > 0 {
        vr::log_msg(&format!("vr: grab: {gone} on top of it came loose"));
    }
}

/// The corners of the box around a thing's box, along the world's axes.
fn spans(rows: &Matrix, lo: V, hi: V) -> Option<(V, V)> {
    let (axes, at) = (basis(*rows)?, world(rows[3]));
    let (middle, half) = (scale(add(lo, hi), 0.5), scale(sub(hi, lo), 0.5));
    let c: V = std::array::from_fn(|i| at[i] + (0..3).map(|k| axes[k][i] * middle[k]).sum::<f32>());
    let h: V = std::array::from_fn(|i| (0..3).map(|k| axes[k][i].abs() * half[k]).sum());
    Some((sub(c, h), add(c, h)))
}

/// Which of these boxes stand on that one, or on one that does.
fn stands_on(all: &[(V, V)], from: (V, V)) -> Vec<usize> {
    let (mut out, mut under): (Vec<usize>, _) = (Vec::new(), vec![from]);
    for _ in 0..STACK {
        let next: Vec<usize> = (0..all.len()).filter(|i| !out.contains(i)).filter(|&i| {
            let (lo, hi) = all[i];
            under.iter().any(|u| (lo[2] - u.1[2]).abs() < ON_TOP && (0..2).all(|k| lo[k] < u.1[k] - 0.01 && hi[k] > u.0[k] + 0.01))
        }).collect();
        under = next.iter().map(|&i| all[i]).collect();
        out.extend(next);
    }
    out
}

/// A thing at rest sleeps, and asleep it takes no velocity: woken first.
fn push(base: usize, t: Thing, up: f32) -> bool {
    // SAFETY: a live object.
    unsafe { run(base, WAKE, Args::default().entity(handle(base, t.at)), 0) };
    set_velocity(base, t.at, [0.0, 0.0, up])
}

pub(super) struct Pool {
    storage: usize,
    stride: usize,
    flags: usize,
    pub slots: usize,
    live: u32,
}
/// How many slots are looked at in one tick.
const PART: usize = 1024;
/// How near things are kept in mind, and how near they are asked for their box (m).
const AROUND: f32 = 5.0;
const CLOSE: f32 = 1.5;
/// Within which of a hand there are marks on them (m), and as far around the feet on what lies this
/// much below the player's own point.
const MARKED: f32 = 1.0;
const GROUND: f32 = 0.6;
/// Their own point may be that much further away than the side they are taken at (m).
const LARGE: f32 = 0.6;
/// Which use of a slot it is.
const USE_NO: u32 = 0x07FE_0000;

impl Pool {
    pub(super) fn objects(base: usize) -> Option<Self> {
        Self::at(base + OBJECT_POOL)
    }
    /// The pool this points to.
    pub(super) fn at(pointer: usize) -> Option<Self> {
        let pool = read::<usize>(pointer).filter(|&p| p >= 65536)?;
        let [stride, slots] = read::<[u32; 2]>(pool + 8)?.map(|v| v as usize);
        let of = Self { storage: read(pool)?, stride, slots, flags: read(pool + 0x28)?, live: read(pool + 0x30)? };
        ((0x80..0x4000).contains(&stride) && (1..200_000).contains(&slots) && of.live != 0).then_some(of)
    }
    pub(super) fn alive(&self, t: Thing) -> bool {
        t.slot < self.slots && read::<u32>(self.flags + t.slot * 4).is_some_and(|f| f & self.live == self.live && f & USE_NO == t.use_no)
    }
    /// Adds to `out` everything in these slots whose own point is this near to one of `points`.
    pub(super) fn near(&self, slots: std::ops::Range<usize>, points: &[V], within: f32, out: &mut Vec<Thing>) {
        let mut page = [0u32; PART];
        let whole = self.slots.checked_mul(self.stride).is_some_and(|len| region(self.storage, len, false));
        let slots = slots.start..slots.end.min(self.slots);
        for from in slots.clone().step_by(PART) {
            let flags = &mut page[..(slots.end - from).min(PART)];
            if !read_words(self.flags + from * 4, flags) {
                continue;
            }
            for (i, f) in flags.iter().enumerate().filter(|(_, f)| *f & self.live == self.live) {
                let slot = from + i;
                let at = self.storage + slot * self.stride;
                // SAFETY: within the title's pool, which was just seen to be there and stays.
                let p = if whole { Some(unsafe { ((at + 0x70) as *const [f32; 4]).read_unaligned() }) } else { read(at + 0x70) };
                let Some(p) = p.map(world) else { continue };
                if points.iter().any(|&q| length(sub(p, q)) < within) {
                    out.push(Thing { at, slot, use_no: f & USE_NO });
                }
            }
        }
    }
}

/// Fills `out` from the title's memory, if all of it is there.
fn read_words(at: usize, out: &mut [u32]) -> bool {
    use windows_sys::Win32::System::{Diagnostics::Debug::ReadProcessMemory, Threading::GetCurrentProcess};
    let (len, mut n) = (size_of_val(out), 0);
    // SAFETY: writes to `out` alone; what is not there makes it fail.
    at >= 65536 && unsafe { ReadProcessMemory(GetCurrentProcess(), at as _, out.as_mut_ptr().cast(), len, &mut n) } != 0 && n == len
}

/// Lets something that rests in the air fall, if it is this model.
pub(super) fn wake(base: usize, t: Thing, name: u64) -> bool {
    /// In its body: 2 while it rests.
    const STATE: usize = 0x156;
    let is = |at: usize, name: u64| read::<usize>(at).filter(|&p| p >= 65536).and_then(|p| read::<u64>(p + 0x60)) == Some(name);
    let rests = |at: usize| read::<usize>(at + 0x38).filter(|&p| p >= 65536).and_then(|p| read::<u8>(p + STATE)) == Some(2);
    let named = is(t.at + 0x20, name);
    if named && rests(t.at) {
        // SAFETY: something of the title that was just seen to be there, on the title's own thread.
        unsafe { run(base, WAKE, Args::default().entity(handle(base, t.at)), 0) };
    }
    named
}

/// Whether it is part of the building: what the title knows of its body says how firmly it is fixed
/// there, 0 for what lies or stands by itself. Measured in a store and a house on 2027-01-01: of 126
/// models that fall when they are lifted one says more than 0, and 49 of 66 that hang in the air do.
fn built_in(entity: usize) -> bool {
    const BODY: usize = 0x38;
    const DEFINITION: usize = 0x1a8;
    const HELD_BY: usize = 0xbc;
    let pointer = |at: usize| read::<usize>(at).filter(|&p| p >= 65536);
    let Some(body) = pointer(entity + BODY) else { return true };
    pointer(body + DEFINITION).and_then(|d| read::<f32>(d + HELD_BY)).is_some_and(|by| by.is_finite() && by != 0.0)
}

/// A thing's model: its name's hash and the corners of its box.
fn model(t: Thing) -> Option<(u64, V, V)> {
    model_of(t.at)
}
pub(super) fn model_of(entity: usize) -> Option<(u64, V, V)> {
    let info = read::<usize>(entity + 0x20).filter(|&p| p >= 65536)?;
    let b = model_bounds(info)?;
    let (middle, least) = ([b[0], b[1], b[2]], [b[4], b[5], b[6]]);
    Some((read::<u64>(info + 0x60)?, least, sub(scale(middle, 2.0), least)))
}

/// Whether a hand can take something of this box.
fn fits(lo: V, hi: V) -> bool {
    let mut s = sub(hi, lo);
    s.sort_by(|a, b| b.total_cmp(a));
    s.iter().all(|v| v.is_finite()) && s[0] <= LONG && s[1] <= WIDE && s[1] >= LEAST && s[2] >= 0.0
}

/// The same for what is frozen.
fn goods(lo: V, hi: V) -> bool {
    let mut s = sub(hi, lo);
    s.sort_by(|a, b| b.total_cmp(a));
    fits(lo, hi) && s[0] <= GOODS_LONG && s[1] <= GOODS_WIDE
}

/// The point of the box nearest to `p`, then a little towards its middle: the fingers go round it.
fn nearest(lo: V, hi: V, p: V) -> V {
    std::array::from_fn(|i| p[i].clamp(lo[i], hi[i].max(lo[i])))
}
fn inside(lo: V, hi: V, p: V) -> V {
    let d = sub(hi, lo);
    let deep = (d[0].min(d[1]).min(d[2]) * 0.5).clamp(0.0, DEEP);
    let to = sub(scale(add(lo, hi), 0.5), p);
    let l = length(to);
    if l > 1e-3 { add(p, scale(to, deep.min(l) / l)) } else { p }
}

/// Where the way from the middle of the box to the eye leaves the box.
fn front(lo: V, hi: V, eye: V) -> V {
    let middle = scale(add(lo, hi), 0.5);
    let way = sub(eye, middle);
    let part = (0..3).map(|i| (hi[i] - lo[i]) * 0.5 / way[i].abs().max(1e-4)).fold(1.0, f32::min);
    add(middle, scale(way, part))
}

/// Whether something at `p` gets a mark, `far` from the nearer hand: near a hand, or on the ground
/// around the player, whose `own` point is a metre above it. One that has one keeps it a bit longer.
fn marked(far: f32, p: V, own: Option<V>, had: bool) -> bool {
    let within = if had { MARKED * 1.1 } else { MARKED };
    let on_the_ground = own.is_some_and(|own| p[2] < own[2] - GROUND && (p[0] - own[0]).hypot(p[1] - own[1]) < within);
    far < within || on_the_ground
}

/// With the camera at `cam`: shows the marks there.
pub(super) fn marks(cam: &Matrix, live: bool) {
    static ON: AtomicBool = AtomicBool::new(false);
    let marks = MARKS.lock().unwrap_or_else(|e| e.into_inner());
    let axes = basis(*cam).filter(|_| live && marks.1.is_some_and(|at| at.elapsed() < FRESH));
    if !ON.swap(axes.is_some(), Relaxed) && axes.is_none() {
        return;
    }
    let seen = axes.map_or(Vec::new(), |[r, f, u]| marks.0.iter().map(|&(p, near)| {
        let d = sub(p, world(cam[3]));
        ([dot(r, d), dot(u, d), -dot(f, d)], near)
    }).collect());
    vr::show_marks(&seen);
}

/// How fast the hand is now, over the last 25 ms and more.
fn speed(swing: &VecDeque<(Instant, V)>) -> V {
    let Some(last) = swing.back() else { return [0.0; 3] };
    let before = swing.iter().rev().find(|s| last.0.saturating_duration_since(s.0) >= Duration::from_millis(25));
    let v = before.map(|b| scale(sub(last.1, b.1), 1.0 / last.0.saturating_duration_since(b.0).as_secs_f32()));
    v.filter(|v| length(*v) < 15.0).unwrap_or([0.0; 3])
}

/// How a thing let go of flies: as fast as the hand was at its fastest within the last moment.
/// `rush`: how fast that was by the headset's own samples.
fn flight(swing: &VecDeque<(Instant, V)>, now: Instant, rush: Option<f32>) -> V {
    let best = rushed(fastest(swing, now), rush);
    let s = length(best);
    if s < SWING { [0.0; 3] } else { scale(best, (s * GAIN).min(MOST) / s) }
}
/// That way, but as fast as the headset itself saw the hand. The title's thread sees it seldom.
pub(super) fn rushed(way: V, rush: Option<f32>) -> V {
    match (unit(way), rush) {
        (Some(way), Some(speed)) => scale(way, speed),
        _ => way,
    }
}
pub(super) fn fastest(swing: &VecDeque<(Instant, V)>, now: Instant) -> V {
    let recent: Vec<_> = swing.iter().filter(|s| now.saturating_duration_since(s.0) < Duration::from_millis(220)).collect();
    let mut best = [0.0; 3];
    for (i, a) in recent.iter().enumerate() {
        let Some(b) = recent[i..].iter().find(|b| b.0.saturating_duration_since(a.0) >= Duration::from_millis(45)) else { break };
        let v = scale(sub(b.1, a.1), 1.0 / b.0.saturating_duration_since(a.0).as_secs_f32());
        // Faster than any arm: the hand was lost and found.
        if length(v).is_finite() && length(v) < 15.0 && length(v) > length(best) {
            best = v;
        }
    }
    best
}

/// The angles (pitch, roll, yaw; radians) the title's commands take for a turn, in order 2.
fn angles(rows: &Matrix) -> V {
    let [r, f, u] = [xyz(rows[0]), xyz(rows[1]), xyz(rows[2])];
    [f[2].clamp(-1.0, 1.0).asin(), (-r[2]).atan2(u[2]), (-f[0]).atan2(f[1])]
}

/// Where a palm is in this frame.
pub(super) fn palm_of(frame: &Frame, k: usize) -> Option<V> {
    let t = frame.targets[k]?;
    Some(Pose::new(frame.body, t.wrist, t.rotation)?.palm(k))
}

/// The wrist in the world, and from its axes to the world's and back.
#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub(super) origin: V,
    axes: [V; 3],
    rotation: Q,
}
impl Pose {
    pub(super) fn new(body: Matrix, wrist: V, rotation: Q) -> Option<Self> {
        let axes = basis(body)?;
        let origin = add(world(body[3]), std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * wrist[k]).sum()));
        Some(Self { origin, axes, rotation })
    }
    pub(super) fn out(&self, v: V) -> V {
        let v = qrot(self.rotation, v);
        std::array::from_fn(|i| (0..3).map(|k| self.axes[k][i] * v[k]).sum())
    }
    pub(super) fn back(&self, v: V) -> V {
        qrot(conj(self.rotation), self.axes.map(|a| dot(a, v)))
    }
    pub(super) fn palm(&self, side: usize) -> V {
        add(self.origin, self.out(PALM[side]))
    }
    fn fingers(&self, side: usize) -> V {
        add(self.origin, scale(self.out(PALM[side]), take::FINGERS))
    }
    /// How a thing at `rows` sits, once its surface is at the palm.
    fn sits(&self, side: usize, rows: &Matrix, lo: V, hi: V) -> Option<Sits> {
        let axes = basis(*rows)?;
        let (at, palm) = (world(rows[3]), self.palm(side));
        let p = axes.map(|a| dot(a, sub(palm, at)));
        let touch = inside(lo, hi, nearest(lo, hi, p));
        let touch: V = std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * touch[k]).sum());
        let [r, f, u] = axes.map(|a| self.back(a));
        let from = self.back(sub(sub(palm, touch), self.origin));
        (length(from) < 2.0).then_some([r, f, u, from])
    }
    fn place(&self, sits: &Sits, mut rows: Matrix) -> Option<Matrix> {
        for i in 0..3 {
            rows[i][..3].copy_from_slice(&self.out(sits[i]));
        }
        let sector = sub(world(rows[3]), xyz(rows[3]));
        rows[3][..3].copy_from_slice(&sub(add(self.origin, self.out(sits[3])), sector));
        rows.iter().all(|r| r[..3].iter().all(|x| x.is_finite())).then_some(rows)
    }
}

/// Where to draw `entity`, if a hand holds it.
pub(super) fn placed(entity: usize, player: usize, wrists: &[Option<Motion>; 2], frame: &Frame, rows: Matrix) -> Option<Matrix> {
    let side = HOLDS.iter().position(|h| h.load(Acquire) == entity)?;
    let sits = SITS.lock().unwrap_or_else(|e| e.into_inner())[side]?;
    let posed = wrists[side].as_ref().filter(|w| w.player == player && w.when.elapsed() < Duration::from_millis(300));
    let (wrist, rotation) = posed.map(|w| (w.motion.to, w.motion.rotation)).or_else(|| frame.targets[side].map(|t| (t.wrist, t.rotation)))?;
    let new = Pose::new(frame.body, wrist, rotation)?.place(&sits, rows)?;
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())[side] = Some((Instant::now(), new));
    Some(new)
}

fn chatty() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_GRAB_LOG").as_deref() == Ok("1"))
}

/// Hangs the thing from the hand's bone.
fn take(base: usize, player: usize, t: Thing, side: usize, pose: &Pose, lookup: extern "system" fn(u32) -> usize) -> bool {
    let bone = BONES.lock().unwrap_or_else(|e| e.into_inner()).0.iter().position(|n| n == ["skel_l_hand", "skel_r_hand"][side]);
    let (Some(bone), Some((hash, lo, hi)), Some(rows)) = (bone, model(t), read::<Matrix>(t.at + 0x40)) else { return false };
    let Some(sits) = pose.sits(side, &rows, lo, hi) else { return false };
    SITS.lock().unwrap_or_else(|e| e.into_inner())[side] = Some(sits);
    SHOWN.lock().unwrap_or_else(|e| e.into_inner())[side] = None;
    HOLDS[side].store(t.at, Release);
    let args = Args::default().entity(handle(base, t.at)).entity(handle(base, player)).slot(bone as u64);
    let args = args.vector([0.0; 3]).vector([0.0; 3]).yes(false).yes(false).yes(false).yes(false).slot(2);
    // SAFETY: the command's own arguments, both entities live.
    unsafe { run(base, ATTACH, args, 0) };
    let record = read::<u32>(t.at + 0x9c).map_or(0usize, |id| lookup(id));
    let pair = read::<u32>(record.wrapping_add(0x148)).unwrap_or(0);
    let ours = attached_to(record, player);
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    if TAKEN.fetch_add(1, Relaxed) < 60 {
        let d = sub(hi, lo);
        vr::log_msg(&format!("vr: grab: side={side} took {hash:016x} box={d:.2?} bone={bone} hangs={ours} on={} own={} sits={:.2?}", pair as i16, (pair >> 16) as i16, sits[3]));
    }
    if !ours {
        drop_it(base, side, t);
    }
    ours
}

/// Takes it off the hand's bone, and no more.
fn drop_it(base: usize, side: usize, t: Thing) {
    HOLDS[side].store(0, Release);
    // SAFETY: the command's own arguments and a live object.
    unsafe { run(base, DETACH, Args::default().entity(handle(base, t.at)).yes(true).yes(true), 0) };
}

/// Whether the title has it hanging on something.
pub(super) fn hangs(base: usize, entity: usize) -> bool {
    // SAFETY: takes a live entity and gives a yes or no.
    unsafe { run(base, ATTACHED, Args::default().entity(handle(base, entity)), 1) as u32 != 0 }
}
/// Takes it off what the title has it on and lets it fly from there. Whether it does.
///
/// It is not placed first: what comes out of the title's own hand then stands 0.9 m lower and does
/// not take the velocity.
pub(super) fn release(base: usize, entity: usize, v: V) -> bool {
    let e = handle(base, entity);
    // SAFETY: each command with its own arguments and a live object.
    unsafe {
        run(base, DETACH, Args::default().entity(e).yes(true).yes(true), 0);
        run(base, WAKE, Args::default().entity(e), 0);
    }
    set_velocity(base, entity, v) && !hangs(base, entity)
}
/// Puts something that is free there, with this velocity.
pub(super) fn fling(base: usize, entity: usize, at: V, v: V) -> bool {
    // SAFETY: the command's own arguments and a live object.
    unsafe { run(base, PLACE, Args::default().entity(handle(base, entity)).vector(at).yes(false).yes(false).yes(false).slot(0), 0) };
    set_velocity(base, entity, v)
}

/// Lets go of it where it is seen, with this velocity.
fn let_go(base: usize, side: usize, t: Thing, v: V) {
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner())[side].take().filter(|s| s.0.elapsed() < Duration::from_millis(300));
    drop_it(base, side, t);
    let e = handle(base, t.at);
    // SAFETY: each command with its own arguments and a live object.
    unsafe {
        if let Some((_, rows)) = shown {
            run(base, PLACE, Args::default().entity(e).vector(world(rows[3])).yes(false).yes(false).yes(false).slot(0), 0);
            run(base, TURN, Args::default().entity(e).vector(angles(&rows)).slot(2).yes(true), 0);
        }
    }
    let given = push(base, t, 0.0) && set_velocity(base, t.at, v);
    static GONE: AtomicUsize = AtomicUsize::new(0);
    if GONE.fetch_add(1, Relaxed) < 60 {
        let turned = read::<Matrix>(t.at + 0x40).zip(shown).map(|(now, (_, rows))| {
            let off = |i: usize| dot(xyz(now[i]), xyz(rows[i])).clamp(-1.0, 1.0).acos().to_degrees();
            (length(sub(world(now[3]), world(rows[3]))), off(0).max(off(1)).max(off(2)))
        });
        vr::log_msg(&format!("vr: grab: side={side} let go at {:.1} m/s {v:.1?} given={given} drawn={} off={turned:.3?}", length(v), shown.is_some()));
    }
}


/// After the title's own tick, on its thread.
pub fn tick(lookup: extern "system" fn(u32) -> usize) {
    let base = BASE.load(Acquire);
    let (things, doors) = (vr::hand_grab() != 0, vr::hand_doors() != 0);
    let on = things || doors || vr::hand_people() != 0 || vr::hand_climb() != 0 || vr::hand_swim() != 0 || vr::hand_chute() != 0 || vr::hand_food() != 0 || vr::hand_take() != 0 || vr::hand_throws() != 0 || strike::on() || strike::swings();
    if base == 0 || (!on && !holds(0) && !holds(1)) || !known(base) {
        return;
    }
    let Ok(mut store) = STORE.try_lock() else { return };
    let s = &mut *store;
    let now = Instant::now();
    TICKED.store(super::now_ms(), Release);
    if !settled(base) {
        (s.still, s.back) = (true, None);
        larp_game::prompts::within_reach(None);
        larp_game::prompts::on_the_crank(false);
        return;
    }
    let is = player_is(base);
    let player = is.0;
    let Some(pool) = Pool::objects(base) else { return };
    if is != s.player {
        // Nobody there, or someone else: what the last one held stays behind.
        for (k, hand) in s.hand.iter().enumerate() {
            match hand {
                Hand::Held(t) if pool.alive(*t) => drop_it(base, k, *t),
                _ => HOLDS[k].store(0, Release),
            }
        }
        let fixed = std::mem::replace(&mut s.fixed, Fixed::NONE);
        *s = Store { fixed, ..Store::new(is) };
    }
    if s.still {
        // What a closed hand has stays in it: its grip and its place have to be known again first.
        let back = *s.back.get_or_insert_with(super::now_ms);
        let known = ASKED.load(Acquire) > back + 20 && ACTOR.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|f| f.player == player && f.when.elapsed() < FRESH);
        if !known && super::now_ms() < back + LOST.as_millis() as u64 {
            return;
        }
        s.still = false;
        s.seen = [Some(now); 2];
        s.swing.iter_mut().for_each(VecDeque::clear);
        s.fists.rest(base, player, now);
    }
    for (k, _) in climb::tick(&mut s.climb, base, player, now).into_iter().enumerate().filter(|(_, held)| *held) {
        vr::pulse(k, 0.5, 40);
    }
    for (k, _) in swim::tick(&mut s.swim, base, player, now).into_iter().enumerate().filter(|(_, begun)| *begun) {
        vr::pulse(k, 0.25, 60);
    }
    chute::tick(&mut s.chute, base, player, now);
    let frame = (*ACTOR.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| on && f.player == player && f.when.elapsed() < FRESH && !vr::in_vehicle());
    let asked = since(&ASKED) < FRESH;
    let free: [bool; 2] = std::array::from_fn(|k| asked && FREE[k].load(Acquire));
    let closed: [bool; 2] = std::array::from_fn(|k| asked && CLOSED[k].load(Acquire));
    let poses: [Option<Pose>; 2] = std::array::from_fn(|k| frame.and_then(|f| f.targets[k].and_then(|t| Pose::new(f.body, t.wrist, t.rotation))).filter(|_| free[k]));
    // The hand with the food in it is not a free one.
    let palms = std::array::from_fn(|k| frame.and_then(|f| f.targets[k].and_then(|t| Pose::new(f.body, t.wrist, t.rotation))).map(|p| p.palm(k)));
    let palms: [Option<V>; 2] = palms;
    s.food.tick(base, player, palms, closed, frame.map(|f| (f.when, f.view)), now);
    if s.throw.tick(base, player, frame.zip(palms[1]).map(|(f, p)| (f.when, p)), frame.map(|f| f.view), now) {
        vr::pulse(1, 0.4, 40);
    }
    let own = read::<[f32; 4]>(player + 0x70).map_or([0.0; 3], world);
    people::watch_scenes(base, player, own, now);
    if !s.fish.catch(base, player, own, |within| s.people.animals(base, own, within), now) {
        s.fish.tick(base, closed[1], frame.map(|f| f.view), own, now);
    } else {
        larp_game::prompts::on_the_crank(false);
    }
    s.throw.meets(base, player, |at| s.people.find(base, player, own, at), now);
    let mut presses = [false; 2];
    for k in 0..2 {
        if poses[k].is_some() {
            s.seen[k] = Some(now);
        }
        // A hand out of sight for a moment keeps what it has.
        let there = s.seen[k].is_some_and(|at| now.saturating_duration_since(at) < LOST);
        let swing = &mut s.swing[k];
        match (poses[k], frame) {
            (Some(p), Some(f)) if swing.back().is_none_or(|b| f.when > b.0) => swing.push_back((f.when, p.palm(k))),
            _ if there => {}
            _ => swing.clear(),
        }
        while swing.len() > 40 {
            swing.pop_front();
        }
        let pressed = closed[k] && !s.was[k];
        s.was[k] = closed[k];
        presses[k] = pressed;
        if (s.food.reaches[k] || s.food.pages[k]) && matches!(s.hand[k], Hand::Empty) {
            s.near[k] = None;
            if pressed && s.food.reaches[k] {
                s.food.closes(k);
                vr::pulse(k, 0.7, 60);
            }
        }
        if let Some(t) = s.guns[k].filter(|t| pool.alive(*t) && matches!(s.hand[k], Hand::Empty)) {
            s.near[k] = None;
            if pressed {
                s.picks.take(base, player, t.at, now);
                vr::pulse(k, 0.7, 60);
            }
        }
        s.hand[k] = match std::mem::replace(&mut s.hand[k], Hand::Empty) {
            Hand::Held(t) if !pool.alive(t) => {
                HOLDS[k].store(0, Release);
                Hand::Empty
            }
            Hand::Held(t) if closed[k] && there => Hand::Held(t),
            Hand::Held(t) => {
                let v = if there { flight(&s.swing[k], now, vr::hand_rush(k)) } else { [0.0; 3] };
                let_go(base, k, t, v);
                vr::pulse(k, 0.25, 30);
                Hand::Empty
            }
            Hand::Pushed(t, at, from, was_frozen) if pool.alive(t) => {
                let here = read::<[f32; 4]>(t.at + 0x70).map_or(from, world);
                if length(sub(here, from)) > MOVED {
                    match poses[k].filter(|_| closed[k]) {
                        Some(pose) if take(base, player, t, k, &pose, lookup) => {
                            vr::pulse(k, 0.7, 60);
                            s.fixed.took(model(t).map_or(0, |m| m.0));
                            if let Some(room) = was_frozen {
                                topple(base, &pool, &s.around, t, room);
                            }
                            Hand::Held(t)
                        }
                        _ => Hand::Empty,
                    }
                } else if now.saturating_duration_since(at) > Duration::from_millis(PUSH_MS) {
                    let hash = model(t).map_or(0, |m| m.0);
                    static STUCK: AtomicUsize = AtomicUsize::new(0);
                    if STUCK.fetch_add(1, Relaxed) < 30 {
                        vr::log_msg(&format!("vr: grab: side={k} {hash:016x} does not move"));
                    }
                    s.fixed.stuck(hash, here, now);
                    s.near[k] = None;
                    if was_frozen.is_some() {
                        freeze(base, t, true);
                    }
                    Hand::Empty
                } else {
                    push(base, t, PUSH);
                    Hand::Pushed(t, at, from, was_frozen)
                }
            }
            _ => match s.near[k].filter(|t| pressed && pool.alive(*t)) {
                Some(t) => {
                    let was_frozen = room(t).filter(|_| frozen(base, t));
                    if was_frozen.is_some() {
                        freeze(base, t, false);
                    }
                    let from = read::<[f32; 4]>(t.at + 0x70).map_or([0.0; 3], world);
                    if push(base, t, PUSH) { Hand::Pushed(t, now, from, was_frozen) } else { Hand::Empty }
                }
                None => Hand::Empty,
            },
        };
    }
    s.picks.tick(base, player, now);
    let empty = |k: usize| matches!(s.hand[k], Hand::Empty) && s.guns[k].is_none() && !food::full(k) && !s.food.reaches[k] && !s.food.pages[k] && !s.people.busy(k);
    let offers = std::array::from_fn(|k| s.offers[k].filter(|_| empty(k)));
    // What lies loose the hand itself takes.
    let takes = std::array::from_fn(|k| presses[k] && s.near[k].is_none() || std::mem::take(&mut s.touch[k].new) && empty(k));
    let holds = std::array::from_fn(|k| closed[k] || s.touch[k].on);
    let radio = std::array::from_fn(|k| s.radio[k].filter(|_| empty(k)));
    // A door the hand moves itself: the title's button would have the player walk through it.
    let doorway = std::array::from_fn(|k| empty(k) && (s.door_near[k] || s.door_hands.holds(k)));
    s.take.tick(offers, doorway, radio, takes, holds, s.food.packs(), now);
    let dt = s.ticked.replace(now).map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32()).min(0.05);
    let feet = frame.and_then(|_| read::<[f32; 4]>(player + 0x70)).map(world);
    let mut hands: [door::Palm; 2] = std::array::from_fn(|k| door::Palm {
        // A thing goes first.
        palm: poses[k].map(|p| p.palm(k)).or_else(|| s.seen[k].filter(|at| now.saturating_duration_since(*at) < LOST).and(s.swing[k].back()).map(|b| b.1))
            .filter(|_| matches!(s.hand[k], Hand::Empty) && s.near[k].is_none()),
        speed: speed(&s.swing[k]),
        flung: flight(&s.swing[k], now, vr::hand_rush(k)),
        closed: closed[k],
        pressed: presses[k],
    });
    // Then somebody, then a door.
    let felt = s.people.step(base, player, feet, hands, now);
    let hits = if let Some((feet, frame)) = feet.zip(frame) {
        let hand = |k: usize| palms[k].filter(|_| matches!(s.hand[k], Hand::Empty) && !s.people.holds_on(k) && !s.door_hands.holds(k) );
        s.fists.step(base, player, feet, [hand(0), hand(1)], strike::edge(&frame), &frame.view, s.people.around(), now)
    } else {
        s.fists.rest(base, player, now);
        [None; 2]
    };
    for k in 0..2 {
        if let Some((strength, ms)) = hits[k].or(felt[k]) {
            vr::pulse(k, strength, ms);
        }
        if !doors || s.people.busy(k) {
            hands[k].palm = None;
        }
    }
    let had = (s.door_near, [0, 1].map(|k| s.door_hands.holds(k)));
    s.door_near = s.door_hands.step(base, &s.doors, |d| pool.alive(d.t), hands, dt);
    if s.door_hands.breaks {
        vr::press(vr::Presses::X, 250);
    }
    for k in 0..2 {
        if s.door_hands.stops[k] {
            vr::pulse(k, 0.8, 30);
        } else if s.door_hands.holds(k) != had.1[k] {
            vr::pulse(k, if had.1[k] { 0.25 } else { 0.7 }, 40);
        } else if s.door_near[k] && !had.0[k] {
            vr::pulse(k, 0.35, 50);
        }
        NEAR[k].store(s.near[k].is_some() || s.door_near[k] || s.people.busy(k) || s.food.reaches[k] || s.food.pages[k] || s.take.reaches[k] || s.take.plays[k] || s.guns[k].is_some() || k == 1 && s.fish.reaches, Release);
    }
    // There are tens of thousands of them, most of them far away: a part each time.
    let began = Instant::now();
    let points: Vec<V> = (0..2).filter_map(|k| poses[k].map(|p| p.palm(k))).chain(feet).collect();
    if let Some(feet) = feet {
        pool.near(s.sweep..s.sweep + PART, &[feet], AROUND, &mut s.found);
    }
    s.sweep += PART;
    if s.sweep >= pool.slots {
        s.sweep = 0;
        s.around = std::mem::take(&mut s.found);
        s.doors.clear();
        if doors {
            s.doors.extend(s.around.iter().filter(|t| pool.alive(**t)).filter_map(|&t| {
                let (_, lo, hi) = model(t)?;
                door::Door::of(base, t, lo, hi)
            }));
        }
    }
    s.took = s.took.max(began.elapsed());
    if s.looked.is_none_or(|at| now.saturating_duration_since(at) > Duration::from_millis(50)) {
        s.looked = Some(now);
        let within = if vr::hand_marks() != 0 && vr::current_weapon() == 0 { f32::max(CLOSE, MARKED + LARGE) } else { CLOSE };
        let close = |t: &&Thing| pool.alive(**t) && read::<[f32; 4]>(t.at + 0x70).map(world).is_some_and(|p| points.iter().any(|&q| length(sub(p, q)) < within));
        let at_hand = |t: &Thing| read::<[f32; 4]>(t.at + 0x70).map(world).is_some_and(|p| points.iter().any(|&q| length(sub(p, q)) < CLOSE));
        let near: Vec<Thing> = if things || vr::hand_take() != 0 { s.around.iter().filter(close).copied().collect() } else { Vec::new() };
        PICKUP.store(near.iter().any(|t| read::<u32>(t.at + 0x9c).is_some_and(|id| is_pickup(base, id)) && at_hand(t)), Release);
        let had = s.guns;
        s.guns = palms.map(|palm| {
            let palm = palm.filter(|_| vr::hand_take() != 0)?;
            let far = |t: &Thing| read::<[f32; 4]>(t.at + 0x70).map(|p| length(sub(world(p), palm))).filter(|far| *far < take::LIES);
            let lies = |t: &Thing| read::<u32>(t.at + 0x9c).is_some_and(|id| is_pickup(base, id) && gunplay::on_its_own(id));
            near.iter().filter_map(|t| Some((far(t)?, *t))).filter(|(_, t)| lies(t)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
        });
        GUN_NEAR.store(s.guns[1].is_some(), Release);
        for k in (0..2).filter(|&k| s.guns[k].is_some() && s.guns[k] != had[k]) {
            vr::pulse(k, 0.35, 50);
        }
        look(base, s, &pool, near, poses, closed, frame.map(|f| world(f.view[3])), now);
    }
}

/// Finds what is in reach of the open hands among `things`.
#[allow(clippy::too_many_arguments)]
fn look(base: usize, s: &mut Store, pool: &Pool, things: Vec<Thing>, poses: [Option<Pose>; 2], closed: [bool; 2], eye: Option<V>, now: Instant) {
    let seeks: [bool; 2] = std::array::from_fn(|k| vr::hand_grab() != 0 && poses[k].is_some() && !closed[k] && matches!(s.hand[k], Hand::Empty));
    let palms: Vec<V> = (0..2).filter(|&k| seeks[k]).filter_map(|k| poses[k].map(|p| p.palm(k))).collect();
    let took = std::mem::take(&mut s.took);

    // Each: how near its box is to a palm.
    let boxes: Vec<_> = things.iter().filter_map(|&t| Some((t, model(t)?, read::<Matrix>(t.at + 0x40)?))).collect();
    for k in 0..2 {
        // Next to what: the title's prompts do not say what they are about.
        let mut next: Vec<(f32, usize)> = Vec::new();
        if let Some(pose) = poses[k].filter(|_| vr::hand_take() != 0) {
            let palm = pose.palm(k);
            let by_door = s.door_near[k] || s.door_hands.holds(k);
            let small = |lo: &V, hi: &V| sub(*hi, *lo).iter().all(|s| *s < take::SMALL);
            next.extend(boxes.iter().filter(|(t, (_, lo, hi), _)| !by_door || small(lo, hi) && !s.doors.iter().any(|d| d.t.at == t.at)).filter_map(|(t, (_, lo, hi), rows)| {
                let axes = basis(*rows)?;
                let p = axes.map(|a| dot(a, sub(palm, world(rows[3]))));
                let far = length(sub(p, nearest(*lo, *hi, p)));
                let lies = far < take::LIES && read::<u32>(t.at + 0x9c).is_some_and(|id| is_pickup(base, id));
                (sub(*hi, *lo).iter().all(|s| *s < take::LARGE) && (far < take::NEXT_TO || lies)).then_some((far, t.at))
            }));
            next.sort_by(|a, b| a.0.total_cmp(&b.0));
        }
        // The title offers to take something, and there is something small: a chair beside it does not count.
        let offered = larp_game::prompts::shown(take::Y) && next.iter().take(6).any(|&(far, at)| {
            far < take::SMALL_AT && boxes.iter().any(|(t, (_, lo, hi), _)| t.at == at && sub(*hi, *lo).iter().all(|s| *s < take::SMALL)) && !hangs(base, at)
        });
        s.radio[k] = next.iter().filter(|_| larp_game::prompts::shown(take::LEFT)).find(|&&(far, at)| {
            far < take::RADIO_AT && boxes.iter().any(|(t, (_, lo, hi), _)| t.at == at && take::like_a_radio(sub(*hi, *lo)))
        }).map(|n| n.0);
        // Fingers in the front of a machine press it. In a fridge or on a shelf the hand is after the goods.
        let size = |at: usize| boxes.iter().find(|(t, _, _)| t.at == at).map(|(_, (_, lo, hi), _)| sub(*hi, *lo));
        let goods = next.iter().any(|n| size(n.1).is_some_and(|s| s.iter().all(|s| *s < take::SMALL)) && !hangs(base, n.1));
        let front = poses[k].filter(|_| larp_game::prompts::shown(take::Y) && !goods).and_then(|pose| {
            let tip = pose.fingers(k);
            boxes.iter().filter(|(t, (_, lo, hi), _)| next.iter().any(|n| n.1 == t.at) && take::like_a_machine(sub(*hi, *lo))).filter_map(|(_, (_, lo, hi), rows)| {
                let axes = basis(*rows)?;
                let p = axes.map(|a| dot(a, sub(tip, world(rows[3]))));
                Some(length(sub(p, nearest(*lo, *hi, p))))
            }).min_by(f32::total_cmp)
        });
        let body = read::<[f32; 4]>(s.player.0 + 0x70).map(world);
        s.touch[k].step(front, poses[k].zip(body).map_or(0.0, |(p, b)| { let d = sub(p.palm(k), b); d[0].hypot(d[1]) }));
        s.offers[k] = next.into_iter().take(6).find(|n| !hangs(base, n.1)).map(|n| n.0);
        let had = s.near[k];
        s.near[k] = poses[k].filter(|_| seeks[k]).and_then(|pose| {
            let palm = pose.palm(k);
            let mut reach: Vec<(f32, Thing)> = boxes.iter().filter_map(|(t, (hash, lo, hi), rows)| {
                let axes = basis(*rows)?;
                let at = world(rows[3]);
                let p = axes.map(|a| dot(a, sub(palm, at)));
                let far = length(sub(p, nearest(*lo, *hi, p)));
                let fixed = s.fixed.has(*hash, at, now);
                let mine = HOLDS.iter().any(|h| h.load(Acquire) == t.at);
                let in_the_way = offered && sub(*hi, *lo).iter().any(|s| *s >= take::SMALL);
                (fits(*lo, *hi) && !fixed && !mine && !in_the_way && far < if had == Some(*t) { REACH_ON } else { REACH } && (s.fixed.taken.contains(hash) || !built_in(t.at))).then_some((far, *t))
            }).collect();
            reach.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Hats, phones and what a passer-by carries hang on someone.
            reach.into_iter().map(|r| r.1).find(|t| loose(base, *t))
        });
        // Goods on a shelf that the title sells are its own affair, and a radio is played, not carried off.
        if s.take.plays[k] || s.take.reaches[k] && s.near[k].is_some_and(|t| frozen(base, t)) {
            s.near[k] = None;
        }
        if s.near[k].is_some() && s.near[k] != had {
            vr::pulse(k, 0.35, 50);
        }
    }
    let own = read::<[f32; 4]>(s.player.0 + 0x70).map(world);
    let shown = eye.filter(|_| vr::hand_marks() != 0 && !palms.is_empty() && vr::current_weapon() == 0 && !vr::radial_wheel_open()).map(|eye| {
        // What is in reach, then the nearest.
        let mut all: Vec<_> = boxes.iter().filter(|(t, (_, lo, hi), _)| fits(*lo, *hi) && !HOLDS.iter().any(|h| h.load(Acquire) == t.at)).filter_map(|(t, (hash, lo, hi), rows)| {
            let (axes, at) = (basis(*rows)?, world(rows[3]));
            if s.fixed.has(*hash, at, now) {
                return None;
            }
            let p = front(*lo, *hi, axes.map(|a| dot(a, sub(eye, at))));
            let p = add(at, std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * p[k]).sum()));
            let far = palms.iter().map(|&q| length(sub(p, q))).fold(f32::MAX, f32::min);
            let reached = s.near.contains(&Some(*t));
            (reached || marked(far, p, own, s.marked.contains(t)) && (s.fixed.taken.contains(hash) || !built_in(t.at))).then_some((reached, far, *t, p))
        }).collect();
        all.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
        all.truncate(2 * vr::MARKS);
        all.retain(|m| m.0 || loose(base, m.2));
        all.truncate(vr::MARKS);
        all
    }).unwrap_or_default();
    s.marked = shown.iter().map(|m| m.2).collect();
    let crank = s.fish.mark().filter(|_| vr::hand_marks() != 0);
    let marks: Vec<_> = crank.into_iter().chain(shown.iter().map(|m| (m.3, m.0))).take(vr::MARKS).collect();
    let fresh = (!marks.is_empty()).then_some(now);
    *MARKS.lock().unwrap_or_else(|e| e.into_inner()) = (marks, fresh);
    if chatty() {
        static SEEN: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
        static SCANS: AtomicU32 = AtomicU32::new(0);
        let n = SCANS.fetch_add(1, Relaxed);
        if n % 100 == 0 {
            vr::log_msg(&format!("vr: grab: look {n}: {} of {} slots near, {} us, palms={palms:.2?} seeks={seeks:?}", things.len(), pool.slots, took.as_micros()));
        }
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        for (t, (hash, lo, hi), rows) in &boxes {
            if seen.len() < 300 && !seen.contains(&(t.slot, t.use_no)) {
                seen.push((t.slot, t.use_no));
                let at = world(rows[3]);
                let far = palms.iter().map(|&p| length(sub(p, at))).fold(f32::MAX, f32::min);
                vr::log_msg(&format!("vr: grab: sees {hash:016x} slot={} box={:.2?} at={at:.2?} {far:.2} m fits={} loose={}", t.slot, sub(*hi, *lo), fits(*lo, *hi), loose(base, *t)));
            }
        }
    }
}

/// Whether the live object `id` is one the title picks up itself.
fn is_pickup(base: usize, id: u32) -> bool {
    // SAFETY: the function was checked, and what has no such part gives 0.
    let of = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + PICKUP_COMPONENT.1) };
    of(id) != 0
}

/// No pickup and hanging on nothing. Frozen only if it is small, and by choice.
fn loose(base: usize, t: Thing) -> bool {
    let Some(id) = read::<u32>(t.at + 0x9c) else { return false };
    // SAFETY: takes the entity and gives a yes or no.
    let hangs = || hangs(base, t.at);
    let small = || vr::hand_goods() != 0 && physics(base, t.at) != 0 && model(t).is_some_and(|m| goods(m.1, m.2));
    !is_pickup(base, id) && !hangs() && (!frozen(base, t) || small())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turned(q: Q, at: V) -> Matrix {
        let row = |v: V| { let v = qrot(q, v); [v[0], v[1], v[2], 0.0] };
        [row([1.0, 0.0, 0.0]), row([0.0, 1.0, 0.0]), row([0.0, 0.0, 1.0]), [at[0], at[1], at[2], 0.0]]
    }

    #[test]
    fn the_title_says_what_is_part_of_the_building() {
        let thing = |by: f32| {
            let mut definition = vec![0u64; 0x40];
            definition[0xb8 / 8] = u64::from(by.to_bits()) << 32;
            let mut body = vec![0u64; 0x40];
            body[0x1a8 / 8] = definition.as_ptr() as u64;
            let mut entity = vec![0u64; 0x10];
            entity[0x38 / 8] = body.as_ptr() as u64;
            let is = built_in(entity.as_ptr() as usize);
            drop((definition, body, entity));
            is
        };
        assert!(!thing(0.0) && !thing(f32::NAN) && thing(1.0) && thing(-1.0) && thing(150.0));
        // Without a body no hand moves it.
        assert!(built_in([0u64; 0x10].as_ptr() as usize));
    }

    #[test]
    fn what_is_built_in_is_let_be_for_good() {
        let (mut f, t) = (Fixed::NONE, Instant::now());
        let (a, b, later) = ([1.0, 0.0, 0.0], [2.0, 0.0, 0.0], t + FIXED);
        f.stuck(7, a, t);
        assert!(f.has(7, a, t) && !f.has(7, b, t) && !f.has(8, a, t) && !f.has(7, a, later));
        f.stuck(7, a, later);
        assert!(f.has(7, a, later + FIXED) && !f.has(7, b, later));
        // A second one of its kind: all of them.
        f.stuck(7, b, later);
        assert!(f.has(7, [3.0; 3], later + FIXED));
        // One came loose: only those that did not.
        f.took(7);
        assert!(!f.has(7, [3.0; 3], later) && f.has(7, a, later));
        f.stuck(7, b, later);
        f.stuck(7, [4.0; 3], later);
        assert!(!f.has(7, [3.0; 3], later));
    }

    #[test]
    fn a_cup_and_a_cone_fit_a_door_and_a_lamp_post_do_not() {
        let b = |x: f32, y: f32, z: f32| fits([-x / 2.0, -y / 2.0, 0.0], [x / 2.0, y / 2.0, z]);
        assert!(b(0.13, 0.13, 0.12) && b(0.35, 0.35, 0.7) && b(0.05, 0.05, 1.1));
        assert!(!b(1.0, 0.1, 2.1) && !b(0.2, 0.2, 6.0) && !b(1.2, 1.2, 0.5) && !b(0.0, 0.0, 0.0));
    }

    #[test]
    fn what_stands_on_a_can_comes_down_with_it() {
        let b = |x: f32, z: f32| ([x, 0.0, z], [x + 0.2, 0.2, z + 0.2]);
        // Two in a row at the bottom, one across both, one on top of that; one far up, one beside.
        let all = [b(0.2, 0.0), b(0.1, 0.2), b(0.1, 0.41), b(0.0, 1.5), b(0.6, 0.2)];
        assert_eq!(stands_on(&all, b(0.0, 0.0)), [1, 2]);
        assert!(stands_on(&all, all[2]).is_empty());
        let (lo, hi) = spans(&turned(turn_about([0.0, 0.0, 1.0], 90.0), [1.0, 2.0, 3.0]), [0.0, 0.0, 0.0], [0.4, 0.2, 0.1]).unwrap();
        assert!(length(sub(sub(hi, lo), [0.2, 0.4, 0.1])) < 1e-4 && (lo[2] - 3.0).abs() < 1e-4);
    }

    #[test]
    fn a_pail_is_goods_and_a_cabinet_is_not() {
        let b = |x: f32, y: f32, z: f32| goods([-x / 2.0, -y / 2.0, 0.0], [x / 2.0, y / 2.0, z]);
        assert!(b(0.48, 0.46, 0.43) && b(0.11, 0.05, 0.05) && b(0.85, 0.52, 0.58));
        assert!(!b(1.02, 0.65, 0.5) && !b(1.2, 0.2, 0.2));
    }

    #[test]
    fn a_mark_is_on_the_side_that_is_seen() {
        let (lo, hi) = ([-0.1, -0.2, 0.0], [0.1, 0.2, 0.6]);
        assert!(length(sub(front(lo, hi, [0.0, -2.0, 0.3]), [0.0, -0.2, 0.3])) < 1e-5);
        assert!(length(sub(front(lo, hi, [0.0, 0.0, 5.0]), [0.0, 0.0, 0.6])) < 1e-5);
        let p = front(lo, hi, [1.0, -1.0, 1.3]);
        assert!((p[0] - 0.1).abs() < 1e-5 && p[1] > -0.2 && p[2] < 0.6);
    }

    #[test]
    fn a_thing_comes_to_the_palm_and_stays_there_as_the_hand_moves() {
        let body = turned(turn_about([0.0, 0.0, 1.0], 40.0), [10.0, -5.0, 3.0]);
        let (lo, hi) = ([-0.04, -0.04, 0.0], [0.04, 0.04, 0.20]);
        for side in 0..2 {
            let pose = Pose::new(body, [0.3, 0.4, 0.1], turn_about([1.0, 0.0, 0.0], 25.0)).unwrap();
            let palm = pose.palm(side);
            let bottle = turned(turn_about([0.0, 1.0, 0.0], 15.0), add(palm, [0.12, 0.0, -0.10]));
            let sits = pose.sits(side, &bottle, lo, hi).unwrap();
            let there = pose.place(&sits, bottle).unwrap();
            // As it stood, with its middle line in the fist.
            for i in 0..3 {
                assert!(length(sub(xyz(there[i]), xyz(bottle[i]))) < 1e-4);
            }
            let axes = basis(there).unwrap();
            let p = axes.map(|a| dot(a, sub(palm, world(there[3]))));
            assert!(p[0].hypot(p[1]) < 0.03 && (0.0..0.2).contains(&p[2]), "{p:?}");
            // The hand turned round and elsewhere: seen from the palm nothing changes.
            let other = Pose::new(body, [0.1, 0.6, 0.4], turn_about([0.0, 0.0, 1.0], 130.0)).unwrap();
            let there = other.place(&sits, bottle).unwrap();
            let axes = basis(there).unwrap();
            let q = axes.map(|a| dot(a, sub(other.palm(side), world(there[3]))));
            assert!(length(sub(p, q)) < 1e-3);
        }
    }

    #[test]
    fn a_swing_throws_and_a_still_hand_drops() {
        let t0 = Instant::now();
        let path = |v: f32| (0..30).map(|i| (t0 + Duration::from_millis(i * 11), [0.0, v * i as f32 * 0.011, 1.0])).collect::<VecDeque<_>>();
        let now = t0 + Duration::from_millis(330);
        assert_eq!(flight(&path(0.3), now, None), [0.0; 3]);
        // As fast as the headset saw it, and the way the title saw it.
        assert!((flight(&path(4.0), now, Some(6.0))[1] - 9.0).abs() < 0.1);
        assert!((flight(&path(4.0), now, None)[1] - 6.0).abs() < 0.1);
        assert!(length(flight(&path(14.9), now, None)) <= MOST + 1e-3);
        // Lost and found again, or long ago: no throw.
        assert_eq!(flight(&path(60.0), now, None), [0.0; 3]);
        assert_eq!(flight(&path(4.0), now + Duration::from_secs(1), None), [0.0; 3]);
    }

    #[test]
    fn the_angles_give_the_turn_back() {
        for (x, y, z) in [(17.0, -45.0, 137.0), (-69.0, 166.0, -172.0), (0.0, 0.0, 90.0)] {
            // The title's order 2: about its forward, then its right, then up.
            let q = qmul(turn_about([0.0, 0.0, 1.0], z), qmul(turn_about([1.0, 0.0, 0.0], x), turn_about([0.0, 1.0, 0.0], y)));
            let a = angles(&turned(q, [0.0; 3])).map(f32::to_degrees);
            assert!((a[0] - x).abs() < 0.01 && (a[1] - y).abs() < 0.01 && (a[2] - z).abs() < 0.01, "{a:?}");
        }
    }
}
