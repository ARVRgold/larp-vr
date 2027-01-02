//! The practice away from the story ("Practise now"): the title saves the game, the player is taken
//! to places that are good to learn at and finds there what a lesson needs, and at the end the title
//! loads what it saved. So nothing of it is kept, neither the weapons nor what was used up. Until it
//! is loaded the title's further saves are not written.
//!
//! `DO_AUTOSAVE` and what goes with it are from viper-community/viper (GPL-3.0-or-later). The
//! function that loads is the one behind the pause menu's "Load Game".
use super::testing::{self, Tool};
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering::AcqRel};

/// Where a lesson is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Scene {
    /// A lonely beach in Gambit Bay. Nobody is hurt or disturbed there.
    Beach = 1,
    /// The same with guns in the sand.
    Guns,
    /// At the water of that beach, where a line can be cast.
    Water,
    /// In a 247 Supermarket, before the fridges.
    Store,
    /// Where cars are parked.
    Street,
    /// A small airfield, with a helicopter.
    Airfield,
    /// High up in the aircraft the player sits in.
    High,
    /// A runway, with a plane.
    Runway,
}

impl Scene {
    pub(super) fn from(n: u32) -> Option<Self> {
        [Self::Beach, Self::Guns, Self::Water, Self::Store, Self::Street, Self::Airfield, Self::High, Self::Runway].into_iter().find(|s| *s as u32 == n)
    }
    /// On the ground (m).
    fn place(self) -> V {
        match self {
            Self::Beach | Self::Guns => [-3277.5, -5500.3, 2.6],
            Self::Store => [-2000.1, -5353.8, 5.6],
            Self::Street => STREET,
            Self::Water => [-3273.1, -5500.2, 1.5],
            Self::Airfield => testing::AIRFIELD,
            Self::High => testing::UP,
            Self::Runway => testing::RUNWAY,
        }
    }
    /// Who is this near to it need not be taken there (m).
    fn near(self) -> f32 {
        match self {
            Self::Water => 2.5,
            // What is put down lies before the eyes: not in the water.
            Self::Guns => 4.0,
            // The store is right beside it.
            Self::Store | Self::Street => 7.0,
            Self::High => 0.0,
            _ => 25.0,
        }
    }
    /// What is brought there.
    fn craft(self) -> Option<(Tool, usize)> {
        match self {
            Self::Airfield => Some((Tool::Helicopter, 0)),
            Self::Runway => Some((Tool::Plane, 1)),
            _ => None,
        }
    }
}
/// Between the pumps before that store, where cars stand on both sides.
const STREET: V = [-2012.9, -5346.5, 5.6];

/// What lies in the sand: one of each that is loaded in another way, and a knife.
pub const GUNS: [(Tool, u32); 7] = [
    (Tool::Pistol, 0x362C_337E),
    (Tool::Revolver, 0x6390_0E61),
    (Tool::Shotgun, 0xF238_661C),
    (Tool::Rifle, 0x298D_4E30),
    (Tool::Sniper, 0x3DB0_3763),
    (Tool::Launcher, 0x9A60_5B86),
    (Tool::Blade, 0x6B99_2EEE),
];

/// How far it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Status {
    #[default]
    Off,
    /// The title saves.
    Saves,
    /// The player is on the way to a place.
    Travels,
    /// The guns are laid out, or a vehicle comes.
    Lays,
    /// There, and everything is there.
    There,
    /// The title does not save now: the practice stays where the player is, and gives nothing.
    Refused,
    /// The title loads what it saved.
    Returns,
    /// It did not. The player has to do it in the pause menu.
    Stuck,
}

/// What a lesson asks for, counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Did {
    /// A gun has rounds again, put in by hand.
    Loads,
    /// A slide, a bolt or a pump was worked.
    Racks,
    /// A magazine dropped, a cylinder or a barrel opened.
    Opens,
    /// A magazine, a shell or a round went in.
    Seats,
    Throws,
    Eats,
    /// A line was cast, and the crank went round once.
    Casts,
    Reels,
}
pub type Counts = [u32; 8];
static DID: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

pub(super) fn did(what: Did) {
    DID[what as usize].fetch_add(1, Release);
}

