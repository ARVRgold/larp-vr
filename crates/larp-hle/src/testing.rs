//! What the practice hands out (`outing.rs`): a weapon or a vehicle at once, ammunition that does not run
//! out, a player nobody hurts and police that does not come. Outside the practice nothing of it can be
//! had. Only a build with the feature `test-tools` has it in the menu as well, to try things out; there
//! the switches last until the game ends.
//! What was given is the title's from then on: it saves the weapons, and it notes in the
//! save that a vehicle came by a cheat.
//!
//! The title's functions are from viper-community/viper (GPL-3.0-or-later), as are the hashes of the
//! vehicles. The places are from GTADB.ORG's landmarks (CC BY 4.0, https://map.gtadb.org), their
//! height was measured.
use super::*;
use std::sync::atomic::AtomicU32;

/// A gun by its name's hash, and what it is called.
pub type Gun = (u32, &'static str);
/// The same of a vehicle.
type Ride = (u64, &'static str);
/// A place on the ground (m), and what it is called.
type Spot = ([f32; 3], &'static str);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Tool {
    Pistol,
    Revolver,
    Smg,
    Rifle,
    Shotgun,
    Sniper,
    MachineGun,
    Launcher,
    Car,
    Motorcycle,
    Boat,
    Plane,
    Helicopter,
    Travel,
    Ammo,
    Unhurt,
    Police,
    Fireworks,
    Thrown,
    Blade,
    Rod,
    Glasses,
    Money,
}
use Tool::*;

/// The menu has them.
pub const MENU: bool = cfg!(feature = "test-tools");

/// Whether this may be had now: in the practice, which loads the game that was saved before it.
fn may(tool: Tool) -> bool {
    MENU || outing::gives() && !matches!(tool, Travel | Fireworks | Money)
}

impl Tool {
    pub const ALL: [Self; 23] = [Pistol, Revolver, Smg, Rifle, Shotgun, Sniper, MachineGun, Launcher, Car, Motorcycle, Boat, Plane, Helicopter, Travel, Ammo, Unhurt, Police, Fireworks, Thrown, Blade, Rod, Glasses, Money];

    fn bit(self) -> u32 {
        1 << self as u32
    }

    /// Whether it stays on, and is not done once.
    pub fn stays(self) -> bool {
        matches!(self, Ammo | Unhurt | Police | Fireworks | Money)
    }

    /// Its name, what it does, and what its button says.
    pub fn about(self) -> (&'static str, &'static str, &'static str) {
        const KEEPS: &str = "Go through the list, then confirm the one you want. It goes to a free place on your body and stays in your save game. With no place free you drop the gun of that kind that is in your hand.";
        const COMES: &str = "Go through the list, then confirm the one you want. It appears about ten metres ahead of you, so face open ground. The game notes that a cheat was used.";
        if !MENU {
            return ("", "", "");
        }
        match self {
            Pistol => ("Pistols", KEEPS, "Choose One"),
            Revolver => ("Revolvers", KEEPS, "Choose One"),
            Smg => ("Submachine Guns", KEEPS, "Choose One"),
            Rifle => ("Rifles", KEEPS, "Choose One"),
            Shotgun => ("Shotguns", KEEPS, "Choose One"),
            Sniper => ("Sniper Rifles", KEEPS, "Choose One"),
            MachineGun => ("Machine Guns", KEEPS, "Choose One"),
            Launcher => ("Launchers", KEEPS, "Choose One"),
            Thrown => ("Grenades and Fire Bottles", "Go through the list, then confirm the one you want. Hold the right trigger, swing and let go of it: it flies the way your hand did. Without a swing it goes to the crosshair. They stay in your save game.", "Choose One"),
            Blade => ("Knife", "It goes to your left hip and stays in your save game.", "Choose One"),
            Rod => ("Fishing Rod", "Stand right at the water with nothing in the way. It stays in your save game.", "Choose One"),
            Glasses => ("Binoculars and Flashlight", "Go through the list, then confirm the one you want. Hold the binoculars up to your eyes to look through them. They go to the weapon wheel and stay in your save game.", "Choose One"),
            Car => ("Cars", "Go through the list, then confirm the one you want. It appears about ten metres ahead of you, so face open ground. In the tank hold the right grip and pull the right trigger to shoot. The game notes that a cheat was used.", "Choose One"),
            Motorcycle => ("Motorcycles", COMES, "Choose One"),
            Boat => ("Boats", "Go through the list, then confirm the one you want. It appears about ten metres ahead of you, so face the water. The game notes that a cheat was used.", "Choose One"),
            Plane => ("Planes", "Go through the list, then confirm the one you want. It appears about ten metres ahead of you and is wide: face a runway, a wide road or a beach. Places below takes you to one. The LAZER starts unarmed: hold both grips and the left trigger, and choose a gun on the wheel.", "Choose One"),
            Helicopter => ("Helicopters", "Go through the list, then confirm the one you want. It appears about ten metres ahead of you, so face open ground, away from trees, poles and wires. The game notes that a cheat was used.", "Choose One"),
            Travel => ("Places", "Go through the list, then confirm the one you want. You are there at once, on foot. Runways and airfields have room for planes. The shooting range is the game's own: its shop sells the pass. Not during a mission.", "Choose One"),
            Ammo => ("Endless Ammunition", "What you carry for your weapons does not run out. You still reload. Until you end the game.", ""),
            Money => ("Endless Money", "Your purse is filled up to $5,000 again and again, for the stores. What is in it stays in your save game. Until you end the game.", ""),
            Unhurt => ("Never Hurt", "Nothing hurts you. Until you end the game.", ""),
            Police => ("No Police", "The police does not look for you, whatever you do. Until you end the game.", ""),
            Fireworks => ("Fireworks", "Over the place you look at, for a minute and a half. Best in the dark. They hurt nobody, but people may run.", ""),
        }
    }

    /// The guns of the title one can be chosen from. There are others with the same picture of the
    /// world but without moving parts, sound and picture in the wheel: for people far away.
    pub fn guns(self) -> &'static [Gun] {
        static GUNS: OnceLock<[Vec<Gun>; 8]> = OnceLock::new();
        let all = GUNS.get_or_init(|| {
            let mut all: [Vec<Gun>; 8] = Default::default();
            for line in include_str!("weapon_poses.txt").lines().filter(|l| !l.starts_with('#')) {
                let mut part = line.split('|');
                let (Some(hash), Some(name), Some(kind)) = (part.next().and_then(|h| u32::from_str_radix(h, 16).ok()), part.next(), part.next()) else { continue };
                let tool = match kind {
                    "Handgun" => Pistol,
                    "Revolver" => Revolver,
                    "Smg" => Smg,
                    "AssaultRifle" | "TacticalRifle" => Rifle,
                    "Shotgun" => Shotgun,
                    "Sniper" => Sniper,
                    "Lmg" => MachineGun,
                    "Launcher" => Launcher,
                    _ => continue,
                };
                all[tool as usize].push((hash, name));
            }
            all
        });
        match self {
            Thrown => &[(0xC24E_18BF, "Frag Grenade"), (0x82AC_E2D4, "Stick Grenade"), (0x517A_B3F0, "Fire Bottle")],
            Blade => &[(0x6B99_2EEE, "Knife")],
            Rod => &[(arsenal::FISHING_ROD, "Fishing Rod")],
            Glasses => &[(scope::BINOCULARS, "Binoculars"), (0xEBA4_BBDE, "Flashlight")],
            _ => all.get(self as usize).map_or(&[], Vec::as_slice),
        }
    }

    /// How much ammunition comes with one.
    pub(super) fn rounds(self) -> i32 {
        match self {
            Pistol | Smg | Rifle => 240,
            MachineGun => 400,
            Launcher => 12,
            Thrown => 10,
            Blade | Rod | Glasses => 1,
            _ => 60,
        }
    }

    fn rides(self) -> &'static [Ride] {
        match self {
            Car => &[(0x4892_BE1F_9E76_DE37, "Bravado Banshee"), (0x5416_13F9_417C_82BA, "Pegassi Infernus"), (0xAC66_DA55_BED1_EB5F, "Gallivanter Baller"), (0x42DC_813E_B4C3_3611, "Canis Kamacho"), (0x9F17_4535_F077_6A5B, "Fire Engine"), (0x3E44_C05A_19E2_EBBD, "APC"), (0x833F_7939_ECB6_A4E3, "Rhino Tank, Shoots")],
            Motorcycle => &[(0xBBE5_73F0_B7DA_49A8, "Dinka Double-T"), (0x10D3_23D5_55AC_74DB, "Maibatsu Sanchez"), (0xA31E_FFE4_28B7_274C, "Western Nightblade"), (0x70D5_4E4D_4361_6BCB, "BMX")],
            Boat => &[(0x1894_B0C6_83E7_E218, "Shitzu Squalo"), (0x22E9_AE3C_D4DC_5EFF, "Jet Ski"), (0x1088_0FEC_5B24_5C35, "Airboat"), (0xBACE_FD45_7E06_5833, "Marquis Sailing Boat"), (0x5904_17B3_0B28_3C70, "Kayak")],
            Plane => &[(0xF9C6_1F0E_9075_2BED, "Lapwing Mallard"), (0x67A1_CBFE_0ADD_FD54, "Lapwing Mammatus"), (0xAFBE_2516_20DA_F34D, "Dodo, Lands on Water"), (0xA445_99A2_25B9_44EE, "Bottcher Duster"), (0xA12D_0ADF_B58E_0BC1, "Shamal Jet"), (0x6C00_88BE_0B14_40A1, "P-996 LAZER, Shoots")],
            Helicopter => &[(0x7261_F9EA_A39B_720E, "Maverick"), (0x82DB_2B6C_2C21_A79A, "Swift"), (0x964E_35F7_7D2E_6F77, "Buzzard"), (0xA71A_14DE_62AB_C578, "Sea Sparrow"), (0x8BE7_2B31_90F3_264E, "Valkyrie"), (0x2716_9B29_EB40_B641, "Cargobob")],
            _ => &[],
        }
    }

    fn spots(self) -> &'static [Spot] {
        match self {
            Travel => &SPOTS,
            _ => &[],
        }
    }

    /// The names of what one can be chosen from.
    pub fn list(self) -> impl Iterator<Item = &'static str> {
        self.guns().iter().map(|g| g.1).chain(self.rides().iter().map(|r| r.1)).chain(self.spots().iter().map(|s| s.1))
    }
}

