//! The mouse on the title's menus and map, ported from Darner's
//! `gameinput.rs` (v2026.12.04.01): the system cursor shows and points.
//!
//! On a menu the item under the cursor is selected (`mouselook`'s screen
//! hook), left click is A, right click B, the wheel the d-pad's up and
//! down, the side buttons the shoulders. On the map the cursor is the map's
//! own: dragging with the left (or middle) button pans it 1:1, the wheel
//! zooms about the cursor, a left click (no drag) is A (a waypoint), right
//! click B, a middle click X.
//!
//! The window's thread feeds it (`window_message`), the poll takes the pad
//! it makes (`pad`), the title's map and menu threads take the cursor, drag
//! and zoom (`mouselook`).

use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

use super::{A, B, DOWN, LEFT_SHOULDER, PadState, RIGHT_SHOULDER, UP, X};

/// What the mouse is for now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiMode {
    /// The world (or F10, or no hooks): not the menus'.
    #[default]
    None,
    Menu,
    Map,
}

/// Drag past this (squared pixels) before the map pans.
const DRAG_THRESHOLD_SQ: i32 = 16;
// WM_MOUSEMOVE carries the button state at the time of the move.
const MK_LBUTTON: usize = 0x0001;
const MK_MBUTTON: usize = 0x0010;
/// Client-pixel motion squared required on the open map before mouse takes over the map cursor
/// (ignores stationary/synthetic `WM_MOUSEMOVE` messages when a gamepad user opens the map).
const MAP_CURSOR_ACTIVATE_SQ: i32 = 4;
/// How long a click's button is pressed.
const PULSE: Duration = Duration::from_millis(80);
/// A wheel notch on a menu: pressed this long, then let go this long.
const WHEEL_PULSE: Duration = Duration::from_millis(70);
const WHEEL_GAP: Duration = Duration::from_millis(40);

/// One drag step since the map last took one: where the cursor was and is
/// (normalized to the client area), and by how many pixels it moved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DragStep {
    pub prev_norm: [f32; 2],
    pub cur_norm: [f32; 2],
    pub dx_px: i32,
    pub dy_px: i32,
}

/// Last known client dimensions for VR pointer pixel drag scaling.
static CLIENT_W: AtomicI32 = AtomicI32::new(1920);
static CLIENT_H: AtomicI32 = AtomicI32::new(1080);

static CURSOR_X: AtomicU32 = AtomicU32::new(0x3f00_0000);
static CURSOR_Y: AtomicU32 = AtomicU32::new(0x3f00_0000);
static HOVER_SEQ: AtomicU64 = AtomicU64::new(0);
/// When the cursor moved last, and which groups of screens have taken which of its moves.
static HOVER_TAKEN: Mutex<HoverTaken> = Mutex::new(HoverTaken::NONE);
static MAP_CURSOR_ACTIVE: AtomicBool = AtomicBool::new(false);
static ZOOM_WHEEL: AtomicI32 = AtomicI32::new(0);
static DRAG: Mutex<Option<DragStep>> = Mutex::new(None);