pub fn counts() -> Counts {
    std::array::from_fn(|i| DID[i].load(Acquire))
}

/// There was no player for a moment: a game was loaded or begun, or left for the title's start screen.
static GONE: AtomicBool = AtomicBool::new(false);
pub(crate) fn nobody() {
    GONE.store(true, Release);
}

static STATUS: AtomicU32 = AtomicU32::new(0);
static ASKED: AtomicU32 = AtomicU32::new(0);
const BEGIN: u32 = 1;
const END: u32 = 2;
static WANTED: AtomicU32 = AtomicU32::new(0);
/// The place the player was brought to last.
static AT: AtomicU32 = AtomicU32::new(0);
/// The kind of the gun in the hand, and one more.
static IN_HAND: AtomicU32 = AtomicU32::new(0);

pub fn status() -> Status {
    use Status::*;
    [Off, Saves, Travels, Lays, There, Refused, Returns, Stuck][STATUS.load(Acquire) as usize % 8]
}

/// After the title's next tick: saves and begins.
pub fn begin() {
    STATUS.store(Status::Saves as u32, Release);
    (WANTED.store(0, Release), AT.store(0, Release), GONE.store(false, Release));
    ASKED.store(BEGIN, Release);
}

/// Back to what was saved.
pub fn end() {
    ASKED.store(END, Release);
}

/// Takes the player there, unless they are there.
pub fn go(to: Scene) {
    if AT.load(Acquire) != to as u32 {
        WANTED.store(to as u32, Release);
    }
}

/// Whether the player was brought there and has everything.
pub fn is_at(place: Scene) -> bool {
    AT.load(Acquire) == place as u32 && status() == Status::There
}

/// The kind of gun in the player's hand, while the practice is on.
pub fn gun() -> Option<Tool> {
    (IN_HAND.load(Acquire) as usize).checked_sub(1).and_then(|k| Tool::ALL.get(k)).copied()
}

/// Saves that the title may write only once its own save is loaded again.
static HELD_BACK: AtomicBool = AtomicBool::new(false);
/// When the title's autosave was last on the disk.
static SAVED: Mutex<Option<Instant>> = Mutex::new(None);
const AUTOSAVE_NAME: &str = "SARC0015";

/// Whether the title's save of that name is not to be written now.
pub(crate) fn holds_back(container: &str) -> bool {
    is_a_game(container) && HELD_BACK.load(Acquire)
}
/// Whether the practice may hand things out: the title saves nothing until it has loaded its own save again.
pub(super) fn gives() -> bool {
    HELD_BACK.load(Acquire)
}
/// One slot of "Load Game". The others keep the settings and the like.
fn is_a_game(container: &str) -> bool {
    container.starts_with("SARC")
}

/// That save is on the disk.
pub(crate) fn saved(container: &str) {
    if container == AUTOSAVE_NAME {
        *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}

const DO_AUTOSAVE: (u64, usize) = (0xC558_FB94_2845_F764, 0x0446_1180);
const LOAD: ([u8; 12], usize) = ([0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x30, 0, 0, 0, 0, 0], 0x0289_CD50);
const AUTOSAVE_SLOT: u32 = 15;
/// 1 while the title is asked to load a save.
const LOADS: usize = 0x09DF_77C0;
/// How long each may take.
const SAVES_WITHIN: Duration = Duration::from_secs(20);
const LOADS_WITHIN: Duration = Duration::from_secs(6);
const ONE_GUN: Duration = Duration::from_secs(4);
/// Who is this near to where they were is left there (m).
const NEAR_ENOUGH: f32 = 3.0;
const CRAFT_WITHIN: Duration = Duration::from_secs(25);
/// So many dollars are in the purse in a store at least.
const PURSE: i32 = 200;

fn knows(base: usize) -> bool {
    grab::there(base, &[DO_AUTOSAVE, grab::PLACE]) && read::<[u8; 7]>(base + LOAD.1).is_some_and(|b| b == LOAD.0[..7])
}

/// A gun on its way into the sand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Lays {
    Next,
    /// It was given, and is to come into the hand.
    Drawn(Instant),
    /// It was let go of: the thing, and where it goes.
    Falls(Instant, usize, u32),
}

