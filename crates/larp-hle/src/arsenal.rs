//! Each weapon the player carries has its own place on the body: pistols at the hips, long guns
//! behind the shoulders, what is swung or thrown at the left hip (LarpCity VR, `holsters = 2`).
//!
//! What goes where and the title's equip request are from gta6-vr's vivr/src/holster.rs, how the
//! inventory is read from viper-community/viper (both GPL-3.0-or-later).
//!
//! The pad [`ask`]s when the right grip closes at a place; [`tick`] runs after the title's tick,
//! reads what is carried, draws and puts away.
use super::*;
use larp_gpu::vr::{HOLSTER_CHEST as CHEST, HOLSTER_PLACES as PLACES};
use std::sync::atomic::{AtomicU32, Ordering::AcqRel};

/// The title's own functions (1.0.2.1): their first bytes, and their place.
const INVENTORY: ([u8; 8], usize) = ([0x48, 0x83, 0xec, 0x28, 0xe8, 0x17, 0x00, 0x00], 0x050A_B0D0);
const FIND_ITEM: ([u8; 8], usize) = ([0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81], 0x01AE_EB20);
const WEAPON_INFO: ([u8; 8], usize) = ([0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57], 0x0008_1790);
const EQUIP_COMPONENT: ([u8; 8], usize) = ([0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d], 0x050E_1520);
const WEAPON_MANAGER: ([u8; 8], usize) = ([0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d], 0x04F3_A1D0);
const EQUIP: ([u8; 8], usize) = ([0x48, 0x83, 0xec, 0x68, 0xc4, 0xc1, 0x7c, 0x10], 0x0053_2B80);
const SCRIPT_HANDLE: ([u8; 8], usize) = ([0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec], 0x002A_6520);
const FUNCTIONS: [([u8; 8], usize); 7] = [INVENTORY, FIND_ITEM, WEAPON_INFO, EQUIP_COMPONENT, WEAPON_MANAGER, EQUIP, SCRIPT_HANDLE];
/// The title's script command for the weapon in a hand: the hash near its start, and its place.
const CURRENT: (u64, usize) = (0x465F_E2AB_C578_1BB4, 0x04A8_2950);

/// What the inventory has for empty hands, and what else is no weapon to carry.
const HANDS: u32 = 0x5595_784F;
const UNARMED: u32 = 0xA271_9263;
const HIDDEN: [u32; 3] = [0x86C4_F67D, 0x0621_0773, 0x3858_6BE1];
/// `joaat("weapon")`, the kind of an item.
const WEAPON: u32 = 0xE68A_4A98;

/// How long the title may take: 0.4 s into an empty hand, up to 1.3 s for another weapon.
const CHECK: Duration = Duration::from_millis(2000);
/// Between two requests.
const AGAIN: Duration = Duration::from_millis(350);
const FRESH_MS: u64 = 400;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Class {
    Side,
    Long,
    Other,
}

/// By the weapon's group, else by how many of its kind the title lets the player carry.
fn class(group: u32, kind: u32) -> Option<Class> {
    match (group, kind) {
        (0x18D5_FA97 | 0xBE5B_8969 | 0x2926_8262, _) => Some(Class::Side),
        (0xD493_21D4 | 0x5C4C_5883, _) => Some(Class::Other),
        (0x451B_04BC | 0x39D5_C192 | 0x3343_1399 | 0xC6E9_A5C5 | 0xB7BB_D827 | 0xA27A_4F9F, _) => Some(Class::Long),
        (_, 2) => Some(Class::Side),
        (_, 1 | 3) => Some(Class::Long),
        _ => None,
    }
}

/// Where a weapon of that class is at home: pistols at the right hip, long guns behind the right
/// shoulder, knives and what is thrown at the left hip. The places after the first are for what finds
/// it taken. A pistol put away in haste beside the shoulder is not looked for there, nor a rifle at
/// the hip.
fn homes(class: Class) -> &'static [usize] {
    match class {
        Class::Side => &[0, 1],
        Class::Long => &[2, 3],
        Class::Other => &[1, CHEST, 0],
    }
}
fn at_home(carried: &[(u32, Class)], weapon: u32, place: usize) -> bool {
    carried.iter().any(|c| c.0 == weapon && homes(c.1).contains(&place))
}