const ADD_WEAPON: ([u8; 8], usize) = ([0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54], 0x02EE_4C60);
const CAN_ADD: ([u8; 8], usize) = ([0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53], 0x02EC_72C0);
const ENDLESS: ([u8; 8], usize) = ([0x8a, 0x81, 0xbd, 0x02, 0x00, 0x00, 0xf6, 0xd2], 0x01DB_4130);
const BRING: ([u8; 8], usize) = ([0x56, 0x48, 0x81, 0xec, 0xe0, 0x07, 0x00, 0x00], 0x0301_1D30);
const MOST_WANTED: ([u8; 8], usize) = ([0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x89, 0x0d], 0x0582_F080);
const FORGIVE: ([u8; 8], usize) = ([0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x85], 0x03EB_8530);
const HURTS: ([u8; 8], usize) = ([0x56, 0x48, 0x83, 0xec, 0x30, 0xc5, 0xf8, 0x29], 0x04BE_3640);
/// How many kinds of damage there are.
const KINDS: usize = 19;
/// The title's own most.
const STARS: i32 = 6;
/// In the part of an inventory that is asked about things: how many weapons of each kind fit.
const FITS: [(u32, usize); 3] = [(1, 0x244), (2, 0x238), (3, 0x234)];
const QUERY: usize = 0x190;