struct State {
    stage: Status,
    since: Instant,
    /// The switches (`testing.rs`) as they were.
    tools: [bool; 3],
    /// Where the player's own weapons belong on the body.
    worn: Vec<(u32, usize)>,
    left: VecDeque<(u32, V)>,
    lays: Lays,
    /// The title has begun to load.
    loading: bool,
    /// Where the player was: the title itself puts who loads to bed in their home.
    from: Option<V>,
    /// The lessons at the store and in the street begin with empty hands.
    tidies: Option<Instant>,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
const TOOLS: [Tool; 3] = [Tool::Ammo, Tool::Unhurt, Tool::Police];

/// Where the guns lie: on an arc before the player, from the left to the right, so high that they
/// fall the last bit.
fn spots(feet: V, ahead: V) -> Vec<V> {
    let ahead = unit([ahead[0], ahead[1], 0.0]).unwrap_or([0.0, 1.0, 0.0]);
    let right = [ahead[1], -ahead[0], 0.0];
    (0..GUNS.len())
        .map(|i| {
            let a = (i as f32 - (GUNS.len() - 1) as f32 / 2.0) * 0.36;
            add(feet, add(add(scale(ahead, 1.5 * a.cos()), scale(right, 1.5 * a.sin())), [0.0, 0.0, 0.5]))
        })
        .collect()
}

/// After the title's own tick, on its thread.
pub fn tick() {
    let now = Instant::now();
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let asked = ASKED.swap(0, AcqRel);
    if state.is_none() && asked != BEGIN {
        return;
    }
    let base = BASE.load(Acquire);
    let player = || read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536 && crate::vehicle::in_world());
    let shows = |s: Status| STATUS.store(s as u32, Release);
    if asked == BEGIN && state.as_ref().is_none_or(|s| s.stage == Status::Refused) {
        let can = base != 0 && knows(base) && player().is_some() && !vr::in_vehicle() && !vr::in_cutscene() && arsenal::known(base);
        // SAFETY: on the title's own thread in play, and the command was checked.
        let saves = can && unsafe { grab::run(base, DO_AUTOSAVE, grab::Args::default(), 1) } & 0xff != 0;
        vr::log_msg(&format!("vr: practice: begins, can={can} saves={saves}"));
        if !saves {
            shows(Status::Refused);
            return;
        }
        shows(Status::Saves);
        let from = player().and_then(|p| read::<[f32; 4]>(p + 0x70)).map(world);
        *state = Some(State { stage: Status::Saves, since: now, from, tools: TOOLS.map(testing::is_on), worn: vr::holster_kept(), left: VecDeque::new(), lays: Lays::Next, loading: false, tidies: None });
        return;
    }
    let Some(s) = state.as_mut() else { return };
    let gone = GONE.swap(false, AcqRel) || grab::player_is(base).0 == 0;
    let loads = gone || read::<u8>(base + LOADS) == Some(1);
    if (asked == END || gone) && s.stage == Status::Saves {
        // Nothing was changed yet.
        *state = None;
        shows(Status::Off);
        return;
    }
    if asked == END && !matches!(s.stage, Status::Returns | Status::Stuck) || loads && !matches!(s.stage, Status::Saves | Status::Returns) {
        // The player may also have loaded something in the pause menu, or begun anew.
        if !loads {
            load(base);
        }
        vr::log_msg(&format!("vr: practice: back, by the player={loads}"));
        (s.stage, s.since, s.loading) = (Status::Returns, now, loads);
        // Who loaded or began another game is where that begins.
        s.from = s.from.filter(|_| !loads);
        (AT.store(0, Release), WANTED.store(0, Release));
        testing::stay();
    }
    let passed = now.saturating_duration_since(s.since);
    match s.stage {
        Status::Saves => {
            let saved = (*SAVED.lock().unwrap_or_else(|e| e.into_inner())).is_some_and(|at| at > s.since);
            if saved {
                HELD_BACK.store(true, Release);
                TOOLS.iter().for_each(|&t| testing::set(t, true));
                s.stage = Status::There;
                vr::log_msg(&format!("vr: practice: saved after {passed:.1?}"));
            } else if passed > SAVES_WITHIN {
                vr::log_msg("vr: practice: the title did not save");
                *state = None;
                shows(Status::Refused);
                return;
            }
        }
        Status::Returns => {
            // A menu is no load: then the player is still there.
            s.loading |= loads;
            if s.loading && !loads && grab::settled(base) && passed > Duration::from_secs(1) {
                HELD_BACK.store(false, Release);
                TOOLS.iter().zip(s.tools).for_each(|(&t, was)| testing::set(t, was));
                if vr::holster_kept() != s.worn {
                    vr::set_holster_kept(std::mem::take(&mut s.worn));
                    std::thread::spawn(vr::save_settings);
                }
                let home = player().and_then(|p| read::<[f32; 4]>(p + 0x70)).map(world);
                let from = s.from.filter(|from| home.is_none_or(|at| length(sub(at, *from)) > NEAR_ENOUGH));
                from.into_iter().for_each(testing::travel);
                vr::log_msg(&format!("vr: practice: everything is as it was, after {passed:.1?}, back from {home:.1?} to {from:.1?}"));
                IN_HAND.store(0, Release);
                *state = None;
                shows(Status::Off);
                return;
            }
            if !s.loading && passed > LOADS_WITHIN {
                vr::log_msg("vr: practice: the title did not load");
                s.stage = Status::Stuck;
            }
        }
        _ => {
            let Some(player) = player() else { return };
            held(base, player);
            if let Some(to) = Scene::from(WANTED.swap(0, AcqRel)).filter(|to| *to as u32 != AT.load(Acquire)) {
                let near = read::<[f32; 4]>(player + 0x70).map(world).is_some_and(|p| length(sub(p, to.place())) < to.near());
                vr::log_msg(&format!("vr: practice: to {to:?}, near={near}"));
                if !near {
                    testing::travel(to.place());
                }
                AT.store(to as u32, Release);
                (s.stage, s.since) = (Status::Travels, now);
            }
            if s.tidies.is_some_and(|at| now.saturating_duration_since(at) > Duration::from_millis(1500)) {
                s.tidies = None;
                arsenal::empty_the_hand();
            }
            match s.stage {
                // What is brought needs ground over there as well: one fell through what had not loaded.
                Status::Travels if testing::arrived() && passed > Duration::from_millis(if Scene::from(AT.load(Acquire)).and_then(Scene::craft).is_some() { 6000 } else { 1500 }) => {
                    s.stage = Status::There;
                    let at = Scene::from(AT.load(Acquire));
                    if at == Some(Scene::Store)
                        && let Some(id) = read::<u32>(player + 0x9c)
                    {
                        testing::cash(base, id, PURSE);
                    }
                    // One to draw at the wheel. The player's own may still lie on the beach.
                    if at == Some(Scene::Street)
                        && let Some(id) = read::<u32>(player + 0x9c)
                        && arsenal::inventory(base, id).is_some_and(|all| arsenal::own(base, all, GUNS[0].1).is_none())
                    {
                        testing::give(base, id, GUNS[0].1, 60);
                    }
                    s.tidies = matches!(at, Some(Scene::Store | Scene::Street)).then_some(now);
                    if let Some((tool, which)) = at.and_then(Scene::craft) {
                        testing::ask(tool, which);
                        (s.stage, s.since) = (Status::Lays, now);
                    }
                    if at == Some(Scene::Guns)
                        && let Some(rows) = read::<Matrix>(player + 0x40)
                    {
                        // Before the eyes: the body may stand another way.
                        let looks = (*ACTOR.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.player == player && f.when.elapsed() < Duration::from_secs(1)).map(|f| f.view[1]);
                        let [x, y, z, _] = looks.unwrap_or(rows[1]);
                        s.left = GUNS.iter().map(|g| g.1).zip(spots(world(rows[3]), [x, y, z])).collect();
                        (s.stage, s.since, s.lays) = (Status::Lays, now, Lays::Next);
                    }
                }
                Status::Lays => match Scene::from(AT.load(Acquire)).and_then(Scene::craft) {
                    Some((tool, _)) if testing::said(tool) == Some("Coming") && passed < CRAFT_WITHIN => {}
                    Some(_) => s.stage = Status::There,
                    None => lay(base, player, s, now),
                },
                _ => {}
            }
        }
    }
    shows(s.stage);
}