/// Which weapon is where. First where the player put it, then where it was, then the first free
/// place for its class, long guns before blades, then for a gun the left hip.
fn assign(carried: &[(u32, Class)], kept: &[(u32, usize)], before: [u32; PLACES]) -> [u32; PLACES] {
    let mut out = [0; PLACES];
    let put = |out: &mut [u32; PLACES], weapon: u32, place: usize| {
        if out[place] == 0 && !out.contains(&weapon) && carried.iter().any(|c| c.0 == weapon) {
            out[place] = weapon;
        }
    };
    let before = before.into_iter().enumerate().filter(|b| b.1 != 0).map(|(place, weapon)| (weapon, place));
    for (weapon, place) in kept.iter().copied().chain(before).filter(|&(weapon, place)| at_home(carried, weapon, place)) {
        put(&mut out, weapon, place);
    }
    for which in [Class::Side, Class::Long, Class::Other] {
        let of: Vec<u32> = carried.iter().filter(|c| c.1 == which).map(|c| c.0).collect();
        for &weapon in &of {
            homes(which).iter().for_each(|&place| put(&mut out, weapon, place));
        }
        // The first place is not left empty for the second, unless the player wants it there.
        let (first, others) = (homes(which)[0], &homes(which)[1..]);
        if out[first] == 0
            && let Some(&place) = others.iter().find(|&&p| of.contains(&out[p]) && !kept.contains(&(out[p], p)))
        {
            out.swap(first, place);
        }
    }
    for &(weapon, _) in carried.iter().filter(|c| c.1 == Class::Long) {
        put(&mut out, weapon, 1);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Draw(u32),
    /// Put away, and it belongs here from now on.
    Away(bool),
    Nothing,
}

/// What closing the grip at `place` does with `held` in the hand (0: nothing). `homes`: those of that
/// weapon. At the first of them it is always put away, whatever is there.
fn decide(place: usize, held: u32, homes: &[usize], slots: &[u32; PLACES]) -> Act {
    match (held, slots[place]) {
        (0, 0) => Act::Nothing,
        (0, there) => Act::Draw(there),
        (held, there) if held == there => Act::Away(false),
        // Both hands and a gun are often at the chest: only its own weapon goes there.
        _ if place == CHEST && !homes.contains(&place) => Act::Nothing,
        _ if homes.first() == Some(&place) => Act::Away(true),
        (_, 0) => Act::Away(homes.contains(&place)),
        (_, there) => Act::Draw(there),
    }
}

/// For the phone the title puts the weapon away. The left hand has the phone here, so the right one
/// takes the weapon back.
struct Beside {
    /// The weapon that was last in the hand, and when.
    had: Option<(u32, Instant)>,
    /// The phone is out: the weapon to take back, since when it is waited for, and how often it was
    /// asked for.
    out: Option<(Option<u32>, Instant, u32)>,
}

impl Beside {
    /// The phone is there this long after the weapon went, at most.
    const FOR_IT: Duration = Duration::from_millis(1500);
    /// Before that the title has not finished with the phone, or with the last request.
    const WAITS: Duration = Duration::from_millis(400);

    /// The weapon to draw now.
    fn step(&mut self, phone: bool, held: u32, now: Instant) -> Option<u32> {
        if held != 0 {
            self.had = Some((held, now));
        }
        if !phone || held != 0 {
            // One that is put away with the phone out stays away.
            self.out = phone.then_some((None, now, 0));
            return None;
        }
        let had = self.had.filter(|(_, at)| now.saturating_duration_since(*at) < Self::FOR_IT).map(|(weapon, _)| weapon);
        let (weapon, since, asked) = self.out.get_or_insert((had, now, 0));
        if *asked >= 3 || now.saturating_duration_since(*since) < Self::WAITS {
            return None;
        }
        (*since, *asked) = (now, *asked + 1);
        *weapon
    }
}

struct Store {
    beside: Beside,
    slots: [u32; PLACES],
    /// The last weapon in the hand.
    had: u32,
    looked: Option<Instant>,
    /// The weapon asked for, and since when.
    check: Option<(u32, Instant)>,
    last: Option<Instant>,
    said: String,
}
static STORE: Mutex<Store> = Mutex::new(Store { beside: Beside { had: None, out: None }, slots: [0; PLACES], had: 0, looked: None, check: None, last: None, said: String::new() });
/// What was in the hand, the last one first.
static RECENT: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Which of the two characters has an item on them, in the item; 0 for nobody. And the one who is
/// played, in the inventory.
const CARRIED_BY: usize = 0x58;
const PLAYED: usize = 8;
/// The place the grip closed at, plus one.
static ASKED: AtomicU32 = AtomicU32::new(0);
static TICKED: AtomicU64 = AtomicU64::new(0);
/// The places (one bit each) where the grip draws.
static DRAWS: AtomicU32 = AtomicU32::new(0);
/// Asked for in the place of a place: the last weapon, and its bit in [`DRAWS`].
const LAST: usize = PLACES;
/// And that what is in the hand is put away, wherever that is.
const AWAY: usize = PLACES + 1;
/// The same with what is no weapon to carry.
const ANYTHING: usize = PLACES + 2;
/// What the title has in the hand (0: nothing), and when that was asked.
static NOW: Mutex<Option<(u32, Instant)>> = Mutex::new(None);

/// The title's fishing rod.
pub(super) const FISHING_ROD: u32 = 0xCCCA_787D;
static ROD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the title has a fishing rod in the player's hands.
pub fn rod() -> bool {
    ROD.load(Acquire)
}

/// What the title has in the hand on foot, 0 for nothing. `None`: that is not known.
pub(super) fn holds() -> Option<u32> {
    NOW.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, at)| at.elapsed() < Duration::from_millis(300)).map(|(held, _)| held)
}

