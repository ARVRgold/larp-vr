//! A second one of a thing. What the title put into the hand itself it takes away again once it leaves
//! that hand any other way than by its own button. So a copy of it flies, and the title's goes.
//!
//! Nobody else looks after the copies: the oldest goes when there are many, or when it is far away.

use super::*;
use std::collections::VecDeque;

/// Its own functions: their first bytes, and their place (1.0.2.1).
const MAKE: ([u8; 8], usize) = ([0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec], 0x024E_6B90);
const REMOVE: ([u8; 8], usize) = ([0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x85, 0xc9], 0x024E_6C40);
/// Whom the title's own ones belong to.
const OWNER: usize = 0x0AB4_5DF0;
/// So many there are at most, and after this long those go that are this far away (m).
const MOST: usize = 16;
const LASTS: Duration = Duration::from_secs(90);
const AWAY: f32 = 15.0;
/// Where the title's own one waits for its end: this far below (m).
const BELOW: f32 = 40.0;

/// The title's own one, until it is put away.
static HIDDEN: AtomicUsize = AtomicUsize::new(0);
static TWINS: Mutex<VecDeque<(usize, u32, Instant)>> = Mutex::new(VecDeque::new());

fn known(base: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| [MAKE, REMOVE].iter().all(|f| read::<[u8; 8]>(base + f.1) == Some(f.0)))
}

fn lives((entity, handle, _): &(usize, u32, Instant)) -> bool {
    read::<u32>(entity + 0x9c) == Some(*handle)
}

/// Makes another one of `entity`, there and with this velocity. On the title's own thread.
pub(super) fn of(base: usize, entity: usize, rows: &Matrix, speed: V, now: Instant) -> bool {
    make(base, entity, rows, speed, now).is_some()
}

fn make(base: usize, entity: usize, rows: &Matrix, speed: V, now: Instant) -> Option<()> {
    #[repr(C, align(32))]
    struct Place(Matrix);
    let (model, ..) = grab::model_of(entity)?;
    let owner = read::<u32>(base + OWNER)?;
    if !known(base) || !speed.iter().all(|v| v.is_finite()) {
        return None;
    }
    let (axes, at) = (basis(*rows)?, world(rows[3]));
    let row = |v: V| [v[0], v[1], v[2], 0.0];
    let place = Place([row(axes[0]), row(axes[1]), row(axes[2]), row(at)]);
    // SAFETY: the function was checked; the model is the one of something that is there, so it is loaded.
    let made = unsafe {
        let make: extern "system" fn(u64, *const Place, u32, u32) -> usize = std::mem::transmute(base + MAKE.1);
        make(model, &place, 1, owner)
    };
    let handle = read::<u32>(made + 0x9c).filter(|_| made >= 65536)?;
    let flies = grab::release(base, made, speed);
    let is = read::<[f32; 4]>(made + 0x70).map(world);
    vr::log_msg(&format!("vr: twin: of {model:016x}, {:.2?} m off, flies={flies}", is.map(|p| length(sub(p, at)))));
    let mut twins = TWINS.lock().unwrap_or_else(|e| e.into_inner());
    twins.push_back((made, handle, now));
    while twins.len() > MOST {
        twins.pop_front().into_iter().for_each(|t| remove(base, t));
    }
    Some(())
}

fn remove(base: usize, twin: (usize, u32, Instant)) {
    if lives(&twin) {
        // SAFETY: as above, and it is still the one that was made.
        let remove: extern "system" fn(usize) = unsafe { std::mem::transmute(base + REMOVE.1) };
        remove(twin.0);
    }
}

/// Not to be seen from now on, nor in the way: the title's own one. See [`put_away`].
pub(super) fn hide(base: usize, entity: usize) {
    HIDDEN.store(entity, Release);
    below(base, entity);
}
fn below(base: usize, entity: usize) {
    if let Some(at) = read::<[f32; 4]>(entity + 0x70).map(world) {
        grab::fling(base, entity, add(at, [0.0, 0.0, -BELOW]), [0.0; 3]);
    }
}

/// Where to draw it if it is that one.
pub(super) fn hidden(entity: usize, mut rows: Matrix) -> Option<Matrix> {
    (HIDDEN.load(Acquire) == entity).then(|| {
        rows[3][2] -= BELOW;
        rows
    })
}

/// A moment later: what just left the title's hand does not always go where it is put. The title takes it
/// away itself.
pub(super) fn put_away(base: usize, entity: usize, handle: u32) {
    if read::<u32>(entity + 0x9c) == Some(handle) && !grab::hangs(base, entity) {
        below(base, entity);
    }
    HIDDEN.store(0, Release);
}

/// The oldest one goes once it is far from `player`. Each tick.
pub(super) fn tidy(base: usize, player: V, now: Instant) {
    let mut twins = TWINS.lock().unwrap_or_else(|e| e.into_inner());
    twins.retain(lives);
    let old = twins.front().is_some_and(|t| now.saturating_duration_since(t.2) >= LASTS);
    if old && twins.front().and_then(|t| read::<[f32; 4]>(t.0 + 0x70)).is_some_and(|p| length(sub(world(p), player)) > AWAY) {
        twins.pop_front().into_iter().for_each(|t| remove(base, t));
    }
}
