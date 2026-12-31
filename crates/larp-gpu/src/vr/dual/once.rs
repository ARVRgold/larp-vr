//! What moves by itself moves once for a pair of pictures.
//!
//! The small particles (spray, sparks, dust) and the wind are moved on by the graphics card, from
//! the same lists that draw a picture. Native stereo runs those lists for each eye, so both went on
//! twice in a pair: the right eye saw every drop of a splash in another place than the left eye, and
//! the two together ran at double speed. Here only the first pass moves them on, and the second one
//! draws what the first has made.
//!
//! The title has a way to draw particles without moving them: while the game is paused, the step only
//! hands the buffers on, and the two buffers don't change places at the end of the picture. The second
//! pass takes that way, and the first one leaves the change of places to the second. Of the wind the
//! second pass only names the textures to the programs that read them, as other lists of the title do.
use super::detour::{install_call_site_hook, install_vtable_call_hook};
use super::stereo_hooks::dual_pass_active_pass;
use std::sync::atomic::{AtomicUsize, Ordering::*};

/// Where the title asks whether the game is paused, before it moves the particles on: the load of
/// the function table, and further on the call.
const STEP_ASKS: usize = 0x4AD_EB33;
const STEP_BYTES: [u8; 16] = [
    0x48, 0x8B, 0x05, 0x3E, 0x78, 0x03, 0x02, 0x48, 0x89, 0xD6, 0xFF, 0x90, 0xE0, 0, 0, 0,
];
/// The same question before the two buffers change places.
const SWAP_ASKS: usize = 0xA9_AA6F;
const SWAP_BYTES: [u8; 13] = [0x48, 0x8B, 0x05, 0x02, 0xB9, 0x07, 0x06, 0xFF, 0x90, 0xE0, 0, 0, 0];
/// The function table both read, and the function in it.
const CLOCK_TABLE: usize = 0x6B1_6378;
const PAUSED: usize = 0xE0;
/// The list that moves the wind on, and the function that names its textures.
const WIND_CALL: usize = 0xD3_ADA7;
const WIND_BYTES: [u8; 5] = [0xE8, 0xF4, 0x77, 0x3C, 0xFF];
const WIND_NAMES: usize = 0xA2_8030;
const WIND_NAMES_BYTES: [u8; 8] = [0x56, 0x57, 0x48, 0x83, 0xEC, 0x38, 0x48, 0x8B];

static BASE: AtomicUsize = AtomicUsize::new(0);
static WIND: AtomicUsize = AtomicUsize::new(0);

/// Which of the two passes of a pair leaves the particles' step out, and which the change of places.
fn left_out(pass: Option<u32>, spray: bool) -> (bool, bool) {
    (spray && pass == Some(1), spray && pass == Some(0))
}

unsafe fn paused(clock: usize) -> u8 {
    unsafe {
        let table = *((BASE.load(Acquire) + CLOCK_TABLE) as *const usize);
        let ask: unsafe extern "system" fn(usize) -> u8 = core::mem::transmute(*((table + PAUSED) as *const usize));
        ask(clock)
    }
}

unsafe extern "system" fn step_paused(clock: usize) -> u8 {
    if left_out(dual_pass_active_pass(), crate::vr::shared_motion() >= 1).0 {
        return 1;
    }
    unsafe { paused(clock) }
}

unsafe extern "system" fn swap_paused(clock: usize) -> u8 {
    if left_out(dual_pass_active_pass(), crate::vr::shared_motion() >= 1).1 {
        return 1;
    }
    unsafe { paused(clock) }
}

unsafe extern "system" fn wind() {
    let of = if dual_pass_active_pass() == Some(1) && crate::vr::shared_motion() >= 2 {
        BASE.load(Acquire) + WIND_NAMES
    } else {
        WIND.load(Acquire)
    };
    unsafe { core::mem::transmute::<usize, unsafe extern "system" fn()>(of)() }
}

fn stands(at: usize, bytes: &[u8]) -> Result<(), String> {
    let found = unsafe { core::slice::from_raw_parts(at as *const u8, bytes.len()) };
    if found == bytes { Ok(()) } else { Err(format!("other code at {at:#x}: {found:02x?}")) }
}

/// Called once before the title's threads start. Each part stays as the title has it if its code is
/// not what is expected.
pub unsafe fn install(base: usize) {
    BASE.store(base, Release);
    let spray = || -> Result<(), String> {
        // Both or neither: a step without its change of places would repeat itself.
        stands(base + STEP_ASKS, &STEP_BYTES)?;
        stands(base + SWAP_ASKS, &SWAP_BYTES)?;
        unsafe {
            install_vtable_call_hook(base + STEP_ASKS + 10, PAUSED as u32, step_paused as *const () as usize)?;
            install_vtable_call_hook(base + SWAP_ASKS + 7, PAUSED as u32, swap_paused as *const () as usize)
        }
    };
    let air = || -> Result<(), String> {
        stands(base + WIND_NAMES, &WIND_NAMES_BYTES)?;
        unsafe { install_call_site_hook(base + WIND_CALL, &WIND_BYTES, wind as *const () as usize, &WIND) }
    };
    for (what, done) in [("particles", spray()), ("wind", air())] {
        match done {
            Ok(()) => vlog!("[stereo] {what} can move once for both eyes"),
            Err(e) => vlog!("[stereo] WARN {what} move once per eye: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pair_steps_once_and_changes_places_once() {
        let pair = |spray| {
            let (mut steps, mut swaps) = (0, 0);
            for pass in [Some(0), Some(1)] {
                let (step, swap) = left_out(pass, spray);
                steps += u32::from(!step);
                swaps += u32::from(!swap);
                // The buffers never change places before the second eye has drawn from them.
                assert!(!spray || pass == Some(1) || swap);
            }
            (steps, swaps)
        };
        assert_eq!(pair(true), (1, 1));
        assert_eq!(pair(false), (2, 2), "switched off, all is as before");
        assert_eq!(left_out(None, true), (false, false), "one eye at a time: the title's own way");
    }
    #[test]
    fn the_calls_lie_where_the_bytes_say() {
        assert_eq!(STEP_BYTES[10..12], [0xFF, 0x90]);
        assert_eq!(SWAP_BYTES[7..9], [0xFF, 0x90]);
        // Both loads read the same function table.
        let table = |at: usize, b: &[u8]| (at + 7).wrapping_add_signed(i32::from_le_bytes(b[3..7].try_into().unwrap()) as isize);
        assert_eq!(table(STEP_ASKS, &STEP_BYTES), CLOCK_TABLE);
        assert_eq!(table(SWAP_ASKS, &SWAP_BYTES), CLOCK_TABLE);
    }
}
