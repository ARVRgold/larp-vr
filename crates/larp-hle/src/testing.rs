//! To try things out (F10, "Test tools"): a weapon or a vehicle at once, ammunition that does not run
//! out, a player nobody hurts and police that does not come. The switches last until the game ends.
//! What was given is the title's from then on: it saves the weapons, and it notes in the profile that
//! a vehicle came by a cheat.
//!
//! The title's functions are from viper-community/viper (GPL-3.0-or-later), as are the hashes of the
//! vehicles.
use super::*;
use std::sync::atomic::AtomicU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Tool {
    Sniper,
    Rifle,
    Smg,
    Shotgun,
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
    pub const ALL: [Self; 13] = [Sniper, Rifle, Smg, Shotgun, Launcher, Car, Motorcycle, Boat, Plane, Helicopter, Ammo, Unhurt, Police];

    fn bit(self) -> u32 {
        1 << self as u32
    }

    /// Whether it stays on, and is not done once.
    pub fn stays(self) -> bool {
        matches!(self, Ammo | Unhurt | Police)
    }

    /// Its name, what it does, and what its button says.
    pub fn about(self) -> (&'static str, &'static str, &'static str) {
        const KEEPS: &str = "It goes to a free place on your body and stays in your save game.";
        const COMES: &str = "It appears next to you, so stand where there is room. The game notes that a cheat was used.";
        match self {
            Sniper => ("Sniper Rifle", KEEPS, "Give It to Me"),
            Rifle => ("Assault Rifle", KEEPS, "Give It to Me"),
            Smg => ("Submachine Gun", KEEPS, "Give It to Me"),
            Shotgun => ("Shotgun", KEEPS, "Give It to Me"),
            Launcher => ("Grenade Launcher", KEEPS, "Give It to Me"),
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

    /// The weapon it gives, and with how much ammunition.
    fn weapon(self) -> Option<(u32, i32)> {
        Some(match self {
            Sniper => (0x2F82_4957, 40),
            Rifle => (0xA13B_CF8E, 240),
            Smg => (0x42A2_194A, 240),
            Shotgun => (0xE33B_F980, 60),
            Launcher => (0x7115_D13A, 12),
            _ => return None,
        })
    }

    fn vehicle(self) -> Option<u64> {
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

static ASKED: AtomicU32 = AtomicU32::new(0);
static ON: AtomicU32 = AtomicU32::new(0);
static SAID: Mutex<Option<(Tool, &'static str)>> = Mutex::new(None);

/// Done after the title's next tick.
pub fn ask(tool: Tool) {
    say(tool, "Coming");
    ASKED.fetch_or(tool.bit(), std::sync::atomic::Ordering::AcqRel);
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
        let Some((at, most)) = fits else { return "No Room for It" };
        // SAFETY: a field of a live inventory, just read.
        unsafe { (at as *mut i32).write(most + 1) };
        if can(query, info, 0) == 0 {
            // SAFETY: as above.
            unsafe { (at as *mut i32).write(most) };
            return "No Room for It";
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
    if number == 0 { "No Room for It" } else { "You Have It" }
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
    if base == 0 || ((asked | on | was) == 0 && CAME.lock().unwrap_or_else(|e| e.into_inner()).is_none()) {
        return;
    }
    let Some(player) = read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536 && crate::vehicle::in_world()) else { return };
    let Some(id) = read::<u32>(player + 0x9c) else { return };
    for tool in Tool::ALL.into_iter().filter(|t| asked & t.bit() != 0) {
        ASKED.fetch_and(!tool.bit(), std::sync::atomic::Ordering::AcqRel);
        let how = if let Some((hash, ammo)) = tool.weapon() {
            give(base, id, hash, ammo)
        } else if let Some(model) = tool.vehicle().filter(|_| known(base, BRING)) {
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
            assert_eq!([t.stays(), t.weapon().is_some(), t.vehicle().is_some()].iter().filter(|x| **x).count(), 1, "{t:?}");
            assert_eq!(t.about().2.is_empty(), t.stays(), "{t:?}");
        }
    }

    #[test]
    fn a_switch_stays_until_it_is_turned_off() {
        set(Police, true);
        assert!(is_on(Police) && !is_on(Unhurt));
        set(Police, false);
        assert!(!is_on(Police));
    }
}
