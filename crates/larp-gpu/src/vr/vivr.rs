//! VIVR's VRG1 camera heartbeat. A loaded bridge alone does not mean the
//! scripted camera owns the view (loading screens, pause, Numpad0, etc.).
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub fn launched() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("VIVR_PUENTE_LARPVR").is_some_and(|v| v == "1"))
}

pub fn selected() -> bool {
    super::external_arms() && launched()
}

#[derive(Default)]
struct Heartbeat {
    previous: Option<u32>,
    last_camera: Option<Instant>,
}

// VIVR 0.9.196 Game::turned publishes GAME_SEAT_TOLD on every
// active camera update, even when the pose for this call was missing.
// Game::stopped clears the flags and does not advance calls.
const GAME_HEAD_DRIVEN: u32 = 1;
const GAME_SEAT_TOLD: u32 = 1 << 25;

impl Heartbeat {
    fn observe(&mut self, calls: u32, flags: u32, paused: bool, now: Instant) -> bool {
        let advanced = self.previous.replace(calls).is_some_and(|old| old != calls);
        if paused {
            self.last_camera = None;
        } else if advanced && flags & (GAME_HEAD_DRIVEN | GAME_SEAT_TOLD) != 0 {
            self.last_camera = Some(now);
        }
        self.live(now)
    }

    // One missing GAME_HEAD_DRIVEN bit or a writer in mid-update must
    // not switch both eyes to a panel and recenter the next frame.
    // Only a new camera call extends the deadline, never a repeated read.
    fn live(&self, now: Instant) -> bool {
        self.last_camera
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(120))
    }
}

#[cfg(windows)]
fn open() -> Option<usize> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Memory::{FILE_MAP_READ, MapViewOfFile, OpenFileMappingW},
    };
    let name: Vec<_> = "Local\\ViperVrGame\0".encode_utf16().collect();
    // SAFETY: nul-terminated name, read-only 64-byte view retained for
    // process lifetime like pose_export. The view holds its own reference.
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr());
        if h.is_null() {
            return None;
        }
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 64);
        CloseHandle(h);
        (!view.Value.is_null()).then_some(view.Value as usize)
    }
}

#[cfg(windows)]
pub fn camera_live() -> bool {
    if !launched() {
        return false;
    }
    static STATE: Mutex<(Option<usize>, Heartbeat)> = Mutex::new((
        None,
        Heartbeat {
            previous: None,
            last_camera: None,
        },
    ));
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if !selected() {
        state.1 = Heartbeat::default();
        return false;
    }
    if state.0.is_none() {
        state.0 = open();
    }
    let Some(addr) = state.0 else { return false };
    // SAFETY: fixed aligned words inside the mapped VRG1 block. VIVR
    // publishes flags/calls under a sequence lock, pause independently.
    let read = |offset: usize| unsafe {
        ((addr + offset) as *const std::sync::atomic::AtomicU32)
            .as_ref()
            .unwrap()
            .load(std::sync::atomic::Ordering::SeqCst)
    };
    if read(0) != 0x3147_5256 || read(4) != 1 || read(56) != 0 {
        state.1 = Heartbeat::default();
        return false;
    }
    for _ in 0..4 {
        let seq = read(8);
        if seq & 1 != 0 {
            std::hint::spin_loop();
            continue;
        }
        let (flags, calls, paused) = (read(12), read(20), read(56) != 0);
        if read(8) == seq {
            return state.1.observe(calls, flags, paused, Instant::now());
        }
    }
    if read(56) != 0 {
        state.1 = Heartbeat::default();
        return false;
    }
    state.1.live(Instant::now())
}

#[cfg(not(windows))]
pub fn camera_live() -> bool {
    false
}

#[test]
fn only_a_fresh_driven_camera_counts() {
    let mut h = Heartbeat::default();
    let now = Instant::now();
    assert!(!h.observe(4, 1, false, now));
    assert!(h.observe(5, 1, false, now));
    assert!(!h.observe(5, 1, false, now + Duration::from_millis(500)));
    assert!(!h.observe(6, 1, true, now));
    assert!(!h.observe(7, 32, false, now));
    assert!(h.observe(8, 33, false, now));
}

#[test]
fn intermittent_camera_gaps_do_not_recenter_or_extend_stale_tracking() {
    let mut h = Heartbeat::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    assert!(!h.observe(0, 1, false, start));
    for n in 1..=72 {
        // Alternate 36 Hz driven and empty samples while presenting at 72 Hz.
        let t = at(n * 14);
        assert!(h.observe(n as u32, (n % 2) as u32, false, t));
        assert!(h.live(t)); // concurrent writer, no readable sample
    }
    assert!(!h.observe(73, 0, false, at(71 * 14 + 120)));
    assert!(h.observe(74, 1, false, at(1200)));
    assert!(!h.observe(74, 1, false, at(1320)));
    assert!(h.observe(75, 1, false, at(1330)));
    assert!(!h.observe(76, 1, true, at(1340)));
    assert!(!h.live(at(1350)));
}

#[test]
fn turned_camera_survives_missing_head_samples_but_not_a_stopped_publisher() {
    let mut h = Heartbeat::default();
    let start = Instant::now();
    assert!(!h.observe(1, GAME_SEAT_TOLD, false, start));
    for i in 2..=90 {
        assert!(h.observe(
            i,
            GAME_SEAT_TOLD,
            false,
            start + Duration::from_millis(i as u64 * 30)
        ));
    }
    assert!(!h.observe(90, 0, false, start + Duration::from_millis(2900)));
    assert!(!h.observe(
        91,
        GAME_SEAT_TOLD,
        true,
        start + Duration::from_millis(3000)
    ));
}
