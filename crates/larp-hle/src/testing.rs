//! To try things out (F10, "Test tools"): a weapon or a vehicle at once, ammunition that does not run
//! out, a player nobody hurts and police that does not come. The switches last until the game ends.
//! What was given is the title's from then on: it saves the weapons, and it notes in the profile that
//! a vehicle came by a cheat.
//!
//! The title's functions are from viper-community/viper (GPL-3.0-or-later), as are the hashes of the
//! vehicles.
use super::*;
use std::sync::atomic::AtomicU32;

/// A gun by its name's hash, and what it is called.
pub type Gun = (u32, &'static str);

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
    Ammo,
    Unhurt,
    Police,
}
use Tool::*;

impl Tool {
    pub const ALL: [Self; 16] = [Pistol, Revolver, Smg, Rifle, Shotgun, Sniper, MachineGun, Launcher, Car, Motorcycle, Boat, Plane, Helicopter, Ammo, Unhurt, Police];

    fn bit(self) -> u32 {
        1 << self as u32
    }

    /// Whether it stays on, and is not done once.
    pub fn stays(self) -> bool {
        matches!(self, Ammo | Unhurt | Police)
    }

    /// Its name, what it does, and what its button says.
    pub fn about(self) -> (&'static str, &'static str, &'static str) {
        const KEEPS: &str = "Go through the list, then confirm the one you want. It goes to a free place on your body and stays in your save game. With no place free you drop the gun of that kind that is in your hand.";
        const COMES: &str = "It appears next to you, so stand where there is room. The game notes that a cheat was used.";
        match self {
            Pistol => ("Pistols", KEEPS, "Choose One"),
            Revolver => ("Revolvers", KEEPS, "Choose One"),
            Smg => ("Submachine Guns", KEEPS, "Choose One"),
            Rifle => ("Rifles", KEEPS, "Choose One"),
            Shotgun => ("Shotguns", KEEPS, "Choose One"),
            Sniper => ("Sniper Rifles", KEEPS, "Choose One"),
            MachineGun => ("Machine Guns", KEEPS, "Choose One"),
            Launcher => ("Launchers", KEEPS, "Choose One"),
            Car => ("Sports Car", COMES, "Bring It Here"),
            Motorcycle => ("Motorcycle", COMES, "Bring It Here"),
            Boat => ("Boat", "It appears next to you, so stand in the water. The game notes that a cheat was used.", "Bring It Here"),
            Plane => ("Plane", "It appears next to you and is wide, so stand on open ground like a beach, away from trees and poles. The game notes that a cheat was used.", "Bring It Here"),
            Helicopter => ("Helicopter", COMES, "Bring It Here"),
            Ammo => ("Endless Ammunition", "What you carry for your weapons does not run out. You still reload. Until you end the game.", ""),
            Unhurt => ("Never Hurt", "Nothing hurts you. Until you end the game.", ""),
            Police => ("No Police", "The police does not look for you, whatever you do. Until you end the game.", ""),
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
        all.get(self as usize).map_or(&[], Vec::as_slice)
    }

    /// How much ammunition comes with one.
    fn rounds(self) -> i32 {
        match self {
            Pistol | Smg | Rifle => 240,
            MachineGun => 400,
            Launcher => 12,
            _ => 60,
        }
    }

    pub fn vehicle(self) -> Option<u64> {
        Some(match self {
            Car => 0x4892_BE1F_9E76_DE37,
            Motorcycle => 0xBBE5_73F0_B7DA_49A8,
            Boat => 0x1894_B0C6_83E7_E218,
            Plane => 0xF9C6_1F0E_9075_2BED,
            Helicopter => 0x7261_F9EA_A39B_720E,
            _ => return None,
        })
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

static ASKED: AtomicU32 = AtomicU32::new(0);
/// The gun that was chosen last, since when, and whether another was dropped for it.
static WANTED: Mutex<Option<(Tool, u32, Instant, bool)>> = Mutex::new(None);
static ON: AtomicU32 = AtomicU32::new(0);
static SAID: Mutex<Option<(Tool, &'static str)>> = Mutex::new(None);

/// Done after the title's next tick.
pub fn ask(tool: Tool) {
    say(tool, "Coming");
    ASKED.fetch_or(tool.bit(), std::sync::atomic::Ordering::AcqRel);
}

/// The same for one of its guns.
pub fn ask_gun(tool: Tool, which: usize) {
    if let Some(&(hash, _)) = tool.guns().get(which) {
        say(tool, "Coming");
        *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some((tool, hash, Instant::now(), false));
    }
}

pub fn set(tool: Tool, on: bool) {
    if on {
        ON.fetch_or(tool.bit(), std::sync::atomic::Ordering::AcqRel);
    } else {
        ON.fetch_and(!tool.bit(), std::sync::atomic::Ordering::AcqRel);
    }
}

pub fn is_on(tool: Tool) -> bool {
    ON.load(Acquire) & tool.bit() != 0
}

/// The vehicle that was asked for last, and when.
static CAME: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
/// How long and how near to the player it is looked for (s, m).
const COMES_WITHIN: f32 = 8.0;
const COMES_NEAR: f32 = 40.0;
const VEHICLES: usize = 0x0ABB_E8C8;

/// The title puts it in the air and leaves it there until something touches it.
fn let_it_down(base: usize, player: usize) {
    let mut came = CAME.lock().unwrap_or_else(|e| e.into_inner());
    let Some((model, at)) = *came else { return };
    if at.elapsed().as_secs_f32() > COMES_WITHIN {
        *came = None;
        return;
    }
    let (Some(pool), Some(here)) = (grab::Pool::at(base + VEHICLES), read::<[f32; 4]>(player + 0x70).map(world)) else { return };
    let mut near = Vec::new();
    pool.near(0..pool.slots, &[here], COMES_NEAR, &mut near);
    near.into_iter().for_each(|t| grab::wake(base, t, model));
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

const NO_ROOM: &str = "No Room for It";
/// Puts a weapon in the inventory the way one is picked up.
pub(super) fn give(base: usize, id: u32, hash: u32, ammo: i32) -> &'static str {
    #[repr(C, align(16))]
    struct Block<const N: usize>([u8; N]);
    if !known(base, ADD_WEAPON) || !known(base, CAN_ADD) || !arsenal::known(base) {
        return "Not in This Version";
    }
    let Some(inventory) = arsenal::inventory(base, id) else { return "Not Now" };
    if arsenal::own(base, inventory, hash).is_some() {
        return "You Have It";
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
    let mut request = Block([0u8; 0x90]);
    for (at, word) in [(0x64, hash), (0x70, 0xBC93_F7C8), (0x74, ammo as u32), (0x78, 0xA121_2100)] {
        request.0[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
    let mut done = Block([0u8; 0x70]);
    let mut number = 0u32;
    // SAFETY: as above; the request and the empty callback are the title's size.
    let add: extern "system" fn(usize, *mut u32, *mut u8, *mut u8) = unsafe { std::mem::transmute(base + ADD_WEAPON.1) };
    add(query, &mut number, request.0.as_mut_ptr(), done.0.as_mut_ptr());
    if number == 0 { NO_ROOM } else { "You Have It" }
}

/// Drops the gun in the hand if it is of the kind that the new one needs the place of.
fn make_room(base: usize, player: usize, hash: u32) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    if !*KNOWN.get_or_init(|| grab::there(base, &[DROP])) || !arsenal::known(base) {
        return false;
    }
    let held = arsenal::in_hand(base, player);
    let kind = |hash| arsenal::group(base, hash).map(|g| g.1);
    if held == 0 || kind(held).is_none() || kind(held) != kind(hash) {
        return false;
    }
    let args = grab::Args::default().entity(grab::handle(base, player)).yes(false).yes(false);
    // SAFETY: on the title's own thread with a live player, and the command was checked.
    unsafe { grab::run(base, DROP, args, 0) };
    true
}

fn give_wanted(base: usize, player: usize, id: u32) {
    let mut wanted = WANTED.lock().unwrap_or_else(|e| e.into_inner());
    let Some((tool, hash, since, dropped)) = *wanted else { return };
    let mut how = give(base, id, hash, tool.rounds());
    if how == NO_ROOM {
        if !dropped && make_room(base, player, hash) {
            vr::log_msg(&format!("vr: test tools: the gun in the hand is dropped for {hash:08x}"));
            *wanted = Some((tool, hash, Instant::now(), true));
            return;
        }
        if dropped && since.elapsed() < MAKES_ROOM {
            return;
        }
        how = "Hold One to Swap It";
    }
    *wanted = None;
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
    // For test runs without the menu.
    static FROM_START: OnceLock<()> = OnceLock::new();
    FROM_START.get_or_init(|| set(Unhurt, is_on(Unhurt) || std::env::var_os("LARP_NO_DAMAGE").is_some_and(|v| v == "1")));
    let (asked, on, was) = (ASKED.load(Acquire), ON.load(Acquire), WAS.load(Acquire));
    let waits = CAME.lock().unwrap_or_else(|e| e.into_inner()).is_some() || WANTED.lock().unwrap_or_else(|e| e.into_inner()).is_some();
    if base == 0 || ((asked | on | was) == 0 && !waits) {
        return;
    }
    let Some(player) = read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536 && crate::vehicle::in_world()) else { return };
    let Some(id) = read::<u32>(player + 0x9c) else { return };
    for tool in Tool::ALL.into_iter().filter(|t| asked & t.bit() != 0) {
        ASKED.fetch_and(!tool.bit(), std::sync::atomic::Ordering::AcqRel);
        let how = if let Some(model) = tool.vehicle().filter(|_| known(base, BRING)) {
            // SAFETY: on the title's own thread, where its cheats run, and the function was checked.
            let bring: extern "system" fn(u64) = unsafe { std::mem::transmute(base + BRING.1) };
            bring(model);
            *CAME.lock().unwrap_or_else(|e| e.into_inner()) = Some((model, Instant::now()));
            "It Is Here"
        } else {
            "Not in This Version"
        };
        vr::log_msg(&format!("vr: test tools: {tool:?}: {how}"));
        say(tool, how);
    }
    give_wanted(base, player, id);
    let_it_down(base, player);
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
            assert_eq!([t.stays(), !t.guns().is_empty(), t.vehicle().is_some()].iter().filter(|x| **x).count(), 1, "{t:?}");
            assert_eq!(t.about().2.is_empty(), t.stays(), "{t:?}");
        }
    }

    #[test]
    fn every_gun_the_reload_knows_can_be_chosen_once() {
        let all: Vec<Gun> = Tool::ALL.iter().flat_map(|t| t.guns()).copied().collect();
        let known = include_str!("weapon_poses.txt").lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(all.len(), known);
        let mut hashes: Vec<u32> = all.iter().map(|g| g.0).collect();
        hashes.sort_unstable();
        hashes.dedup();
        assert_eq!(hashes.len(), known);
        assert!(Sniper.guns().contains(&(0x2F82_4957, "Fairview FF-SR")) && Sniper.guns().len() == 5);
    }

    #[test]
    fn a_switch_stays_until_it_is_turned_off() {
        set(Police, true);
        assert!(is_on(Police) && !is_on(Unhurt));
        set(Police, false);
        assert!(!is_on(Police));
    }
}