fn load(base: usize) {
    if knows(base) {
        // SAFETY: on the title's own thread, as its pause menu calls it, and the function was checked.
        let load: extern "system" fn(u32) = unsafe { std::mem::transmute(base + LOAD.1) };
        load(AUTOSAVE_SLOT);
    }
}

/// Notes the kind of gun in the hand.
fn held(base: usize, player: usize) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    let hash = arsenal::in_hand(base, player);
    if LAST.swap(hash, AcqRel) != hash {
        let kind = Tool::ALL.iter().position(|t| t.guns().iter().any(|g| g.0 == hash));
        IN_HAND.store(kind.map_or(0, |k| k as u32 + 1), Release);
    }
}

/// Puts one gun after the other in the hand and from there in the sand.
fn lay(base: usize, player: usize, s: &mut State, now: Instant) {
    let Some(&(hash, to)) = s.left.front() else {
        s.stage = Status::There;
        return;
    };
    let Some(id) = read::<u32>(player + 0x9c) else { return };
    let late = |since: Instant| now.saturating_duration_since(since) > ONE_GUN;
    s.lays = match s.lays {
        Lays::Next => {
            testing::give(base, id, hash, GUNS.iter().find(|g| g.1 == hash).map_or(1, |g| g.0.rounds().min(120)));
            Lays::Drawn(now)
        }
        Lays::Drawn(since) if late(since) => {
            vr::log_msg(&format!("vr: practice: {hash:08x} did not come into the hand"));
            s.left.pop_front();
            Lays::Next
        }
        Lays::Drawn(since) => {
            let carried = (*HOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|c| c.still(player) && gunplay::hash_of(c.handle) == Some(hash));
            if let Some(c) = carried.filter(|c| grab::hangs(base, c.entity)) {
                testing::drop_weapon(base, player);
                Lays::Falls(now, c.entity, c.handle)
            } else {
                arsenal::hold(base, id, hash);
                Lays::Drawn(since)
            }
        }
        Lays::Falls(since, entity, handle) => {
            let there = read::<u32>(entity + 0x9c) == Some(handle);
            if there && grab::hangs(base, entity) && !late(since) {
                return;
            }
            let put = there && grab::fling(base, entity, to, [0.0; 3]);
            vr::log_msg(&format!("vr: practice: {hash:08x} lies there={there} put={put}"));
            s.left.pop_front();
            Lays::Next
        }
    };
}