/// The right grip closed at that place. Whether it needs no button of the title's.
pub fn ask(place: usize) -> bool {
    let live = vr::holsters() == 2 && super::now_ms().saturating_sub(TICKED.load(Acquire)) < FRESH_MS;
    if live {
        ASKED.store(place as u32 + 1, Release);
    }
    live && DRAWS.load(Acquire) & 1 << place != 0
}

/// Whether the hand is empty and the last weapon can be asked for.
pub fn has_last() -> bool {
    vr::holsters() == 2 && super::now_ms().saturating_sub(TICKED.load(Acquire)) < FRESH_MS && DRAWS.load(Acquire) & 1 << LAST != 0
}

pub fn ask_last() {
    ASKED.store(LAST as u32 + 1, Release);
}

pub fn ask_away() {
    ASKED.store(AWAY as u32 + 1, Release);
}

/// The same, whatever it is: a fishing rod too.
pub(super) fn empty_the_hand() {
    ASKED.store(ANYTHING as u32 + 1, Release);
}

pub(super) fn known(base: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| {
        let there = FUNCTIONS.iter().filter(|(bytes, rva)| {
            // SAFETY: only read, where the memory is.
            region(base + rva, 8, false) && unsafe { ((base + rva) as *const [u8; 8]).read() } == *bytes
        }).count();
        // SAFETY: as above.
        let command = region(base + CURRENT.1, 0x100, false)
            && unsafe { ((base + CURRENT.1) as *const [u8; 0x100]).read() }.windows(8).any(|w| w == CURRENT.0.to_le_bytes());
        vr::log_msg(&format!("vr: holsters: {there} of {} functions in place, command={command}", FUNCTIONS.len()));
        there == FUNCTIONS.len() && command
    })
}

fn part_of(base: usize, of: usize, id: u32) -> usize {
    // SAFETY: checked by `known`; each looks an entity's part up by its number and gives 0 for none.
    let part = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + of) };
    part(id)
}

/// An item of an inventory.
#[derive(Clone, Copy)]
struct Item {
    at: usize,
    /// Its name's.
    hash: u32,
    weapon: bool,
}