fn lock<T>(m: &'static Mutex<T>) -> MutexGuard<'static, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The cursor, normalized to the client area (0..1 each way).
pub fn cursor_norm() -> [f32; 2] {
    [f32::from_bits(CURSOR_X.load(Ordering::Relaxed)), f32::from_bits(CURSOR_Y.load(Ordering::Relaxed))]
}

/// The title has several groups of screens up at once (a menu with the world's hints behind it),
/// and each asks for itself: one that has nothing under the cursor must not take the move away
/// from the others.
struct HoverTaken {
    seq: u64,
    moved: Option<Instant>,
    by: [(u64, u64); 8],
    next: usize,
}
impl HoverTaken {
    const NONE: Self = Self { seq: 0, moved: None, by: [(0, 0); 8], next: 0 };
    /// So long after the move a group may still take it.
    const FRESH: Duration = Duration::from_millis(100);

    fn take(&mut self, group: u64, seq: u64, now: Instant) -> bool {
        if seq != self.seq {
            (self.seq, self.moved) = (seq, Some(now));
        }
        if self.moved.is_none_or(|at| now.saturating_duration_since(at) > Self::FRESH) {
            return false;
        }
        if let Some(known) = self.by.iter_mut().find(|b| b.0 == group) {
            return std::mem::replace(&mut known.1, seq) != seq;
        }
        self.by[self.next] = (group, seq);
        self.next = (self.next + 1) % self.by.len();
        true
    }
}

/// The cursor, if it moved since this group of screens last took it.
pub fn take_hover_if_moved(group: u64) -> Option<[f32; 2]> {
    lock(&HOVER_TAKEN).take(group, HOVER_SEQ.load(Ordering::Acquire), Instant::now()).then(cursor_norm)
}

/// The map's cursor follows the mouse (it moved, clicked or scrolled on the map).
pub fn map_cursor_active() -> bool {
    MAP_CURSOR_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_map_cursor_active(on: bool) {
    MAP_CURSOR_ACTIVE.store(on, Ordering::Relaxed);
}

/// The wheel's delta on the map since it was last taken (positive: in).
pub fn take_zoom_wheel() -> i32 {
    ZOOM_WHEEL.swap(0, Ordering::AcqRel)
}

/// The drag since it was last taken.
pub fn take_drag() -> Option<DragStep> {
    lock(&DRAG).take()
}

fn clear_map_inputs() {
    ZOOM_WHEEL.store(0, Ordering::Relaxed);
    *lock(&DRAG) = None;
}

/// Discard any gesture interrupted by focus loss or the F10 overlay.
pub(super) fn cancel() {
    lock(&UI).sync(UiMode::None);
}

/// Real host gamepad input arrived: yield the map cursor back to the controller
/// immediately so a resting Windows cursor never blocks gamepad map navigation.
pub(crate) fn on_pad_activity() {
    let was_cursor = MAP_CURSOR_ACTIVE.swap(false, Ordering::Relaxed);
    let had_wheel = ZOOM_WHEEL.swap(0, Ordering::Relaxed) != 0;
    if !was_cursor && !had_wheel {
        return;
    }
    let mut ui = lock(&UI);
    let mode = ui.mode;
    *ui = Ui { mode, ..Default::default() };
    *lock(&DRAG) = None;
}

#[derive(Clone, Copy, Debug, Default)]
struct Held {
    down: bool,
    origin: (i32, i32),
    last: (i32, i32),
    origin_norm: [f32; 2],
    last_norm: [f32; 2],
    dragged: bool,
}

impl Held {
    fn release(&mut self) -> bool {
        let was = std::mem::take(self);
        was.down && !was.dragged
    }

    fn press(&mut self, at: (i32, i32), norm: [f32; 2]) {
        *self = Held { down: true, origin: at, last: at, origin_norm: norm, last_norm: norm, dragged: false };
    }

    /// The pixels moved and the step's start, `None` short of a drag.
    fn moved(&mut self, at: (i32, i32), norm: [f32; 2]) -> Option<((i32, i32), [f32; 2])> {
        if !self.down {
            return None;
        }
        let from = if self.dragged {
            (self.last, self.last_norm)
        } else {
            let (dx, dy) = (at.0 - self.origin.0, at.1 - self.origin.1);
            if dx * dx + dy * dy < DRAG_THRESHOLD_SQ {
                return None;
            }
            self.dragged = true;
            (self.origin, self.origin_norm)
        };
        self.last = at;
        self.last_norm = norm;
        Some(((at.0 - from.0.0, at.1 - from.0.1), from.1))
    }
}

#[derive(Debug, Default)]
struct Ui {
    mode: UiMode,
    last_xy: Option<(i32, i32)>,
    lmb: Held,
    mmb: Held,
    rmb: bool,
    xb1: bool,
    xb2: bool,
    pulses: Vec<(u32, Instant)>,
    wheel_steps: i32,
    wheel_rest: i32,
    /// The wheel's press: up or down, and since when; then a gap until.
    wheel_now: Option<(bool, Instant)>,
    wheel_free_at: Option<Instant>,
}

static UI: Mutex<Ui> = Mutex::new(Ui {
    mode: UiMode::None,
    last_xy: None,
    lmb: Held { down: false, origin: (0, 0), last: (0, 0), origin_norm: [0.5; 2], last_norm: [0.5; 2], dragged: false },
    mmb: Held { down: false, origin: (0, 0), last: (0, 0), origin_norm: [0.5; 2], last_norm: [0.5; 2], dragged: false },
    rmb: false,
    xb1: false,
    xb2: false,
    pulses: Vec::new(),
    wheel_steps: 0,
    wheel_rest: 0,
    wheel_now: None,
    wheel_free_at: None,
});

impl Ui {
    fn poll_buttons(&mut self, buttons_held: u32) {
        let held = |vk: u32| buttons_held & (1 << vk) != 0;
        // A map click is emitted on button-up. The physical poll can see
        // a release before the window receives that message (#218,
        // @hodenbaer in #1201). Use the message order for map gestures.
        if self.mode != UiMode::Map && !held(1) {
            self.lmb = Held::default();
        }
        if !held(2) {
            self.rmb = false;
        }
        if !held(5) {
            self.xb1 = false;
        }
        if !held(6) {
            self.xb2 = false;
        }
    }

    fn map_move_buttons(&mut self, wparam: usize) {
        // If a release was lost outside the client area, the next move
        // must not drag the map or finish the old click.
        if wparam & MK_LBUTTON == 0 {
            self.lmb = Held::default();
        }
        if wparam & MK_MBUTTON == 0 {
            self.mmb = Held::default();
        }
    }

    fn note_move_xy(&mut self, x: i32, y: i32) -> bool {
        match self.last_xy {
            None => {
                self.last_xy = Some((x, y));
                false
            }
            Some((lx, ly)) => {
                let (dx, dy) = (x - lx, y - ly);
                if dx * dx + dy * dy >= MAP_CURSOR_ACTIVATE_SQ {
                    self.last_xy = Some((x, y));
                    true
                } else {
                    false
                }
            }
        }
    }

    fn pulse(&mut self, button: u32) {
        self.pulses.retain(|(b, _)| *b != button);
        self.pulses.push((button, Instant::now()));
    }

    /// Follows the mode: a new mode starts clean (a button held across
    /// the change is never a click in it).
    fn sync(&mut self, mode: UiMode) {
        if self.mode != mode {
            *self = Ui { mode, ..Default::default() };
            clear_map_inputs();
            if mode != UiMode::Map {
                set_map_cursor_active(false);
            }
        }
    }
}

fn client(hwnd: *mut std::ffi::c_void) -> Option<(i32, i32)> {
    let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a plain query on a window of this process.
    if unsafe { wm::GetClientRect(hwnd, &mut rect) } != 0 && rect.right > 0 && rect.bottom > 0 {
        CLIENT_W.store(rect.right, Ordering::Relaxed);
        CLIENT_H.store(rect.bottom, Ordering::Relaxed);
        Some((rect.right, rect.bottom))
    } else {
        None
    }
}

fn place_cursor(norm: [f32; 2]) {
    let moved = cursor_norm() != norm;
    CURSOR_X.store(norm[0].to_bits(), Ordering::Relaxed);
    CURSOR_Y.store(norm[1].to_bits(), Ordering::Relaxed);
    if moved {
        HOVER_SEQ.fetch_add(1, Ordering::AcqRel);
    }
}

fn norm_at(x: i32, y: i32, size: (i32, i32)) -> [f32; 2] {
    [(x as f32 / size.0 as f32).clamp(0.0, 1.0), (y as f32 / size.1 as f32).clamp(0.0, 1.0)]
}

/// The messages the menus do not take while the title is held for its
/// pipelines (`larp_gpu::pipeline::holding_input`): a press or a wheel turn
/// then would queue a pulse, or leave a button held, that presses the title's
/// buttons once the hold ends. A button pressed then is not held after it;
/// its release is still taken.
fn ignored_while_held(message: u32) -> bool {
    matches!(
        message,
        wm::WM_LBUTTONDOWN | wm::WM_RBUTTONDOWN | wm::WM_MBUTTONDOWN | wm::WM_XBUTTONDOWN | wm::WM_MOUSEWHEEL
    )
}

/// A window message while the mouse is the menus' (`mode` not `None`):
/// the cursor's position, clicks, drags and the wheel. Returns whether it
/// was taken (the bindings do not see it).
pub(super) fn window_message(mode: UiMode, hwnd: *mut std::ffi::c_void, message: u32, wparam: usize, lparam: isize) -> bool {
    let mut ui = lock(&UI);
    ui.sync(mode);
    if mode == UiMode::None {
        return false;
    }
    if larp_gpu::pipeline::holding_input() && ignored_while_held(message) {
        return true;
    }
    let at = ((lparam & 0xffff) as u16 as i16 as i32, ((lparam >> 16) & 0xffff) as u16 as i16 as i32);
    let size = client(hwnd);
    let norm = size.map_or_else(cursor_norm, |s| norm_at(at.0, at.1, s));
    let place = place_cursor;
    let map = mode == UiMode::Map;
    match message {
        wm::WM_MOUSEMOVE => {
            if map {
                ui.map_move_buttons(wparam);
                let already_active = map_cursor_active();
                let moved_enough = ui.note_move_xy(at.0, at.1);
                if !already_active && !moved_enough && !ui.lmb.down && !ui.mmb.down {
                    return false;
                }
                if size.is_some() {
                    place(norm);
                }
                set_map_cursor_active(true);
                let step = ui.lmb.moved(at, norm).or_else(|| ui.mmb.moved(at, norm));
                if let Some(((dx, dy), prev)) = step {
                    let mut drag = lock(&DRAG);
                    match drag.as_mut() {
                        Some(s) => {
                            s.cur_norm = norm;
                            s.dx_px = s.dx_px.saturating_add(dx);
                            s.dy_px = s.dy_px.saturating_add(dy);
                        }
                        None => *drag = Some(DragStep { prev_norm: prev, cur_norm: norm, dx_px: dx, dy_px: dy }),
                    }
                }
            } else if size.is_some() {
                place(norm);
            }
        }
        wm::WM_LBUTTONDOWN => {
            place(norm);
            ui.lmb.press(at, norm);
            if map {
                ui.last_xy = Some(at);
                set_map_cursor_active(true);
            } else {
                ui.pulse(A);
            }
        }
        wm::WM_LBUTTONUP => {
            if ui.lmb.release() && map {
                ui.pulse(A);
            }
        }
        wm::WM_MBUTTONDOWN if map => {
            place(norm);
            ui.last_xy = Some(at);
            set_map_cursor_active(true);
            ui.mmb.press(at, norm);
        }
        wm::WM_MBUTTONUP if map => {
            if ui.mmb.release() {
                ui.pulse(X);
            }
        }
        wm::WM_MBUTTONDOWN | wm::WM_MBUTTONUP => {}
        wm::WM_RBUTTONDOWN => {
            if map {
                set_map_cursor_active(true);
            }
            ui.rmb = true;
            ui.pulse(B);
        }
        wm::WM_RBUTTONUP => ui.rmb = false,
        wm::WM_XBUTTONDOWN | wm::WM_XBUTTONUP => {
            let down = message == wm::WM_XBUTTONDOWN;
            let (held, button) =
                if (wparam >> 16) & 0xffff == 2 { (&mut ui.xb2, RIGHT_SHOULDER) } else { (&mut ui.xb1, LEFT_SHOULDER) };
            *held = down;
            if down {
                ui.pulse(button);
            }
        }
        wm::WM_MOUSEWHEEL => {
            let delta = i32::from((wparam >> 16) as u16 as i16);
            if map && crate::mouselook::map_zoom_hooked() {
                set_map_cursor_active(true);
                ZOOM_WHEEL.fetch_add(delta, Ordering::Relaxed);
            } else {
                ui.wheel_rest += delta;
                let notches = ui.wheel_rest / 120;
                ui.wheel_rest %= 120;
                ui.wheel_steps = (ui.wheel_steps + notches).clamp(-16, 16);
            }
        }
        _ => return false,
    }
    true
}

/// VR pointer thresholds (adapted from BVRMods/vodka-vr):
const VR_DRAG_START: f32 = 0.012;
const VR_MOVE_START: f32 = 0.004;
const VR_PRESS: f32 = 0.6;
const VR_RELEASE: f32 = 0.35;
const VR_ZOOM_RATE: f32 = 480.0;
/// A laser at rest on the title's pages, because the stick chooses there, has to go this far to
/// choose again: a hand is never quite still.
const VR_WAKES: f32 = 0.03;
/// So long the title has to choose what the laser was put on with the press itself.
const VR_CHOOSES: Duration = Duration::from_millis(60);

#[derive(Debug, Default)]
struct VrPointer {
    mode: UiMode,
    rests: bool,
    press: Option<Instant>,
    down: bool,
    origin: [f32; 2],
    last: [f32; 2],
    dragged: bool,
    placed: Option<[f32; 2]>,
    pulse_until: Option<Instant>,
    zoom_rest: f32,
    polled: Option<Instant>,
}

static VR: Mutex<VrPointer> = Mutex::new(VrPointer {
    mode: UiMode::None,
    rests: false,
    press: None,
    down: false,
    origin: [0.0; 2],
    last: [0.0; 2],
    dragged: false,
    placed: None,
    pulse_until: None,
    zoom_rest: 0.0,
    polled: None,
});

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct VrPointed {
    pub buttons: u32,
    /// The right trigger is the laser's.
    pub takes_trigger: bool,
    /// The right stick too.
    pub takes_stick: bool,
}

/// Drives the in-game map cursor from the right VR controller's laser pointer:
/// trigger tap sets a waypoint (`A`), trigger hold + move pans the map 1:1,
/// and right stick Y zooms about the cursor. On the title's other pages it chooses and presses.
/// Under them is a button that leads to the settings menu (`larp_gpu::vr::offer_menu_button`).
pub(crate) fn vr_pointer(hit: Option<[f32; 2]>, trigger: f32, stick_y: f32) -> VrPointed {
    let mode = crate::mouselook::ui_mode();
    let now = Instant::now();
    let shown = crate::mouselook::menu_or_paused();
    // The settings look like the photo studio from here, but that is the one the player pauses for.
    let page = match shown {
        Some("pause_menu" | "map" | "frontend" | "menu_pause") => true,
        Some("sys_pause") => !crate::mouselook::photo_mode_active() || crate::mouselook::a_page_listens(),
        Some("user_pause") => !crate::mouselook::photo_mode_active(),
        _ => false,
    };
    let player = crate::mouselook::has_player();
    if !player {
        crate::arm_ik::outing::nobody();
    }
    let own = page && player;
    #[cfg(feature = "lab")]
    {
        static LAST: Mutex<Option<(Option<&str>, bool)>> = Mutex::new(None);
        let is = (shown, player);
        if lock(&LAST).replace(is) != Some(is) {
            larp_gpu::vr::log_msg(&format!("vr: menu: shown={shown:?} player={} mode={mode:?}", is.1));
        }
    }
    larp_gpu::vr::offer_menu_button(own && mode != UiMode::None);
    {
        let mut way = lock(&WAY);
        way.step(own && larp_gpu::vr::menu_button_pointed(), trigger, now);
        if let Some(since) = way.left {
            let (buttons, done) = leaves(now.duration_since(since), shown.is_some());
            if done {
                way.left = None;
                crate::settings::ask_open();
            }
            return VrPointed { buttons, takes_trigger: true, takes_stick: false };
        }
        if way.down {
            return VrPointed { takes_trigger: true, ..Default::default() };
        }
    }
    let mut vr = lock(&VR);
    if mode == UiMode::Menu && vr.mode == mode {
        let cs = larp_gpu::vr::controller_state();
        return page_step(&mut vr, hit, trigger, cs.left_x.hypot(cs.left_y) > 0.4, now);
    }
    if vr.mode != mode {
        // A trigger held since before is no press.
        *vr = VrPointer { mode, rests: true, down: (mode == UiMode::Menu || vr.down) && trigger > VR_RELEASE, ..Default::default() };
    }
    vr_step(
        &mut vr,
        mode,
        hit,
        trigger,
        stick_y,
        now,
        crate::mouselook::map_zoom_hooked(),
    )
}

/// The button under the title's menu, and the way from there to ours.
#[derive(Debug, Default)]
struct Way {
    down: bool,
    left: Option<Instant>,
}
static WAY: Mutex<Way> = Mutex::new(Way { down: false, left: None });

impl Way {
    /// Whether the button was pressed just now.
    fn step(&mut self, pointed: bool, trigger: f32, now: Instant) -> bool {
        let pressed = trigger > if self.down { VR_RELEASE } else { VR_PRESS };
        // Slid onto it with the trigger held is no press: then the title's page has it.
        let new = pressed && !self.down && pointed && !lock(&VR).down;
        self.down = pressed && (self.down || new);
        if new {
            self.left = Some(now);
        }
        new
    }
}

/// What leaves the title's menu so long after the button was pressed, and whether ours may come. As
/// for the menu button (`pause`) only B does, one page at a time.
fn leaves(after: Duration, shown: bool) -> (u32, bool) {
    let ms = after.as_millis();
    if !shown || ms >= 2600 {
        return (0, true);
    }
    (if ms % 380 < 120 { B } else { 0 }, false)
}

/// The title's pages other than the map: what the laser moves onto is chosen, and the trigger
/// presses it, as long as it is held. The stick chooses as ever, until the hand moves again.
fn page_step(vr: &mut VrPointer, hit: Option<[f32; 2]>, trigger: f32, stick: bool, now: Instant) -> VrPointed {
    let far = |a: [f32; 2], b: [f32; 2], d: f32| (a[0] - b[0]).hypot(a[1] - b[1]) > d;
    let pressed = trigger > if vr.down { VR_RELEASE } else { VR_PRESS };
    let new = pressed && !vr.down;
    vr.down = pressed;
    vr.rests |= stick;
    if let Some(at) = hit {
        let was = *vr.placed.get_or_insert(at);
        if stick {
            vr.placed = Some(at);
        } else if new || far(at, was, if vr.rests { VR_WAKES } else { VR_MOVE_START }) {
            if new {
                vr.press = Some(now + if at != cursor_norm() { VR_CHOOSES } else { Duration::ZERO });
            }
            vr.rests = false;
            place_cursor(at);
            vr.placed = Some(at);
        }
    }
    let held = vr.press.is_some_and(|from| now >= from && (vr.down || now < from + PULSE));
    if vr.press.is_some_and(|from| !vr.down && now >= from + PULSE) {
        vr.press = None;
    }
    VrPointed { buttons: if held { A } else { 0 }, takes_trigger: hit.is_some() || vr.down, takes_stick: false }
}

fn vr_step(
    vr: &mut VrPointer,
    mode: UiMode,
    hit: Option<[f32; 2]>,
    trigger: f32,
    stick_y: f32,
    now: Instant,
    zoom_hooked: bool,
) -> VrPointed {
    let dt = vr
        .polled
        .map_or(0.0, |t| now.duration_since(t).as_secs_f32().min(0.1));
    vr.polled = Some(now);
    if mode != UiMode::Map {
        // The pull that closed the page is not one on the gun's trigger.
        let down = vr.down && trigger > VR_RELEASE;
        *vr = VrPointer { mode: vr.mode, rests: vr.rests, down, polled: Some(now), ..Default::default() };
        return VrPointed { takes_trigger: down, ..Default::default() };
    }
    let far = |a: [f32; 2], b: [f32; 2], d: f32| (a[0] - b[0]).hypot(a[1] - b[1]) > d;
    if let Some(at) = hit
        && (vr.down || vr.placed.is_none_or(|p| far(p, at, VR_MOVE_START)) || map_cursor_active())
    {
        place_cursor(at);
        vr.placed = Some(at);
        set_map_cursor_active(true);
    }
    let pressed = trigger > if vr.down { VR_RELEASE } else { VR_PRESS };
    match (pressed, vr.down, hit) {
        (true, false, Some(at)) => {
            vr.down = true;
            vr.dragged = false;
            vr.origin = at;
            vr.last = at;
        }
        (true, true, Some(at)) => {
            if !vr.dragged && far(at, vr.origin, VR_DRAG_START) {
                vr.dragged = true;
            }
            if vr.dragged && at != vr.last {
                let (w, h) = (
                    CLIENT_W.load(Ordering::Relaxed),
                    CLIENT_H.load(Ordering::Relaxed),
                );
                let px = |a: f32, b: f32, size: i32| ((a - b) * size as f32).round() as i32;
                let (dx, dy) = (px(at[0], vr.last[0], w), px(at[1], vr.last[1], h));
                let mut drag = lock(&DRAG);
                match drag.as_mut() {
                    Some(s) => {
                        s.cur_norm = at;
                        s.dx_px = s.dx_px.saturating_add(dx);
                        s.dy_px = s.dy_px.saturating_add(dy);
                    }
                    None => {
                        *drag = Some(DragStep {
                            prev_norm: vr.last,
                            cur_norm: at,
                            dx_px: dx,
                            dy_px: dy,
                        })
                    }
                }
                vr.last = at;
            }
        }
        (false, true, _) => {
            if !vr.dragged {
                vr.pulse_until = Some(now + PULSE);
            }
            vr.down = false;
            vr.dragged = false;
        }
        _ => {}
    }
    let ours = hit.is_some() || vr.down;
    if ours && zoom_hooked && stick_y.abs() > 0.3 {
        vr.zoom_rest += stick_y * VR_ZOOM_RATE * dt;
        let whole = vr.zoom_rest.trunc();
        if whole != 0.0 {
            vr.zoom_rest -= whole;
            ZOOM_WHEEL.fetch_add(whole as i32, Ordering::Relaxed);
            set_map_cursor_active(true);
        }
    } else {
        vr.zoom_rest = 0.0;
    }
    let pulsing = vr.pulse_until.is_some_and(|t| now < t);
    if !pulsing {
        vr.pulse_until = None;
    }
    VrPointed {
        buttons: if pulsing { A } else { 0 },
        takes_trigger: ours,
        takes_stick: ours,
    }
}

/// The pad the mouse makes on the menus now; `buttons` the mouse buttons
/// held now (bits by virtual key, as `GetAsyncKeyState` has them), so a
/// release the window missed lets go.
pub(super) fn pad(mode: UiMode, buttons_held: u32) -> PadState {
    let mut ui = lock(&UI);
    ui.sync(mode);
    if mode == UiMode::None {
        return PadState::default();
    }
    ui.poll_buttons(buttons_held);
    let now = Instant::now();
    ui.pulses.retain(|(_, at)| now.duration_since(*at) < PULSE);
    let mut buttons = ui.pulses.iter().fold(0, |v, (b, _)| v | b);
    if mode == UiMode::Menu && ui.lmb.down {
        buttons |= A;
    }
    if ui.rmb {
        buttons |= B;
    }
    if ui.xb1 {
        buttons |= LEFT_SHOULDER;
    }
    if ui.xb2 {
        buttons |= RIGHT_SHOULDER;
    }
    // The wheel: one press per notch, a gap between.
    if let Some((_, since)) = ui.wheel_now
        && now.duration_since(since) >= WHEEL_PULSE
    {
        ui.wheel_now = None;
        ui.wheel_free_at = Some(now + WHEEL_GAP);
    }
    if ui.wheel_now.is_none() && ui.wheel_steps != 0 && ui.wheel_free_at.is_none_or(|t| now >= t) {
        let up = ui.wheel_steps > 0;
        ui.wheel_steps -= if up { 1 } else { -1 };
        ui.wheel_now = Some((up, now));
    }
    let mut pad = PadState { buttons, ..Default::default() };
    if let Some((up, _)) = ui.wheel_now {
        match mode {
            UiMode::Menu => pad.buttons |= if up { UP } else { DOWN },
            // The map without the zoom hook: the triggers zoom.
            _ => {
                if up {
                    pad.right_trigger = 1.0;
                } else {
                    pad.left_trigger = 1.0;
                }
            }
        }
    }
    pad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_group_of_screens_takes_a_move_once() {
        let (mut t, now) = (HoverTaken::NONE, Instant::now());
        assert!(t.take(1, 5, now) && t.take(2, 5, now), "the second asks for itself");
        assert!(!t.take(1, 5, now) && !t.take(2, 5, now));
        assert!(t.take(2, 6, now), "the next move");
        assert!(!t.take(3, 6, now + Duration::from_secs(1)), "a menu that opens later is left alone");
    }

    #[test]
    fn a_poll_before_the_map_receives_button_up_must_not_lose_the_click() {
        let mut ui = Ui { mode: UiMode::Map, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.mmb.press((100, 100), [0.5; 2]);
        // The poll sees the physical release before Windows dispatches either up message.
        ui.poll_buttons(0);
        assert!(ui.lmb.release());
        assert!(ui.mmb.release());
        assert!(!ui.lmb.release());
        assert!(!ui.mmb.release());
    }

    #[test]
    fn queued_drag_and_missed_release_do_not_set_waypoints() {
        let mut ui = Ui { mode: UiMode::Map, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.poll_buttons(0);
        ui.map_move_buttons(MK_LBUTTON);
        assert!(ui.lmb.moved((120, 120), [0.6; 2]).is_some());
        assert!(!ui.lmb.release());

        ui.lmb.press((100, 100), [0.5; 2]);
        ui.mmb.press((100, 100), [0.5; 2]);
        ui.map_move_buttons(0);
        assert!(ui.lmb.moved((120, 120), [0.6; 2]).is_none());
        assert!(ui.mmb.moved((120, 120), [0.6; 2]).is_none());
        assert!(!ui.lmb.release());
        assert!(!ui.mmb.release());
    }

    #[test]
    fn menu_hold_still_ends_even_when_button_up_is_lost() {
        let mut ui = Ui { mode: UiMode::Menu, ..Default::default() };
        ui.lmb.press((100, 100), [0.5; 2]);
        ui.poll_buttons(0);
        assert!(!ui.lmb.down);
    }

    #[test]
    fn presses_and_the_wheel_wait_out_the_pipeline_hold_but_releases_do_not() {
        for down in [wm::WM_LBUTTONDOWN, wm::WM_RBUTTONDOWN, wm::WM_MBUTTONDOWN, wm::WM_XBUTTONDOWN, wm::WM_MOUSEWHEEL] {
            assert!(ignored_while_held(down));
        }
        for other in [wm::WM_LBUTTONUP, wm::WM_RBUTTONUP, wm::WM_MBUTTONUP, wm::WM_XBUTTONUP, wm::WM_MOUSEMOVE] {
            assert!(!ignored_while_held(other));
        }
    }

    #[test]
    fn the_laser_chooses_and_presses_on_the_title_s_pages() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut vr = VrPointer { mode: UiMode::Menu, rests: true, ..Default::default() };
        place_cursor([0.0; 2]);
        // Where the menu opened it does not choose yet, nor for a hand that trembles.
        assert_eq!(page_step(&mut vr, Some([0.5, 0.5]), 0.0, false, at(0)), VrPointed { takes_trigger: true, ..Default::default() });
        page_step(&mut vr, Some([0.51, 0.5]), 0.0, false, at(10));
        assert_eq!(cursor_norm(), [0.0; 2]);
        page_step(&mut vr, Some([0.5, 0.56]), 0.0, false, at(20));
        assert_eq!(cursor_norm(), [0.5, 0.56]);
        // The trigger presses as long as it is held, at least for a moment.
        assert_eq!(page_step(&mut vr, Some([0.5, 0.56]), 1.0, false, at(30)).buttons, A);
        assert_eq!(page_step(&mut vr, Some([0.5, 0.56]), 0.0, false, at(50)).buttons, A);
        assert_eq!(page_step(&mut vr, Some([0.5, 0.56]), 0.0, false, at(130)).buttons, 0);
        // The stick goes on from there, and a press of the trigger is first put where it points.
        page_step(&mut vr, Some([0.5, 0.56]), 0.0, true, at(200));
        page_step(&mut vr, Some([0.52, 0.56]), 0.0, false, at(210));
        assert_eq!(cursor_norm(), [0.5, 0.56]);
        assert_eq!(page_step(&mut vr, Some([0.52, 0.56]), 1.0, false, at(220)).buttons, 0);
        assert_eq!(cursor_norm(), [0.52, 0.56]);
        assert_eq!(page_step(&mut vr, Some([0.52, 0.56]), 1.0, false, at(290)).buttons, A);
        // Beside the page it is the title's.
        page_step(&mut vr, None, 0.0, false, at(400));
        assert_eq!(page_step(&mut vr, None, 0.0, false, at(410)), VrPointed::default());
    }

    #[test]
    fn the_pull_that_closed_the_menu_does_not_shoot() {
        let now = Instant::now();
        let mut vr = VrPointer { down: true, ..Default::default() };
        let mut pulls = |trigger| vr_step(&mut vr, UiMode::None, None, trigger, 0.0, now, false).takes_trigger;
        assert!(pulls(1.0) && pulls(0.9));
        // Let go of, and the next one is the gun's again.
        assert!(!pulls(0.0) && !pulls(1.0));
    }

    #[test]
    fn the_button_leaves_the_title_s_menu_first() {
        let mut way = Way::default();
        let now = Instant::now();
        assert!(!way.step(true, 0.0, now) && way.step(true, 1.0, now) && !way.step(true, 1.0, now));
        assert!(way.down && way.left == Some(now));
        let ms = Duration::from_millis;
        assert_eq!([leaves(ms(50), true), leaves(ms(200), true), leaves(ms(260), false)], [(B, false), (0, false), (0, true)]);
        // A page below takes one more, and a menu that does not go is covered.
        assert_eq!([leaves(ms(400), true), leaves(ms(3000), true)], [(B, false), (0, true)]);
    }

    #[test]
    fn stationary_mouse_does_not_steal_map_cursor_and_pad_yields_it_back() {
        let mut ui = Ui::default();
        assert!(!ui.note_move_xy(500, 300));
        assert!(!ui.note_move_xy(500, 300));
        assert!(!ui.note_move_xy(501, 300));
        assert!(ui.note_move_xy(503, 300));

        set_map_cursor_active(true);
        ZOOM_WHEEL.store(120, Ordering::Relaxed);
        on_pad_activity();
        assert!(!map_cursor_active());
        assert_eq!(ZOOM_WHEEL.load(Ordering::Relaxed), 0);
    }
}