/// The one in the hand is dropped (viper-community/viper, `DROP_PED_WEAPON`).
const DROP: (u64, usize) = (0x1ACC_EB7B_C3D6_19F5, 0x04A8_BBB0);
/// How long the title gets to take a dropped gun out of the inventory.
const MAKES_ROOM: Duration = Duration::from_millis(1500);

/// The gun that was chosen last, since when, and whether another was dropped for it.
static WANTED: Mutex<Option<(Tool, u32, Instant, Room)>> = Mutex::new(None);
static ON: AtomicU32 = AtomicU32::new(0);
static SAID: Mutex<Option<(Tool, &'static str)>> = Mutex::new(None);

/// One of its guns or vehicles, after the title's next tick.
pub fn ask(tool: Tool, which: usize) {
    if !may(tool) {
        return;
    }
    LOST.store(0, Release);
    if let Some(&(hash, _)) = tool.guns().get(which) {
        say(tool, "Coming");
        *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some((tool, hash, Instant::now(), Room::Asked));
    } else if let Some(&(model, _)) = tool.rides().get(which) {
        say(tool, "Coming");
        *CALLED.lock().unwrap_or_else(|e| e.into_inner()) = Some((tool, model));
    } else if let Some(&(to, _)) = tool.spots().get(which) {
        say(tool, "Going");
        *GOING.lock().unwrap_or_else(|e| e.into_inner()) = Some((to, Instant::now(), false));
    }
}

pub fn set(tool: Tool, on: bool) {
    if on && may(tool) {
        ON.fetch_or(tool.bit(), std::sync::atomic::Ordering::AcqRel);
    } else {
        ON.fetch_and(!tool.bit(), std::sync::atomic::Ordering::AcqRel);
    }
}

pub fn is_on(tool: Tool) -> bool {
    ON.load(Acquire) & tool.bit() != 0
}

/// The vehicle to bring.
static CALLED: Mutex<Option<(Tool, u64)>> = Mutex::new(None);
/// The vehicle that was asked for last, when, and once it is there how long that took (s).
static CAME: Mutex<Option<(Tool, u64, Instant, Option<f32>)>> = Mutex::new(None);
/// How long and how near to the player it is looked for (s, m): the title may have to read it from
/// the disk first. Once there it may still hang in the air for so long (s).
const COMES_WITHIN: f32 = 20.0;
const SETTLES: f32 = 6.0;
const COMES_NEAR: f32 = 40.0;
/// Farther below the player it is no vehicle any more: it fell through ground that was not there yet (m).
const SUNK: f32 = 8.0;
/// How often the last one got lost that way, and was brought again.
static LOST: AtomicU32 = AtomicU32::new(0);
const VEHICLES: usize = 0x0ABB_E8C8;

/// The title puts it in the air and leaves it there until something touches it.
fn let_it_down(base: usize, player: usize) {
    let mut came = CAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some((tool, model, at, there)) = *came else { return };
    let since = at.elapsed().as_secs_f32();
    if since > there.map_or(COMES_WITHIN, |t| t + SETTLES) {
        if there.is_none() {
            vr::log_msg(&format!("vr: test tools: {tool:?} did not come"));
            say(tool, "Did Not Come");
        }
        *came = None;
        return;
    }
    let (Some(pool), Some(here)) = (grab::Pool::at(base + VEHICLES), read::<[f32; 4]>(player + 0x70).map(world)) else { return };
    let mut near = Vec::new();
    pool.near(0..pool.slots, &[here], COMES_NEAR, &mut near);
    near.retain(|t| read::<[f32; 4]>(t.at + 0x70).is_some_and(|p| world(p)[2] > here[2] - SUNK));
    let here = near.into_iter().fold(false, |here, t| grab::wake(base, t, model) || here);
    if !here && there.is_some() {
        // The player may have gone elsewhere since.
        let stays = GOING.lock().unwrap_or_else(|e| e.into_inner()).is_none_or(|g| g.1 < at);
        let again = stays && crate::vehicle::vehicle().is_none() && LOST.fetch_add(1, std::sync::atomic::Ordering::AcqRel) < 2;
        vr::log_msg(&format!("vr: test tools: {tool:?} is gone after {since:.1} s, again={again}"));
        if again {
            *CALLED.lock().unwrap_or_else(|e| e.into_inner()) = Some((tool, model));
        }
        *came = None;
        return;
    }
    if here && there.is_none() {
        vr::log_msg(&format!("vr: test tools: {tool:?} came after {since:.1} s"));
        say(tool, "It Is Here");
        *came = Some((tool, model, at, Some(since)));
    }
}

/// Not a place but a height (m): the aircraft the player sits in goes there.
pub(super) const UP: V = [0.0, 0.0, 1000.0];
/// Before the door of the house the story begins with.
const HOME: V = [-2351.0, -5526.0, 6.2];
pub(super) const RUNWAY: V = [-2811.4, -258.9, 4.9];
pub(super) const AIRFIELD: V = [-2776.1, -4420.5, 2.1];
/// How fast a plane flies there (m/s).
const CRUISES: f32 = 65.0;
const SPOTS: [Spot; 15] = [
    (HOME, "Home"),
    (RUNWAY, "Vice City Airport, Runway"),
    (AIRFIELD, "Southpoint Airfield"),
    ([-7338.6, 3253.2, 5.7], "Wild Hog Airfield"),
    ([-6947.0, -6396.0, 3.2], "Mile Zero Air Station, Military"),
    ([1958.1, 314.5, 3.9], "Ocean Beach"),
    ([1359.7, -108.4, 3.4], "Vice Beach Marina"),
    ([-2567.0, -5888.8, 3.0], "Key Lento Marina"),
    ([-513.5, -45.7, 2.6], "Vice City Downtown"),
    // The title's own: its shop sells what one needs to shoot there.
    ([-2317.6, 1231.7, 6.2], "Griffin Shooting Range"),
    ([-3299.3, 1461.6, 5.2], "Swampy Sal's"),
    ([-4006.9, 4756.0, 25.9], "Thrillbilly Mud Club"),
    ([-6733.3, 2323.3, 19.0], "Gellhorn Raceway"),
    ([-3430.0, 6370.2, 403.6], "Mount Kalaga"),
    (UP, "1,000 m Up, in Your Aircraft"),
];

/// Where the player is taken, since when, and whether they were put there yet.
static GOING: Mutex<Option<(V, Instant, bool)>> = Mutex::new(None);

/// Takes the player to that place.
pub(super) fn travel(to: V) {
    *GOING.lock().unwrap_or_else(|e| e.into_inner()) = Some((to, Instant::now(), false));
}
/// Whether they are where they were to go, for a moment: the ground has to load.
pub(super) fn arrived() -> bool {
    GOING.lock().unwrap_or_else(|e| e.into_inner()).is_none_or(|g| g.2 && g.1.elapsed().as_secs_f32() > SETTLES_IN)
}
/// Leaves them where they are, with what they have.
pub(super) fn stay() {
    *GOING.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CALLED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *CAME.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
const SETTLES_IN: f32 = 2.5;
/// How long the ground there may take to load (s). Who falls this far below it (m) is put back.
const LOADS_WITHIN: f32 = 25.0;
const FELL: f32 = 2.0;

/// Takes the aircraft with the player up. Hold Y there to jump out with a parachute.
fn go_up(base: usize) -> &'static str {
    let craft = crate::vehicle::vehicle().filter(|_| crate::vehicle::seat() == crate::vehicle::Seat::AircraftPilot);
    let Some((craft, rows)) = craft.and_then(|c| Some((c, read::<Matrix>(c + 0x40)?))) else { return "Get In an Aircraft First" };
    let at = world(rows[3]);
    let ahead = if crate::vehicle::in_helicopter() { [0.0; 3] } else { unit([rows[1][0], rows[1][1], 0.0]).unwrap_or([0.0; 3]) };
    grab::fling(base, craft, [at[0], at[1], at[2].max(UP[2])], scale(ahead, CRUISES));
    vr::log_msg(&format!("vr: test tools: the aircraft is taken up from {at:.0?}"));
    "You Are There"
}

fn go(base: usize, player: usize) {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    let mut going = GOING.lock().unwrap_or_else(|e| e.into_inner());
    let Some((to, since, there)) = *going else { return };
    if to == UP {
        *going = None;
        say(Travel, if *KNOWN.get_or_init(|| grab::there(base, &[grab::PLACE])) { go_up(base) } else { "Not in This Version" });
        return;
    }
    if !there && (crate::vehicle::vehicle().is_some() || !*KNOWN.get_or_init(|| grab::there(base, &[grab::PLACE]))) {
        *going = None;
        say(Travel, if crate::vehicle::vehicle().is_some() { "Get Out First" } else { "Not in This Version" });
        return;
    }
    let Some(here) = read::<[f32; 4]>(player + 0x70).map(world) else { return };
    // Somewhere else by now: walked off, or the title took them away.
    let left = there && (here[0] - to[0]).hypot(here[1] - to[1]) > 30.0;
    if left || since.elapsed().as_secs_f32() > LOADS_WITHIN {
        *going = None;
        return;
    }
    if !there || here[2] < to[2] - FELL {
        let above = [to[0], to[1], to[2] + 0.3];
        // SAFETY: on the title's own thread with a live player, and the command was checked.
        unsafe { grab::run(base, grab::PLACE, grab::Args::default().entity(grab::handle(base, player)).vector(above).yes(false).yes(false).yes(false).slot(0), 0) };
        if !there {
            vr::log_msg(&format!("vr: test tools: taken from {here:.0?} to {to:.0?}"));
            say(Travel, "You Are There");
            *going = Some((to, Instant::now(), true));
        }
    }
}

/// How the last one went.
pub fn said(tool: Tool) -> Option<&'static str> {
    SAID.lock().unwrap_or_else(|e| e.into_inner()).filter(|s| s.0 == tool).map(|s| s.1)
}