/// The items of an inventory. The title keeps one for both main characters: most weapons are in it
/// twice, and one that was left behind stays besides a new one.
fn items(inventory: usize) -> Option<Vec<Item>> {
    let map = read::<usize>(inventory + 0x10).filter(|&p| p >= 65536)?;
    let groups = read::<u32>(map + 0x60).filter(|n| (1..=4096).contains(n))? as usize;
    let at = read::<usize>(map + 0x68).filter(|&p| p >= 65536)?;
    let mut out = Vec::new();
    for group in (0..groups).map(|g| at + g * 400) {
        let used = read::<[u8; 16]>(group)?;
        for slot in (0..16).filter(|&i| used[i] < 0x80) {
            let Some(item) = read::<usize>(group + 16 + slot * 24 + 16).filter(|&p| p >= 65536) else { continue };
            let Some(what) = read::<usize>(item + 0x38).filter(|&p| p >= 65536) else { continue };
            if let Some([hash, _, kind]) = read::<[u32; 3]>(what + 8) {
                out.push(Item { at: item, hash, weapon: kind == WEAPON });
            }
        }
    }
    Some(out)
}

/// The weapons the player with that number has on them; `known` first.
pub(super) fn carried(base: usize, id: u32) -> Vec<u32> {
    let Some(inventory) = inventory(base, id) else { return Vec::new() };
    let mut all: Vec<u32> = items(inventory).unwrap_or_default().iter().filter(|i| i.weapon && ![0, HANDS, UNARMED].contains(&i.hash)).map(|i| i.hash).collect();
    all.sort_unstable();
    all.dedup();
    all.retain(|&h| own(base, inventory, h).is_some());
    all
}

/// The inventory of the entity with that number, and what the title knows of a weapon; `known` first.
pub(super) fn inventory(base: usize, id: u32) -> Option<usize> {
    Some(part_of(base, INVENTORY.1, id)).filter(|&p| p >= 65536)
}
pub(super) fn info(base: usize, hash: u32) -> Option<usize> {
    Some(part_of(base, WEAPON_INFO.1, hash)).filter(|&p| p >= 65536)
}

/// A weapon's group and carry kind, once the title has loaded them.
pub(super) fn group(base: usize, hash: u32) -> Option<(u32, u32)> {
    let info = info(base, hash)?;
    let shared = read::<usize>(info + 0x28).filter(|&p| p >= 65536).unwrap_or(info);
    let [group, kind] = read::<[u32; 2]>(read::<usize>(shared + 0x10).filter(|&p| p >= 65536)? + 0x2c)?;
    Some((group, kind))
}

/// Whether the title has it among what is fired, not among blades, clubs and what is thrown.
pub(super) fn shoots(base: usize, hash: u32) -> bool {
    /// Pistols, revolvers, submachine guns, rifles, machine guns, shotguns, sniper rifles, launchers, stun guns.
    const FIRED: [u32; 9] = [0x18D5_FA97, 0xBE5B_8969, 0xC6E9_A5C5, 0x39D5_C192, 0x451B_04BC, 0x3343_1399, 0xB7BB_D827, 0xA27A_4F9F, 0x2926_8262];
    base != 0 && known(base) && group(base, hash).is_some_and(|(group, _)| FIRED.contains(&group))
}

/// The item of that name that the character who is played has on them. With the other one's pistol in
/// the hand the title's weapon wheel says that there is none, and some lie in a car or at home.
pub(super) fn own(base: usize, inventory: usize, hash: u32) -> Option<usize> {
    // Wherever it is.
    let (slot, mode) = (-1i32, -1i32);
    // SAFETY: checked by `known`; it only reads a live inventory and these.
    let find = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, *const u32, *const i32, *const i32) -> usize>(base + FIND_ITEM.1) };
    let first = find(inventory + 0x190, &hash, &slot, &mode);
    if first < 65536 || hash == HANDS {
        return Some(first).filter(|&f| f >= 65536);
    }
    // The title gives the first one, which may be the other character's or one left behind.
    let by = |item: usize| read::<u32>(item + CARRIED_BY).filter(|&who| who != 0);
    let played = read::<u32>(inventory + PLAYED).filter(|&who| who != 0);
    if played.is_some() && by(first) == played {
        return Some(first);
    }
    let all = items(inventory)?;
    let played = played.filter(|_| all.iter().any(|i| by(i.at) == played));
    all.iter().find(|i| i.hash == hash && by(i.at).is_some_and(|who| played.is_none_or(|p| p == who))).map(|i| i.at)
}

