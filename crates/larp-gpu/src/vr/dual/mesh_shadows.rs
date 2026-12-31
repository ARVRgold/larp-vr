//! The sun's shadows on glass and other things drawn straight into the picture.
//!
//! Most of the picture gets the sun's shadows from its depth, measured from the eye. Glass can't: its
//! program takes the place of the pane itself, and in native stereo those places are relative to the
//! middle between the eyes. The title aims the shadow map at the camera of the thread's viewport
//! though, which is the eye's. So a shadow landed half the distance of the eyes off in each picture,
//! once to the left and once to the right, and hung in the air halfway to the pane.
//!
//! For the lists that draw such things the title gets the middle for this one calculation.
use super::detour::install_inline_detour;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};

/// The lists drawn that way: 13 is the title's glass and what else can be seen through.
static LISTS: [AtomicU64; 2] = [AtomicU64::new(1 << 13), AtomicU64::new(0)];

/// Writes the constants the sun's shadow maps are read with.
const SHADOWS: usize = 0x533_93B0;
const SHADOWS_BYTES: [u8; 19] =
    [0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0x20, 0x02, 0, 0, 0xC5, 0x78, 0x29, 0x94, 0x24, 0x10, 0x02, 0, 0];
static SHADOWS_REST: AtomicUsize = AtomicUsize::new(0);

/// Where the title's block of thread storage has the current viewport, and that has the camera.
const VIEWPORT: usize = 0x12B8;
const CAMERA: usize = 0xF0;
/// The slot of the thread's storage that holds the title's block, plus one.
static BLOCK: AtomicUsize = AtomicUsize::new(0);
static TELL: AtomicBool = AtomicBool::new(false);

#[repr(C, align(64))]
struct Viewport([u8; super::stereo_hooks::GRC_VIEWPORT_SIZE]);

pub(super) fn wanted(list: Option<u32>) -> bool {
    list.is_some_and(|l| l < 128 && LISTS[l as usize / 64].load(Relaxed) >> (l % 64) & 1 == 1)
        && crate::vr::water_depth() == 1
}

/// The camera to measure from: the middle, if `camera` is an eye beside it.
fn middle_of(camera: [f32; 4], middle: [f32; 4]) -> Option<[f32; 4]> {
    let off: f32 = (0..3).map(|i| (camera[i] - middle[i]).powi(2)).sum();
    (1e-6..0.25).contains(&off).then_some([middle[0], middle[1], middle[2], camera[3]])
}

/// The calling thread's current viewport, where the title keeps it.
fn current() -> Option<*mut usize> {
    let slot = BLOCK.load(Relaxed).checked_sub(1)?;
    let storage: *const usize;
    // SAFETY: the calling thread's own storage. The title's block is in it as long as the title's
    // code runs on the thread, and that has just called.
    unsafe {
        std::arch::asm!("mov {}, gs:[0x58]", out(reg) storage, options(nostack, readonly, preserves_flags));
        let block = if storage.is_null() { 0 } else { *storage.add(slot) };
        (block != 0).then(|| (block + VIEWPORT) as *mut usize)
    }
}

unsafe extern "system" fn shadows() -> usize {
    let title = || unsafe { core::mem::transmute::<usize, unsafe extern "system" fn() -> usize>(SHADOWS_REST.load(Acquire))() };
    if TELL.load(Relaxed) {
        tell();
    }
    if !wanted(super::stereo_hooks::current_dl_type()) {
        return title();
    }
    let (Some(record), Some(at)) = (super::stereo_hooks::active_stereo_record(), current()) else { return title() };
    // SAFETY: the viewport the title is about to read, and its pointer in this thread's own storage,
    // which is put back before anything else can read it.
    unsafe {
        let was = *at;
        if was < 0x10000 {
            return title();
        }
        let Some(middle) = middle_of(*((was + CAMERA) as *const [f32; 4]), record.union_cam[3]) else { return title() };

        let mut own = Viewport(*(was as *const [u8; super::stereo_hooks::GRC_VIEWPORT_SIZE]));
        (own.0.as_mut_ptr().add(CAMERA) as *mut [f32; 4]).write_unaligned(middle);
        *at = own.0.as_mut_ptr() as usize;
        let given = title();
        *at = was;
        given
    }
}