fn say(tool: Tool, what: &'static str) {
    *SAID.lock().unwrap_or_else(|e| e.into_inner()) = Some((tool, what));
}

fn known(base: usize, f: ([u8; 8], usize)) -> bool {
    read::<[u8; 8]>(base + f.1) == Some(f.0)
}

/// So many dollars endless money is.
const PURSE: i32 = 5000;
/// Dollars, and the title's reason for what is found.
const CASH: u32 = 0x7C40_7083;
const FOUND: u32 = 0xBC94_03C8;
const ADD_ITEMS: ([u8; 8], usize) = ([0x4d, 0x85, 0xc9, 0x0f, 0x8f, 0xa7, 0x7e, 0xcc], 0x011F_C930);
const COUNTS: usize = 0x00D1_5860;
const NOTHING: usize = 0x0AB3_CD80;

/// Fills the player's purse up to so many dollars (viper-community/viper, `give_items`).
pub(super) fn cash(base: usize, id: u32, dollars: i32) {
    if !known(base, ADD_ITEMS) || !known(base, ADD_WEAPON) {
        return;
    }
    let Some(inventory) = arsenal::inventory(base, id) else { return };
    // SAFETY: on the title's own thread with a live inventory; the version was checked by the other two.
    let count: extern "system" fn(usize, u32) -> i32 = unsafe { std::mem::transmute(base + COUNTS) };
    let had = count(inventory + QUERY, CASH);
    let Some(query) = read::<usize>(inventory + QUERY + 8).filter(|&p| p >= 65536 && (0..dollars).contains(&had)) else { return };
    let mut number = read::<u32>(base + NOTHING).unwrap_or(0);
    let flag = 0u8;
    // SAFETY: as above, and the function was checked.
    let add: extern "system" fn(usize, *mut u32, u32, i64, u32, *const u8) = unsafe { std::mem::transmute(base + ADD_ITEMS.1) };
    add(query, &mut number, CASH, i64::from(dollars - had), FOUND, &flag);
    vr::log_msg(&format!("vr: test tools: ${had} in the purse, now ${}", count(inventory + QUERY, CASH)));
}