/// Gives the gun of that kind for this lesson, if the player cannot pick it up any more, and what does
/// not lie there.
pub fn hand_over(kind: Tool) {
    let which = GUNS.iter().find(|g| g.0 == kind).map_or(Some(0), |gun| kind.guns().iter().position(|g| g.0 == gun.1));
    if let Some(which) = which.filter(|_| !kind.guns().is_empty() && HELD_BACK.load(Acquire)) {
        testing::ask(kind, which);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gun_in_the_sand_is_one_that_can_be_chosen() {
        for (kind, hash) in GUNS {
            assert!(kind.guns().iter().any(|g| g.0 == hash), "{kind:?}");
        }
        let all = spots([1.0, 2.0, 3.0], [0.0, 5.0, 1.0]);
        assert!(all.iter().all(|p| (length(sub(*p, [1.0, 2.0, 3.5])) - 1.5).abs() < 1e-3 && p[1] > 2.5), "{all:?}");
        assert!(all.windows(2).all(|w| length(sub(w[0], w[1])) > 0.5 && w[1][0] > w[0][0]));
    }

    #[test]
    fn only_the_titles_saves_are_held_back() {
        assert!(is_a_game(AUTOSAVE_NAME) && is_a_game("SARC0000") && !is_a_game("SettingsProfileSettings") && !is_a_game("Player"));
        assert!(!holds_back(AUTOSAVE_NAME));
    }
}