/// The weapon of that carry kind that was in the hand last, or else one that is carried.
pub(super) fn latest(base: usize, inventory: usize, kind: u32) -> Option<u32> {
    let recent = RECENT.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let all = items(inventory)?.into_iter().filter(|i| i.weapon).map(|i| i.hash);
    recent.into_iter().chain(all).find(|&h| ![0, HANDS, UNARMED].contains(&h) && group(base, h).is_some_and(|g| g.1 == kind) && own(base, inventory, h).is_some())
}

pub(super) fn in_hand(base: usize, player: usize) -> u32 {
    let mut held = 0u32;
    let args = grab::Args::default().entity(grab::handle(base, player)).slot(&raw mut held as u64).slot(0).yes(false);
    // SAFETY: checked by `known`; the command writes the hash and says whether there is one.
    let any = unsafe { grab::run(base, CURRENT, args, 1) } as u8 != 0;
    if !any || held == HANDS || held == UNARMED { 0 } else { held }
}

/// Asks the title to take that item in the hand, the way its weapon wheel does.
fn equip(base: usize, id: u32, manager: usize, item: usize) -> bool {
    #[repr(C, align(16))]
    struct Request([u8; 0x30]);
    let equip = part_of(base, EQUIP_COMPONENT.1, id);
    // Where the title allows no weapons, it stays that way.
    let (Some(mode), Some(allowed)) = (read::<u8>(manager + 0x49), read::<u8>(manager + 0x1454)) else { return false };
    if equip < 65536 || allowed & 0x20 == 0 {
        return false;
    }
    let mut request = Request([0; 0x30]);
    request.0[0] = if mode & 0x10 != 0 { 1 } else { 2 };
    request.0[4] = 3;
    request.0[0x0d] = 1;
    request.0[0x0e] = 1;
    // SAFETY: checked by `known`; the key is part of a live item, the request as the title's own.
    let ask = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, usize, u32, *mut Request) -> u8>(base + EQUIP.1) };
    ask(equip + 0x10, item + 0x20, 0, &mut request) != 0
}

/// Takes that one in the hand.
pub(super) fn hold(base: usize, id: u32, hash: u32) -> bool {
    let (inventory, manager) = (part_of(base, INVENTORY.1, id), part_of(base, WEAPON_MANAGER.1, id));
    inventory >= 65536 && manager >= 65536 && own(base, inventory, hash).is_some_and(|item| equip(base, id, manager, item))
}

/// The first time the title takes a rod out it does not hear the left trigger with it; the second time
/// it does. So it is put away and taken out again once, when it is there.
fn rod_again(base: usize, player: usize, held: u32, now: Instant) {
    /// It is drawn, and the title has loaded what goes with it. Then the hand is seen empty.
    const DRAWN: Duration = Duration::from_millis(1000);
    const EMPTY: Duration = Duration::from_millis(250);
    /// Whose rod it was, since when the title is as it is, and whether the rod was put away.
    static DONE: Mutex<(usize, u32)> = Mutex::new((0, 0));
    static SINCE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let Some(id) = read::<u32>(player + 0x9c) else { return };
    let (mut since, mut done) = (SINCE.lock().unwrap_or_else(|e| e.into_inner()), DONE.lock().unwrap_or_else(|e| e.into_inner()));
    if *done == (player, id) || !(held == FISHING_ROD || (held == 0 && since.is_some_and(|s| s.1))) {
        *since = None;
        return;
    }
    let (at, away) = *since.get_or_insert((now, false));
    let passed = now.saturating_duration_since(at);
    if !away && passed > DRAWN {
        *since = hold(base, id, HANDS).then_some((now, true));
    } else if away && held == 0 && passed > EMPTY {
        vr::log_msg(&format!("vr: fishing: the rod is taken out again, given={}", hold(base, id, FISHING_ROD)));
        *done = (player, id);
        *since = None;
    } else if away && passed > DRAWN {
        *done = (player, id);
    }
}