const NO_ROOM: &str = "No Room for It";
const HAVE: &str = "You Have It";
/// Puts a weapon in the inventory the way one is picked up.
pub(super) fn give(base: usize, id: u32, hash: u32, ammo: i32) -> &'static str {
    if !known(base, ADD_WEAPON) || !known(base, CAN_ADD) || !arsenal::known(base) {
        return "Not in This Version";
    }
    let Some(inventory) = arsenal::inventory(base, id) else { return "Not Now" };
    if arsenal::own(base, inventory, hash).is_some() {
        return HAVE;
    }
    let Some(info) = arsenal::info(base, hash) else { return "Not in This Version" };
    // SAFETY: on the title's own thread, a live inventory and weapon, and the function was checked.
    let can: extern "system" fn(usize, usize, u8) -> u8 = unsafe { std::mem::transmute(base + CAN_ADD.1) };
    let query = inventory + QUERY;
    if can(query, info, 0) == 0 {
        // Its places are full: one more of its kind.
        let kind = arsenal::group(base, hash).map(|g| g.1);
        let fits = FITS.iter().find(|f| Some(f.0) == kind).and_then(|f| Some((query + f.1, read::<i32>(query + f.1).filter(|n| (0..8).contains(n))?)));
        let Some((at, most)) = fits else { return NO_ROOM };
        // SAFETY: a field of a live inventory, just read.
        unsafe { (at as *mut i32).write(most + 1) };
        if can(query, info, 0) == 0 {
            // SAFETY: as above.
            unsafe { (at as *mut i32).write(most) };
            return NO_ROOM;
        }
    }
    if add(base, query, hash, ammo) == 0 { NO_ROOM } else { HAVE }
}