/// Says once for each list who asks for the shadows, to find the lists above.
#[cold]
fn tell() {
    use windows_sys::Win32::System::Diagnostics::Debug::RtlCaptureStackBackTrace;
    static SEEN: std::sync::Mutex<Vec<(Option<u32>, usize)>> = std::sync::Mutex::new(Vec::new());
    let list = super::stereo_hooks::current_dl_type();
    let base = super::BASE.load(Acquire);
    let mut frames = [std::ptr::null_mut(); 10];
    let n = unsafe { RtlCaptureStackBackTrace(0, 10, frames.as_mut_ptr(), std::ptr::null_mut()) } as usize;
    let title: Vec<usize> =
        frames[..n].iter().map(|f| (*f as usize).wrapping_sub(base)).filter(|f| *f < 0x1000_0000).collect();
    let key = (list, title.first().copied().unwrap_or(0));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&key) {
        seen.push(key);
        let eye = super::stereo_hooks::dual_pass_active_eye();
        let camera = current().map(|at| unsafe { *at }).filter(|v| *v > 0x10000).map(|v| unsafe { *((v + CAMERA) as *const [f32; 3]) });
        let middle = super::stereo_hooks::active_stereo_record().map(|r| r.union_cam[3]);
        vlog!("[stereo] sun shadows for list {list:?} eye {eye:?} from {title:x?}, camera {camera:?} middle {middle:?}");
    }
}

/// `slot` is where a thread's storage has the title's block.
pub(crate) unsafe fn install(base: usize, slot: Option<u32>) {
    let Some(slot) = slot else {
        vlog!("[stereo] WARN shadows on glass float: the title's thread storage is unknown");
        return;
    };
    BLOCK.store(slot as usize + 1, Release);
    match unsafe { install_inline_detour(base + SHADOWS, &SHADOWS_BYTES, shadows as *const () as usize, &SHADOWS_REST) } {
        Ok(()) => vlog!("[stereo] the sun's shadows lie on glass"),
        Err(e) => vlog!("[stereo] WARN shadows on glass float: {e}"),
    }
    if let Ok(lists) = std::env::var("LARP_MESH_SHADOW_LISTS") {
        for word in &LISTS {
            word.store(0, Relaxed);
        }
        for l in lists.split(',').filter_map(|l| l.trim().parse::<usize>().ok()).filter(|l| *l < 128) {
            LISTS[l / 64].fetch_or(1 << (l % 64), Relaxed);
        }
        TELL.store(true, Release);
        vlog!("[stereo] lists with the middle's sun shadows: {lists} (at {:p})", &LISTS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_eye_beside_the_middle_moves_to_it() {
        let middle = [100.0, -20.0, 5.0, 1.0];
        assert_eq!(middle_of([100.03, -20.01, 5.0, 7.0], middle), Some([100.0, -20.0, 5.0, 7.0]));
        // The middle itself, a mirror's or a map's camera.
        assert_eq!(middle_of(middle, middle), None);
        assert_eq!(middle_of([103.0, -20.0, 5.0, 1.0], middle), None);
        assert_eq!(middle_of([f32::NAN, -20.0, 5.0, 1.0], middle), None);
    }

    #[test]
    fn only_what_is_seen_through_is_measured_from_the_middle() {
        assert_eq!((0..256).filter(|l| wanted(Some(*l))).collect::<Vec<u32>>(), [13]);
        assert!(!wanted(None));
        // Those lists have the origin in the middle; the ones with each eye's own keep the eye.
        assert!((0..128).all(|l| !(wanted(Some(l)) && super::super::own_origin::wanted(Some(l)))));
    }
}
