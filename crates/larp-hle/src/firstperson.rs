//! The title's first-person view, which no control of its reaches
//! (`larp_game::hooks::FirstPerson`): the settings' `first_person`, its
//! row of the menu, or F7.
//!
//! The title's own test for that view is true when its view mode is 2; its
//! camera selector then picks the first-person camera. While the option is
//! on, the mode is kept at 2 from the selector's entry ([`selecting`]),
//! which runs on the title's camera thread; switched off, the value found
//! there is put back. A short black cut, as when the title changes view.
//! The hook: `apps/larp` `hooks.rs` `first_person`.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const FIRST_PERSON: u32 = 2;

static ON: AtomicBool = AtomicBool::new(false);
static EXPLICIT: AtomicBool = AtomicBool::new(false);
/// The mode is ours, and what the title's was.
static HELD: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicU32 = AtomicU32::new(0);
/// The title has the view for a scene of its own, which breaks off in first person.
static LENT: AtomicBool = AtomicBool::new(false);
/// Where the title keeps its view mode.
static MODE: AtomicPtr<u32> = AtomicPtr::new(std::ptr::null_mut());
/// When [`from_behind_for_a_move`] did so last.
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);

/// The option's value (`crate::settings`).
pub fn set(on: bool) {
    EXPLICIT.store(true, Ordering::Release);
    ON.store(on, Ordering::Release);
    larp_gpu::vr::set_third_person_active(!on);
    larp_gpu::framewarp::set_first_person(on);
}

pub fn on() -> bool {
    if !EXPLICIT.load(Ordering::Acquire) && larp_gpu::vr::active() {
        return true;
    }
    ON.load(Ordering::Acquire)
}

/// The title's own view for a scene of its, and the player's eyes again after it.
pub fn lend(scene: bool) {
    if LENT.swap(scene, Ordering::AcqRel) != scene {
        larp_gpu::vr::log_msg(if scene { "vr: the title has the view for its scene" } else { "vr: its scene is over" });
    }
}

pub fn lent() -> bool {
    LENT.load(Ordering::Acquire)
}

/// For some moves of the player's the title asks for its view mode, and leaves them out in first person.
/// For the rest of this tick it is the one from behind. The camera goes there too, so these pictures
/// are kept from the player ([`steps_back`]).
///
/// # Safety
/// On the title's own thread, in the world.
pub unsafe fn from_behind_for_a_move() {
    const BEHIND: u32 = 0;
    let mode = MODE.load(Ordering::Acquire);
    if !mode.is_null() && on() && !lent() && HELD.load(Ordering::Acquire) {
        // SAFETY: what the camera selector found there, a field of an object that stays.
        unsafe { mode.write_unaligned(BEHIND) };
        *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
}

/// Whether a camera away from the player's eyes is there only because of that.
pub fn steps_back() -> bool {
    const LASTS: Duration = Duration::from_millis(350);
    ASKED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < LASTS)
}

/// At the entry of the title's camera selector: the view mode at `mode`
/// is made first person while the option is on, and the title's own again
/// once it is off.
///
/// # Safety
/// `mode` is the title's view mode, readable and writable, on the thread
/// that selects the camera.
pub unsafe fn selecting(mode: *mut u32) {
    // SAFETY: the caller's view mode.
    let now = unsafe { mode.read_unaligned() };
    MODE.store(mode, Ordering::Release);
    if on() && !lent() {
        if now != FIRST_PERSON {
            if !HELD.swap(true, Ordering::Relaxed) {
                SAVED.store(now, Ordering::Relaxed);
            }
            // SAFETY: as above.
            unsafe { mode.write_unaligned(FIRST_PERSON) };
        }
    } else if HELD.swap(false, Ordering::Relaxed) {
        // SAFETY: as above.
        unsafe { mode.write_unaligned(SAVED.load(Ordering::Relaxed)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holds_first_person_and_gives_the_titles_mode_back() {
        let mut mode = 1u32;
        // SAFETY: a u32 of the test's own.
        let mut select = || unsafe {
            selecting(&mut mode);
            mode
        };
        assert_eq!(select(), 1);
        set(true);
        assert_eq!(select(), FIRST_PERSON);
        // Held: a second look does not take 2 for the title's mode.
        assert_eq!(select(), FIRST_PERSON);
        // For a move of the player's only, and the title's own mode is still known.
        // SAFETY: as above, and nobody else has it.
        unsafe { from_behind_for_a_move() };
        // SAFETY: as above.
        assert_eq!(unsafe { MODE.load(Ordering::Relaxed).read() }, 0);
        assert_eq!(select(), FIRST_PERSON);
        // Lent for a scene, and held again.
        lend(true);
        assert_eq!([select(), select()], [1, 1]);
        lend(false);
        assert_eq!(select(), FIRST_PERSON);
        set(false);
        assert_eq!(select(), 1);
        assert_eq!(select(), 1);
    }
}