/// Puts so many rounds and the weapon itself, if it is not there, in the inventory of `query`.
fn add(base: usize, query: usize, hash: u32, ammo: i32) -> u32 {
    #[repr(C, align(16))]
    struct Block<const N: usize>([u8; N]);
    let mut request = Block([0u8; 0x90]);
    for (at, word) in [(0x64, hash), (0x70, 0xBC93_F7C8), (0x74, ammo as u32), (0x78, 0xA121_2100)] {
        request.0[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    let mut done = Block([0u8; 0x70]);
    let mut number = 0u32;
    // SAFETY: as above; the request and the empty callback are the title's size.
    let add: extern "system" fn(usize, *mut u32, *mut u8, *mut u8) = unsafe { std::mem::transmute(base + ADD_WEAPON.1) };
    add(query, &mut number, request.0.as_mut_ptr(), done.0.as_mut_ptr());
    number
}

/// What does not run out has to be there first: two fillings at least for the gun in the hand.
fn refill(base: usize, id: u32) {
    /// One that did not get any stays as it is.
    static IN_VAIN: Mutex<Option<(u32, i32)>> = Mutex::new(None);
    let Some((hash, total, most)) = gunplay::rounds() else { return };
    let mut in_vain = IN_VAIN.lock().unwrap_or_else(|e| e.into_inner());
    if *in_vain == Some((hash, total)) {
        return;
    }
    let Some(inventory) = arsenal::inventory(base, id).filter(|_| total < 2 * most && known(base, ADD_WEAPON)) else { return };
    *in_vain = Some((hash, total));
    let given = add(base, inventory + QUERY, hash, 4 * most);
    vr::log_msg(&format!("vr: test tools: {hash:08x} had {total} rounds, {} more, given={given}, now {:?}", 4 * most, gunplay::rounds().map(|r| r.1)));
}

/// How far it is with making room for a new weapon: one of its kind has to be in the hand to be
/// dropped.
#[derive(Clone, Copy, PartialEq)]
enum Room {
    Asked,
    Drawn,
    Dropped,
}

/// The title lets the weapon in the hand fall. It can be taken up again. Whether it knows how.
pub(super) fn drop_weapon(base: usize, player: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    if !*KNOWN.get_or_init(|| grab::there(base, &[DROP])) {
        return false;
    }
    // Both no: it lies there and is not seen.
    let args = grab::Args::default().entity(grab::handle(base, player)).yes(true).yes(false);
    // SAFETY: on the title's own thread with a live player, and the command was checked.
    unsafe { grab::run(base, DROP, args, 0) };
    true
}

/// Drops the gun in the hand if it is of the kind that the new one needs the place of. If not, draws
/// the one of that kind that was held last.
fn make_room(base: usize, player: usize, id: u32, hash: u32, far: Room) -> Option<Room> {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    if !*KNOWN.get_or_init(|| grab::there(base, &[DROP])) || !arsenal::known(base) {
        return None;
    }
    let held = arsenal::in_hand(base, player);
    let kind = arsenal::group(base, hash)?.1;
    if held == 0 || arsenal::group(base, held).is_none_or(|g| g.1 != kind) {
        if far == Room::Asked {
            let old = arsenal::latest(base, arsenal::inventory(base, id)?, kind)?;
            return arsenal::hold(base, id, old).then_some(Room::Drawn);
        }
        return Some(far);
    }
    drop_weapon(base, player);
    vr::log_msg(&format!("vr: test tools: {held:08x} is dropped for {hash:08x}"));
    Some(Room::Dropped)
}

fn give_wanted(base: usize, player: usize, id: u32) {
    /// The one that was given goes in the hand as soon as it can.
    static NEW: Mutex<Option<(u32, Instant)>> = Mutex::new(None);
    let mut new = NEW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((hash, since)) = *new
        // A fishing rod that is taken out while it is in the hand no longer hears the left trigger.
        && (since.elapsed() > MAKES_ROOM || arsenal::in_hand(base, player) == hash || arsenal::hold(base, id, hash))
    {
        *new = None;
    }
    let mut wanted = WANTED.lock().unwrap_or_else(|e| e.into_inner());
    let Some((tool, hash, since, far)) = *wanted else { return };
    let mut how = give(base, id, hash, tool.rounds());
    if how == NO_ROOM {
        if far != Room::Dropped
            && since.elapsed() < MAKES_ROOM
            && let Some(now) = make_room(base, player, id, hash, far)
        {
            if now != far {
                *wanted = Some((tool, hash, Instant::now(), now));
            }
            return;
        }
        if far == Room::Dropped && since.elapsed() < MAKES_ROOM {
            return;
        }
        how = "Hold One to Swap It";
    }
    *wanted = None;
    *new = (how == HAVE).then(|| (hash, Instant::now()));
    vr::log_msg(&format!("vr: test tools: {tool:?} {hash:08x}: {how}"));
    say(tool, how);
}

/// The player's share of every kind of damage before nothing hurt them.
static HURT: Mutex<Option<(usize, [f32; KINDS])>> = Mutex::new(None);

fn unhurt(base: usize, player: usize, on: bool) {
    let mut was = HURT.lock().unwrap_or_else(|e| e.into_inner());
    if !known(base, HURTS) || (!on && was.is_none()) {
        return;
    }
    // SAFETY: on the title's own thread with a live player, and the function was checked.
    let set: extern "system" fn(usize, i32, f32) = unsafe { std::mem::transmute(base + HURTS.1) };
    if on {
        if was.is_none_or(|w| w.0 != player) {
            *was = Some((player, std::array::from_fn(|kind| strike::share_of(base, player, kind).unwrap_or(1.0))));
        }
        (0..KINDS).for_each(|kind| set(player, kind as i32, 0.0));
    } else if let Some((who, shares)) = was.take()
        && who == player
    {
        shares.iter().enumerate().for_each(|(kind, share)| set(player, kind as i32, *share));
    }
}

/// After the title's own tick, on its thread.
pub fn tick() {
    static WAS: AtomicU32 = AtomicU32::new(0);
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let base = BASE.load(Acquire);
    if MENU {
        // For test runs without the menu.
        static FROM_START: OnceLock<()> = OnceLock::new();
        FROM_START.get_or_init(|| set(Unhurt, is_on(Unhurt) || std::env::var_os("LARP_NO_DAMAGE").is_some_and(|v| v == "1")));
    }
    let (on, was) = (ON.load(Acquire), WAS.load(Acquire));
    let waits = CALLED.lock().unwrap_or_else(|e| e.into_inner()).is_some() || CAME.lock().unwrap_or_else(|e| e.into_inner()).is_some() || WANTED.lock().unwrap_or_else(|e| e.into_inner()).is_some() || GOING.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    if base == 0 || ((on | was) == 0 && !waits) {
        return;
    }
    let Some(player) = read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536 && grab::settled(base)) else { return };
    let Some(id) = read::<u32>(player + 0x9c) else { return };
    let called = CALLED.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some((tool, model)) = called {
        let how = if known(base, BRING) {
            // SAFETY: on the title's own thread, where its cheats run, and the function was checked.
            let bring: extern "system" fn(u64) = unsafe { std::mem::transmute(base + BRING.1) };
            bring(model);
            *CAME.lock().unwrap_or_else(|e| e.into_inner()) = Some((tool, model, Instant::now(), None));
            "Coming"
        } else {
            "Not in This Version"
        };
        vr::log_msg(&format!("vr: test tools: {tool:?}: {how}"));
        say(tool, how);
    }
    give_wanted(base, player, id);
    let_it_down(base, player);
    go(base, player);
    if MENU && (on | was) & Fireworks.bit() != 0 && !fireworks::tick(base, player, on & Fireworks.bit() != 0) {
        set(Fireworks, false);
    }
    // The title sets some of these again.
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if on == was && last.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
        return;
    }
    *last = Some(Instant::now());
    WAS.store(on, Release);
    let changed = |t: Tool| (on | was) & t.bit() != 0;
    if changed(Unhurt) {
        unhurt(base, player, on & Unhurt.bit() != 0);
    }
    if changed(Ammo) && known(base, ENDLESS) && arsenal::known(base)
        && let Some(inventory) = arsenal::inventory(base, id)
    {
        // SAFETY: on the title's own thread, a live inventory, and the function was checked.
        let endless: extern "system" fn(usize, u8) = unsafe { std::mem::transmute(base + ENDLESS.1) };
        endless(inventory + QUERY, u8::from(on & Ammo.bit() != 0));
    }
    if on & Ammo.bit() != 0 && arsenal::known(base) {
        refill(base, id);
    }
    if MENU && on & Money.bit() != 0 {
        cash(base, id, PURSE);
    }
    if changed(Police) && known(base, MOST_WANTED) && known(base, FORGIVE) {
        let off = on & Police.bit() != 0;
        // SAFETY: on the title's own thread with a live player, and both functions were checked.
        let (most, forgive): (extern "system" fn(i32), extern "system" fn(usize)) = unsafe { (std::mem::transmute(base + MOST_WANTED.1), std::mem::transmute(base + FORGIVE.1)) };
        most(if off { 0 } else { STARS });
        if off && was & Police.bit() == 0 {
            forgive(player);
        }
    }
    if on != was {
        vr::log_msg(&format!("vr: test tools: on={:?}", Tool::ALL.into_iter().filter(|t| on & t.bit() != 0).collect::<Vec<_>>()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_does_one_thing() {
        for t in Tool::ALL {
            assert_eq!([t.stays(), !t.guns().is_empty(), !t.rides().is_empty(), !t.spots().is_empty()].iter().filter(|x| **x).count(), 1, "{t:?}");
            assert_eq!(t.about().2.is_empty(), t.stays() || !MENU, "{t:?}");
        }
    }

    #[test]
    fn every_gun_the_reload_knows_can_be_chosen_once() {
        let all: Vec<Gun> = Tool::ALL.iter().filter(|t| !matches!(t, Thrown | Blade | Rod | Glasses)).flat_map(|t| t.guns()).copied().collect();
        let known = include_str!("weapon_poses.txt").lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(all.len(), known);
        let mut hashes: Vec<u32> = all.iter().map(|g| g.0).collect();
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), known);
        assert!(Sniper.guns().contains(&(0x2F82_4957, "Fairview FF-SR")) && Sniper.guns().len() == 5);
    }

    #[test]
    fn without_the_menu_only_the_practice_gives_anything() {
        if MENU {
            return;
        }
        for t in Tool::ALL {
            (set(t, true), ask(t, 0));
            assert!(!is_on(t) && said(t).is_none() && t.about() == ("", "", ""), "{t:?}");
        }
        assert!(WANTED.lock().unwrap().is_none() && CALLED.lock().unwrap().is_none() && arrived());
    }

    #[test]
    fn a_switch_stays_until_it_is_turned_off() {
        if !MENU {
            return;
        }
        set(Police, true);
        assert!(is_on(Police) && !is_on(Unhurt));
        set(Police, false);
        assert!(!is_on(Police));
    }
}