/// So long a weapon that was put away may still be seen in the hand.
const LEAVES: Duration = Duration::from_millis(600);

/// Once the title has nothing in the hand, neither has this mod: no crosshair, no finger at a trigger.
fn empties(was: Option<u32>, held: Option<u32>) {
    static SINCE: Mutex<Option<(u32, Instant)>> = Mutex::new(None);
    let mut since = SINCE.lock().unwrap_or_else(|e| e.into_inner());
    match was {
        _ if held != Some(0) => *since = None,
        Some(had) if had != 0 => *since = Some((had, Instant::now())),
        _ => {}
    }
    let Some((had, at)) = *since else { return };
    if at.elapsed() < LEAVES {
        vr::forget_weapon_in_hand();
    } else {
        if vr::current_weapon() != 0 {
            vr::log_msg(&format!("vr: holsters: {had:08x} is away, and something of it is still in the hand: {:08x}", vr::current_weapon()));
        }
        *since = None;
    }
}

/// After the title's own tick, on its thread.
pub fn tick() {
    let base = BASE.load(Acquire);
    // What was asked for where it cannot be done is not done later.
    let asked = (ASKED.swap(0, AcqRel) as usize).checked_sub(1);
    let on = base != 0 && vr::active() && !vr::in_vehicle() && !vr::in_cutscene() && crate::vehicle::in_world() && known(base);
    let player = on.then(|| read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536)).flatten();
    let held = player.map(|player| in_hand(base, player));
    let was = std::mem::replace(&mut *NOW.lock().unwrap_or_else(|e| e.into_inner()), held.map(|held| (held, Instant::now())));
    if was.map(|w| w.0) != held {
        ROD.store(held == Some(FISHING_ROD), Release);
    }
    empties(was.map(|w| w.0), held);
    if let Some((player, held)) = player.zip(held) {
        rod_again(base, player, held, Instant::now());
    }
    let Some((held, player, id)) = player.zip(held).filter(|_| vr::holsters() == 2).and_then(|(p, held)| Some((held, p, read::<u32>(p + 0x9c)?))) else {
        vr::set_holsters_worth(None);
        return;
    };
    let Ok(mut store) = STORE.try_lock() else { return };
    let s = &mut *store;
    let now = Instant::now();
    let due = s.check.is_some() || s.looked.is_none_or(|at| now.saturating_duration_since(at) > Duration::from_millis(250));
    if asked.is_none() && !due {
        return;
    }
    s.looked = Some(now);
    let inventory = part_of(base, INVENTORY.1, id);
    let manager = part_of(base, WEAPON_MANAGER.1, id);
    let Some(items) = (inventory >= 65536 && manager >= 65536).then(|| items(inventory)).flatten() else {
        vr::set_holsters_worth(None);
        return;
    };
    let mut hashes: Vec<u32> = items.iter().filter(|i| i.weapon).map(|i| i.hash).filter(|h| ![0, HANDS, UNARMED].contains(h) && !HIDDEN.contains(h)).collect();
    hashes.sort_unstable();
    hashes.dedup();
    let carried: Vec<(u32, Class)> = hashes.iter().filter(|&&h| own(base, inventory, h).is_some())
        .filter_map(|&h| group(base, h).and_then(|(group, kind)| Some((h, class(group, kind)?)))).collect();
    s.slots = assign(&carried, &vr::holster_kept(), s.slots);
    let at_home = carried.iter().find(|c| c.0 == held).map_or(&[][..], |c| homes(c.1));
    // Something in the hand that is no weapon to carry, such as a tool: left alone.
    let foreign = held != 0 && !carried.iter().any(|c| c.0 == held);
    if held != 0 && !foreign {
        s.had = held;
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        if recent.first() != Some(&held) {
            recent.retain(|&h| h != held);
            recent.insert(0, held);
            recent.truncate(8);
        }
    }
    let last = if held == 0 && carried.iter().any(|c| c.0 == s.had) { Act::Draw(s.had) } else { Act::Nothing };
    let act = |place: usize| match place {
        LAST => last,
        ANYTHING if held != 0 => Act::Away(false),
        _ if foreign || place == ANYTHING => Act::Nothing,
        AWAY => if held != 0 { Act::Away(false) } else { Act::Nothing },
        _ => decide(place, held, at_home, &s.slots),
    };
    let places = |is: fn(Act) -> bool| (0..PLACES).filter(|&p| is(act(p))).map(|p| 1 << p).sum::<u32>();
    vr::set_holsters_worth(Some(places(|a| a != Act::Nothing)));
    // With the title's own short press of LB a second one would draw it again.
    let nothing = own(base, inventory, HANDS);
    let away = if nothing.is_some() { places(|a| matches!(a, Act::Away(_))) } else { 0 };
    DRAWS.store(away | places(|a| matches!(a, Act::Draw(_))) | u32::from(last != Act::Nothing) << LAST, Release);
    TICKED.store(super::now_ms(), Release);
    let said = format!("held={held:08x} places={:08x?} carried={:08x?}", s.slots, carried);
    if said != s.said {
        static SAID: AtomicUsize = AtomicUsize::new(0);
        if SAID.fetch_add(1, Relaxed) < 200 {
            let all: Vec<_> = hashes.iter().map(|&h| (h, group(base, h))).collect();
            vr::log_msg(&format!("vr: holsters: {said} all={all:08x?} player={player:x}"));
        }
        s.said = said;
    }
    if let Some((want, since)) = s.check {
        let took = now.saturating_duration_since(since);
        if held == want || took > CHECK {
            vr::log_msg(&format!("vr: holsters: {want:08x} asked for, {held:08x} in the hand after {} ms", took.as_millis()));
            s.check = None;
            if held == want {
                vr::pulse(1, 0.6, 50);
            }
        }
    }
    let phone = phone_out() && vr::phone_in_left_hand() && vr::one_job_per_hand();
    if let Some(want) = s.beside.step(phone, if foreign { 0 } else { held }, now) {
        let given = own(base, inventory, want).is_some_and(|item| equip(base, id, manager, item));
        vr::log_msg(&format!("vr: holsters: {want:08x} back in the hand beside the phone, given={given}"));
    }
    let Some(place) = asked.filter(|_| s.last.is_none_or(|at| now.saturating_duration_since(at) > AGAIN)) else { return };
    s.last = Some(now);
    match act(place) {
        Act::Draw(want) => {
            let given = own(base, inventory, want).is_some_and(|item| equip(base, id, manager, item));
            vr::log_msg(&format!("vr: holsters: place {place}, held={held:08x}: asked for {want:08x}, given={given}"));
            s.check = given.then_some((want, now));
        }
        Act::Away(stays) => {
            let given = nothing.is_some_and(|item| equip(base, id, manager, item));
            vr::log_msg(&format!("vr: holsters: place {place}: {held:08x} put away, given={given} stays={stays}"));
            if stays && !vr::holster_kept().contains(&(held, place)) {
                vr::keep_in_holster(held, place);
                s.slots = s.slots.map(|w| if w == held { 0 } else { w });
                s.slots[place] = held;
                std::thread::spawn(vr::save_settings);
            }
        }
        Act::Nothing => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Class::*;

    #[test]
    fn each_gun_has_its_place_and_keeps_it() {
        let carried = [(1, Side), (3, Long), (2, Side), (4, Long), (5, Other)];
        let all = assign(&carried, &[], [0; PLACES]);
        assert_eq!(all, [1, 2, 3, 4, 5]);
        // One pistol gone: the other is at the right hip now. A third long gun finds the left one.
        assert_eq!(assign(&[(2, Side), (3, Long), (4, Long), (6, Long)], &[], all), [2, 6, 3, 4, 0]);
        // Where the player put it comes first, whoever was there before.
        assert_eq!(assign(&carried, &[(2, 0), (9, 1)], all), [2, 1, 3, 4, 5]);
        assert_eq!(assign(&carried, &[(4, 2)], all), [1, 2, 4, 3, 5]);
        assert_eq!(assign(&[(2, Side)], &[(2, 1)], all), [0, 2, 0, 0, 0]);
        // A pistol left beside the shoulder is looked for at the hip.
        assert_eq!(assign(&[(1, Side), (3, Long)], &[(1, 2)], [3, 0, 1, 0, 0]), [1, 0, 3, 0, 0]);
        // A knife is at the left hip, never behind a shoulder.
        assert_eq!(assign(&[(1, Side), (5, Other)], &[], [0; PLACES]), [1, 5, 0, 0, 0]);
        assert_eq!(assign(&[(5, Other), (7, Other)], &[], [0; PLACES]), [0, 5, 0, 0, 7]);
        assert_eq!(assign(&[(3, Long), (4, Long), (5, Other)], &[(5, 2)], [0, 0, 5, 0, 0]), [0, 5, 3, 4, 0]);
    }

    #[test]
    fn the_weapon_that_went_for_the_phone_comes_back() {
        let run = |steps: &[(u64, bool, u32)]| {
            let (t0, mut beside) = (Instant::now(), Beside { had: None, out: None });
            steps.iter().map(|&(ms, phone, held)| beside.step(phone, held, t0 + Duration::from_millis(ms))).collect::<Vec<_>>()
        };
        assert_eq!(run(&[(0, false, 7), (250, false, 0), (900, true, 0), (1150, true, 0), (1400, true, 0), (1650, true, 7), (1900, true, 7)]),
            [None, None, None, None, Some(7), None, None]);
        // Put away with the phone out, or long before it came: it stays away.
        assert_eq!(run(&[(0, true, 7), (250, true, 0), (900, true, 0), (1500, true, 0)]), [None; 4]);
        assert_eq!(run(&[(0, false, 7), (250, false, 0), (1600, true, 0), (2100, true, 0), (2600, true, 0)]), [None; 5]);
        // Where the title gives none, it is not asked for ever.
        let given = run(&[&[(0, false, 7)][..], &(1..40).map(|k| (k * 250, true, 0)).collect::<Vec<_>>()].concat());
        assert_eq!(given.iter().flatten().count(), 3);
    }

    #[test]
    fn a_closed_grip_draws_puts_away_and_changes() {
        let slots = [1, 0, 3, 0, 5];
        let [side, long, other] = [Side, Long, Class::Other].map(homes);
        assert_eq!([0, 1, 4].map(|p| decide(p, 0, &[], &slots)), [Act::Draw(1), Act::Nothing, Act::Draw(5)]);
        assert_eq!([0, 1, 2, 4].map(|p| decide(p, 1, side, &slots)), [Act::Away(false), Act::Away(true), Act::Draw(3), Act::Nothing]);
        assert_eq!([0, 4].map(|p| decide(p, 5, other, &slots)), [Act::Draw(1), Act::Away(false)]);
        // At the first place of its class any of them is put away, and is there the next time.
        assert_eq!([(1, 5, other), (2, 4, long)].map(|(place, held, homes)| decide(place, held, homes, &slots)), [Act::Away(true); 2]);
        assert_eq!(decide(2, 5, other, &slots), Act::Draw(3));
        assert_eq!(decide(2, 1, side, &slots), Act::Draw(3));
        // Not at home there: it goes where it belongs.
        assert_eq!(decide(1, 3, long, &slots), Act::Away(false));
    }

    #[test]
    fn the_title_groups_give_classes() {
        assert_eq!([0x18D5_FA97, 0x39D5_C192, 0xD493_21D4].map(|g| class(g, 0)), [Some(Side), Some(Long), Some(Other)]);
        assert_eq!([0, 1, 2, 3].map(|kind| class(7, kind)), [None, Some(Long), Some(Side), Some(Long)]);
    }
}
