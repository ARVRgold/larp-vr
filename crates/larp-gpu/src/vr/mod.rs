//! PCVR (OpenXR + D3D12) stereoscopic VR subsystem for `larp`, modeled on VIVR.
//!
//! Controlled by `LARP_VR=1` (off by default — zero overhead when disabled).
//! Uses a **dedicated VR thread** and its own D3D12 direct command queue (`vr_queue`)
//! so `xrCreateSession` / `xrWaitFrame` / `xrEndFrame` NEVER block the game's present
//! thread or Windows message pump, and OpenXR's compositor never contends with `larp`'s
//! main graphics queue.
//!
//! On each `Host::present`, the game copies its back buffer into a 2-slot GPU ring
//! (`vr_src[0..2]`) and signals a fence; the VR thread waits on that fence on `vr_queue`,
//! runs VIVR's 3-phase depth-based stereo warp (`vrstereo.hlsl`), and submits to OpenXR
//! at the headset's native refresh rate.

pub mod openxr;
pub mod proton;
#[cfg(test)]
mod session_test;
mod kerosene_overlay;
mod steering;
mod flying;
pub use flying::{Craft, HandFlight, hand_flight, set_hand_flies, set_stick_hand, stick_hand};
pub use steering::{hand_steer, set_hand_steers};
mod stereo;
mod display_roll;
pub mod aim_hud;
mod reticle;
pub mod vehicle_hud;
mod cover;

/// Starts compiling the headset's slow shaders in the background (see `stereo::kernels`).
pub(crate) fn prewarm_shaders() {
    stereo::hybrid::prewarm();
    if parse_bool_env("LARP_VR", false) {
        stereo::prewarm();
    }
}
mod prediction;
pub use prediction::{camera_prediction,set_camera_prediction,observe_camera};
mod scope;
pub use scope::ScopeLens;
mod pose_lead;
pub use pose_lead::{HeadAim, head_lead, set_head_lead};
pub mod late_warp;
mod backdrop;
mod late_hands;
mod between;
mod mirror_frames;
mod screen_pass;
pub use late_hands::{BOTTLE_ROOM, Body, Crate, Goes, LateHand, Limb, Skin, note_late_hands, note_late_skin};
pub use late_warp::{late_warp, set_late_warp};
mod view_tilt;
pub use view_tilt::{set_view_tilt, view_tilt, view_tilt_rad, view_tilt_size};
mod comfort;
mod crosshair;
mod wheel_pointer;
mod rush;
pub use rush::hand_rush;
mod ease;
pub use ease::sticks_move;
mod marks;
pub use marks::{MARKS, show_arrow, show_marks};
pub use wheel_pointer::{Station, set_stations_open, station_pointed, wheel_pointed};
pub use crosshair::{camera_from, camera_level, crosshair_choice, set_aim_distance, set_aim_line, set_crosshair_choice, title_aim};
mod weapon_calib;
pub use weapon_calib::{note_weapon_in_hand, forget_weapon_in_hand, note_tool, note_gun, current_weapon, weapon_calib, weapon_is_calibrated, set_weapon_calib, reset_weapon_calib, weapon_grip, learn_weapon_grip, weapon_calib_unsaved, save_weapon_calib, FIELDS as WEAPON_CALIB_FIELDS, LIMITS as WEAPON_CALIB_LIMITS};
mod center;

pub fn level_recenter() -> bool {
    static LEVEL: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *LEVEL.get_or_init(|| std::env::var("LARP_LEVEL_RECENTER").as_deref() == Ok("1"))
}

pub use comfort::{whole_view, set_whole_view, vr_reflex, set_vr_reflex, snap_turn, set_snap_turn, snap_step, tunnel, set_tunnel, exact_depth, set_exact_depth, clean_edges, set_clean_edges, test_tools, set_test_tools, body_in_hand, set_body_in_hand, hand_lead, set_hand_lead, late_hands, set_late_hands, hand_background, set_hand_background, hand_chute, set_hand_chute, hand_throttle, set_hand_throttle, hand_paddle, set_hand_paddle, plane_lean, set_plane_lean, vehicle_lean, set_vehicle_lean, flight_hint, set_flight_hint, fishing_hint, set_fishing_hint, hand_flying, set_hand_flying, flight_hands, set_flight_hands, scope_upright, set_scope_upright, left_hand_aims, set_left_hand_aims, bike_lean, set_bike_lean, people_stagger, set_people_stagger, crosshair, set_crosshair, head_panels, set_head_panels, wheel_laser, set_wheel_laser, vehicle_forward, set_vehicle_forward, vehicle_hands, set_vehicle_hands, stick_drives, set_stick_drives, virtual_stock, set_virtual_stock, two_hand_grab, set_two_hand_grab, manual_reload, set_manual_reload, load_manual_reload, reload_on, reload_style, set_reload_style, weapon_fingers, set_weapon_fingers, hand_fingers, set_hand_fingers, pistol_spin, set_pistol_spin, aim_dot, set_aim_dot, barrel_shots, set_barrel_shots, body_ik, set_body_ik, body_turn, set_body_turn, body_turn_limit, held_larger, set_held_larger, held_size, pistol_larger, set_pistol_larger, pistol_size, weapon_seat, set_weapon_seat, holsters, set_holsters, draw_anywhere, set_draw_anywhere, hand_grab, set_hand_grab, free_pairs, set_free_pairs, hand_marks, set_hand_marks, hand_goods, set_hand_goods, hand_doors, set_hand_doors, hand_people, set_hand_people, hand_fists, set_hand_fists, hand_blades, set_hand_blades, hand_throws, set_hand_throws, hand_fishing, set_hand_fishing, knife_grip, set_knife_grip, gun_threat, set_gun_threat, hand_climb, set_hand_climb, hand_swim, set_hand_swim, hand_gestures, set_hand_gestures, hand_food, set_hand_food, hand_take, set_hand_take, laser_menu, set_laser_menu, controls_learned, set_controls_learned, vehicle_hint, set_vehicle_hint, phone_controls, set_phone_controls, button_layout, set_button_layout, one_job_per_hand, hand_steering, set_hand_steering, cutscene_view, set_cutscene_view, film_blur, set_film_blur, car_mirrors, set_car_mirrors, mirror_frames, set_mirror_frames, exact_frames, set_exact_frames, set_mirrors, mirror_normals, own_scopes, life_size_cutscene, flat_cutscene, set_close_up, open_matte_fov, phone_hand, set_phone_hand, phone_in_left_hand, phone_larger, set_phone_larger, phone_size, phone_touch, set_phone_touch, revolver_reload, set_revolver_reload, weapon_recoil, set_weapon_recoil, shotgun_pump, set_shotgun_pump, reload_arrows, set_reload_arrows, bolt_by_hand, set_bolt_by_hand, menu_in_world, set_menu_in_world, rifle_scope, set_rifle_scope, scope_zoom, set_scope_zoom, scope_damping, set_scope_damping, weapon_damping, set_weapon_damping, weapon_sync, set_weapon_sync, larp_arms, external_arms, adaptive_tier, adaptive_lod, set_adaptive_lod, adaptive_crowd, set_adaptive_crowd, adaptive_crowd_pct, pacing_trace, set_pacing_trace, hud_follow, set_hud_follow, afw_near, set_afw_near, afw_near_veh, set_afw_near_veh, hybrid_fill, set_hybrid_fill, hybrid_reflect, set_hybrid_reflect, hybrid_debug, set_hybrid_debug, hybrid_settle, set_hybrid_settle, tracked_hands, set_tracked_hands, native_defer_lists, set_native_defer_lists, shared_motion, set_shared_motion, water_depth, set_water_depth};
mod pd;
mod holster;
pub use holster::{HOLSTER_CHEST, HOLSTER_PLACES, holster_kept, holster_reached, keep_in_holster, set_holster_kept, set_holsters_worth};
mod menu_pointer;
mod menu_sheet;
mod menu_button;
pub use menu_pointer::menu_pointed;
pub use menu_button::{menu_button_pointed, offer_menu_button};
mod ofxr_osr;
pub mod framegen;
pub mod late_tick;
pub use late_tick::{late_tick, set_late_tick};
pub(crate) use comfort::pairs_uncapped;
use comfort::sights_by_hand;
pub(crate) mod osr_fg;
mod ahead;
pub mod pose_export;
pub mod vivr;
pub(crate) mod cadence;
mod alternate_input;
#[cfg(test)]
mod afw_fg_test;
pub(crate) mod vrs;

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

pub(super) fn vr_log(msg: &str) {
    static FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
    let mut g = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        let path = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("larp")
            .join("vr.log");
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        *g = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&path).ok();
    }
    if let Some(f) = g.as_mut() {
        let _ = writeln!(f, "{msg}");
        let _ = f.flush();
    }
}

use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_LIST_TYPE_DIRECT, D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE, D3D12_HEAP_FLAG_NONE,
    D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_TEXTURE2D,
    D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_FLAGS,
    D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE,
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATES, ID3D12CommandAllocator,
    ID3D12CommandQueue, ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
use windows::core::Interface;

use crate::host::{Host, transition};
pub use openxr::{VrControllerState, VrTouch};
use openxr::{OpenXrSession, XrPosef, XrQuaternionf, XrVector3f};
use stereo::{
    F_AER, F_CATMULL_ROM, F_DEPTH_INVERTED, F_EDGE_GUIDE, F_FLAT, F_HAS_UI, F_HDR, F_HIDE_UI_CENTER, F_HOLE_MIRROR,
    F_HANDS, F_OUT_LINEAR, F_RETICLE, StereoConstants, StereoResources,
};

// ---------------------------------------------------------------------------
// Live-tunable VR configuration (env vars + F10 VR tab)
// ---------------------------------------------------------------------------

static ENABLED: OnceLock<bool> = OnceLock::new();

static IPD_MM_X10: AtomicU32 = AtomicU32::new(630);        // 63.0 mm (0 = flat 2D)
static WORLD_SCALE_X100: AtomicU32 = AtomicU32::new(100); // 1.00
static CAP_PX: AtomicU32 = AtomicU32::new(192);           // max disparity (scale-1 eye px)
static SHARP_X100: AtomicU32 = AtomicU32::new(30);        // 0.30 CAS sharpening (cleaner, less grain)
static GAMMA_X100: AtomicU32 = AtomicU32::new(100);       // 1.00 dark-scene gamma lift
static EDGE_FADE_X10: AtomicU32 = AtomicU32::new(30);     // 3.0 deg window edge fade
static HEAD_DEAD_X100: AtomicU32 = AtomicU32::new(0);     // 0.00 deg TAA dead zone
static EYE_SCALE_X100: AtomicU32 = AtomicU32::new(100);   // 1.00 OpenXR recommended scale
static HEAD_TRACKING: AtomicBool = AtomicBool::new(true); // true = VR Head Tracked, false = 3D Screen
/// 0 = VR (Head Tracked), 1 = 3D Screen Small (0.60x), 2 = Medium (0.85x), 3 = Large (1.15x), 4 = IMAX (1.50x).
static DISPLAY_MODE: AtomicU32 = AtomicU32::new(0);
static HOLE_MIRROR: AtomicBool = AtomicBool::new(true);   // mirror vs 4x4 blur hole fill
static EDGE_GUIDE: AtomicBool = AtomicBool::new(true);    // edge-guided disparity lookup
static CATMULL_ROM: AtomicBool = AtomicBool::new(true);   // Catmull-Rom vs bilinear
static FOV_SCALE_X100: AtomicU32 = AtomicU32::new(100);   // 100 = 1.00x native 1:1 angular FOV (zero distortion)
/// In-engine vertical camera FOV in degrees written to `camFrame + 0x50` (0 = game default, 95 = full VR FOV).
static CAM_FOV_DEG: AtomicU32 = AtomicU32::new(95);
/// Explicit Horizontal FOV in degrees (`0` = Auto 1:1 aspect match to Vertical FOV).
static HFOV_CLAMP_DEG: AtomicU32 = AtomicU32::new(0);
/// Unused legacy atomic kept for API compatibility (Vertical FOV is controlled by `CAM_FOV_DEG`).
static VFOV_CLAMP_DEG: AtomicU32 = AtomicU32::new(95);
/// 0 = Parallel (Depth 3D / VIVR), 1 = Converged (Depth 3D), 2 = AER + Reconstruction,
/// 3 = Synced Stereo, 4 = Mono, 5 = AER + Reconstruction + FrameGen (default),
/// 6 = Hybrid, 7 = Hybrid + DLSS FG.
static STEREO_MODE: AtomicU32 = AtomicU32::new(ALTERNATE_AER);
// The menu owns the requested setting. Only the display worker owns GPU state.
static OSR_REQUESTED: AtomicBool = AtomicBool::new(false);
/// OFXR / VR Frame Reprojection mode:
///   0 = Auto (Depth3D Game-MV FG, Synced DLSS-FG Optical Flow)
///   1 = DLSS-FG Optical Flow (OFA) — zero cross-eye MVs, pure per-eye RTX Optical Flow
///   2 = DLSS-FG (Game MVs) — Dual Per-Eye DLSS-FG using the title Motion Vectors
///   3 = Depth ASW (PureDark) — 3D depth-based translational ASW (FG off in True Stereo)
///   4 = ATW Only (Off) — pure OpenXR hardware rotational ATW (FG & ASW off in True Stereo)
/// Legacy AFW settings (5/6) migrate to Auto. AER selects reconstruction independently.
static OFXR_MODE: AtomicU32 = AtomicU32::new(0);
static AER_SWAP_EYES: AtomicBool = AtomicBool::new(false);
static AER_MOTION_RECOVERY: AtomicBool = AtomicBool::new(false);
static AER_CABIN_SR: AtomicBool = AtomicBool::new(false);
static AER_EYE_SEQ: AtomicU32 = AtomicU32::new(0);
/// Synced Sequential Stereo (Non-AER): `0` = Left eye (live sim tick), `1` = Right eye (frozen sim tick `dt = 0`).
static SYNCED_PASS: AtomicU32 = AtomicU32::new(0);
static SYNCED_FREEZE_ACTIVE: AtomicBool = AtomicBool::new(false);
static HEAD_GAIN_X100: AtomicU32 = AtomicU32::new(150);   // 1.50x head-tracking rotation gain for 1:1 game camera match
static ATW_DELAY_MS: AtomicU32 = AtomicU32::new(35);      // OpenXR ATW render-pose latency compensation (ms)
static FIXED_TW_X1000: AtomicU32 = AtomicU32::new(0);     // 0 = auto
static SIX_DOF: AtomicBool = AtomicBool::new(true);       // true = in-engine 6DoF head position
static MOTION_CONTROLS: AtomicBool = AtomicBool::new(true); // true = gun aim + fist punch motion controls
static CONTENT_FILTER: AtomicBool = AtomicBool::new(false); // true = real-time profanity audio filter
static NO_NUDITY: AtomicBool = AtomicBool::new(false);      // true = in-engine CERO/JP+SA modesty filter
static HUD_SCALE_X100: AtomicU32 = AtomicU32::new(40);      // 0.40x HUD scale pulls UI elements toward FOV center
static VR_AUTO_SCALE_PCT: AtomicU32 = AtomicU32::new(100);  // 1..=100% scale for Auto (OpenXR) VR resolution
static THROTTLE_DESKTOP_MIRROR: AtomicBool = AtomicBool::new(true); // throttle desktop mirror to 2Hz in VR to save GPU copy + DWM
static LAST_DESKTOP_MIRROR_MS: AtomicU64 = AtomicU64::new(0);
/// The eye the last picture of the game was for, or [`BOTH_EYES`]. The monitor only shows the right
/// one's: pictures of both in turn would shake.
static PICTURE_EYE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(BOTH_EYES);
const BOTH_EYES: usize = 2;
const MONITOR_EYE: usize = 1;
/// CheekyFoveated DLSS center subrect percentage (`100` = Off / Full, `75` = Quality, `65` = Balanced, `55` = Perf, `45` = Aggressive, `35` = Ultra, `25` = Extreme).
static FOVEATED_DLSS_PCT: AtomicU32 = AtomicU32::new(100);
static CHEEKY_PERIPH_DLAA: AtomicBool = AtomicBool::new(false);
/// Committed CheekyFoveated DLSS percentage actually used by `dlss.rs`. Updated only at the
/// present boundary after `settle_now` drains in-flight command lists (debounced 400 ms while
/// stepping in F10) so old NGX DLSS features free their VRAM before new ones are allocated.
static ACTIVE_FOVEATED_DLSS_PCT: AtomicU32 = AtomicU32::new(100);
static FOVEATED_DLSS_CHANGED_MS: AtomicU64 = AtomicU64::new(0);
/// CheekyFoveated DLSS-NR (DLSS 5 Neural Rendering, NGX Feature 18): 0 = Off, 1 = Subtle (0.5), 2 = Balanced (1.0), 3 = Strong (1.5).
static DLSS_NR_MODE: AtomicU32 = AtomicU32::new(0);
/// DLSS-NR Style profile (`DLSSNR.Style`): 0 = Style A (Standard), 1 = Style B (Natural), 2 = Style C (Cinematic).
static DLSS_NR_STYLE: AtomicU32 = AtomicU32::new(0);
/// D3D12 Hardware Eye-Tracked VRS Tier 2: 0 = Off (Default), 1 = Quality (2x2 outer), 2 = Balanced (4x4 outer), 3 = Performance (tight fovea + 4x4 outer).
static VRS_MODE: AtomicU32 = AtomicU32::new(0);
/// Live OpenXR eye-gaze target UV (`0..10000` -> `0.0..1.0`) for dynamic eye-tracked foveation.
static EYE_GAZE_UV_X10000: [AtomicU32; 2] = [AtomicU32::new(5000), AtomicU32::new(5000)];
static EYE_GAZE_LIVE: AtomicBool = AtomicBool::new(false);
static LAST_EYE_GAZE_MS: AtomicU64 = AtomicU64::new(0);
/// Live Ray Tracing mode in VR: 0 = Full (Default), 1 = No RT Reflections, 2 = GI Only (No Refl/Shadows), 3 = Off (All RT).
static RT_MODE: AtomicU32 = AtomicU32::new(0);
/// Hybrid Pass-1 Stereo Reuse in Synced Sequential (`dt = 0`):
/// 0 = Off, 1 = On (skip Pass-1 BVH + world-space Irradiance Cache + Density Shadow Mips).
static PASS1_REUSE_MODE: AtomicU32 = AtomicU32::new(1);
/// Live Time of Day selection in F10 -> VR: 0 = Auto, 1 = Morning (7:00), 2 = Afternoon (14:00), 3 = Evening (18:30), 4 = Night (22:30).
static TIME_OF_DAY_MODE: AtomicU32 = AtomicU32::new(0);
/// Pending one-shot clock apply (0 = none, 1..=4 = preset to apply on next simulation tick).
static TIME_OF_DAY_PENDING: AtomicU32 = AtomicU32::new(0);

pub fn time_of_day_mode() -> u32 {
    TIME_OF_DAY_MODE.load(Ordering::Relaxed)
}

pub fn set_time_of_day_mode(mode: u32) {
    let m = mode.min(4);
    TIME_OF_DAY_MODE.store(m, Ordering::Relaxed);
    if m > 0 {
        TIME_OF_DAY_PENDING.store(m, Ordering::Release);
    }
}

/// Consumes a pending Time of Day request from F10 -> VR and returns `(hour, minute, second)`.
pub fn take_time_of_day_request() -> Option<(i32, i32, i32)> {
    match TIME_OF_DAY_PENDING.swap(0, Ordering::AcqRel) {
        1 => Some((7, 0, 0)),   // Morning
        2 => Some((14, 0, 0)),  // Afternoon
        3 => Some((18, 30, 0)), // Evening (sunset)
        4 => Some((22, 30, 0)), // Night
        _ => None,
    }
}
static RECENTER_REQ: AtomicBool = AtomicBool::new(false);
static RESET_NEXT_GUIDE: AtomicBool = AtomicBool::new(false);
static RECENTER_VK: AtomicI32 = AtomicI32::new(0x77);     // VK_F8

/// Head-tracking yaw/pitch deltas (micro-radians) consumed by `larp-hle::mousehook`.
static HEAD_DYAW_URAD: AtomicI32 = AtomicI32::new(0);
static HEAD_DPITCH_URAD: AtomicI32 = AtomicI32::new(0);
static HEAD_LIVE: AtomicBool = AtomicBool::new(false);
/// True only during live head-tracked VR gameplay (`head_on` in `vr_worker_thread`:
/// excludes pause menus, map, title screen, cutscenes, F10 overlay, and 3D Screen).
static HEAD_ON: AtomicBool = AtomicBool::new(false);
/// True whenever stereo rendering is live (VR head-tracked gameplay, cutscenes, and 3D Screen modes).
static STEREO_ON: AtomicBool = AtomicBool::new(false);
/// True while live gameplay HUD is submitted on its own 3D OpenXR quad layer, so
/// `draw.rs::vr_hud_viewport()` renders `ui_tex` at full 100% 4K sharpness.
static HUD_QUAD_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Latest 3D scene aspect ratio (`src_w / src_h * 10000`), used to auto-compensate
/// gameplay `hud_scale` inside the 16:9 `3840x2160` UI plane.
static SCENE_ASPECT_X10000: AtomicU32 = AtomicU32::new(17778);
/// Width by height of the picture the title draws.
pub fn scene_aspect() -> f32 {
    SCENE_ASPECT_X10000.load(Ordering::Relaxed) as f32 * 1e-4
}
/// True while GTA VI's radial weapon/equipment/radio wheel (`HUD_QUICK_SELECT`) is open.
static RADIAL_WHEEL_OPEN: AtomicBool = AtomicBool::new(false);
/// True while GTA VI is on a full-screen pause, map, or frontend menu (instant Frame-0
/// detection from `larp-hle::mouselook::vr_menu_screen_active()`).
static MENU_SCREEN_OPEN: AtomicBool = AtomicBool::new(false);
/// True while GTA VI's Photo Studio is active (instant Frame-0 detection from
/// `larp-hle::mouselook::photo_mode_active()`).
static PHOTO_MODE_OPEN: AtomicBool = AtomicBool::new(false);
/// Signed residual `(target_yaw - cam_yaw, target_pitch - cam_pitch)` in micro-radians published by
/// `vrcam::propagate_cam_frame_hook` so `mousehook` converges the title's body/camera to exact 1:1 without overshoot.
static CAM_REM_YAW_URAD: AtomicI32 = AtomicI32::new(0);
static CAM_REM_PITCH_URAD: AtomicI32 = AtomicI32::new(0);
static GAMEPAD_RIGHT_STICK_ACTIVE: AtomicBool = AtomicBool::new(false);
static GAMEPAD_AIMING: AtomicBool = AtomicBool::new(false);
static THIRD_PERSON_ACTIVE: AtomicBool = AtomicBool::new(false);
static THIRD_PERSON_AIMING: AtomicBool = AtomicBool::new(false);
static IN_VEHICLE: AtomicBool = AtomicBool::new(false);
static IN_CUTSCENE: AtomicBool = AtomicBool::new(false);
/// The phone or a weapon is out in a vehicle, and the arms follow the controllers there.
static HANDS_IN_VEHICLE: AtomicBool = AtomicBool::new(false);

pub fn set_third_person_active(on: bool) {
    THIRD_PERSON_ACTIVE.store(on, Ordering::Relaxed);
}
pub fn third_person_active() -> bool {
    THIRD_PERSON_ACTIVE.load(Ordering::Relaxed)
}
pub fn set_in_vehicle(on: bool) {
    IN_VEHICLE.store(on, Ordering::Relaxed);
}
pub fn in_vehicle() -> bool {
    IN_VEHICLE.load(Ordering::Relaxed)
}
pub fn set_hands_in_vehicle(on: bool) {
    HANDS_IN_VEHICLE.store(on, Ordering::Relaxed);
}
/// Whether the arms are the title's, on the wheel or a seat.
fn seated_arms() -> bool {
    in_vehicle() && !HANDS_IN_VEHICLE.load(Ordering::Relaxed)
}
pub fn set_in_cutscene(on: bool) {
    IN_CUTSCENE.store(on, Ordering::Relaxed);
}
pub fn in_cutscene() -> bool {
    IN_CUTSCENE.load(Ordering::Relaxed)
}
pub fn set_radial_wheel_open(on: bool) {
    RADIAL_WHEEL_OPEN.store(on, Ordering::Relaxed);
}
pub fn radial_wheel_open() -> bool {
    RADIAL_WHEEL_OPEN.load(Ordering::Relaxed)
}
pub fn set_menu_screen_open(on: bool) {
    MENU_SCREEN_OPEN.store(on, Ordering::Relaxed);
}
pub fn menu_screen_open() -> bool {
    MENU_SCREEN_OPEN.load(Ordering::Relaxed)
}
pub fn set_photo_mode_open(on: bool) {
    PHOTO_MODE_OPEN.store(on, Ordering::Relaxed);
}
pub fn photo_mode_open() -> bool {
    PHOTO_MODE_OPEN.load(Ordering::Relaxed)
}
pub fn set_gamepad_aiming(aiming: bool) {
    GAMEPAD_AIMING.store(aiming, Ordering::Relaxed);
}
pub fn third_person_aiming() -> bool {
    THIRD_PERSON_AIMING.load(Ordering::Relaxed)
}

pub fn set_cam_residual(rem_yaw: f32, rem_pitch: f32) {
    CAM_REM_YAW_URAD.store((rem_yaw * 1e6).round().clamp(-3_200_000.0, 3_200_000.0) as i32, Ordering::Relaxed);
    CAM_REM_PITCH_URAD.store((rem_pitch * 1e6).round().clamp(-1_600_000.0, 1_600_000.0) as i32, Ordering::Relaxed);
}

pub fn take_cam_residual() -> (f32, f32) {
    if !head_tracking_live() {
        return (0.0, 0.0);
    }
    let dy = CAM_REM_YAW_URAD.swap(0, Ordering::AcqRel);
    let dp = CAM_REM_PITCH_URAD.swap(0, Ordering::AcqRel);
    (dy as f32 * 1e-6, dp as f32 * 1e-6)
}

pub fn set_gamepad_right_stick_active(active: bool) {
    GAMEPAD_RIGHT_STICK_ACTIVE.store(active, Ordering::Relaxed);
}

/// Camera-local 6DoF head offset in tenths of a millimetre (`1e-4 m`) consumed by `larp-hle::vrcam`.
static SIX_DOF_OFFSET_01MM: [AtomicI32; 3] = [AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)];
/// Virtual left-stick `(x, y)` in `1e-4` units emitted by true roomscale follow-step walking.
static ROOM_STEP_STICK_1E4: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
/// Closed-loop decoupled gun-aim state: while `GUN_AIM_DECOUPLED` is true, `vrcam` takes the drawn
/// camera from the user's real head alone, so right-hand gun aiming NEVER moves the head camera!
static GUN_AIM_DECOUPLED: AtomicBool = AtomicBool::new(false);
/// Yaw difference `wrap_pi(head_yaw - aim_yaw)` (microradians) published by `vrcam.rs`
/// while decoupled so `gameinput.rs` keeps left-stick movement head-oriented.
static MOVE_YAW_OFFSET_URAD: AtomicI32 = AtomicI32::new(0);
/// Normalized `[u, v]` (0..=1 from top-left) where the right VR controller points
/// on the floating menu/map screen, plus timestamp for staleness checks.
static MAP_POINTER_UV: Mutex<Option<([f32; 2], std::time::Instant)>> = Mutex::new(None);

/// Where the weapon in the hand points: in the camera's axes (right, ahead, up), and in the room.
static VISUAL_ATTACHMENT: Mutex<Option<(std::time::Instant,[f32;3],Option<[f32;3]>)>> = Mutex::new(None);
/// `level`: [`camera_level`] of the camera whose axes these are. The weapon is drawn some time after it:
/// with the newest camera instead, each turn of the head would seem one of the weapon.
pub fn set_visual_attachment(axis:Option<[f32;3]>, level:Option<[f32;4]>) {
    *VISUAL_ATTACHMENT.lock().unwrap_or_else(|e|e.into_inner()) =
        axis.map(|a|(std::time::Instant::now(),a,level.and_then(|level|crosshair::in_room_of(level,a))));
}
fn attachment() -> Option<([f32;3],Option<[f32;3]>)> {
    (*VISUAL_ATTACHMENT.lock().unwrap_or_else(|e|e.into_inner()))
        .filter(|(at,..)|at.elapsed()<std::time::Duration::from_millis(160))
        .map(|(_,axis,room)|(axis,room))
}
pub fn attachment_axis() -> Option<[f32;3]> {
    attachment().map(|(axis,_)|axis)
}

fn marker_flags(show:bool, sampled:bool, attached:bool) -> u32 {
    if !show { 0 } else if sampled { F_RETICLE | F_HIDE_UI_CENTER }
    else if attached { F_HIDE_UI_CENTER } else { 0 }
}

#[test]
fn display_requires_game_sample_and_keeps_idle_mask() {
    assert_eq!(marker_flags(true,false,true),F_HIDE_UI_CENTER);
    assert_eq!(marker_flags(true,true,true),F_HIDE_UI_CENTER|F_RETICLE);
    assert_eq!(marker_flags(true,true,false),F_HIDE_UI_CENTER|F_RETICLE);
    assert_eq!(marker_flags(false,true,true),0);
    assert_eq!(marker_flags(true,false,false),0);
}

/// Where the title aims, from its camera to the right, ahead and up. None while the head aims.
pub fn set_title_aim(way: Option<[f32; 3]>) {
    crosshair::set_title_aim(way);
    if way.is_some() {
        AIM_RETICLE_SEQ.fetch_add(1, Ordering::Release);
    }
}
/// Bumped on every game aim sample (`set_title_aim`), so motion aim corrects once per sample.
static AIM_RETICLE_SEQ: AtomicU32 = AtomicU32::new(0);

/// Latest OpenXR head orientation quaternion (published every VR tick so `vrcam::propagate_cam_frame_hook`
/// can stamp each rendered game frame with its exact bit-exact render pose in `CAM_POSE_RING`!).
static LATEST_HEAD_Q: Mutex<XrQuaternionf> = Mutex::new(XrQuaternionf::IDENTITY);
/// 64-slot ring of exact head orientations stamped into `camFrame.near` bits `1..6` (matching VIVR's
/// near-plane pose tag), eliminating ATW latency guessing at any framerate (18/30/60/120 FPS)!
const CAM_POSE_SLOTS: usize = 64;
static CAM_POSE_SEQ: AtomicU32 = AtomicU32::new(0);
/// Only LOCAL changes invalidate absolute ATW stamps. A manual F8 rebase
/// leaves the runtime's coordinates intact.
static LOCAL_EPOCH: AtomicU32 = AtomicU32::new(0);
pub(crate) fn local_epoch() -> u32 {
    LOCAL_EPOCH.load(Ordering::Acquire)
}
static CAM_POSE_RING: Mutex<[Option<XrQuaternionf>; CAM_POSE_SLOTS]> = Mutex::new([None; CAM_POSE_SLOTS]);
/// Monotonic counter incremented on every `vr::update_depth` so `submit_frame_inner` detects when
/// DLSS/FSR is off (depth not updating) and still alternates AER eyes cleanly.
static LAST_AER_DEPTH_SEQ: AtomicU64 = AtomicU64::new(0);
static AER_FALLBACK_EYE: AtomicU32 = AtomicU32::new(0);

/// Snapshot of the headset's exact orientation published every 72/90Hz OpenXR tick so
/// `vrcam::propagate_cam_frame_hook` can lock the title's rendered camera 1:1 to `head_q`
/// (Luke Ross-style zero-lag exact head orientation) and stamp the exact same `head_q`.
#[derive(Clone, Copy)]
pub struct HeadDriveState {
    pub head_q: [f32; 4],
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub right_stick_active: bool,
    pub recenter_gen: u32,
    pub local_epoch: u32,
    pub aim: HeadAim,
    /// Incremented on the exact OpenXR tick `ScopeStabilizer` exits zoom back to raw 1:1 head
    /// orientation so `vrcam` rebases `anchor_yaw` atomically with zero 1-frame snap.
    pub zoom_gen: u32,
    pub scope_stabilized: bool,
    /// True once `ScopeStabilizer` has latched entry for the current zoom session (all modes,
    /// including `Off`), letting `vrcam` apply the identical latched entry offset on Frame 1.
    pub zoom_active: bool,
}

static HEAD_DRIVE_STATE: Mutex<HeadDriveState> = Mutex::new(HeadDriveState {
    head_q: [0.0, 0.0, 0.0, 1.0],
    yaw: 0.0,
    pitch: 0.0,
    roll: 0.0,
    right_stick_active: false,
    recenter_gen: 0,
    local_epoch: 0,
    aim: HeadAim::NONE,
    zoom_gen: 0,
    scope_stabilized: false,
    zoom_active: false,
});
static RECENTER_GEN: AtomicU32 = AtomicU32::new(0);

pub fn head_drive_state() -> HeadDriveState {
    *HEAD_DRIVE_STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Stamps the given OpenXR head orientation (`[x, y, z, w]`) into `CAM_POSE_RING` and returns the
/// 6-bit tag (`0..63`) to pack into `camFrame.near` bits `1..6`.
pub fn stamp_cam_render_pose_q(q_arr: [f32; 4], space: u32, aim: HeadAim) -> u32 {
    let q = q_norm(XrQuaternionf { x: q_arr[0], y: q_arr[1], z: q_arr[2], w: q_arr[3] });
    let tag = CAM_POSE_SEQ.fetch_add(1, Ordering::Relaxed) & 63;
    pose_lead::stamp(tag, aim);
    let mut ring = CAM_POSE_RING.lock().unwrap_or_else(|e| e.into_inner());
    ring[tag as usize] = (space == local_epoch()).then_some(q);
    tag
}

/// Stamps the current OpenXR head orientation into `CAM_POSE_RING` and returns the 6-bit tag (`0..63`)
/// to pack into `camFrame.near` bits `1..6`.
pub fn stamp_cam_render_pose() -> u32 {
    let q = *LATEST_HEAD_Q.lock().unwrap_or_else(|e| e.into_inner());
    let tag = CAM_POSE_SEQ.fetch_add(1, Ordering::Relaxed) & 63;
    let mut ring = CAM_POSE_RING.lock().unwrap_or_else(|e| e.into_inner());
    ring[tag as usize] = Some(q);
    tag
}

fn lookup_stamped_pose(near: f32) -> Option<XrQuaternionf> {
    let tag = ((near.to_bits() >> 1) & 63) as usize;
    CAM_POSE_RING.lock().unwrap_or_else(|e| e.into_inner())[tag]
}

fn lookup_stamped_pose_prev(near: f32) -> Option<XrQuaternionf> {
    let tag = ((((near.to_bits() >> 1) & 63) + 63) & 63) as usize;
    CAM_POSE_RING.lock().unwrap_or_else(|e| e.into_inner())[tag]
}

/// Looks up the exact stamped OpenXR head quaternion (`[x, y, z, w]`) from a `view.near` value
/// so `dlssfg` can bind the exact `(q_prev, q_curr)` directly to each generated & kept frame.
pub(crate) fn lookup_near_pose(near: f32) -> Option<[f32; 4]> {
    lookup_stamped_pose(near).map(|q| [q.x, q.y, q.z, q.w])
}

/// Smoothly interpolates two `[x, y, z, w]` quaternions (`t in [0, 1]`) for DLSS-FG generated frames.
pub(crate) fn nlerp_pose(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let q = q_nlerp(
        XrQuaternionf { x: a[0], y: a[1], z: a[2], w: a[3] },
        XrQuaternionf { x: b[0], y: b[1], z: b[2], w: b[3] },
        t.clamp(0.0, 1.0),
    );
    [q.x, q.y, q.z, q.w]
}
/// receives the exact historical head pose that the GPU frame was rendered for (true ATW!).
/// Ring buffer of recent `(elapsed_ms, head_orientation)` samples (fallback when pose tag absent).
static POSE_HISTORY: Mutex<std::collections::VecDeque<(u64, XrQuaternionf)>> =
    Mutex::new(std::collections::VecDeque::new());

/// Latest polled OpenXR VR controller state (sticks, triggers, grips, face/menu buttons).
/// Emulated console / preset profile (`0 = Xbox Series X`, `1 = Xbox Series S`, `2 = PS5 Pro (VR-Tuned)`).
static VR_CONSOLE_PROFILE: AtomicU32 = AtomicU32::new(0);
/// VR D-Pad & Menu modifier choice (`0 = Thumbrest`, `1 = A + B Touch`, `2 = Both`).
static VR_DPAD_MOD: AtomicU32 = AtomicU32::new(0);
/// Refresh-divider FPS lock (F10 -> VR Adv): real game frames paced to the headset's live
/// refresh (`predictedDisplayPeriod`, any rate: 72/80/90/96/100/120/144 Hz...) divided by this.
/// `0` = Off, `1` = 1/2 refresh (default; 2x frame generation or ASW fills the rest),
/// `2` = 1/3 refresh (3x frame generation, e.g. OFXR Bridge).
static VR_FPS_LOCK: AtomicU32 = AtomicU32::new(1);
/// Live OpenXR `predictedDisplayPeriod` in nanoseconds (e.g. `13_888_900` = 72 Hz, `11_111_111` = 90 Hz).
static DISPLAY_PERIOD_NS: AtomicU64 = AtomicU64::new(0);
/// Headset frames the worker has begun (`xrWaitFrame` returns), with a condvar the FPS lock's
/// headset-synced path waits on, and the measured time between them (EMA, ns). A runtime's
/// spacewarp (VD SSW / ASW) throttles `xrWaitFrame` to half rate while still reporting the full
/// display period, so the measured interval is what tells the two apart.
/// Adapted from Rivas1985/larp-vr v0.9.12test.
static WAIT_SEQ: (Mutex<u64>, std::sync::Condvar) = (Mutex::new(0), std::sync::Condvar::new());
static WAIT_INTERVAL_NS: AtomicU64 = AtomicU64::new(0);
static WAIT_LAST_MS: AtomicU64 = AtomicU64::new(0);
/// RT denoiser history fix for True Stereo (AER / Synced), applied at start (needs a restart):
/// `0` = Off (game default), `1` = Reflections only (GI history kept), `2` = Reflections + GI
/// (GI history reset every frame: stops GI ghosting but makes RT shadows grainy).
static RT_HISTORY_FIX: AtomicU32 = AtomicU32::new(1);
/// Saved preference. Changing the command list path or title patches requires a restart.
static RT_PER_EYE: AtomicBool = AtomicBool::new(true);
/// Opt-in asymmetric frustum preference for Alternate AER (auto-enables per-eye RT history;
/// default off to keep low-VRAM GPUs on the shared-history symmetric path).
static ASYM_AER: AtomicBool = AtomicBool::new(false);
/// Latest OpenXR asymmetric per-eye FOV tangents `[angleLeft, angleRight, angleUp, angleDown]`
/// (radians) for eye 0 and eye 1, populated every frame for opt-in asymmetric frustum projection.
static XR_EYE_FOVS: Mutex<Option<[[f32; 4]; 2]>> = Mutex::new(None);

pub(super) fn xr_eye_fovs() -> Option<[[f32; 4]; 2]> {
    *XR_EYE_FOVS.lock().unwrap_or_else(|e| e.into_inner())
}
/// RT reflection denoiser history length in frames when the fix is on (`0` = game default,
/// `1` = no accumulation + camera cut). Shorter = less cross-eye ghosting, more noise.
static RT_REFL_HISTORY: AtomicU32 = AtomicU32::new(4);
/// Aiming eye (VIVR): while ADS in first person, that eye sees the game's own camera (zero
/// disparity) so iron sights and red dots line up with the target. `0` Off, `1` Right, `2` Left.
static AIM_EYE: AtomicU32 = AtomicU32::new(1);
/// Smoothly eased Aiming Eye bias in ten-thousandths (`-5000..=+5000` -> `-0.5..=+0.5`):
/// `+0.5` aligns the Right eye to `0.0` (Left at `-IPD`); `-0.5` aligns the Left eye to `0.0`.
static AIM_EYE_BIAS_1E4: AtomicI32 = AtomicI32::new(0);
/// Left trigger held (aim down sights), from the merged gamepad / VR controller pad.
static ADS_HELD: AtomicBool = AtomicBool::new(false);
/// VR hand markers (VIVR M3a): a sphere at each tracked controller and a short pointer on the right.
/// Off by default (F10 -> VR -> VR Hand Markers).
static HAND_MARKERS: AtomicBool = AtomicBool::new(false);
/// Height (degrees) of the floating screen for the title's menus and cutscenes (F10 -> VR ->
/// Menu & Cutscene Screen). Fixed, so entering a menu never shows the screen at the 95 deg
/// gameplay FOV first. `0` = follow the title's FOV (`0.70 * tan(fov / 2)`, the old behaviour).
static MENU_SCREEN_DEG: AtomicU32 = AtomicU32::new(55);
/// Scope & binocular stereo mode (`F10 -> VR -> Scope & Binocular 3D`):
/// `0` = Matched 3D (scales IPD by `1 / zoom` so retinal stereo matches gameplay 1:1, default),
/// `1` = 2D (Flat Scope, zeroes eye shift while zoomed `< 30 deg`),
/// `2` = Unscaled (keeps full unscaled IPD while zoomed).
static SCOPE_3D_MODE: AtomicU32 = AtomicU32::new(0);
/// Scope & binocular head-tracking stabilization (`F10 -> VR -> Scope Stabilization`):
/// `0` = Matched (1:1 retinal aim: scales head yaw/pitch by `1 / M` + light OIS + stick pitch, default),
/// `1` = OIS (Tremor Filter: fluid-head damping with soft tremor cone and velocity-scaled smoothness),
/// `2` = Locked (Bipod: freezes head rotation in scope, stick/mouse aim only),
/// `3` = Off (raw unstabilized 1:1 head tracking).
static SCOPE_STAB_MODE: AtomicU32 = AtomicU32::new(0);
/// Vertical aim pitch trim applied on scope/binocular entry in tenths of a degree (`-60..=60` = `-6.0..=+6.0 deg`).
static SCOPE_PITCH_DEG_X10: AtomicI32 = AtomicI32::new(0);
/// Live optical Scope Focus (DoF) strength (`F10 -> VR -> Scope Focus (DoF)`):
/// `0` = Off, `1` = Subtle (default), `2` = High.
static SCOPE_DOF_MODE: AtomicU32 = AtomicU32::new(1);
/// Live distant texture & object detail boost while zoomed (`F10 -> VR -> Scope Detail Boost`):
/// `0` = Off, `1` = Balanced (1.5x, default), `2` = High (2x).
static SCOPE_DETAIL_MODE: AtomicU32 = AtomicU32::new(1);
/// Effective active Scope Detail Boost tier (`0` = normal, `1` = Balanced, `2` = High) with 2 s exit hold,
/// consumed live by `larp-hle::settings::asking` / `applying`.
static SCOPE_DETAIL_ACTIVE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Live gameplay zoomed optic vertical FOV in hundredths of a degree (`0` = not zoomed,
/// `100..3000` = `1.00..30.00 deg` binoculars / weapon scopes).
static ZOOM_FOV_DEG_X100: AtomicU32 = AtomicU32::new(0);
/// Latest filtered pre-zoom eye-tracking entry offset `(dyaw, dpitch)` in micro-radians.
static LIVE_EYE_ENTRY_URAD: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
/// Atomically latched eye-tracking entry offset captured on the exact `0 -> >0` zoom transition
/// so Frame 1 (`vrcam`) and Frame 2+ (`ScopeStabilizer`) share the bit-exact same entry angle.
static LATCHED_EYE_ENTRY_URAD: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
static KEROSENE_MENU_OPEN: AtomicBool = AtomicBool::new(false);

pub fn kerosene_menu_open() -> bool {
    KEROSENE_MENU_OPEN.load(Ordering::Relaxed)
}

pub fn set_kerosene_menu_open(open: bool) {
    KEROSENE_MENU_OPEN.store(open, Ordering::Relaxed);
}

pub fn console_profile() -> u32 {
    VR_CONSOLE_PROFILE.load(Ordering::Relaxed)
}

pub fn set_console_profile(v: u32) {
    VR_CONSOLE_PROFILE.store(v.min(2), Ordering::Relaxed);
}

/// The one this run started with. What is chosen meanwhile counts from the next start on.
static CONSOLE_STARTED: AtomicU32 = AtomicU32::new(0);
pub fn console_started() -> u32 {
    CONSOLE_STARTED.load(Ordering::Relaxed)
}
pub fn set_console_started(v: u32) {
    CONSOLE_STARTED.store(v.min(2), Ordering::Relaxed);
}

pub fn dpad_mod_mode() -> u32 {
    VR_DPAD_MOD.load(Ordering::Relaxed)
}

pub fn set_dpad_mod_mode(v: u32) {
    VR_DPAD_MOD.store(v.min(5), Ordering::Relaxed);
}

pub fn dpad_mod_active(vr: &VrControllerState) -> bool {
    !one_job_per_hand() && dpad_modifier(dpad_mod_mode(), vr)
}

/// The right stick's click, for the title. While a held click is the D-pad modifier a short one is
/// passed on once it is let go.
pub fn right_stick_clicked(vr: &VrControllerState) -> bool {
    static CLICK: Mutex<StickClick> = Mutex::new(StickClick { down: None, used: false, until: None });
    let clicked = if dpad_mod_mode() == 5 {
        let used = vr.left_x.hypot(vr.left_y) > 0.45 || vr.x || vr.y;
        CLICK.lock().unwrap_or_else(|e| e.into_inner()).step(vr.right_stick_click, used, std::time::Instant::now())
    } else {
        vr.right_stick_click
    };
    clicked && (LOOK_BEHIND_APART.load(Ordering::Relaxed) || !look_behind_off())
}

/// "Look behind" has a source of its own in the title's input (`larp-hle` native_actions): the
/// click itself can always be the title's, whose missions ask for it.
pub fn set_look_behind_apart() {
    LOOK_BEHIND_APART.store(true, Ordering::Relaxed);
}
static LOOK_BEHIND_APART: AtomicBool = AtomicBool::new(false);

/// The D-pad modifier as it is without [`one_job_per_hand`].
pub fn other_dpad_mod(vr: &VrControllerState) -> bool {
    dpad_modifier(dpad_mod_mode(), vr)
}

struct StickClick {
    down: Option<std::time::Instant>,
    used: bool,
    until: Option<std::time::Instant>,
}
impl StickClick {
    fn step(&mut self, down: bool, used: bool, now: std::time::Instant) -> bool {
        if down {
            let since = *self.down.get_or_insert(now);
            self.used = (self.used && since != now) || used;
            self.until = None;
        } else if let Some(since) = self.down.take() {
            let short = now.saturating_duration_since(since) < Duration::from_millis(300);
            self.until = (short && !std::mem::take(&mut self.used)).then(|| now + Duration::from_millis(120));
        }
        self.until.is_some_and(|until| now < until)
    }
}

#[test]
fn a_short_stick_click_still_reaches_the_title() {
    let (t0, mut click) = (std::time::Instant::now(), StickClick { down: None, used: false, until: None });
    let mut at = |ms: u64, down, used| click.step(down, used, t0 + Duration::from_millis(ms));
    assert!(!at(0, true, false) && !at(100, true, false));
    assert!(at(150, false, false) && at(250, false, false) && !at(280, false, false));
    // Held, or with the left stick: only the D-pad.
    assert!(!at(1000, true, false) && !at(1400, true, false) && !at(1410, false, false));
    assert!(!at(2000, true, false) && !at(2050, true, true) && !at(2100, true, false) && !at(2110, false, false));
    assert!(!at(3000, true, false) && at(3100, false, false));
}

// Resolve menu shortcuts and emulated gamepad input with the same rule.
// Existing Touch profiles keep their behavior while turning.
fn dpad_modifier(mode: u32, vr: &VrControllerState) -> bool {
    if !vr.active || vr.dpad_up || vr.dpad_down || vr.dpad_left || vr.dpad_right {
        return false;
    }
    let ab = vr.a_touch && vr.b_touch;
    match mode {
        0 => vr.right_thumbrest,
        1 => ab,
        2 => vr.right_thumbrest || ab,
        4 => vr.right_thumbrest && vr.right_x.abs() <= 0.12 && vr.right_y.abs() <= 0.12,
        5 => vr.right_stick_click,
        _ => false,
    }
}

#[test]
fn physical_dpad_and_optional_turn_guard_preserve_touch_modes() {
    let mut vr = VrControllerState::default();
    vr.active = true;
    vr.right_thumbrest = true;
    vr.right_x = -0.5;
    assert!(dpad_modifier(0, &vr));
    assert!(!dpad_modifier(1, &vr));
    assert!(dpad_modifier(2, &vr));
    assert!(!dpad_modifier(3, &vr));
    assert!(!dpad_modifier(4, &vr));
    vr.right_x = 0.0;
    assert!(dpad_modifier(4, &vr));
    vr.right_y = 0.13;
    assert!(!dpad_modifier(4, &vr));
    vr.right_y = 0.0;
    vr.a_touch = true;
    vr.b_touch = true;
    assert!(dpad_modifier(1, &vr));
    assert!(!dpad_modifier(5, &vr));
    vr.right_stick_click = true;
    assert!(dpad_modifier(5, &vr));
    vr.dpad_up = true;
    assert!((0..=5).all(|mode| !dpad_modifier(mode, &vr)));
}

pub fn fps_lock_mode() -> u32 {
    if alternate_selected() { framegen::alternate_output() - 1 }
    else if pd_fg_selected() && framegen::backend() != 0 { framegen::multiplier() - 1 }
    else { VR_FPS_LOCK.load(Ordering::Relaxed) }
}

// Single-image cutscenes bypass stereo OFA. Keep the saved multiplier for
// gameplay and use a supported native lock only when flat FG is enabled.
fn flat_ofa_lock(saved: u32, native_fg: bool) -> u32 {
    if !native_fg { 0 } else if saved == 3 { 1 } else { saved }
}

pub(crate) fn presentation_lock_mode() -> u32 {
    let saved = fps_lock_mode();
    if alternate_selected() && screen_view() {
        // The stereo output (1x or 2x) is unrelated to the native flat
        // generator. Request one intermediate for each single-image frame.
        u32::from(ofxr_allow_dlssfg())
    } else if pd_fg_selected() && framegen::backend() != 0 && screen_view() {
        flat_ofa_lock(saved, ofxr_allow_dlssfg())
    } else {
        saved
    }
}

#[test]
fn flat_frames_do_not_use_a_four_refresh_stereo_lock() {
    for lock in [1, 2, 3] {
        assert_eq!(flat_ofa_lock(lock, false), 0);
    }
    assert_eq!(flat_ofa_lock(1, true), 1);
    assert_eq!(flat_ofa_lock(2, true), 2);
    assert_eq!(flat_ofa_lock(3, true), 1);
}

#[test]
fn alternate_flat_generation_and_stereo_have_separate_cadence() {
    // All mode, driver and clock state is global. Never mutate the test runner.
    const CHILD: &str = "LARP_TEST_ALT_FLAT";
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, "1").env("LARP_VR", "1").env("LARP_VR_FAKE_HEAD", "1")
            .env("LOCALAPPDATA", std::env::temp_dir().join(format!("larp-alt-{}", std::process::id())))
            .output().unwrap();
        assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"), "{out:?}");
        return;
    }
    use crate::dlssfg;
    assert!(active());
    set_stereo_mode(ALTERNATE_AER);
    let period = Duration::from_nanos(11_111_111);
    DISPLAY_PERIOD_NS.store(period.as_nanos() as u64, Ordering::Relaxed);
    set_ofxr_mode(0);
    SCREEN_VIEW.store(true, Ordering::Release);
    assert_eq!(dlssfg::ask(0), 0);
    assert_eq!(fps_lock_period(), None, "no generator available");
    dlssfg::simulate_native_dlss_offer();
    for hybrid in [false, true] {
        for rate in [1, 2] {
            framegen::set_alternate_mode(rate, hybrid);
            for pref in 0..=4 {
                set_ofxr_mode(pref);
                SCREEN_VIEW.store(false, Ordering::Release);
                assert_eq!(dlssfg::ask(2), 0, "no pre-generation in stereo");
                assert_eq!(fps_lock_period(), Some(period * rate));
                SCREEN_VIEW.store(true, Ordering::Release);
                // Alternate AER / Native Stereo never spin up NGX DLSS-G (saves ~195-300 MB VRAM).
                assert_eq!(dlssfg::ask(2), 0, "Alternate mode never allocates NGX DLSS-G");
                assert!(framegen::status().is_none());
                assert_eq!(fps_lock_period(), None, "no half-rate pacing during flat menus");
                dlssfg::simulate_dlss_2x(false);
                assert_eq!(fps_lock_period(), None);
                assert!(alternate_input::flat_submit(true, true, None));
                SCREEN_VIEW.store(false, Ordering::Release);
                assert!(alternate_input::flat_submit(true, false, Some(0)), "late native real image");
                assert!(!alternate_input::flat_submit(true, false, None));
                assert!(!alternate_input::flat_submit(false, false, Some(0)));
                assert_eq!(dlssfg::ask(2), 0);
                dlssfg::simulate_dlss_2x(false);
                assert_eq!(framegen::alternate_mode(), (rate, hybrid));
                assert_eq!(fps_lock_period(), Some(period * rate));
            }
        }
    }
}

pub fn set_fps_lock_mode(m: u32) {
    VR_FPS_LOCK.store(m.min(2), Ordering::Relaxed);
}

/// The headset's live refresh rate in Hz, once OpenXR has reported a display period.
pub fn display_hz() -> Option<f32> {
    display_period().map(|p| 1.0 / p.as_secs_f32())
}

/// Selectable RT reflection history lengths (`F10 -> VR`); `0` = game default.
pub const RT_REFL_HISTORY_STEPS: &[u32] = &[0, 1, 2, 3, 4, 6, 8];

pub fn aim_eye() -> u32 {
    AIM_EYE.load(Ordering::Relaxed)
}

pub fn set_aim_eye(m: u32) {
    AIM_EYE.store(m.min(2), Ordering::Relaxed);
}

pub fn set_ads_held(on: bool) {
    ADS_HELD.store(on, Ordering::Relaxed);
}
pub fn ads_held() -> bool {
    ADS_HELD.load(Ordering::Relaxed)
}

pub fn set_move_yaw_offset(rad: f32) {
    let urad = if rad.is_finite() {
        (rad * 1e6).round() as i32
    } else {
        0
    };
    MOVE_YAW_OFFSET_URAD.store(urad, Ordering::Relaxed);
}

pub fn move_yaw_offset() -> f32 {
    MOVE_YAW_OFFSET_URAD.load(Ordering::Relaxed) as f32 * 1e-6
}

/// Where the right VR controller currently points on the floating menu/map screen
/// (`[u, v]` in `0..=1` from top-left), if valid within the last 100 ms.
pub fn map_pointer_uv() -> Option<[f32; 2]> {
    MAP_POINTER_UV
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .filter(|(_, at)| at.elapsed() < std::time::Duration::from_millis(100))
        .map(|(uv, _)| uv)
}

pub fn menu_screen_deg() -> u32 {
    MENU_SCREEN_DEG.load(Ordering::Relaxed)
}

pub fn set_menu_screen_deg(d: u32) {
    MENU_SCREEN_DEG.store(if d == 0 { 0 } else { d.clamp(20, 100) }, Ordering::Relaxed);
}

pub fn scope_3d_mode() -> u32 {
    SCOPE_3D_MODE.load(Ordering::Relaxed)
}

pub fn set_scope_3d_mode(mode: u32) {
    SCOPE_3D_MODE.store(mode.min(2), Ordering::Relaxed);
}

pub fn scope_stab_mode() -> u32 {
    SCOPE_STAB_MODE.load(Ordering::Relaxed)
}

pub fn set_scope_stab_mode(mode: u32) {
    SCOPE_STAB_MODE.store(mode.min(3), Ordering::Relaxed);
}

pub fn scope_pitch_deg() -> f32 {
    SCOPE_PITCH_DEG_X10.load(Ordering::Relaxed) as f32 * 0.1
}

pub fn set_scope_pitch_deg(deg: f32) {
    let v = if deg.is_finite() { (deg.clamp(-6.0, 6.0) * 10.0).round() as i32 } else { 0 };
    SCOPE_PITCH_DEG_X10.store(v.clamp(-60, 60), Ordering::Relaxed);
}

pub fn scope_dof_mode() -> u32 {
    SCOPE_DOF_MODE.load(Ordering::Relaxed)
}

pub fn set_scope_dof_mode(mode: u32) {
    SCOPE_DOF_MODE.store(mode.min(2), Ordering::Relaxed);
}

pub fn scope_detail_mode() -> u32 {
    SCOPE_DETAIL_MODE.load(Ordering::Relaxed)
}

pub fn set_scope_detail_mode(mode: u32) {
    let m = mode.min(2);
    SCOPE_DETAIL_MODE.store(m, Ordering::Relaxed);
    if m == 0 {
        SCOPE_DETAIL_ACTIVE.store(0, Ordering::Relaxed);
    }
}

/// Active live Scope Detail Boost tier (`0` = off, `1` = Balanced (1.5x), `2` = High (2x)),
/// held for ~2 s after un-scoping so rapid LT taps do not thrash GTA VI's texture streamer.
pub fn scope_detail_boost_active() -> u8 {
    SCOPE_DETAIL_ACTIVE.load(Ordering::Relaxed)
}

fn effective_scope_detail_boost(mode: u32, zoomed: bool, now_ms: u64, hold_until_ms: &mut u64) -> u8 {
    let tier = mode.min(2) as u8;
    if tier == 0 {
        *hold_until_ms = 0;
        return 0;
    }
    if zoomed {
        *hold_until_ms = now_ms.saturating_add(2000);
        tier
    } else if now_ms < *hold_until_ms {
        tier
    } else {
        0
    }
}

pub(crate) fn scope_dof_wants_depth() -> bool {
    zoom_fov_deg().is_some() && scope_dof_mode() > 0
}

/// Encodes Scope Focus (DoF) strength (`0..=255` in bits `8..15` of `asw_stale_eye`) while zoomed.
fn scope_dof_packed_bits(mode: u32, zoom_fov: Option<f32>, display_vfov: f32) -> u32 {
    let Some(zf) = zoom_fov.filter(|v| mode > 0 && v.is_finite() && (1.0..40.0).contains(v)) else {
        return 0;
    };
    let gain = scope_zoom_gain_for(zf, display_vfov);
    let mag = (1.0 / gain).clamp(1.0, 25.0);
    // Scale gently with optical magnification so a 15x sniper scope gets deeper focus separation than 3.5x optics.
    let zoom_fac = (0.65 + 0.35 * ((mag - 2.0) / 10.0).clamp(0.0, 1.0)).clamp(0.65, 1.0);
    let base = match mode {
        1 => 0.48, // Subtle (~2.5 px soft focus at 2688x2496)
        _ => 1.00, // High (~5.2 px soft focus at 2688x2496)
    };
    let u = ((base * zoom_fac) * 255.0).round().clamp(1.0, 255.0) as u32;
    u << 8
}

/// Saccade- and blink-resistant rolling median filter for pre-zoom OpenXR eye gaze tangents.
/// Rejects rapid eye flicks / blink transients (`> 2.0 rad/s`) so a momentary eye-tracker spike
/// never throws initial scope entry off target, while preserving steady VOR / gaze fixations.
#[derive(Default)]
struct GazeFixationFilter {
    samples: [(u64, [f32; 2]); 7],
    len: usize,
    head: usize,
    last_raw: Option<(u64, [f32; 2])>,
    last_valid_ms: u64,
}

impl GazeFixationFilter {
    fn reset(&mut self) {
        self.len = 0;
        self.head = 0;
        self.last_raw = None;
        self.last_valid_ms = 0;
    }

    fn observe(&mut self, valid: bool, gaze_tan: [f32; 2], now_ms: u64) {
        if !valid || !gaze_tan[0].is_finite() || !gaze_tan[1].is_finite() {
            if now_ms.saturating_sub(self.last_valid_ms) > 350 {
                self.reset();
            }
            return;
        }
        self.last_valid_ms = now_ms;
        // Reject rapid saccade / blink spikes (> 2.0 rad/s, ~1.3 deg in one 11 ms tick)
        // while keeping normal fixations & smooth VOR tracking (< 0.5 rad/s).
        let is_spike = if let Some((prev_ms, prev)) = self.last_raw {
            let dt_s = (now_ms.saturating_sub(prev_ms) as f32 * 0.001).max(0.004);
            let vel = (gaze_tan[0] - prev[0]).hypot(gaze_tan[1] - prev[1]) / dt_s;
            dt_s < 0.15 && vel > 2.0
        } else {
            false
        };
        self.last_raw = Some((now_ms, gaze_tan));
        if is_spike {
            return;
        }
        self.samples[self.head] = (now_ms, gaze_tan);
        self.head = (self.head + 1) % self.samples.len();
        if self.len < self.samples.len() {
            self.len += 1;
        }
    }

    fn fixation(&self, now_ms: u64, max_age_ms: u64) -> Option<[f32; 2]> {
        if self.len == 0 || now_ms.saturating_sub(self.last_valid_ms) > max_age_ms {
            return None;
        }
        let mut xs = [0.0f32; 7];
        let mut ys = [0.0f32; 7];
        let mut n = 0usize;
        for i in 0..self.len {
            let (ts, [x, y]) = self.samples[i];
            if now_ms.saturating_sub(ts) <= max_age_ms {
                xs[n] = x;
                ys[n] = y;
                n += 1;
            }
        }
        if n == 0 {
            return None;
        }
        xs[..n].sort_by(f32::total_cmp);
        ys[..n].sort_by(f32::total_cmp);
        // Attenuate if eyes are actively sweeping across a wide spread (> ~2.6..6.3 deg)
        // rather than fixated on a target.
        let spread = (xs[n - 1] - xs[0]).max(ys[n - 1] - ys[0]);
        let weight = (1.0 - ((spread - 0.045) / 0.065)).clamp(0.0, 1.0);
        if weight <= 0.0 {
            return None;
        }
        Some([xs[n / 2] * weight, ys[n / 2] * weight])
    }
}

/// Converts head-local OpenXR eye gaze tangent `(tx, ty)` (`+X` right, `+Y` up) and head roll
/// into one-shot `(dyaw, dpitch)` radians to center scope entry on what the player's eyes are looking at.
fn scope_eye_entry_offset(gaze_tan: Option<[f32; 2]>, roll: f32) -> (f32, f32) {
    let Some([tx, ty]) = gaze_tan else {
        return (0.0, 0.0);
    };
    if !tx.is_finite() || !ty.is_finite() || !roll.is_finite() {
        return (0.0, 0.0);
    }
    let (sr, cr) = roll.sin_cos();
    let rx = tx * cr - ty * sr;
    let ry = tx * sr + ty * cr;
    // OpenXR/RAGE yaw > 0 looks left (+Y), so looking right (`rx > 0`) subtracts yaw; pitch > 0 looks up.
    // Clamp to +/-10.3 deg (0.18 rad) so a peripheral glance never throws a 5 deg scope off target.
    let dyaw = (-rx.atan()).clamp(-0.18, 0.18);
    let dpitch = (ry.atan()).clamp(-0.18, 0.18);
    (dyaw, dpitch)
}

/// Returns the atomically latched `(dyaw, dpitch)` radians captured on zoom entry so Frame 1
/// (`vrcam`) and Frame 2+ (`ScopeStabilizer`) agree bit-for-bit with zero 1-frame snap.
pub fn latched_scope_entry_offset() -> (f32, f32) {
    (
        LATCHED_EYE_ENTRY_URAD[0].load(Ordering::Relaxed) as f32 * 1e-6,
        LATCHED_EYE_ENTRY_URAD[1].load(Ordering::Relaxed) as f32 * 1e-6,
    )
}

/// True when right-stick / mouse vertical pitch should be unlocked in First Person so the player
/// can pan elevation coarsely while zoomed in `Matched (1:1)` or `Locked (Bipod)` stabilization.
pub fn scope_stick_pitch_unlocked() -> bool {
    zoom_fov_deg().is_some() && matches!(scope_stab_mode(), 0 | 2)
}

/// Publishes the live zoomed weapon-scope / sight / binocular vertical FOV in degrees (`0.0` when not zoomed).
pub fn set_zoom_fov_deg(deg: f32) {
    let encoded = if deg.is_finite() && (1.0..40.0).contains(&deg) {
        (deg * 100.0).round() as u32
    } else {
        0
    };
    let prev = ZOOM_FOV_DEG_X100.swap(encoded, Ordering::Relaxed);
    if (prev == 0) != (encoded == 0) {
        if encoded > 0 {
            let ey = LIVE_EYE_ENTRY_URAD[0].load(Ordering::Relaxed);
            let ep = LIVE_EYE_ENTRY_URAD[1].load(Ordering::Relaxed);
            LATCHED_EYE_ENTRY_URAD[0].store(ey, Ordering::Relaxed);
            LATCHED_EYE_ENTRY_URAD[1].store(ep, Ordering::Relaxed);
            vr_log(&format!(
                "vr: scope/binocular zoom active (fov={:.1} deg, scope_3d={}, scope_stab={})",
                encoded as f32 * 0.01,
                scope_3d_mode(),
                scope_stab_mode()
            ));
        } else {
            LATCHED_EYE_ENTRY_URAD[0].store(0, Ordering::Relaxed);
            LATCHED_EYE_ENTRY_URAD[1].store(0, Ordering::Relaxed);
            vr_log("vr: scope/binocular zoom ended");
        }
    }
}

/// Live zoomed gameplay optic vertical FOV in degrees (`None` when not looking through a `< 30 deg` optic).
pub fn zoom_fov_deg() -> Option<f32> {
    let v = ZOOM_FOV_DEG_X100.load(Ordering::Relaxed);
    (v > 0).then(|| v as f32 * 0.01)
}

/// Display vertical FOV (degrees) used for full-headset zoomed optics.
fn zoom_display_vfov_deg(cam_fov: f32) -> f32 {
    if cam_fov.is_finite() && cam_fov >= 55.0 { cam_fov } else { 70.0 }
}

/// Inverse optical magnification `1 / M = tan(zoom_fov / 2) / tan(display_vfov / 2)` while zoomed.
fn scope_zoom_gain_for(zoom_fov: f32, display_vfov: f32) -> f32 {
    let num = (zoom_fov.clamp(1.0, 39.99) * 0.5).to_radians().tan();
    let den = (display_vfov.clamp(40.0, 120.0) * 0.5).to_radians().tan();
    if den > 1e-4 { (num / den).clamp(0.02, 1.0) } else { 1.0 }
}

/// Stateful per-tick head-rotation stabilizer for zoomed binoculars and weapon scopes (`< 30 deg`).
///
/// Integrates incremental filtered deltas so variable sniper zoom (e.g. `20 deg -> 8 deg`) and
/// live mode switches never jump the crosshair.
#[derive(Default)]
struct ScopeStabilizer {
    active: bool,
    mode: u32,
    recenter_gen: u32,
    pitch_offset_rad: f32,
    entry_eye: (f32, f32),
    ois_hold: (f32, f32),
    filt: (f32, f32),
    out: (f32, f32),
}

impl ScopeStabilizer {
    /// Returns `(yaw, pitch, stabilized_active, entered_this_tick, exited_this_tick)`.
    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        zoom_fov: Option<f32>,
        display_vfov: f32,
        mode: u32,
        pitch_offset_deg: f32,
        eye_entry: (f32, f32),
        dt_s: f32,
        raw_yaw: f32,
        raw_pitch: f32,
        recenter_gen: u32,
        valid: bool,
    ) -> (f32, f32, bool, bool, bool) {
        let pitch_off = if pitch_offset_deg.is_finite() {
            pitch_offset_deg.clamp(-6.0, 6.0).to_radians()
        } else {
            0.0
        };
        let Some(zf) = zoom_fov.filter(|v| valid && v.is_finite() && (1.0..40.0).contains(v)) else {
            let exited = self.active;
            self.active = false;
            self.entry_eye = (0.0, 0.0);
            return (raw_yaw, raw_pitch, false, false, exited);
        };
        let dt = dt_s.clamp(0.002, 0.1);
        if !self.active || self.recenter_gen != recenter_gen {
            let fresh_entry = !self.active;
            self.active = true;
            self.mode = mode;
            self.recenter_gen = recenter_gen;
            self.pitch_offset_rad = pitch_off;
            self.entry_eye = if fresh_entry { eye_entry } else { (0.0, 0.0) };
            self.ois_hold = (raw_yaw, raw_pitch);
            self.filt = (raw_yaw, raw_pitch);
            self.out = (
                wrap_pi(raw_yaw + self.entry_eye.0),
                (raw_pitch + self.entry_eye.1 + pitch_off).clamp(-1.45, 1.45),
            );
            return (self.out.0, self.out.1, mode < 3, fresh_entry, false);
        }
        if mode >= 3 {
            // Stabilization Off: raw 1:1 head tracking + one-shot eye-entry snap + pitch trim.
            self.mode = mode;
            self.pitch_offset_rad = pitch_off;
            self.out = (
                wrap_pi(raw_yaw + self.entry_eye.0),
                (raw_pitch + self.entry_eye.1 + pitch_off).clamp(-1.45, 1.45),
            );
            return (self.out.0, self.out.1, false, false, false);
        }
        if (pitch_off - self.pitch_offset_rad).abs() > 1e-6 {
            self.out.1 = (self.out.1 + (pitch_off - self.pitch_offset_rad)).clamp(-1.45, 1.45);
            self.pitch_offset_rad = pitch_off;
        }
        if self.mode != mode {
            // Live mode change while zoomed: keep current crosshair position and re-anchor filters.
            self.mode = mode;
            self.ois_hold = (raw_yaw, raw_pitch);
            self.filt = (raw_yaw, raw_pitch);
            return (self.out.0, self.out.1, true, false, false);
        }
        if mode == 2 {
            // Locked (Bipod): freeze head rotation into scope; right stick / mouse drives aim.
            self.ois_hold = (raw_yaw, raw_pitch);
            self.filt = (raw_yaw, raw_pitch);
            return (self.out.0, self.out.1, true, false, false);
        }

        let gain = scope_zoom_gain_for(zf, display_vfov);
        let mag = (1.0 / gain).clamp(1.0, 25.0);

        // 1. Hold-and-drag angular deadzone cone: eliminates sub-degree heartbeat / breathing pulse.
        let dead_rad = if mode == 1 {
            // OIS fluid-head: compact tremor cone with soft quadratic breakaway (no sudden snap).
            (0.08 + 0.012 * (mag - 1.0)).clamp(0.08, 0.25).to_radians()
        } else {
            // Matched (1:1 retinal): light 0.15 deg tremor cone for rock-solid reticle without drag.
            0.15_f32.to_radians()
        };
        let err_y = wrap_pi(raw_yaw - self.ois_hold.0);
        let err_p = raw_pitch - self.ois_hold.1;
        let dist = err_y.hypot(err_p);
        if dist > dead_rad {
            let excess = dist - dead_rad;
            let pull = if mode == 1 {
                let soft = (dead_rad * 1.5).max(1e-4);
                let t = (excess / soft).clamp(0.0, 1.0);
                excess * (0.25 + 0.75 * t)
            } else {
                excess
            };
            let s = pull / dist;
            self.ois_hold.0 = wrap_pi(self.ois_hold.0 + err_y * s);
            self.ois_hold.1 = (self.ois_hold.1 + err_p * s).clamp(-1.45, 1.45);
        }

        // 2. Velocity-adaptive One-Euro filter: heavy smoothing at rest, fluid ramp on pans.
        let prev_filt = self.filt;
        let dy = wrap_pi(self.ois_hold.0 - prev_filt.0);
        let dp = self.ois_hold.1 - prev_filt.1;
        let ang_vel = dy.hypot(dp) / dt;
        let (min_cutoff, beta, min_alpha) = if mode == 1 {
            ((0.55 / mag.sqrt()).clamp(0.18, 0.55), 2.5, 0.012)
        } else {
            (0.9, 25.0, 0.03)
        };
        let tau = 1.0 / (std::f32::consts::TAU * (min_cutoff + beta * ang_vel));
        let alpha = (dt / (dt + tau)).clamp(min_alpha, 1.0);
        self.filt.0 = wrap_pi(prev_filt.0 + dy * alpha);
        self.filt.1 = (prev_filt.1 + dp * alpha).clamp(-1.45, 1.45);

        // 3. Apply incremental step so variable sniper zoom never jumps:
        //    - Matched (0): 1/M retinal gain
        //    - OIS (1): fluid-head damping (~0.25x for calm fine adjustments -> ~0.85x on wider pans)
        let step_y = wrap_pi(self.filt.0 - prev_filt.0);
        let step_p = self.filt.1 - prev_filt.1;
        let step_scale = if mode == 0 {
            gain
        } else {
            let filt_vel = step_y.hypot(step_p) / dt;
            let u = ((filt_vel - 0.06) / (0.45 - 0.06)).clamp(0.0, 1.0);
            let smooth = u * u * (3.0 - 2.0 * u);
            let g_slow = (0.22 + 0.13 / mag.sqrt()).clamp(0.22, 0.35);
            g_slow + (0.85 - g_slow) * smooth
        };
        self.out.0 = wrap_pi(self.out.0 + step_y * step_scale);
        self.out.1 = (self.out.1 + step_p * step_scale).clamp(-1.45, 1.45);
        (self.out.0, self.out.1, true, false, false)
    }
}

/// Stereo IPD multiplier during zoomed weapon scopes & binoculars:
/// - `0` (`Matched 3D`): `tan(zoom_fov / 2) / tan(display_vfov / 2) = 1 / M`, matching retinal disparity 1:1.
/// - `1` (`2D Flat`): `0.0` (monocular centered scope).
/// - `2` (`Unscaled`): `1.0` (original unscaled IPD).
fn zoom_ipd_scale_for(mode: u32, zoom_fov: Option<f32>, display_vfov: f32) -> f32 {
    let Some(zf) = zoom_fov.filter(|v| v.is_finite() && (1.0..40.0).contains(v)) else {
        return 1.0;
    };
    match mode {
        0 => scope_zoom_gain_for(zf, display_vfov),
        1 => 0.0,
        _ => 1.0,
    }
}

/// Effective geometric stereo baseline (metres) including `world_scale` and live scope/binocular scaling.
/// Shared by `aer_next_eye_shift`, `dual::record` (Native Stereo), and `vr_worker_thread` (`baseline`).
pub(crate) fn effective_ipd_m() -> f32 {
    let base = (IPD_MM_X10.load(Ordering::Relaxed) as f32 * 0.0001) * world_scale();
    if base <= 1e-5 {
        return 0.0;
    }
    let scale = zoom_ipd_scale_for(scope_3d_mode(), zoom_fov_deg(), zoom_display_vfov_deg(cam_fov_deg()));
    base * scale
}

/// Per-eye horizontal camera shifts `[left_m, right_m]` preserving total separation `right - left = ipd_m`,
/// shifted smoothly toward `0.0` for the chosen `Aiming Eye` while ADS / looking down sights in first person.
fn eye_shifts_for(ipd_m: f32, aim_bias: f32) -> [f32; 2] {
    let b = aim_bias.clamp(-0.5, 0.5);
    [(-0.5 - b) * ipd_m, (0.5 - b) * ipd_m]
}

pub(crate) fn effective_eye_shifts_m() -> [f32; 2] {
    let ipd_m = effective_ipd_m();
    if ipd_m <= 1e-5 {
        return [0.0, 0.0];
    }
    let bias = AIM_EYE_BIAS_1E4.load(Ordering::Relaxed) as f32 * 1e-4;
    eye_shifts_for(ipd_m, bias)
}

pub fn hand_markers() -> bool {
    HAND_MARKERS.load(Ordering::Relaxed)
}

pub fn set_hand_markers(on: bool) {
    HAND_MARKERS.store(on, Ordering::Relaxed);
}

/// IEEE half from `f32` (round to nearest, no NaN payloads), for packed root constants.
fn f16_bits(v: f32) -> u32 {
    let b = v.to_bits();
    let sign = (b >> 16) & 0x8000;
    let exp = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let mant = b & 0x7f_ffff;
    if !v.is_finite() {
        return sign | 0x7c00;
    }
    if exp <= 0 {
        if exp < -10 {
            return sign;
        }
        let m = (mant | 0x80_0000) >> (1 - exp);
        return sign | ((m + 0x1000) >> 13);
    }
    if exp >= 31 {
        return sign | 0x7bff;
    }
    let r = (sign | ((exp as u32) << 10) | (mant >> 13)) + ((mant >> 12) & 1);
    r.min(sign | 0x7bff)
}

fn pack_f16x2(a: f32, b: f32) -> u32 {
    f16_bits(a) | (f16_bits(b) << 16)
}

pub fn rt_per_eye() -> bool {
    RT_PER_EYE.load(Ordering::Relaxed)
}

pub fn set_rt_per_eye(on: bool) {
    RT_PER_EYE.store(on, Ordering::Relaxed);
}

pub fn asym_aer() -> bool {
    ASYM_AER.load(Ordering::Relaxed)
}

pub fn set_asym_aer(on: bool) {
    ASYM_AER.store(on, Ordering::Relaxed);
}

/// True when Asymmetric AER is actively running in Alternate AER head-tracked gameplay: each eye's
/// off-axis frustum is the headset's own (`asym_aer_shear`), for zero extra VRAM.
pub fn asym_aer_cant_active() -> bool {
    asym_aer()
        && stereo_mode() == ALTERNATE_AER
        && display_mode() == 0
        && (!in_cutscene() || life_size_cutscene())
        && zoom_fov_deg().is_none()
        && xr_eye_fovs().is_some()
}

/// Computes the native `grcViewport` off-axis asymmetric shear `(shift_x, shift_y)` for `eye`
/// (`0` = Left, `1` = Right) at the current render `(aspect, vfov_deg)`, keeping both eyes strictly
/// parallel (`0 deg` cant, `z_L == z_R` everywhere) so shadow cascades and clustered lights match.
pub fn asym_aer_shear(eye: usize, aspect: f32, vfov_deg: f32) -> (f32, f32) {
    if !asym_aer_cant_active() || eye > 1 || !aspect.is_finite() || aspect < 0.25 || !vfov_deg.is_finite() || vfov_deg < 30.0 {
        return (0.0, 0.0);
    }
    let Some(fovs) = xr_eye_fovs() else { return (0.0, 0.0) };
    let [l, r, u, d] = fovs[eye];
    let tan_v = (vfov_deg.to_radians() * 0.5).tan().max(1e-4);
    let tan_h = (aspect * tan_v).max(1e-4);
    let sx = (0.5 * (r.tan() + l.tan()) / tan_h).clamp(-0.6, 0.6);
    let sy = (0.5 * (u.tan() + d.tan()) / tan_v).clamp(-0.6, 0.6);
    if sx.is_finite() && sy.is_finite() { (sx, sy) } else { (0.0, 0.0) }
}

/// Exact minimum vertical FOV (degrees) needed to cover 100% of the headset's parallel off-axis
/// asymmetric eye frustum at the current render aspect ratio (`w / h`). Returns `None` if unavailable.
fn asym_aer_needed_vfov_deg(aspect: f32) -> Option<f32> {
    let fovs = xr_eye_fovs()?;
    if !aspect.is_finite() || aspect < 0.25 {
        return None;
    }
    let mut need_tan_v = 0.0f32;
    for [l, r, u, d] in fovs {
        let half_tan_h = (0.5 * (r.tan() - l.tan())).abs().clamp(0.1, 3.0);
        let half_tan_v = (0.5 * (u.tan() - d.tan())).abs().clamp(0.1, 3.0);
        need_tan_v = need_tan_v.max(half_tan_v).max(half_tan_h / aspect);
    }
    Some((2.0 * need_tan_v.atan()).to_degrees().clamp(60.0, 115.0))
}

pub fn rt_history_fix() -> u32 {
    RT_HISTORY_FIX.load(Ordering::Relaxed)
}

pub fn set_rt_history_fix(m: u32) {
    RT_HISTORY_FIX.store(m.min(2), Ordering::Relaxed);
}

pub fn rt_refl_history() -> u32 {
    RT_REFL_HISTORY.load(Ordering::Relaxed)
}

pub fn set_rt_refl_history(frames: u32) {
    RT_REFL_HISTORY.store(frames.min(16), Ordering::Relaxed);
}

pub(crate) fn display_period() -> Option<std::time::Duration> {
    let ns = DISPLAY_PERIOD_NS.load(Ordering::Relaxed);
    (ns >= 5_000_000 && ns <= 25_000_000).then(|| std::time::Duration::from_nanos(ns))
}

/// Marks one headset frame begun (the worker, after each `xrWaitFrame`).
fn note_headset_frame(now: std::time::Instant) {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if let Some(prev) = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace(now) {
        let dt = now.duration_since(prev).as_nanos() as u64;
        if (3_000_000..=60_000_000).contains(&dt) {
            let ema = WAIT_INTERVAL_NS.load(Ordering::Relaxed);
            let next = if ema == 0 { dt } else { (ema * 7 + dt) / 8 };
            WAIT_INTERVAL_NS.store(next, Ordering::Relaxed);
        }
    }
    WAIT_LAST_MS.store(elapsed_ms(), Ordering::Relaxed);
    let (lock, cv) = &WAIT_SEQ;
    let mut seq = lock.lock().unwrap_or_else(|e| e.into_inner());
    *seq += 1;
    *LAST_HEADSET_FRAME.lock().unwrap_or_else(|e| e.into_inner()) = Some((*seq, now));
    drop(seq);
    cv.notify_all();
}

static LAST_HEADSET_FRAME: Mutex<Option<(u64, std::time::Instant)>> = Mutex::new(None);

/// The last headset frame (its number and when `xrWaitFrame` returned) and the measured interval,
/// while the worker is live. Lets the title's frame-generation pacer put one picture in each
/// headset frame, half a refresh before the worker picks it up.
pub(crate) fn last_headset_frame() -> Option<(u64, std::time::Instant, std::time::Duration)> {
    if !active() || elapsed_ms().saturating_sub(WAIT_LAST_MS.load(Ordering::Relaxed)) > 250 {
        return None;
    }
    let interval = WAIT_INTERVAL_NS.load(Ordering::Relaxed);
    if !(3_000_000..=60_000_000).contains(&interval) {
        return None;
    }
    LAST_HEADSET_FRAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .map(|(seq, at)| (seq, at, std::time::Duration::from_nanos(interval)))
}

/// Headset-synced FPS lock (no pre-AFW frame generation): how many headset frames each title
/// frame takes (`N` normally; `N / 2` under a runtime spacewarp that halves `xrWaitFrame`), if
/// the worker is live. `None` = fall back to the timer.
pub(crate) fn fps_lock_headset_frames() -> Option<u64> {
    if native_stereo() { return None; }
    let div = match (fps_lock_period(), display_period()) {
        (Some(lock), Some(p)) if !p.is_zero() => (lock.as_nanos() as f64 / p.as_nanos() as f64).round(),
        _ => return None,
    };
    if !active() || elapsed_ms().saturating_sub(WAIT_LAST_MS.load(Ordering::Relaxed)) > 250 {
        return None;
    }
    let period = DISPLAY_PERIOD_NS.load(Ordering::Relaxed) as f64;
    let interval = WAIT_INTERVAL_NS.load(Ordering::Relaxed) as f64;
    if period <= 0.0 || interval <= 0.0 {
        return None;
    }
    // Optical FG uses a monotonic lower bound. A slow worker does not
    // change the requested multiplier or the physical refresh period.
    if alternate_selected() && !screen_view() {
        return Some(framegen::alternate_output() as u64);
    }
    if pd_fg_selected() && framegen::backend() != 0 && !screen_view() {
        return Some(framegen::multiplier() as u64);
    }
    Some(((div * period / interval).round() as u64).max(1))
}

/// Waits until `frames` more headset frames have begun since `from` (a `headset_frame_seq`
/// value), at most `timeout`. Returns the sequence number reached.
pub(crate) fn wait_headset_frames(from: u64, frames: u64, timeout: std::time::Duration) -> u64 {
    let (lock, cv) = &WAIT_SEQ;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let target = from + frames;
    let (guard, _) = cv
        .wait_timeout_while(guard, timeout, |seq| *seq < target)
        .unwrap_or_else(|e| e.into_inner());
    *guard
}

pub(crate) fn headset_frame_seq() -> u64 {
    *WAIT_SEQ.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// One real game frame spans two, three or four refresh intervals.
pub(crate) fn fps_lock_period() -> Option<std::time::Duration> {
    // On permanent loss of the selected optical provider, let the two real
    // eyes run normally. Do not persist a transient runtime failure to the INI.
    if !active() {
        return None;
    }
    if alternate_selected() && screen_view() {
        // Only pace at half refresh once the native generator starts.
        // An unavailable optical provider does not own the flat route.
        return if ofxr_allow_dlssfg() && crate::dlssfg::generated_each() == 1 {
            display_period().map(|p| p * 2)
        } else {
            None
        };
    }
    if framegen::unavailable() {
        return None;
    }
    if alternate_selected() {
        let n=framegen::alternate_output();
        return display_period().map(|p| if native_stereo() {native_period(p,n.max(1))} else {p*n});
    }
    let div = match presentation_lock_mode() {
        // Only OFA exposes a fourth interval.
        1 => 2,
        2 => 3,
        3 => 4,
        _ => return None,
    };
    display_period().map(|p| p * div)
}

fn lock_label() -> &'static str {
    if alternate_selected() {
        if screen_view() {
            return if fps_lock_period().is_some() { "1/2" } else { "off" };
        }
        if framegen::unavailable() { return "off"; }
        if native_stereo() {return match native_rate(){1=>"2/1",2=>"1/1",3=>"2/3",_=>"1/2"};}
        if framegen::alternate_output() == 1 { return "1/1"; }
    }
    match fps_lock_mode() {
        1 => "1/2",
        2 => "1/3",
        3 => "1/4",
        _ => "off",
    }
}

/// Reads `console_profile` from `vr_settings.ini` at boot before the title starts
/// (`0 = Xbox Series X`, `1 = Xbox Series S`, `2 = PS5 Pro (VR-Tuned)`).
pub fn saved_console_profile() -> u32 {
    let Ok(text) = std::fs::read_to_string(vr_settings_path()) else {
        return 0;
    };
    for raw in text.lines() {
        let line = raw.trim();
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "console_profile" {
                let val = v.trim().to_ascii_lowercase();
                return match val.as_str() {
                    "1" | "series-s" | "seriess" | "s" | "true" => 1,
                    "2" | "ps5-pro" | "ps5pro" | "ps5" | "pro" => 2,
                    _ => 0,
                };
            }
        }
    }
    0
}

/// Reads `console_profile` from `vr_settings.ini` at boot before the title starts.
pub fn saved_console_is_series_s() -> bool {
    saved_console_profile() == 1
}

/// Latest packed VR controller rumble amplitudes from `larp-hle` (`(left_u16 << 16) | right_u16`).
static VR_RUMBLE_LEVELS: AtomicU64 = AtomicU64::new(0);
/// Timestamp (`elapsed_ms()`) of the last rumble update so haptics auto-stop on pause/stall.
static VR_RUMBLE_LAST_MS: AtomicU64 = AtomicU64::new(0);
/// `elapsed_ms()` deadline while a VR hand-swing gesture holds the melee (`B`) button.
static SWING_MELEE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// True while a recent VR hand swing (slap / punch) is pulsing the melee button.
pub fn swing_melee_active() -> bool {
    active() && SWING_MELEE_UNTIL_MS.load(Ordering::Relaxed) > elapsed_ms()
}

/// A button of the title that a hand presses by what it does in the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presses {
    /// Hits, breaks a door open, puts somebody down.
    X,
    /// Searches or lifts somebody who lies there.
    Y,
    /// The right trigger: takes hold of somebody, throws who is on the shoulder.
    Trigger,
    /// RB: a bite of the food in the hand.
    Eats,
    /// The click of the left stick: a hand on the middle of the steering wheel.
    Horn,
    /// A: both fists before the face in a fight, and a grip that takes something out of a list.
    Blocks,
    /// LB: a page back.
    Leafs,
    /// The direction pad's left: a hand on a radio.
    Left,
}
static PRESSED_UNTIL_MS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
/// Holds it for so long from now, whatever was said before; 0 lets go of it.
pub fn press(which: Presses, ms: u64) {
    PRESSED_UNTIL_MS[which as usize].store(if ms == 0 { 0 } else { elapsed_ms() + ms }, Ordering::Relaxed);
}
pub fn pressed(which: Presses) -> bool {
    active() && PRESSED_UNTIL_MS[which as usize].load(Ordering::Relaxed) > elapsed_ms()
}

static LAB_BITS: AtomicU32 = AtomicU32::new(0);
/// Things to switch off one by one while looking for what is wrong. Always 0 but in a lab build.
pub fn lab_bits() -> u32 {
    if cfg!(feature = "lab") { LAB_BITS.load(Ordering::Relaxed) } else { 0 }
}
pub fn set_lab_bits(bits: u32) {
    LAB_BITS.store(bits, Ordering::Relaxed);
}

static HAND_AIMS: AtomicU64 = AtomicU64::new(0);
/// What is in the right hand has no barrel, like a knife or a bottle: it goes to where the controller
/// points. Forgotten soon when it is not said again.
pub fn set_hand_aims(yes: bool) {
    HAND_AIMS.store(if yes { elapsed_ms() + 200 } else { 0 }, Ordering::Relaxed);
}
fn hand_aims() -> bool {
    HAND_AIMS.load(Ordering::Relaxed) > elapsed_ms()
}

static WATERLINE: AtomicU64 = AtomicU64::new(0);
/// The eyes are where the water begins. Its surface is a few centimetres away there, runs through the near
/// plane, and the picture has both worlds in it: moved along by its depth it falls to pieces. So it is only
/// turned. Forgotten soon when it is not said again.
pub fn set_waterline(yes: bool) {
    if yes { WATERLINE.store(elapsed_ms() + 300, Ordering::Relaxed); }
}
fn waterline() -> bool {
    WATERLINE.load(Ordering::Relaxed) > elapsed_ms()
}
/// Where a controller points (0 left, 1 right), along the right, ahead and up of the title's camera.
pub fn hand_points(hand: usize) -> Option<[f32; 3]> {
    let cs = controller_state();
    let grip = |k: usize| cs.grips[k].map(|p| q_norm(p.orientation));
    let aim = if hand == 1 {
        cs.right_aim_valid.then(|| q_norm(cs.right_aim_quat))?
    } else {
        // The left one is the right one in a mirror.
        let on = cs.right_aim_valid.then(|| q_norm(cs.right_aim_quat)).zip(grip(1)).map(|(aim, grip)| q_mul(q_conj(grip), aim));
        let on = on.map_or(XrQuaternionf { x: -0.5, y: 0.0, z: 0.0, w: 0.866 }, |q| XrQuaternionf { x: q.x, y: -q.y, z: -q.z, w: q.w });
        q_mul(grip(0)?, on)
    };
    let [x, y, z, w] = camera_level()?;
    let v = q_rotate(q_conj(XrQuaternionf { x, y, z, w }), q_rotate(aim, [0.0, 0.0, -1.0]));
    Some([v[0], -v[2], v[1]]).filter(|v| v.iter().all(|x| x.is_finite()))
}

static MELEE_IN_HAND: AtomicU64 = AtomicU64::new(0);
/// A blade or a club is in the right hand. Forgotten soon when it is not said again.
pub fn set_melee_in_hand(yes: bool) {
    MELEE_IN_HAND.store(if yes { elapsed_ms() + 200 } else { 0 }, Ordering::Relaxed);
}
/// Whether a swing of the right hand with its trigger held strikes with what it holds.
pub fn melee_in_hand() -> bool {
    active() && motion_controls() && larp_arms() && !in_vehicle() && MELEE_IN_HAND.load(Ordering::Relaxed) > elapsed_ms()
}

static SCOPE_OPEN: AtomicBool = AtomicBool::new(false);
/// The player looks through a scope: it shows every millimetre the hands are led too far.
pub fn set_scope_open(yes: bool) {
    SCOPE_OPEN.store(yes, Ordering::Relaxed);
}

static HANDS_FULL: AtomicBool = AtomicBool::new(false);
/// The title has put something into a hand that is no weapon: no fists with it.
pub fn set_hands_full(yes: bool) {
    HANDS_FULL.store(yes, Ordering::Relaxed);
}

static NO_CROSSHAIR: AtomicBool = AtomicBool::new(false);
/// What is in the hand is aimed by swinging it, as a fishing rod is.
pub fn set_no_crosshair(yes: bool) {
    NO_CROSSHAIR.store(yes, Ordering::Relaxed);
}

/// True when the player is on foot in VR, unarmed (no held weapon/prop attached to hands),
/// with motion controls + tracked hands active and no overlay open. In this state, squeezing
/// LT/RT curls the left/right hand into a fist and arms fist-swing melee instead of firing/aiming.
pub fn unarmed_fist_mode() -> bool {
    active()
        && motion_controls()
        && larp_arms()
        && !in_vehicle()
        && !crate::overlay::menu_shown()
        && camera_hook_recently_live()
        && attachment_axis().is_none()
        && !HANDS_FULL.load(Ordering::Relaxed)
}

/// Per-hand fist-curl levels `[left, right]` in `[0.0..=1.0]` driven by LT/RT when unarmed.
pub fn unarmed_fist_levels() -> [f32; 2] {
    if !unarmed_fist_mode() {
        return [0.0, 0.0];
    }
    let cs = controller_state();
    if !cs.active {
        return [0.0, 0.0];
    }
    let norm = |v: f32| if v <= 0.08 { 0.0 } else { ((v - 0.08) / 0.92).clamp(0.0, 1.0) };
    [norm(cs.left_trigger), norm(cs.right_trigger)]
}

/// Velocity-based VR hand-swing detector (head-relative so room-scale walking never misfires).
struct SwingMelee {
    prev_rel: [Option<[f32; 3]>; 2],
    prev_ms: u64,
    cooldown_until_ms: u64,
    haptic_until_ms: [u64; 2],
}

impl SwingMelee {
    const SPEED_THRESHOLD_MPS: f32 = 1.75;
    const PULSE_MS: u64 = 45;
    const COOLDOWN_MS: u64 = 380;
    const HAPTIC_MS: u64 = 75;

    fn new() -> Self {
        Self {
            prev_rel: [None, None],
            prev_ms: 0,
            cooldown_until_ms: 0,
            haptic_until_ms: [0, 0],
        }
    }

    /// Updates hand-relative velocity and returns `Some(hand_idx)` when an armed fist triggers.
    fn update(&mut self, now_ms: u64, armed: [bool; 2], head_pos: [f32; 3], hands: [Option<[f32; 3]>; 2]) -> Option<usize> {
        let dt_ms = now_ms.saturating_sub(self.prev_ms);
        self.prev_ms = now_ms;
        let valid_dt = (4..=60).contains(&dt_ms);
        let dt = dt_ms as f32 * 0.001;
        let mut best: Option<(usize, f32)> = None;

        for (h, hand) in hands.into_iter().enumerate() {
            let Some(pos) = hand else {
                self.prev_rel[h] = None;
                continue;
            };
            let rel = [pos[0] - head_pos[0], pos[1] - head_pos[1], pos[2] - head_pos[2]];
            if let Some(prev) = self.prev_rel[h] {
                if armed[h] && valid_dt && now_ms >= self.cooldown_until_ms {
                    let dx = rel[0] - prev[0];
                    let dy = rel[1] - prev[1];
                    let dz = rel[2] - prev[2];
                    let speed = (dx * dx + dy * dy + dz * dz).sqrt() / dt;
                    // Reject OpenXR tracking teleports (> 15 m/s) while catching real punches.
                    if (Self::SPEED_THRESHOLD_MPS..=15.0).contains(&speed)
                        && best.is_none_or(|(_, s)| speed > s)
                    {
                        best = Some((h, speed));
                    }
                }
            }
            self.prev_rel[h] = Some(rel);
        }

        if let Some((hand, _)) = best {
            self.cooldown_until_ms = now_ms + Self::COOLDOWN_MS;
            self.haptic_until_ms[hand] = now_ms + Self::HAPTIC_MS;
            Some(hand)
        } else {
            None
        }
    }

    fn haptic_boost(&self, now_ms: u64) -> (f32, f32) {
        (
            if now_ms < self.haptic_until_ms[0] { 0.55 } else { 0.0 },
            if now_ms < self.haptic_until_ms[1] { 0.55 } else { 0.0 },
        )
    }
}

/// Called from `gameinput::set_rumble` with the title's 4 rumble motors (`[0.0..=1.0]`):
/// `low` (heavy/bass), `high` (crisp/recoil), `left_trigger`, `right_trigger`.
pub fn set_vr_rumble(low: f32, high: f32, left_trigger: f32, right_trigger: f32) {
    let left = low.max(high * 0.65).max(left_trigger * 0.90).clamp(0.0, 1.0);
    let right = high.max(low * 0.65).max(right_trigger * 0.90).clamp(0.0, 1.0);
    let l = (left * f32::from(u16::MAX)) as u64;
    let r = (right * f32::from(u16::MAX)) as u64;
    VR_RUMBLE_LEVELS.store((l << 16) | r, Ordering::Relaxed);
    VR_RUMBLE_LAST_MS.store(elapsed_ms(), Ordering::Relaxed);
}

/// One short pulse in a hand (0 left, 1 right) besides the title's own: until when, and how strong.
static PULSE: [(AtomicU64, AtomicU32); 2] = [const { (AtomicU64::new(0), AtomicU32::new(0)) }; 2];
pub fn pulse(hand: usize, strength: f32, ms: u64) {
    let (until, amp) = &PULSE[hand.min(1)];
    amp.store(strength.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    until.store(elapsed_ms() + ms, Ordering::Release);
}
fn pulsing(hand: usize) -> f32 {
    let (until, amp) = &PULSE[hand];
    if elapsed_ms() < until.load(Ordering::Acquire) { f32::from_bits(amp.load(Ordering::Relaxed)) } else { 0.0 }
}

static VR_CONTROLLER: Mutex<VrControllerState> = Mutex::new(VrControllerState {
    active: false,
    left_x: 0.0,
    left_y: 0.0,
    right_x: 0.0,
    right_y: 0.0,
    left_trigger: 0.0,
    right_trigger: 0.0,
    left_grip: false,
    right_grip: false,
    squeeze: [0.0; 2],
    touch: [VrTouch { trigger: None, thumb: None }; 2],
    a: false,
    b: false,
    a_touch: false,
    b_touch: false,
    x: false,
    y: false,
    left_stick_click: false,
    right_stick_click: false,
    right_thumbrest: false,
    menu: false,
    view: false,
    left_bumper: false,
    right_bumper: false,
    dpad_up: false,
    dpad_down: false,
    dpad_left: false,
    dpad_right: false,
    left_pos: XrVector3f { x: 0.0, y: 0.0, z: 0.0 },
    grips:[None;2],
    left_pos_valid: false,
    right_pos: XrVector3f { x: 0.0, y: 0.0, z: 0.0 },
    right_pos_valid: false,
    right_aim_quat: XrQuaternionf::IDENTITY,
    right_aim_valid: false,
    eye_gaze_tan: [0.0, 0.0],
    eye_gaze_valid: false,
});

pub fn controller_state() -> VrControllerState {
    if !active() {
        return VrControllerState::default();
    }
    *VR_CONTROLLER.lock().unwrap_or_else(|e| e.into_inner())
}

/// The controllers for what the hands do in the world: with the settings menu open nothing is
/// pressed, only the hands move.
pub fn playing_state() -> VrControllerState {
    let cs = controller_state();
    if !menu_open() {
        return cs;
    }
    VrControllerState {
        active: cs.active,
        grips: cs.grips,
        left_pos: cs.left_pos,
        left_pos_valid: cs.left_pos_valid,
        right_pos: cs.right_pos,
        right_pos_valid: cs.right_pos_valid,
        right_aim_quat: cs.right_aim_quat,
        right_aim_valid: cs.right_aim_valid,
        ..VrControllerState::default()
    }
}

static FRAMES_SUBMITTED: AtomicU64 = AtomicU64::new(0);

fn parse_bool_env(name: &str, default: bool) -> bool {
    match std::env::var(name) {
        Ok(v) => match v.trim().to_ascii_lowercase().as_str() {
            "1" | "on" | "true" | "yes" => true,
            "0" | "off" | "false" | "no" => false,
            _ => default,
        },
        Err(_) => default,
    }
}

fn parse_f32_env(name: &str, default: f32, lo: f32, hi: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(lo, hi))
        .unwrap_or(default)
}

/// Initializes VR configuration from `LARP_VR*` environment variables (idempotent).
pub fn active() -> bool {
    *ENABLED.get_or_init(|| {
        let on = parse_bool_env("LARP_VR", false);
        if on {
            let ipd = parse_f32_env("LARP_VR_IPD", 63.0, 0.0, 100.0);
            let scale = parse_f32_env("LARP_VR_WORLD_SCALE", 1.0, 0.25, 3.0);
            let cap = parse_f32_env("LARP_VR_CAP", 128.0, 16.0, 256.0);
            let sharp = parse_f32_env("LARP_VR_SHARP", 0.3, 0.0, 1.0);
            let gamma = parse_f32_env("LARP_VR_GAMMA", 1.0, 1.0, 2.5);
            let fade = parse_f32_env("LARP_VR_EDGE_FADE", 3.0, 0.0, 15.0);
            let dead = parse_f32_env("LARP_VR_HEAD_DEAD", 0.0, 0.0, 3.0);
            let eye_scale = parse_f32_env("LARP_VR_EYE_SCALE", 1.0, 0.5, 1.5);
            let head = parse_bool_env("LARP_VR_HEAD", true);
            let mirror = !std::env::var("LARP_VR_FILL")
                .is_ok_and(|v| v.trim().eq_ignore_ascii_case("blur"));
            let edge_guide = parse_bool_env("LARP_VR_EDGE_GUIDE", true);
            let catmull = parse_bool_env("LARP_VR_CATMULL_ROM", true);
            let fov_scale = parse_f32_env("LARP_VR_FOV_SCALE", 1.00, 0.5, 2.5);
            let cam_fov = parse_f32_env("LARP_VR_CAM_FOV", 95.0, 0.0, 115.0);
            let stereo_mode = match std::env::var("LARP_VR_STEREO").ok().map(|s| s.trim().to_ascii_lowercase()) {
                Some(ref s) if s == "native" || s == "10" => DUAL_PASS,
                Some(ref s) if s == "alternate" || s == "8" => ALTERNATE_AER,
                Some(ref s) if s == "hybrid" || s == "6" => 6,
                Some(ref s) if s == "hybrid_fg" || s == "7" => 7,
                Some(ref s) if s == "afw_fg" || s == "5" => 5u32,
                Some(ref s) if s == "mono" || s == "flat" || s == "2d" || s == "4" => 4u32,
                Some(ref s) if s == "synced" || s == "seq" || s == "3" => 3u32,
                Some(ref s) if s == "aer" || s == "afw" || s == "true" || s == "geo" || s == "2" => 2u32,
                Some(ref s) if s == "converged" || s == "1" => 1u32,
                Some(ref s) if s == "parallel" || s == "0" => 0u32,
                _ => if parse_bool_env("LARP_VR_CONVERGED", false) { 1u32 } else { AFW_FG_STEREO },
            };
            let head_gain = parse_f32_env("LARP_VR_HEAD_GAIN", 1.50, 0.25, 6.0);
            let atw_ms = parse_f32_env("LARP_VR_ATW_MS", 35.0, 0.0, 120.0);
            let six_dof = parse_bool_env("LARP_VR_6DOF", true);
            let motion = parse_bool_env("LARP_VR_MOTION", true);
            let fixed_tw = std::env::var("LARP_VR_FOV")
                .ok()
                .and_then(|v| {
                    let s = v.trim();
                    if s.eq_ignore_ascii_case("auto") { None } else { s.parse::<f32>().ok() }
                })
                .filter(|v| v.is_finite() && (0.3..=3.0).contains(v))
                .unwrap_or(0.0);

            IPD_MM_X10.store((ipd * 10.0).round() as u32, Ordering::Relaxed);
            WORLD_SCALE_X100.store((scale * 100.0).round() as u32, Ordering::Relaxed);
            CAP_PX.store(cap.round() as u32, Ordering::Relaxed);
            SHARP_X100.store((sharp * 100.0).round() as u32, Ordering::Relaxed);
            GAMMA_X100.store((gamma * 100.0).round() as u32, Ordering::Relaxed);
            EDGE_FADE_X10.store((fade * 10.0).round() as u32, Ordering::Relaxed);
            HEAD_DEAD_X100.store((dead * 100.0).round() as u32, Ordering::Relaxed);
            EYE_SCALE_X100.store((eye_scale * 100.0).round() as u32, Ordering::Relaxed);
            HEAD_TRACKING.store(head, Ordering::Relaxed);
            DISPLAY_MODE.store(if head { 0 } else { 2 }, Ordering::Relaxed);
            HOLE_MIRROR.store(mirror, Ordering::Relaxed);
            EDGE_GUIDE.store(edge_guide, Ordering::Relaxed);
            CATMULL_ROM.store(catmull, Ordering::Relaxed);
            FOV_SCALE_X100.store((fov_scale * 100.0).round() as u32, Ordering::Relaxed);
            CAM_FOV_DEG.store(cam_fov.round() as u32, Ordering::Relaxed);
            STEREO_MODE.store(stereo_mode, Ordering::Relaxed);
            HEAD_GAIN_X100.store((head_gain * 100.0).round() as u32, Ordering::Relaxed);
            ATW_DELAY_MS.store(atw_ms.round() as u32, Ordering::Relaxed);
            SIX_DOF.store(six_dof, Ordering::Relaxed);
            MOTION_CONTROLS.store(motion, Ordering::Relaxed);
            FIXED_TW_X1000.store((fixed_tw * 1000.0).round() as u32, Ordering::Relaxed);

            // Overlay any user-saved F10 -> VR menu settings from `%LOCALAPPDATA%\larp\vr_settings.ini`.
            load_saved_settings();
            crate::xr::configure_at_launch();

            tracing::info!(
                reconstruction_framework = if osr_selected() { "OSR" } else { "AFW" },
                ipd_mm = ipd,
                world_scale = scale,
                cap,
                sharp,
                gamma,
                edge_fade_deg = fade,
                eye_scale,
                head_tracking = head,
                hole_fill = if mirror { "mirror" } else { "blur" },
                "vr: LARP_VR=1 enabled (VIVR-baseline PCVR stereo + OpenXR)"
            );
        }
        on
    })
}

pub fn ipd_mm() -> f32 {
    IPD_MM_X10.load(Ordering::Relaxed) as f32 * 0.1
}

pub fn hair_sync() -> bool {
    crate::hairtables::enabled()
}

pub fn set_hair_sync(on: bool) {
    crate::hairtables::set_enabled(on);
}

fn vr_settings_path() -> std::path::PathBuf {
    let dir = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("larp");
    dir.join("vr_settings.ini")
}

/// Persists all live `F10 -> VR` menu settings to `%LOCALAPPDATA%\larp\vr_settings.ini`
/// so they are automatically restored on the next launch.
pub fn save_settings() {
    let path = vr_settings_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let (aer_output, aer_hybrid) = framegen::alternate_mode();
    let body = format!(
        "# LarpCity PCVR (larp-vr) saved menu settings\n\
         stereo_mode = {}\n\
         reconstruction_framework = {}\n\
         framegen_backend = {}\n\
         framegen_multiplier = {}\n\
         ofa_resolution = {}\n\
         alternate_output = {}\n\
         alternate_hybrid = 1\n\
         alternate_dlss = {}\n\
         native_rate = {}\n\
         native_dlss = {}\n\
         alternate_resolution = {}\n\
         ofxr_mode = {}\n\
         swap_aer_eyes = {}\n\
         aer_cabin_sr = {}\n\
         aer_motion_recovery = {}\n\
         hfov = {}\n\
         vfov = {}\n\
         display_mode = {}\n\
         six_dof = {}\n\
         motion_controls = {}\n\
         head_gain = {:.2}\n\
         atw_delay_ms = {}\n\
         ipd_mm = {:.1}\n\
         world_scale = {:.2}\n\
         disparity_cap = {}\n\
         hole_mirror = {}\n\
         sharpness = {:.2}\n\
         gamma = {:.2}\n\
         edge_fade_deg = {:.1}\n\
         head_dead_deg = {:.2}\n\
         content_filter = {}\n\
         no_nudity = {}\n\
         hud_scale = {:.2}\n\
         throttle_mirror = {}\n\
         foveated_dlss_pct = {}\n\
         cheeky_periph_dlaa = {}\n\
         dlss_nr_mode = {}\n\
         dlss_nr_style = {}\n\
         vrs_mode = {}\n\
         rt_mode = {}\n\
         pass1_reuse_mode = {}\n\
         perf_overlay = {}\n\
         console_profile = {}\n\
         dpad_mod = {}\n\
         hair_sync = {}\n\
         adaptive_lod = {}\n\
         native_defer_lists = {}\n\
         shared_motion = {}\n\
         water_depth = {}\n\
         adaptive_crowd = {}\n\
         pacing_trace = {}\n\
         late_tick = {}\n\
         free_pairs = {}\n\
         hud_follow = {}\n\
         camera_prediction = {}\n\
         head_lead = {}\n\
         late_warp = {}\n\
         late_hands = {}\n\
         hand_background = {}\n\
         view_tilt = {}\n\
         afw_near = {}\n\
         afw_near_veh = {}\n\
         hybrid_fill = {}\n\
         hybrid_reflect = {}\n\
         hybrid_debug = {}\n\
         hybrid_settle = {}\n\
         virtual_stock = {}\n\
         two_hand_grab = {}\n\
         left_hand_aims = {}\n\
         manual_reload = {}\n\
         reload_style = {}\n\
         weapon_fingers = {}\n\
         hand_fingers = {}\n\
         pistol_spin = {}\n\
         aim_dot = {}\n\
         crosshair = {}\n\
         barrel_shots = {}\n\
         body_ik = {}\n\
         body_turn = {}\n\
         held_larger = {}\n\
         pistol_larger = {}\n\
         weapon_seat = {}\n\
         holsters = {}\n\
         draw_anywhere = {}\n\
         holster_places = {}\n\
         hand_grab = {}\n\
         hand_marks = {}\n\
         hand_goods = {}\n\
         hand_doors = {}\n\
         hand_people = {}\n\
         hand_fists = {}\n\
         hand_blades = {}\n\
         hand_throws = {}\n\
         hand_fishing = {}\n\
         knife_grip = {}\n\
         hand_climb = {}\n\
         hand_swim = {}\n\
         hand_chute = {}\n\
         hand_throttle = {}\n\
         hand_paddle = {}\n\
         hand_gestures = {}\n\
         wheel_laser = {}\n\
         vehicle_forward = {}\n\
         vehicle_hands = {}\n\
         stick_drives = {}\n\
         bike_lean = {}\n\
         plane_lean = {}\n\
         vehicle_lean = {}\n\
         head_panels = {}\n\
         hand_food = {}\n\
         gun_threat = {}\n\
         people_stagger = {}\n\
         laser_menu = {}\n\
         controls_learned = {}\n\
         vehicle_hint = {}\n\
         flight_hint = {}\n\
         fishing_hint = {}\n\
         phone_controls = {}\n\
         button_layout = {}\n\
         hand_steering = {}\n\
         hand_flying = {}\n\
         flight_hands = {}\n\
         cutscene_view = {}\n\
         cutscene_flat = {}\n\
         film_blur = {}\n\
         car_mirrors = {}\n\
         mirror_frames = {}\n\
         exact_frames = {}\n\
         exact_depth = {}\n\
         clean_edges = {}\n\
         whole_view = {}\n\
         test_tools = {}\n\
         vr_reflex = {}\n\
         body_in_hand = {}\n\
         hand_take = {}\n\
         snap_turn = {}\n\
         tunnel = {}\n\
         reload_arrows = {}\n\
         hand_lead = {}\n\
         phone_hand = {}\n\
         phone_larger = {}\n\
         phone_touch = {}\n\
         revolver_reload = {}\n\
         weapon_recoil = {}\n\
         shotgun_pump = {}\n\
         bolt_by_hand = {}\n\
         menu_in_world = {}\n\
         rifle_scope = {}\n\
         scope_upright = {}\n\
         scope_zoom = {}\n\
         scope_damping = {}\n\
         weapon_damping = {}\n\
         weapon_sync = {}\n\
         wrist_pitch_deg = {}\n\
         skeletal_ik = {}\n\
         fps_lock = {}\n\
         rt_per_eye = {}\n\
         asym_aer = {}\n\
         rt_history_fix = {}\n\
         rt_refl_history = {}\n\
         aim_eye = {}\n\
         vehicle_head_aim = {}\n\
         aim_hud_3d = {}\n\
         hand_markers = {}\n\
         menu_screen_deg = {}\n\
         scope_3d = {}\n\
         scope_stab = {}\n\
         scope_pitch_deg = {:.1}\n\
         scope_dof = {}\n\
         scope_detail = {}\n\
         vr_auto_scale_pct = {}\n",
        stereo_mode(),
        reconstruction_framework(),
        framegen::backend(),
        framegen::multiplier(),
        framegen::ofa_resolution(),
        aer_output,
        u8::from(!aer_hybrid),
        native_rate(),
        u8::from(native_dlss()),
        framegen::alternate_resolution(),
        OFXR_MODE.load(Ordering::Relaxed),
        u8::from(aer_swap_eyes()),
        u8::from(aer_cabin_sr()),
        u8::from(aer_motion_recovery()),
        hfov_clamp_deg(),
        vfov_clamp_deg(),
        display_mode(),
        u8::from(six_dof()),
        u8::from(motion_controls()),
        head_gain(),
        atw_delay_ms(),
        ipd_mm(),
        world_scale(),
        cap_px(),
        u8::from(hole_mirror()),
        sharpness(),
        gamma_lift(),
        edge_fade_deg(),
        head_dead_deg(),
        u8::from(content_filter()),
        u8::from(no_nudity()),
        hud_scale(),
        u8::from(throttle_desktop_mirror()),
        foveated_dlss_pct(),
        u8::from(cheeky_periph_dlaa()),
        dlss_nr_mode(),
        dlss_nr_style(),
        vrs_mode(),
        rt_mode(),
        pass1_reuse_mode(),
        crate::overlay::perf::size() as u32,
        console_profile(),
        dpad_mod_mode(),
        u8::from(hair_sync()),
        adaptive_lod(),
        native_defer_lists(),
        shared_motion(),
        water_depth(),
        adaptive_crowd(),
        pacing_trace(),
        late_tick(),
        free_pairs(),
        hud_follow(),
        camera_prediction(),
        head_lead(),
        late_warp(),
        late_hands(),
        hand_background(),
        view_tilt(),
        afw_near(),
        afw_near_veh(),
        hybrid_fill(),
        hybrid_reflect(),
        hybrid_debug(),
        hybrid_settle(),
        virtual_stock(),
        two_hand_grab(),
        left_hand_aims(),
        reload_on(),
        reload_style(),
        weapon_fingers(),
        hand_fingers(),
        pistol_spin(),
        aim_dot(),
        crosshair(),
        barrel_shots(),
        body_ik(),
        body_turn(),
        held_larger(),
        pistol_larger(),
        weapon_seat(),
        holsters(),
        draw_anywhere(),
        holster::kept_text(),
        hand_grab(),
        hand_marks(),
        hand_goods(),
        hand_doors(),
        hand_people(),
        hand_fists(),
        hand_blades(),
        hand_throws(),
        hand_fishing(),
        knife_grip(),
        hand_climb(),
        hand_swim(),
        hand_chute(),
        hand_throttle(),
        hand_paddle(),
        hand_gestures(),
        wheel_laser(),
        vehicle_forward(),
        vehicle_hands(),
        stick_drives(),
        bike_lean(),
        plane_lean(),
        vehicle_lean(),
        head_panels(),
        hand_food(),
        gun_threat(),
        people_stagger(),
        laser_menu(),
        controls_learned(),
        vehicle_hint(),
        flight_hint(),
        fishing_hint(),
        phone_controls(),
        button_layout(),
        hand_steering(),
        hand_flying(),
        flight_hands(),
        // The official launcher knows 0 and 1 and would make 1 of a 2.
        if cutscene_view() == 2 { 0 } else { cutscene_view() },
        u32::from(cutscene_view() == 2),
        film_blur(),
        car_mirrors(),
        mirror_frames(),
        exact_frames(),
        exact_depth(),
        clean_edges(),
        whole_view(),
        test_tools(),
        vr_reflex(),
        body_in_hand(),
        hand_take(),
        snap_turn(),
        tunnel(),
        reload_arrows(),
        hand_lead(),
        phone_hand(),
        phone_larger(),
        phone_touch(),
        revolver_reload(),
        weapon_recoil(),
        shotgun_pump(),
        bolt_by_hand(),
        menu_in_world(),
        rifle_scope(),
        scope_upright(),
        scope_zoom(),
        scope_damping(),
        weapon_damping(),
        weapon_sync(),
        wrist_pitch_deg(),
        tracked_hands(),
        if alternate_selected() { VR_FPS_LOCK.load(Ordering::Relaxed) } else { fps_lock_mode() },
        u8::from(rt_per_eye()),
        u8::from(asym_aer()),
        rt_history_fix(),
        rt_refl_history(),
        aim_eye(),
        u8::from(vehicle_hud::enabled()),
        u8::from(aim_hud::enabled()),
        u8::from(hand_markers()),
        menu_screen_deg(),
        scope_3d_mode(),
        scope_stab_mode(),
        scope_pitch_deg(),
        scope_dof_mode(),
        scope_detail_mode(),
        vr_auto_scale_pct(),
    );
    let _ = std::fs::write(&path, body);
}

fn load_saved_settings() {
    if let Ok(text) = std::fs::read_to_string(vr_settings_path()) {
        take_settings(&text);
    }
}

/// Lines of the settings file; what they do not name stays as it is.
pub fn take_settings(text: &str) {
    let mut loaded = 0u32;
    let mut backend = framegen::backend();
    let mut resolution = framegen::ofa_resolution();
    let mut alternate_output = 1;
    let mut alternate_dlss = false;
    let mut alternate_resolution = 50;
    let mut multiplier = None;
    let mut flat_cutscenes = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        let b = matches!(val.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes");
        match key {
            "stereo_mode" => if let Ok(n) = val.parse::<u32>() {
                // Boot precedes hook installation. Keep the requested mode for
                // RT setup, then fall back if this image cannot replay stereo.
                if n == DUAL_PASS { STEREO_MODE.store(n, Ordering::Relaxed); }
                else { set_stereo_mode(n); }
                loaded += 1;
            },
            "native_dlss" => if let Ok(n @ 0..=1) = val.parse::<u32>() {
                NATIVE_DLSS.store(n==1, Ordering::Relaxed);
                loaded += 1;
            },
            "native_rate" => if let Ok(n @ 1..=4) = val.parse::<u32>() {
                NATIVE_RATE.store(n, Ordering::Relaxed);
                loaded += 1;
            },
            "framegen_backend" => if let Ok(n) = val.parse() { backend = n; loaded += 1; },
            "framegen_multiplier" => if let Ok(n) = val.parse() { multiplier = Some(n); loaded += 1; },
            "ofa_resolution" => if let Ok(n) = val.parse() { resolution = n; loaded += 1; },
            "alternate_output" => if let Ok(n) = val.parse() { alternate_output = n; loaded += 1; },
            // Older profiles used false for pure OFA. Migrate those to Hybrid.
            "alternate_hybrid" => { loaded += 1; }
            "alternate_dlss" => { alternate_dlss = val == "1"; loaded += 1; }
            "alternate_resolution" => if let Ok(n) = val.parse() { alternate_resolution = n; loaded += 1; },
            "reconstruction_framework" => {
                set_reconstruction_framework(val.parse::<u32>().unwrap_or_default());
                loaded += 1;
            }
            "ofxr_mode" => if let Ok(n) = val.parse::<u32>() { set_ofxr_mode(n); loaded += 1; },
            "swap_aer_eyes" => { set_aer_swap_eyes(b); loaded += 1; }
            "aer_cabin_sr" => { set_aer_cabin_sr(b); loaded += 1; }
            "aer_motion_recovery" => { set_aer_motion_recovery(b); loaded += 1; }
            "hfov" => { /* always kept on Auto (0) matching vertical FOV 1:1 */ }
            "vfov" => if let Ok(n) = val.parse::<u32>() { set_vfov_clamp_deg(n); loaded += 1; },
            "display_mode" => if let Ok(n) = val.parse::<u32>() { set_display_mode(n); loaded += 1; },
            "six_dof" => { /* always kept enabled (true) */ }
            "motion_controls" => { set_motion_controls(b); loaded += 1; }
            "head_gain" => if let Ok(f) = val.parse::<f32>() { set_head_gain(f); loaded += 1; },
            "atw_delay_ms" => { /* always kept at default (35 ms) */ }
            "ipd_mm" => { /* always uses live headset OpenXR IPD */ }
            "world_scale" => if let Ok(f) = val.parse::<f32>() { set_world_scale(f); loaded += 1; },
            "disparity_cap" => if let Ok(n) = val.parse::<u32>() { set_cap_px(n); loaded += 1; },
            "hole_mirror" => { set_hole_mirror(b); loaded += 1; }
            "sharpness" => if let Ok(f) = val.parse::<f32>() { set_sharpness(f); loaded += 1; },
            "gamma" => if let Ok(f) = val.parse::<f32>() { set_gamma_lift(f); loaded += 1; },
            "edge_fade_deg" => if let Ok(f) = val.parse::<f32>() { set_edge_fade_deg(f); loaded += 1; },
            "head_dead_deg" => if let Ok(f) = val.parse::<f32>() { set_head_dead_deg(f); loaded += 1; },
            "content_filter" => { set_content_filter(b); loaded += 1; }
            "no_nudity" => { set_no_nudity(b); loaded += 1; }
            "hud_scale" => if let Ok(f) = val.parse::<f32>() { set_hud_scale(f); loaded += 1; },
            "throttle_mirror" => { set_throttle_desktop_mirror(b); loaded += 1; }
            "foveated_dlss_pct" => if let Ok(n) = val.parse::<u32>() { set_foveated_dlss_pct(n); loaded += 1; },
            "cheeky_periph_dlaa" => { set_cheeky_periph_dlaa(b); loaded += 1; }
            "dlss_nr_mode" => if let Ok(n) = val.parse::<u32>() { set_dlss_nr_mode(n); loaded += 1; },
            "dlss_nr_style" => if let Ok(n) = val.parse::<u32>() { set_dlss_nr_style(n); loaded += 1; },
            "vrs_mode" => if let Ok(n) = val.parse::<u32>() { set_vrs_mode(n); loaded += 1; },
            "rt_mode" => if let Ok(n) = val.parse::<u32>() { set_rt_mode(n); loaded += 1; },
            "pass1_reuse_mode" => { /* always kept at high-performance mode (1) */ }
            "perf_overlay" => if let Ok(n) = val.parse::<u32>() {
                crate::overlay::perf::set_size(crate::overlay::perf::Size::of(n));
                loaded += 1;
            },
            "console_profile" => if let Ok(n) = val.parse::<u32>() {
                set_console_profile(n);
                loaded += 1;
            },
            "dpad_mod" => if let Ok(n) = val.parse::<u32>() {
                set_dpad_mod_mode(n);
                loaded += 1;
            },
            // Older builds saved an on/off half-refresh lock: on = 1/2, off = Off.
            "fg_half_lock" => {
                set_fps_lock_mode(u32::from(b));
                loaded += 1;
            },
            "hair_sync" => if matches!(val, "0" | "1") { set_hair_sync(val == "1"); loaded += 1; },
            "adaptive_lod" => if let Ok(n) = val.parse::<u32>() { set_adaptive_lod(n); loaded += 1; },
            "native_defer_lists" => if let Ok(n) = val.parse::<u32>() { set_native_defer_lists(n); loaded += 1; },
            "shared_motion" => if let Ok(n) = val.parse::<u32>() { set_shared_motion(n); loaded += 1; },
            "water_depth" => if let Ok(n) = val.parse::<u32>() { set_water_depth(n); loaded += 1; },
            "adaptive_crowd" => if let Ok(n) = val.parse::<u32>() { set_adaptive_crowd(n); loaded += 1; },
            "pacing_trace" => if let Ok(n) = val.parse::<u32>() { set_pacing_trace(n); loaded += 1; },
            "late_tick" => if let Ok(n) = val.parse::<u32>() { set_late_tick(n); loaded += 1; },
            "free_pairs" => if let Ok(n) = val.parse::<u32>() { set_free_pairs(n); loaded += 1; },
            "hud_follow" => if let Ok(n) = val.parse::<u32>() { set_hud_follow(n); loaded += 1; },
            "camera_prediction" => if let Ok(n) = val.parse::<u32>() { set_camera_prediction(n); loaded += 1; },
            "head_lead" => if let Ok(n) = val.parse::<u32>() { set_head_lead(n); loaded += 1; },
            "late_warp" => if let Ok(n) = val.parse::<u32>() { set_late_warp(n); loaded += 1; },
            "hand_background" => if let Ok(n) = val.parse::<u32>() { set_hand_background(n); loaded += 1; },
            "late_hands" => if let Ok(n) = val.parse::<u32>() { set_late_hands(n); loaded += 1; },
            "view_tilt" => if let Ok(n) = val.parse::<u32>() { set_view_tilt(n); loaded += 1; },
            "afw_near" => if let Ok(n) = val.parse::<u32>() { set_afw_near(n); loaded += 1; },
            "afw_near_veh" => if let Ok(n) = val.parse::<u32>() { set_afw_near_veh(n); loaded += 1; },
            "hybrid_fill" => if let Ok(n) = val.parse::<u32>() { set_hybrid_fill(n); loaded += 1; },
            "hybrid_reflect" => if let Ok(n) = val.parse::<u32>() { set_hybrid_reflect(n); loaded += 1; },
            "hybrid_debug" => if let Ok(n) = val.parse::<u32>() { set_hybrid_debug(n); loaded += 1; },
            "hybrid_settle" => if let Ok(n) = val.parse::<u32>() { set_hybrid_settle(n); loaded += 1; },
            "virtual_stock" => if let Ok(n) = val.parse::<u32>() { set_virtual_stock(n); loaded += 1; },
            "two_hand_grab" => if let Ok(n) = val.parse::<u32>() { set_two_hand_grab(n); loaded += 1; },
            "left_hand_aims" => if let Ok(n) = val.parse::<u32>() { set_left_hand_aims(n); loaded += 1; },
            "manual_reload" => if let Ok(n) = val.parse::<u32>() { load_manual_reload(n); loaded += 1; },
            "reload_style" => if let Ok(n) = val.parse::<u32>() { set_reload_style(n); loaded += 1; },
            "weapon_fingers" => if let Ok(n) = val.parse::<u32>() { set_weapon_fingers(n); loaded += 1; },
            "hand_fingers" => if let Ok(n) = val.parse::<u32>() { set_hand_fingers(n); loaded += 1; },
            "pistol_spin" => if let Ok(n) = val.parse::<u32>() { set_pistol_spin(n); loaded += 1; },
            "aim_dot" => if let Ok(n) = val.parse::<u32>() { set_aim_dot(n); loaded += 1; },
            "crosshair" => if let Ok(n) = val.parse::<u32>() { set_crosshair(n); loaded += 1; },
            "barrel_shots" => if let Ok(n) = val.parse::<u32>() { set_barrel_shots(n); loaded += 1; },
            "body_ik" => if let Ok(n) = val.parse::<u32>() { set_body_ik(n); loaded += 1; },
            "weapon_seat" => if let Ok(n) = val.parse::<u32>() { set_weapon_seat(n); loaded += 1; },
            "held_larger" => if let Ok(n) = val.parse::<u32>() { set_held_larger(n); loaded += 1; },
            "pistol_larger" => if let Ok(n) = val.parse::<u32>() { set_pistol_larger(n); loaded += 1; },
            "hand_grab" => if let Ok(n) = val.parse::<u32>() { set_hand_grab(n); loaded += 1; },
            "hand_marks" => if let Ok(n) = val.parse::<u32>() { set_hand_marks(n); loaded += 1; },
            "hand_goods" => if let Ok(n) = val.parse::<u32>() { set_hand_goods(n); loaded += 1; },
            "hand_doors" => if let Ok(n) = val.parse::<u32>() { set_hand_doors(n); loaded += 1; },
            "hand_people" => if let Ok(n) = val.parse::<u32>() { set_hand_people(n); loaded += 1; },
            "hand_fists" => if let Ok(n) = val.parse::<u32>() { set_hand_fists(n); loaded += 1; },
            "hand_blades" => if let Ok(n) = val.parse::<u32>() { set_hand_blades(n); loaded += 1; },
            "hand_throws" => if let Ok(n) = val.parse::<u32>() { set_hand_throws(n); loaded += 1; },
            "hand_fishing" => if let Ok(n) = val.parse::<u32>() { set_hand_fishing(n); loaded += 1; },
            "knife_grip" => if let Ok(n) = val.parse::<u32>() { set_knife_grip(n); loaded += 1; },
            "hand_climb" => if let Ok(n) = val.parse::<u32>() { set_hand_climb(n); loaded += 1; },
            "hand_swim" => if let Ok(n) = val.parse::<u32>() { set_hand_swim(n); loaded += 1; },
            "hand_chute" => if let Ok(n) = val.parse::<u32>() { set_hand_chute(n); loaded += 1; },
            "hand_throttle" => if let Ok(n) = val.parse::<u32>() { set_hand_throttle(n); loaded += 1; },
            "hand_paddle" => if let Ok(n) = val.parse::<u32>() { set_hand_paddle(n); loaded += 1; },
            "hand_gestures" => if let Ok(n) = val.parse::<u32>() { set_hand_gestures(n); loaded += 1; },
            "wheel_laser" => if let Ok(n) = val.parse::<u32>() { set_wheel_laser(n); loaded += 1; },
            "vehicle_forward" => if let Ok(n) = val.parse::<u32>() { set_vehicle_forward(n); loaded += 1; },
            "vehicle_hands" => if let Ok(n) = val.parse::<u32>() { set_vehicle_hands(n); loaded += 1; },
            "stick_drives" => if let Ok(n) = val.parse::<u32>() { set_stick_drives(n); loaded += 1; },
            "plane_lean" => if let Ok(n) = val.parse::<u32>() { set_plane_lean(n); loaded += 1; },
            "vehicle_lean" => if let Ok(n) = val.parse::<u32>() { set_vehicle_lean(n); loaded += 1; },
            "bike_lean" => if let Ok(n) = val.parse::<u32>() { set_bike_lean(n); loaded += 1; },
            "head_panels" => if let Ok(n) = val.parse::<u32>() { set_head_panels(n); loaded += 1; },
            "hand_food" => if let Ok(n) = val.parse::<u32>() { set_hand_food(n); loaded += 1; },
            "gun_threat" => if let Ok(n) = val.parse::<u32>() { set_gun_threat(n); loaded += 1; },
            "people_stagger" => if let Ok(n) = val.parse::<u32>() { set_people_stagger(n); loaded += 1; },
            "holsters" => if let Ok(n) = val.parse::<u32>() { set_holsters(n); loaded += 1; },
            "draw_anywhere" => if let Ok(n) = val.parse::<u32>() { set_draw_anywhere(n); loaded += 1; },
            "holster_places" => { holster::read_kept(val); loaded += 1; },
            "laser_menu" => if let Ok(n) = val.parse::<u32>() { set_laser_menu(n); loaded += 1; },
            "controls_learned" => if let Ok(n) = val.parse::<u32>() { set_controls_learned(n); loaded += 1; },
            "fishing_hint" => if let Ok(n) = val.parse::<u32>() { set_fishing_hint(n); loaded += 1; },
            "flight_hint" => if let Ok(n) = val.parse::<u32>() { set_flight_hint(n); loaded += 1; },
            "vehicle_hint" => if let Ok(n) = val.parse::<u32>() { set_vehicle_hint(n); loaded += 1; },
            "phone_controls" => if let Ok(n) = val.parse::<u32>() { set_phone_controls(n); loaded += 1; },
            "button_layout" => if let Ok(n) = val.parse::<u32>() { set_button_layout(n); loaded += 1; },
            "cutscene_view" => if let Ok(n) = val.parse::<u32>() { set_cutscene_view(n); loaded += 1; },
            "cutscene_flat" => { flat_cutscenes = val == "1"; loaded += 1; }
            "car_mirrors" => if let Ok(n) = val.parse::<u32>() { set_car_mirrors(n); loaded += 1; },
            "mirror_frames" => if let Ok(n) = val.parse::<u32>() { set_mirror_frames(n); loaded += 1; },
            "exact_frames" => if let Ok(n) = val.parse::<u32>() { set_exact_frames(n); loaded += 1; },
            "reload_arrows" => if let Ok(n) = val.parse::<u32>() { set_reload_arrows(n); loaded += 1; },
            "snap_turn" => if let Ok(n) = val.parse::<u32>() { set_snap_turn(n); loaded += 1; },
            "tunnel" => if let Ok(n) = val.parse::<u32>() { set_tunnel(n); loaded += 1; },
            "hand_take" => if let Ok(n) = val.parse::<u32>() { set_hand_take(n); loaded += 1; },
            "body_in_hand" => if let Ok(n) = val.parse::<u32>() { set_body_in_hand(n); loaded += 1; },
            "exact_depth" => if let Ok(n) = val.parse::<u32>() { set_exact_depth(n); loaded += 1; },
            "clean_edges" => if let Ok(n) = val.parse::<u32>() { set_clean_edges(n); loaded += 1; },
            "whole_view" => if let Ok(n) = val.parse::<u32>() { set_whole_view(n); loaded += 1; },
            "test_tools" => if let Ok(n) = val.parse::<u32>() { set_test_tools(n); loaded += 1; },
            "vr_reflex" => if let Ok(n) = val.parse::<u32>() { set_vr_reflex(n); loaded += 1; },
            "hand_lead" => if let Ok(n) = val.parse::<u32>() { set_hand_lead(n); loaded += 1; },
            "film_blur" => if let Ok(n) = val.parse::<u32>() { set_film_blur(n); loaded += 1; },
            "flight_hands" => if let Ok(n) = val.parse::<u32>() { set_flight_hands(n); loaded += 1; },
            "hand_flying" => if let Ok(n) = val.parse::<u32>() { set_hand_flying(n); loaded += 1; },
            "hand_steering" => if let Ok(n) = val.parse::<u32>() { set_hand_steering(n); loaded += 1; },
            "phone_hand" => if let Ok(n) = val.parse::<u32>() { set_phone_hand(n); loaded += 1; },
            "phone_larger" => if let Ok(n) = val.parse::<u32>() { set_phone_larger(n); loaded += 1; },
            "phone_touch" => if let Ok(n) = val.parse::<u32>() { set_phone_touch(n); loaded += 1; },
            "body_turn" => if let Ok(n) = val.parse::<u32>() { set_body_turn(n); loaded += 1; },
            "revolver_reload" => if let Ok(n) = val.parse::<u32>() { set_revolver_reload(n); loaded += 1; },
            "weapon_recoil" => if let Ok(n) = val.parse::<u32>() { set_weapon_recoil(n); loaded += 1; },
            "shotgun_pump" => if let Ok(n) = val.parse::<u32>() { set_shotgun_pump(n); loaded += 1; },
            "bolt_by_hand" => if let Ok(n) = val.parse::<u32>() { set_bolt_by_hand(n); loaded += 1; },
            "menu_in_world" => if let Ok(n) = val.parse::<u32>() { set_menu_in_world(n); loaded += 1; },
            "rifle_scope" => if let Ok(n) = val.parse::<u32>() { set_rifle_scope(n); loaded += 1; },
            "scope_upright" => if let Ok(n) = val.parse::<u32>() { set_scope_upright(n); loaded += 1; },
            "scope_zoom" => if let Ok(n) = val.parse::<u32>() { set_scope_zoom(n); loaded += 1; },
            "scope_damping" => if let Ok(n) = val.parse::<u32>() { set_scope_damping(n); loaded += 1; },
            "weapon_damping" => if let Ok(n) = val.parse::<u32>() { set_weapon_damping(n); loaded += 1; },
            "weapon_sync" => if let Ok(n) = val.parse::<u32>() { set_weapon_sync(n); loaded += 1; },
            "wrist_pitch_deg" => if let Ok(n) = val.parse::<i32>() { set_wrist_pitch_deg(n); loaded += 1; },
            "skeletal_ik" => if let Ok(n) = val.parse::<u32>() { set_tracked_hands(n); loaded += 1; },
            "fps_lock" => if let Ok(n) = val.parse::<u32>() {
                set_fps_lock_mode(n);
                loaded += 1;
            },
            "rt_per_eye" if matches!(val, "0" | "1") => { set_rt_per_eye(b); loaded += 1; }
            "asym_aer" if matches!(val, "0" | "1") => { set_asym_aer(b); loaded += 1; }
            "rt_history_fix" => if let Ok(n) = val.parse::<u32>() {
                set_rt_history_fix(n);
                loaded += 1;
            },
            "rt_refl_history" => if let Ok(n) = val.parse::<u32>() {
                set_rt_refl_history(n);
                loaded += 1;
            },
            "aim_eye" => if let Ok(n) = val.parse::<u32>() {
                set_aim_eye(n);
                loaded += 1;
            },
            "vehicle_head_aim" => {
                vehicle_hud::set_enabled(b);
                loaded += 1;
            },
            "aim_hud_3d" => {
                aim_hud::set_enabled(b);
                loaded += 1;
            },
            "hand_markers" => {
                set_hand_markers(b);
                loaded += 1;
            },
            "menu_screen_deg" => if let Ok(n) = val.parse::<u32>() {
                set_menu_screen_deg(n);
                loaded += 1;
            },
            "scope_3d" => if let Ok(n) = val.parse::<u32>() {
                set_scope_3d_mode(n);
                loaded += 1;
            },
            "scope_stab" => if let Ok(n) = val.parse::<u32>() {
                set_scope_stab_mode(n);
                loaded += 1;
            },
            "scope_pitch_deg" => if let Ok(f) = val.parse::<f32>() {
                set_scope_pitch_deg(f);
                loaded += 1;
            },
            "scope_dof" => if let Ok(n) = val.parse::<u32>() {
                set_scope_dof_mode(n);
                loaded += 1;
            },
            "scope_detail" => if let Ok(n) = val.parse::<u32>() {
                set_scope_detail_mode(n);
                loaded += 1;
            },
            "vr_auto_scale_pct" => if let Ok(n) = val.parse::<u32>() {
                set_vr_auto_scale_pct(n);
                loaded += 1;
            },
            _ => {}
        }
    }
    // Parse in either order. Legacy profiles still derive DLSS 2x/3x from fps_lock.
    let (backend, resolution) = framegen::profile(backend, resolution);
    framegen::set_alternate_mode(alternate_output, !alternate_dlss);
    framegen::set_alternate_resolution(alternate_resolution);
    framegen::set_ofa_resolution(resolution);
    framegen::set_backend(backend);
    if let Some(n) = multiplier { framegen::set_multiplier(n); }
    if flat_cutscenes && cutscene_view() == 0 {
        set_cutscene_view(2);
    }
    if loaded > 0 {
        vr_log(&format!("vr: loaded {loaded} saved VR menu settings from {}", vr_settings_path().display()));
    }
}
pub fn set_ipd_mm(mm: f32) {
    IPD_MM_X10.store((mm.clamp(0.0, 100.0) * 10.0).round() as u32, Ordering::Relaxed);
}
pub fn throttle_desktop_mirror() -> bool {
    THROTTLE_DESKTOP_MIRROR.load(Ordering::Relaxed)
}
pub fn set_throttle_desktop_mirror(on: bool) {
    THROTTLE_DESKTOP_MIRROR.store(on, Ordering::Relaxed);
}
pub fn foveated_dlss_pct() -> u32 {
    FOVEATED_DLSS_PCT.load(Ordering::Relaxed)
}
pub fn cheeky_periph_dlaa() -> bool {
    CHEEKY_PERIPH_DLAA.load(Ordering::Relaxed)
}
pub fn set_cheeky_periph_dlaa(on: bool) {
    CHEEKY_PERIPH_DLAA.store(on, Ordering::Relaxed);
}
pub fn active_foveated_dlss_pct() -> u32 {
    ACTIVE_FOVEATED_DLSS_PCT.load(Ordering::Relaxed)
}
pub fn set_foveated_dlss_pct(pct: u32) {
    let v = if pct >= 95 { 100 } else { pct.clamp(20, 90) };
    let prev = FOVEATED_DLSS_PCT.swap(v, Ordering::Relaxed);
    // Must check `ENABLED.get()` (not `active()`), because `load_saved_settings()` calls
    // `set_foveated_dlss_pct()` from inside `ENABLED.get_or_init(...)`!
    if !ENABLED.get().copied().unwrap_or(false) {
        ACTIVE_FOVEATED_DLSS_PCT.store(v, Ordering::Relaxed);
    } else if prev != v {
        FOVEATED_DLSS_CHANGED_MS.store(elapsed_ms(), Ordering::Relaxed);
    }
}
/// True at the present boundary when a user Cheeky % change has settled (400 ms debounce or menu closed)
/// and is ready for the host to drain in-flight GPU work before committing.
pub(crate) fn foveated_dlss_commit_ready() -> bool {
    let target = FOVEATED_DLSS_PCT.load(Ordering::Relaxed);
    if target == ACTIVE_FOVEATED_DLSS_PCT.load(Ordering::Relaxed) {
        return false;
    }
    let since = elapsed_ms().saturating_sub(FOVEATED_DLSS_CHANGED_MS.load(Ordering::Relaxed));
    !crate::overlay::menu_shown() || since >= 400
}
/// Commits the pending Cheeky % after `host::settle_now` has drained all in-flight command lists.
pub(crate) fn commit_foveated_dlss_pct() {
    let target = FOVEATED_DLSS_PCT.load(Ordering::Relaxed);
    ACTIVE_FOVEATED_DLSS_PCT.store(target, Ordering::Relaxed);
}
pub fn dlss_nr_mode() -> u32 {
    DLSS_NR_MODE.load(Ordering::Relaxed)
}
pub fn set_dlss_nr_mode(m: u32) {
    DLSS_NR_MODE.store(m.min(3), Ordering::Relaxed);
}
pub fn dlss_nr_style() -> u32 {
    DLSS_NR_STYLE.load(Ordering::Relaxed)
}
pub fn set_dlss_nr_style(s: u32) {
    DLSS_NR_STYLE.store(s.min(2), Ordering::Relaxed);
}
pub fn vrs_mode() -> u32 {
    VRS_MODE.load(Ordering::Relaxed)
}
pub fn set_vrs_mode(m: u32) {
    VRS_MODE.store(m.min(3), Ordering::Relaxed);
}
pub fn rt_mode() -> u32 {
    RT_MODE.load(Ordering::Relaxed)
}
pub fn set_rt_mode(m: u32) {
    RT_MODE.store(m.min(3), Ordering::Relaxed);
}
pub fn vr_auto_scale_pct() -> u32 {
    VR_AUTO_SCALE_PCT.load(Ordering::Relaxed).clamp(1, 100)
}
pub fn set_vr_auto_scale_pct(pct: u32) {
    VR_AUTO_SCALE_PCT.store(pct.clamp(1, 100), Ordering::Relaxed);
}
pub fn pass1_reuse_mode() -> u32 {
    PASS1_REUSE_MODE.load(Ordering::Relaxed)
}
pub fn set_pass1_reuse_mode(m: u32) {
    PASS1_REUSE_MODE.store(m.min(1), Ordering::Relaxed);
}
/// True when Hybrid Pass-1 Stereo Reuse is active on Pass 1 (`dt = 0`).
#[inline]
pub(crate) fn pass1_reuse_safe_active() -> bool {
    static ENV_ALLOW: OnceLock<bool> = OnceLock::new();
    let allow = *ENV_ALLOW.get_or_init(|| std::env::var("LARP_VR_TEST_PASS1_REUSE").map_or(true, |v| v.trim() != "0"));
    allow && active() && PASS1_REUSE_MODE.load(Ordering::Relaxed) >= 1 && stereo_synced() && synced_freeze_active()
}
/// Returns `(gaze_uv, is_eye_tracked)` for CheekyFoveated DLSS (`[0.5, 0.5]` when fixed).
pub(crate) fn eye_gaze_uv() -> ([f32; 2], bool) {
    if EYE_GAZE_LIVE.load(Ordering::Relaxed) {
        (
            [
                (EYE_GAZE_UV_X10000[0].load(Ordering::Relaxed) as f32 * 1e-4).clamp(0.05, 0.95),
                (EYE_GAZE_UV_X10000[1].load(Ordering::Relaxed) as f32 * 1e-4).clamp(0.05, 0.95),
            ],
            true,
        )
    } else {
        ([0.5, 0.5], false)
    }
}
/// Returns `true` when the desktop monitor mirror blit + `SwapChain::Present` can be skipped: for the
/// other eye's pictures (`eye`, or the last one submitted), and with the throttle for most of the
/// rest, which saves GPU bandwidth & DWM overhead while playing in VR (still refreshes at ~2 Hz so the
/// desktop window stays responsive, and never skips while the F10 menu is open).
pub(crate) fn should_skip_desktop_present(eye: Option<usize>) -> bool {
    if !active() || crate::overlay::menu_flat() {
        return false;
    }
    let eye = eye.unwrap_or_else(|| PICTURE_EYE.load(Ordering::Relaxed));
    if stereo_true() && !screen_view() && eye == 1 - MONITOR_EYE {
        return true;
    }
    if !THROTTLE_DESKTOP_MIRROR.load(Ordering::Relaxed) || crate::overlay::menu_shown() {
        return false;
    }
    let now = elapsed_ms();
    let last = LAST_DESKTOP_MIRROR_MS.load(Ordering::Relaxed);
    if now.saturating_sub(last) < 500 {
        return true;
    }
    LAST_DESKTOP_MIRROR_MS.store(now, Ordering::Relaxed);
    false
}
/// Returns `true` only when the current VR mode actually reads the depth texture on `vr_queue`.
/// Skips the full-res ~32 MB `CopyResource` on the title's main GPU queue in Mono mode and in
/// True Stereo (Synced Sequential / AER) when DLSS-FG is active or Depth ASW is off!
pub(crate) fn needs_depth_copy() -> bool {
    if !active() || stereo_mono() {
        return false;
    }
    // In non-Alternate stereo modes (AFW / OSR / Synced), copy depth while zoomed so Scope DoF works live.
    // Alternate AER / Native Stereo capture depth via `alternate_snapshot` (`dlssfg.rs`) instead.
    if scope_dof_wants_depth() && !alternate_selected() {
        return true;
    }
    if stereo_true() && (crate::dlssfg::generated_each() > 0 || !ofxr_allow_asw()) {
        return false;
    }
    true
}
pub fn head_tracking_enabled() -> bool {
    active() && DISPLAY_MODE.load(Ordering::Relaxed) == 0 && HEAD_TRACKING.load(Ordering::Relaxed)
}
pub fn set_head_tracking(on: bool) {
    HEAD_TRACKING.store(on, Ordering::Relaxed);
    DISPLAY_MODE.store(if on { 0 } else { 2 }, Ordering::Relaxed);
}
pub fn display_mode() -> u32 {
    DISPLAY_MODE.load(Ordering::Relaxed)
}
pub fn set_display_mode(mode: u32) {
    let m = mode.min(4);
    DISPLAY_MODE.store(m, Ordering::Relaxed);
    HEAD_TRACKING.store(m == 0, Ordering::Relaxed);
    if m != 0 {
        RECENTER_REQ.store(true, Ordering::Release);
    }
}
pub fn world_scale() -> f32 {
    WORLD_SCALE_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_world_scale(scale: f32) {
    WORLD_SCALE_X100.store((scale.clamp(0.25, 3.0) * 100.0).round() as u32, Ordering::Relaxed);
}
pub fn sharpness() -> f32 {
    SHARP_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_sharpness(v: f32) {
    SHARP_X100.store((v.clamp(0.0, 1.0) * 100.0).round() as u32, Ordering::Relaxed);
}
pub fn gamma_lift() -> f32 {
    GAMMA_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_gamma_lift(v: f32) {
    GAMMA_X100.store((v.clamp(1.0, 2.5) * 100.0).round() as u32, Ordering::Relaxed);
}
pub fn cap_px() -> u32 {
    CAP_PX.load(Ordering::Relaxed)
}
pub fn set_cap_px(px: u32) {
    CAP_PX.store(px.clamp(16, 256), Ordering::Relaxed);
}
pub fn hole_mirror() -> bool {
    HOLE_MIRROR.load(Ordering::Relaxed)
}
pub fn set_hole_mirror(on: bool) {
    HOLE_MIRROR.store(on, Ordering::Relaxed);
}
pub fn edge_fade_deg() -> f32 {
    EDGE_FADE_X10.load(Ordering::Relaxed) as f32 * 0.1
}
pub fn set_edge_fade_deg(deg: f32) {
    EDGE_FADE_X10.store((deg.clamp(0.0, 15.0) * 10.0).round() as u32, Ordering::Relaxed);
}
pub fn head_dead_deg() -> f32 {
    HEAD_DEAD_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_head_dead_deg(deg: f32) {
    HEAD_DEAD_X100.store((deg.clamp(0.0, 3.0) * 100.0).round() as u32, Ordering::Relaxed);
}
pub fn catmull_rom() -> bool {
    CATMULL_ROM.load(Ordering::Relaxed)
}
pub fn set_catmull_rom(on: bool) {
    CATMULL_ROM.store(on, Ordering::Relaxed);
}
pub fn edge_guide() -> bool {
    EDGE_GUIDE.load(Ordering::Relaxed)
}
pub fn set_edge_guide(on: bool) {
    EDGE_GUIDE.store(on, Ordering::Relaxed);
}
pub fn fov_scale() -> f32 {
    FOV_SCALE_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_fov_scale(scale: f32) {
    FOV_SCALE_X100.store((scale.clamp(0.0, 2.0) * 100.0).round() as u32, Ordering::Relaxed);
}
pub fn cam_fov_deg() -> f32 {
    let chosen = CAM_FOV_DEG.load(Ordering::Relaxed) as f32;
    // The title's own (0) is left to it.
    let whole = if whole_view() != 0 && chosen >= 55.0 { view_tilt::whole_now() } else { None };
    let base = whole.unwrap_or_else(|| view_tilt::vfov(chosen));
    if base >= 55.0 && asym_aer_cant_active() {
        let (w, h) = crate::dlss::output_size().unwrap_or((1, 1));
        if w > 1 && h > 1
            && let Some(tight) = asym_aer_needed_vfov_deg(w as f32 / h as f32)
        {
            return base.min(tight);
        }
    }
    base
}
pub fn set_cam_fov_deg(deg: u32) {
    CAM_FOV_DEG.store(if deg == 0 { 0 } else { deg.clamp(60, 115) }, Ordering::Relaxed);
}
pub fn hfov_clamp_deg() -> u32 {
    HFOV_CLAMP_DEG.load(Ordering::Relaxed)
}
pub fn set_hfov_clamp_deg(deg: u32) {
    HFOV_CLAMP_DEG.store(if deg == 0 { 0 } else { deg.clamp(50, 130) }, Ordering::Relaxed);
}
pub fn vfov_clamp_deg() -> u32 {
    CAM_FOV_DEG.load(Ordering::Relaxed)
}
pub fn set_vfov_clamp_deg(deg: u32) {
    let v = if deg == 0 { 0 } else { deg.clamp(55, 115) };
    CAM_FOV_DEG.store(v, Ordering::Relaxed);
    VFOV_CLAMP_DEG.store(v, Ordering::Relaxed);
}
pub fn stereo_mode() -> u32 {
    STEREO_MODE.load(Ordering::Relaxed)
}

/// Requested framework. Only projections 2 and 5 use this preference.
pub fn osr_selected() -> bool {
    OSR_REQUESTED.load(Ordering::Relaxed)
}

pub fn reconstruction_framework() -> u32 {
    u32::from(osr_selected())
}

pub fn set_reconstruction_framework(framework: u32) {
    OSR_REQUESTED.store(framework == 1, Ordering::Relaxed);
}

// Snapshot both settings independently. Theater sizes are display IDs only.
#[derive(Clone,Copy)]
struct FrameModes { display: u32, stereo: u32 }

impl FrameModes {
    fn tangents(self, vfov:f32, aspect:f32, overlay_open:bool, head_on:bool,
        fixed_tw:f32, fscale:f32, hfov_deg:u32, menu_deg:u32) -> (f32,f32) {
        if overlay_open {
            // F10 menu: grows with the size chosen for the title's own menus, never below a
            // compact 0.70x panel right in front of you, and no wider than a headset shows.
            let own = ((vfov * 0.5).tan() * 0.70).clamp(0.20, 2.0);
            let th = own.max((menu_deg as f32 * 0.5).to_radians().tan().min(0.84));
            (th * aspect, th)
        } else if self.display != 0 {
            // Explicit 3D Screen (Theater) mode with user-chosen screen size.
            let screen_scale = match self.display {
                1 => 0.60, // Small
                2 => 0.85, // Medium
                3 => 1.15, // Large
                _ => 1.50, // IMAX
            };
            let th = ((vfov * 0.5).tan() * screen_scale).clamp(0.20, 2.5);
            (th * aspect, th)
        } else if !head_on || (in_cutscene() && !life_size_cutscene()) {
            // In-game title/pause menus & cutscenes: honor the user's chosen screen height
            // directly (F10 -> VR -> Menu & Cutscene Screen) without shrinking down to narrow
            // close-up cutscene lenses (e.g. 27 deg), even when 3D stereo stays active. When set to Follow (`menu_deg == 0`),
            // clamp to a readable minimum so close-up shots never become tiny.
            let deg = menu_deg;
            let th = if deg > 0 {
                (deg as f32 * 0.5).to_radians().tan().clamp(0.18, 2.5)
            } else {
                (vfov * 0.5).tan().clamp(0.40, 2.0)
            };
            // An opened shot (`open_matte`) has its whole width on it, however narrow the picture is:
            // at the film's own height it would be wider than a headset shows.
            (th * aspect, th)
        } else if fixed_tw > 0.1 {
            (fixed_tw, fixed_tw / aspect)
        } else {
            // Exact 1:1 pinhole match to the title's rendered Vertical FOV (`th = tan(vfov/2)`),
            // with optional direct Horizontal FOV override (`hfov_clamp_deg`).
            let th = ((vfov * 0.5).tan() * fscale.max(0.5)).clamp(0.25, 2.5);
            let tw = if hfov_deg > 0 {
                (hfov_deg as f32 * 0.5).to_radians().tan().clamp(0.35, 3.0)
            } else {
                (th * aspect).clamp(0.35, 3.0)
            };
            (tw, th)
        }
    }
}

/// Fits a separate UI plane of `ui_aspect` (e.g. 16:9) inside the scene's `(tw, th)` tangent
/// box so `vrstereo.hlsl`, `hud_follow`, and `MAP_POINTER_UV` share identical UI coordinates.
fn ui_tangents(tw: f32, th: f32, ui_aspect: f32) -> (f32, f32) {
    if !ui_aspect.is_finite() || ui_aspect <= 1e-4 || th <= 1e-6 {
        return (tw, th);
    }
    let scene_aspect = tw / th;
    if scene_aspect < ui_aspect {
        (tw, tw / ui_aspect)
    } else {
        (th * ui_aspect, th)
    }
}

/// On non-cutscene, non-Photo-Studio floating menus/title/map (`!head_on && !in_cutscene && !photo_open && !overlay_open && display == 0`),
/// widen the fallback floating screen to the UI plane's native aspect (16:9) at the chosen `menu_screen_deg`
/// height so menus fill a readable cinema panel with zero vertical seam behind the pause card and
/// 100% UV alignment on the 3D pause map. Cutscenes and Photo Studio stay un-cropped at native scene aspect.
fn menu_panel_tangents(
    tw: f32,
    th: f32,
    head_on: bool,
    in_cutscene: bool,
    photo_open: bool,
    overlay_open: bool,
    display_mode: u32,
    ui_aspect: Option<f32>,
) -> (f32, f32) {
    if !head_on
        && !in_cutscene
        && !photo_open
        && !overlay_open
        && display_mode == 0
        && let Some(ua) = ui_aspect
        && ua.is_finite()
        && ua > 0.1
    {
        return ((th * ua).clamp(0.25, 3.0), th);
    }
    (tw, th)
}

/// Pure helper for [`hud_viewport_scale`]: returns `None` outside live gameplay (so menus, map,
/// title screen, and cutscenes render at full 100% UI size) and auto-compensates `hud_scale`
/// for narrow headset aspects (1.08:1, 4:3) during live gameplay so vertical text height matches
/// stock `larp-vr` with un-squished 16:9 width and sharper text, clamped cleanly at `1.0`.
fn hud_viewport_scale_for(head_on: bool, base: f32, scene_aspect: f32) -> Option<f32> {
    if !head_on || !base.is_finite() || base >= 0.995 {
        return None;
    }
    const UI_ASPECT: f32 = 3840.0 / 2160.0;
    let aspect = if scene_aspect.is_finite() { scene_aspect.clamp(0.5, 4.0) } else { UI_ASPECT };
    let comp = if aspect < UI_ASPECT { UI_ASPECT / aspect } else { 1.0 };
    let eff = (base * comp).min(1.0);
    (eff < 0.995).then_some(eff)
}

/// Effective viewport scale inside the `3840x2160` UI plane for `draw.rs::vr_hud_viewport`.
/// Returns `None` outside live head-tracked gameplay (pause menus, map, title screen, cutscenes)
/// and whenever the 3D OpenXR HUD quad layer is active (so the quad gets full 100% 4K sharpness).
pub(crate) fn hud_viewport_scale() -> Option<f32> {
    if !active() || crate::overlay::menu_flat() || DISPLAY_MODE.load(Ordering::Relaxed) != 0 {
        return None;
    }
    if HUD_QUAD_ACTIVE.load(Ordering::Acquire) {
        return None;
    }
    let head_on = HEAD_ON.load(Ordering::Acquire) || fake_head_enabled();
    let scene_aspect = SCENE_ASPECT_X10000.load(Ordering::Relaxed) as f32 * 1e-4;
    hud_viewport_scale_for(head_on, hud_scale(), scene_aspect)
}

/// Physical distance (metres) of the 3D OpenXR gameplay HUD quad in `LOCAL` space.
const HUD_QUAD_DIST_M: f32 = 2.0;
/// Downward pitch bias (~5.5 deg, ~15% of panel height) so top-left and top-right HUD,
/// weapon wheel, menu, and map elements drop comfortably into the headset's sweet spot.
const HUD_QUAD_PITCH_BIAS_RAD: f32 = -5.5 * std::f32::consts::PI / 180.0;

/// Computes the 3D `LOCAL`-space `XrPosef`, physical `(width_m, height_m)`, and horizontal
/// half-FOV tangent `quad_tw` for a 16:9 OpenXR quad at [`HUD_QUAD_DIST_M`] with `hfov_deg` width.
fn vr_quad_pose_and_size(
    anchor_pos: [f32; 3],
    panel_yaw: f32,
    panel_pitch: f32,
    hfov_deg: f32,
    ui_aspect: f32,
) -> (openxr::XrPosef, f32, f32, f32) {
    let hy = panel_yaw * 0.5;
    let hp = panel_pitch * 0.5;
    let qy = XrQuaternionf { x: 0.0, y: hy.sin(), z: 0.0, w: hy.cos() };
    let qp = XrQuaternionf { x: hp.sin(), y: 0.0, z: 0.0, w: hp.cos() };
    let q = q_norm(q_mul(qy, qp));
    let fwd = q_rotate(q, [0.0, 0.0, -HUD_QUAD_DIST_M]);
    let pose = openxr::XrPosef {
        orientation: q,
        position: openxr::XrVector3f {
            x: anchor_pos[0] + fwd[0],
            y: anchor_pos[1] + fwd[1],
            z: anchor_pos[2] + fwd[2],
        },
    };
    let quad_tw = (hfov_deg.clamp(30.0, 110.0) * 0.5).to_radians().tan();
    let aspect = if ui_aspect.is_finite() && ui_aspect > 0.2 { ui_aspect } else { 16.0 / 9.0 };
    let width_m = 2.0 * HUD_QUAD_DIST_M * quad_tw;
    let height_m = width_m / aspect;
    (pose, width_m, height_m, quad_tw)
}

/// Computes the 3D `LOCAL`-space `XrPosef`, physical `(width_m, height_m)`, and horizontal
/// half-FOV tangent `quad_tw` for the gameplay HUD quad at [`HUD_QUAD_DIST_M`].
/// `hud_scale` in `[0.30..=1.00]` maps smoothly to `[60..=95]` deg horizontal FOV (`65 deg` at `0.40`).
fn hud_quad_pose_and_size(
    head_pos: [f32; 3],
    panel_yaw: f32,
    panel_pitch: f32,
    hud_scale: f32,
    ui_aspect: f32,
) -> (openxr::XrPosef, f32, f32, f32) {
    let s = hud_scale.clamp(0.30, 1.00);
    let hfov_deg = 45.0 + 50.0 * s;
    vr_quad_pose_and_size(head_pos, panel_yaw, panel_pitch, hfov_deg, ui_aspect)
}

/// Computes the 3D `LOCAL`-space `XrPosef` and physical `(width_m, height_m)` for the
/// Pause Menu / Main Menu / Pause Map 3D panel at [`HUD_QUAD_DIST_M`].
/// `menu_screen_deg = 55` maps to a comfortable `~65 deg` wide 16:9 panel (matching the
/// gameplay 3D HUD panel) rather than ballooning to 85.6 deg.
fn menu_quad_pose_and_size(
    anchor_pos: [f32; 3],
    panel_yaw: f32,
    panel_pitch: f32,
    menu_deg: u32,
    ui_aspect: f32,
) -> (openxr::XrPosef, f32, f32) {
    let deg = if menu_deg > 0 { menu_deg as f32 } else { 55.0 };
    let hfov_deg = (deg * 1.18).clamp(35.0, 105.0);
    let (pose, w, h, _) = vr_quad_pose_and_size(anchor_pos, panel_yaw, panel_pitch, hfov_deg, ui_aspect);
    (pose, w, h)
}

/// Intersects a `LOCAL`-space controller aim ray with a 3D `XrCompositionLayerQuad` facing `+Z`
/// in its pose frame, returning normalized `[u, v]` in `0..=1` (top-left origin) on hit.
fn quad_ray_uv(
    ray_origin: [f32; 3],
    ray_dir: [f32; 3],
    quad_pose: openxr::XrPosef,
    quad_w: f32,
    quad_h: f32,
) -> Option<[f32; 2]> {
    if quad_w <= 1e-3 || quad_h <= 1e-3 {
        return None;
    }
    let inv = q_conj(q_norm(quad_pose.orientation));
    let org = q_rotate(inv, [
        ray_origin[0] - quad_pose.position.x,
        ray_origin[1] - quad_pose.position.y,
        ray_origin[2] - quad_pose.position.z,
    ]);
    let dir = q_rotate(inv, ray_dir);
    if org[2] <= 0.05 || dir[2] >= -0.05 {
        return None;
    }
    let t = -org[2] / dir[2];
    if !(0.05..=10.0).contains(&t) {
        return None;
    }
    let hit_x = org[0] + t * dir[0];
    let hit_y = org[1] + t * dir[1];
    let u = 0.5 + hit_x / quad_w;
    let v = 0.5 - hit_y / quad_h;
    ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then_some([u, v])
}

// Keep each eye's optical center in the same asymmetric frustum passed to
// xrEndFrame. The game camera bounds (tw, th) only control source sampling.
fn native_eye_tangents(fov: openxr::XrFovf) -> [f32; 4] {
    [-fov.angleLeft.tan(), fov.angleRight.tan(), fov.angleUp.tan(), -fov.angleDown.tan()]
}

#[test]
fn native_eye_centers_preserve_asymmetric_headset_views() {
    let eye = |left: f32, right: f32| openxr::XrFovf {
        angleLeft: -left.atan(), angleRight: right.atan(),
        angleUp: 1.2_f32.atan(), angleDown: -0.9_f32.atan(),
    };
    for (view, center) in [
        (eye(1.3, 0.8), 1.3 / 2.1), (eye(0.8, 1.3), 0.8 / 2.1),
        (eye(0.05, 0.95), 0.05), (eye(-0.1, 1.1), -0.1),
    ] {
        let [left, right, top, bottom] = native_eye_tangents(view);
        assert!((left / (left + right) - center).abs() < 1e-6);
        assert!((top - 1.2).abs() < 1e-6 && (bottom - 0.9).abs() < 1e-6);
    }
}

const AFW_MODE: u32 = 6;
const AFW_FG_STEREO: u32 = 5;
const HYBRID:u32=6;
const HYBRID_FG:u32=7;
const ALTERNATE_AER: u32 = 8;
use framegen::alternate::native as native_pair;
pub(crate) mod dual;
#[cfg(test)]
mod native_tests;
pub use dual::{available as dual_pass_available,install as install_dual_pass,record as dual_camera};
const DUAL_PASS:u32=10;
static NATIVE_RATE:AtomicU32=AtomicU32::new(1);
pub fn native_rate()->u32{NATIVE_RATE.load(Ordering::Acquire)}
static NATIVE_DLSS:AtomicBool=AtomicBool::new(false);
pub fn native_dlss()->bool { NATIVE_DLSS.load(Ordering::Acquire) && native_rate()>1 }
pub fn set_native_output(n:u32, dlss:bool) {
    NATIVE_DLSS.store(dlss && n>1,Ordering::Release);
    set_native_rate(n);
}
pub(crate) fn native_selected() -> bool { stereo_mode() == DUAL_PASS }
/// Whether Native Stereo chosen now only works fully after a restart: its
/// RT histories and the way lists are recorded are fixed at the start.
pub fn native_needs_restart() -> bool {
    !crate::xr::enabled_at_launch() || crate::list::thin_on() && !crate::xr::native_deferred_at_launch()
}
pub fn native_stereo() -> bool { stereo_mode() == DUAL_PASS && !screen_view() }
#[cfg(test)]
pub(crate) fn simulate_native_screen(flat: bool) {
    // Only for isolated overlay tests without the game's render hooks.
    STEREO_MODE.store(DUAL_PASS, Ordering::Relaxed);
    SCREEN_VIEW.store(flat, Ordering::Release);
}
pub fn finish_dual_pass_setup() {
    if stereo_mode() == DUAL_PASS && !dual_pass_available() {
        vr_log("vr: Native Stereo unavailable on this image, falling back to Alternate AER");
        set_stereo_mode(ALTERNATE_AER);
    }
}
pub fn set_native_rate(rate:u32){
    let rate=rate.clamp(1,4);
    NATIVE_RATE.store(rate,Ordering::Release);
    vr_log(&format!("vr: Native Dual Pass output {rate}x"));
}
fn native_period(period:std::time::Duration, rate:u32) -> std::time::Duration {
    // Two game presents per real pair, including the fractional 1.5 ticks at 3x.
    period * rate / 2
}
pub fn alternate_selected() -> bool { matches!(stereo_mode(),ALTERNATE_AER|DUAL_PASS) }
pub fn aer_cabin_sr() -> bool {
    AER_CABIN_SR.load(Ordering::Relaxed)
}
pub fn set_aer_cabin_sr(on: bool) {
    AER_CABIN_SR.store(on, Ordering::Relaxed);
}
pub(crate) fn aer_cabin_view() -> bool {
    let mode = stereo_mode();
    (mode == ALTERNATE_AER || (matches!(mode, 2 | AFW_FG_STEREO) && aer_cabin_sr()))
        && in_vehicle() && !third_person_active() && !in_cutscene() && !screen_view()
}
pub fn hybrid_selected()->bool { matches!(stereo_mode(),HYBRID|HYBRID_FG) }
/// Both post-reconstruction modes share the per-eye generator and cadence.
pub(crate) fn pd_fg_selected() -> bool {
    stereo_mode() == AFW_FG_STEREO
}

pub fn afw_fg_selected() -> bool {
    matches!(stereo_mode(),AFW_FG_STEREO|HYBRID_FG)
}

fn frame_gen_preference(mode: u32) -> u32 {
    if mode <= 4 { mode } else { 0 }
}

// Derive the effective mode on every path, including startup and INI reload.
// Never write the temporary AER override over the user's other modes' preference.
fn effective_ofxr(stereo: u32, preference: u32) -> u32 {
    if matches!(stereo, 2 | AFW_FG_STEREO | HYBRID | HYBRID_FG) { AFW_MODE } else { preference }
}

pub fn ofxr_mode() -> u32 {
    effective_ofxr(stereo_mode(), OFXR_MODE.load(Ordering::Relaxed))
}
pub fn set_ofxr_mode(mode: u32) {
    OFXR_MODE.store(frame_gen_preference(mode), Ordering::Relaxed);
}
/// Whether DLSS Frame Generation should run in the current VR OFXR mode (consistent across ALL
/// VR stereo modes: Depth 3D, True Stereo AER, Synced Sequential, and Mono 2D VR).
pub fn ofxr_allow_dlssfg() -> bool {
    // Alternate AER / Native Stereo own frame generation via `ofxr_ofa`. Never spin up
    // NGX DLSS-G even during flat startup/menus/cutscenes, because `nvngx_dlssg.dll`
    // permanently retains its ~195-300 MB GPU heap for the lifetime of the process.
    if alternate_selected() {
        return false;
    }
    // 20 GB+ cards (RTX 5090/4090/3090) have room for the title's DLSS-G next to the two idle
    // per-eye post-FG features, so cutscenes get frame generation in AFW/Hybrid + DLSS FG too.
    let roomy = crate::host::VRAM_MIB.load(Ordering::Relaxed) >= 20 * 1024;
    if screen_view() && (!afw_fg_selected() || roomy) {
        // Cutscenes and menus in non-post-FG two-eye modes show one flat image, like Depth 3D:
        // let the title's own DLSS-FG fill the refreshes. Skip this in AFW/Hybrid + DLSS FG so
        // we never keep a 3rd full-res NGX DLSS-G feature (~500-700 MB VRAM) resident alongside
        // the two per-eye post-FG features on 16 GB GPUs.
        return matches!(frame_gen_preference(OFXR_MODE.load(Ordering::Relaxed)), 0 | 1 | 2);
    }
    matches!(ofxr_mode(), 0 | 1 | 2)
}

/// A two-eye mode (AER, Hybrid, Synced) is showing the flat screen: a cutscene, the title
/// screen or a menu with head tracking off. Set by the worker every frame.
static SCREEN_VIEW: AtomicBool = AtomicBool::new(false);
pub fn screen_view() -> bool {
    SCREEN_VIEW.load(Ordering::Relaxed)
}
/// Whether DLSS-FG should use pure per-eye RTX Optical Flow (OFA) with zeroed game MVs
/// (`DLSSG.MvecScale = 0`, `CameraMotionIncluded = 0`) so cross-eye MVs never warp L/R eyes.
pub fn ofxr_use_optical_flow() -> bool {
    match ofxr_mode() {
        0 => stereo_true() && !(alternate_selected() && screen_view()),
        1 => true,
        _ => false,
    }
}
/// Whether 3D depth-based translational ASW should run in `vr_worker_thread`.
pub fn ofxr_allow_asw() -> bool {
    !alternate_selected() && ofxr_mode() != 4
}
pub fn set_stereo_mode(mode: u32) {
    let mode = if mode == DUAL_PASS && dual_pass_available() || mode == ALTERNATE_AER { mode } else { mode.min(HYBRID_FG) };
    if mode!=stereo_mode() && (mode==DUAL_PASS || stereo_mode()==DUAL_PASS) {
        dual::reset();
    }
    if mode != stereo_mode() {
        if mode == 3 {
            // Re-enter Synced on the live left pass, before any frozen right pass.
            SYNCED_PASS.store(0, Ordering::Release);
        }
        crate::xr::reset_camera_pairing();
        STEREO_MODE.store(mode, Ordering::Relaxed);
    }
}
pub fn stereo_converged() -> bool {
    STEREO_MODE.load(Ordering::Relaxed) == 1
}
pub fn stereo_aer() -> bool {
    matches!(stereo_mode(), 2 | AFW_FG_STEREO | HYBRID | HYBRID_FG | ALTERNATE_AER | DUAL_PASS)
}
pub fn stereo_synced() -> bool {
    STEREO_MODE.load(Ordering::Relaxed) == 3
}
pub fn stereo_mono() -> bool {
    STEREO_MODE.load(Ordering::Relaxed) == 4
}
/// True when either True Geometric Stereo mode (AER or Synced Sequential) is active.
pub fn stereo_true() -> bool {
    matches!(stereo_mode(), 2 | 3 | AFW_FG_STEREO | HYBRID | HYBRID_FG | ALTERNATE_AER | DUAL_PASS)
}
pub fn synced_next_pass() -> u32 {
    let next = SYNCED_PASS.fetch_add(1, Ordering::AcqRel) & 1;
    next
}
pub fn set_synced_freeze_active(on: bool) {
    SYNCED_FREEZE_ACTIVE.store(on, Ordering::Release);
}
pub fn synced_freeze_active() -> bool {
    SYNCED_FREEZE_ACTIVE.load(Ordering::Acquire)
}
pub fn aer_swap_eyes() -> bool {
    AER_SWAP_EYES.load(Ordering::Relaxed)
}
pub fn set_aer_swap_eyes(swap: bool) {
    AER_SWAP_EYES.store(swap, Ordering::Relaxed);
}
pub fn aer_motion_recovery() -> bool {
    AER_MOTION_RECOVERY.load(Ordering::Relaxed)
}
pub fn set_aer_motion_recovery(on: bool) {
    AER_MOTION_RECOVERY.store(on, Ordering::Relaxed);
}
pub fn set_stereo_converged(on: bool) {
    STEREO_MODE.store(u32::from(on), Ordering::Relaxed);
}
/// Called once per game frame from `larp-hle::vrcam::propagate_cam_frame_hook`.
/// When True Stereo (AER or Synced Sequential) is active, returns `Some((eye_0_or_1, signed_half_ipd_metres))`
/// so the title renders alternating Left (`-IPD/2`) and Right (`+IPD/2`) geometric eye cameras!
pub fn aer_next_eye_shift() -> Option<(u32, f32)> {
    if !stereo_true() || !stereo_on_live() {
        return None;
    }
    if native_stereo() {return Some((0,0.0));}
    let ipd_m = effective_ipd_m();
    if ipd_m <= 1e-5 {
        return None;
    }
    let eye = if stereo_synced() {
        // In Synced Sequential, Pass 0 (live sim) = Left (0) and Pass 1 (frozen sim) = Right (1).
        u32::from(SYNCED_FREEZE_ACTIVE.load(Ordering::Acquire))
    } else {
        AER_EYE_SEQ.fetch_add(1, Ordering::Relaxed) & 1
    };
    let shifts = effective_eye_shifts_m();
    let shift = if eye == 0 { shifts[0] } else { shifts[1] };
    Some((eye, shift))
}
pub fn head_gain() -> f32 {
    HEAD_GAIN_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_head_gain(g: f32) {
    HEAD_GAIN_X100.store((g.clamp(0.25, 6.0) * 100.0).round() as u32, Ordering::Relaxed);
}
pub fn atw_delay_ms() -> u32 {
    ATW_DELAY_MS.load(Ordering::Relaxed)
}
pub fn set_atw_delay_ms(ms: u32) {
    ATW_DELAY_MS.store(ms.clamp(0, 120), Ordering::Relaxed);
}
pub fn six_dof() -> bool {
    SIX_DOF.load(Ordering::Relaxed)
}
pub fn set_six_dof(on: bool) {
    SIX_DOF.store(on, Ordering::Relaxed);
    if !on {
        for a in &SIX_DOF_OFFSET_01MM {
            a.store(0, Ordering::Relaxed);
        }
    }
}
pub fn motion_controls() -> bool {
    MOTION_CONTROLS.load(Ordering::Relaxed)
}
pub fn set_motion_controls(on: bool) {
    MOTION_CONTROLS.store(on, Ordering::Relaxed);
}
pub fn content_filter() -> bool {
    CONTENT_FILTER.load(Ordering::Relaxed)
}
pub fn set_content_filter(on: bool) {
    CONTENT_FILTER.store(on, Ordering::Relaxed);
}
pub fn no_nudity() -> bool {
    NO_NUDITY.load(Ordering::Relaxed)
}
pub fn set_no_nudity(on: bool) {
    NO_NUDITY.store(on, Ordering::Relaxed);
}
pub fn hud_scale() -> f32 {
    HUD_SCALE_X100.load(Ordering::Relaxed) as f32 * 0.01
}
pub fn set_hud_scale(s: f32) {
    HUD_SCALE_X100.store((s.clamp(0.30, 1.00) * 100.0).round() as u32, Ordering::Relaxed);
}
/// `LARP_VR_ROOMSTEP=0` disables true roomscale follow-step locomotion (on by default).
fn roomstep_enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_VR_ROOMSTEP")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

/// Virtual left-stick `(right, forward)` from physical roomscale stepping (read by `gameinput.rs`).
pub fn room_step_stick() -> (f32, f32) {
    if !head_tracking_live() || !six_dof() || in_vehicle() {
        return (0.0, 0.0);
    }
    (
        ROOM_STEP_STICK_1E4[0].load(Ordering::Relaxed) as f32 * 1e-4,
        ROOM_STEP_STICK_1E4[1].load(Ordering::Relaxed) as f32 * 1e-4,
    )
}

/// Smoothly pulls horizontal `ref_pos` (`x, z`) toward `hold_pos` (leaving vertical `y` anchored
/// for 1:1 crouching) and returns the matching head-yaw-local virtual left-stick `(right, forward)`.
/// When the player stops walking, `ref_pos` catches up and the stick decays back to `(0, 0)`.
fn advance_room_step(rp: &mut [f32; 3], hold_pos: [f32; 3], head_q: XrQuaternionf, dt_s: f32) -> (f32, f32) {
    let dx = hold_pos[0] - rp[0];
    let dz = hold_pos[2] - rp[2];
    if !dx.is_finite() || !dz.is_finite() {
        return (0.0, 0.0);
    }
    let dist = (dx * dx + dz * dz).sqrt();
    const DEAD_M: f32 = 0.12; // 12 cm lean/sway deadzone
    if dist <= DEAD_M + 1e-4 {
        return (0.0, 0.0);
    }
    if dist >= 2.5 {
        // Tracking jump/teleport: re-anchor without walking.
        rp[0] = hold_pos[0];
        rp[2] = hold_pos[2];
        return (0.0, 0.0);
    }
    let excess = dist - DEAD_M;
    let pull_rate = (excess / 0.25).clamp(0.15, 1.0);
    let step_m = (pull_rate * 1.4 * dt_s).min(excess);
    let nx = dx / dist;
    let nz = dz / dist;
    rp[0] += nx * step_m;
    rp[2] += nz * step_m;

    let fwd_h = q_rotate(head_q, [0.0, 0.0, -1.0]);
    let fl = (fwd_h[0] * fwd_h[0] + fwd_h[2] * fwd_h[2]).sqrt();
    if fl <= 1e-4 {
        return (0.0, 0.0);
    }
    let fx = fwd_h[0] / fl;
    let fz = fwd_h[2] / fl;
    let rx_dir = -fz;
    let rz_dir = fx;
    (
        ((nx * rx_dir + nz * rz_dir) * pull_rate).clamp(-1.0, 1.0),
        ((nx * fx + nz * fz) * pull_rate).clamp(-1.0, 1.0),
    )
}

/// The published head offset with the room position it stands for, written and read as one: a
/// camera stamped with the position of another tick would make Late Head Warp shake.
static SIX_DOF_EYE: Mutex<Option<([f32; 3], [f32; 3])>> = Mutex::new(None);
/// `six_dof_offset` and the head position behind it (LOCAL metres), None while the head does not
/// move the camera.
pub fn six_dof_sample() -> ([f32; 3], Option<[f32; 3]>) {
    match *SIX_DOF_EYE.lock().unwrap_or_else(|e| e.into_inner()) {
        Some((offset, eye)) if six_dof() => (offset, Some(eye)),
        _ => (six_dof_offset(), None),
    }
}
pub fn six_dof_offset() -> [f32; 3] {
    if !head_tracking_live() || !six_dof() {
        return [0.0; 3];
    }
    [
        SIX_DOF_OFFSET_01MM[0].load(Ordering::Relaxed) as f32 * 1e-4,
        SIX_DOF_OFFSET_01MM[1].load(Ordering::Relaxed) as f32 * 1e-4,
        SIX_DOF_OFFSET_01MM[2].load(Ordering::Relaxed) as f32 * 1e-4,
    ]
}
/// Whether the title's camera goes with the weapon in the hand, and the view with the head alone.
pub fn view_decoupled() -> bool {
    head_tracking_live() && motion_controls() && GUN_AIM_DECOUPLED.load(Ordering::Acquire)
}
/// On foot in first person the right stick's click is not the title's "look behind", which only
/// turns the view against the head there. It drops the magazine instead (`larp-hle` gunplay).
pub fn look_behind_off() -> bool {
    head_tracking_live() && !third_person_active() && !in_vehicle()
}
pub fn recenter() {
    RECENTER_REQ.store(true, Ordering::Release);
}
pub fn frames_submitted() -> u64 {
    FRAMES_SUBMITTED.load(Ordering::Relaxed)
}

pub fn log_msg(msg: &str) {
    vr_log(msg);
}

static LAST_CAM_HOOK_MS: AtomicU64 = AtomicU64::new(0);
static START_INSTANT: OnceLock<std::time::Instant> = OnceLock::new();

pub(crate) fn elapsed_ms() -> u64 {
    START_INSTANT.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + 1
}

/// Called by `larp-hle::mousehook` whenever the title's look camera polls input.
pub fn mark_camera_hook_live() {
    LAST_CAM_HOOK_MS.store(elapsed_ms(), Ordering::Relaxed);
}

pub(crate) fn camera_hook_recently_live() -> bool {
    let last = LAST_CAM_HOOK_MS.load(Ordering::Relaxed);
    last != 0 && elapsed_ms().saturating_sub(last) < 1500
}

fn fake_head_enabled() -> bool {
    static FAKE: OnceLock<bool> = OnceLock::new();
    *FAKE.get_or_init(|| parse_bool_env("LARP_VR_FAKE_HEAD", false))
}

/// The menu cannot be drawn in the world: it has its flat screen again.
static MENU_FAILED: AtomicBool = AtomicBool::new(false);
/// Whether the settings menu hangs in the live world while it is open. It does wherever the world is
/// shown around the player; over the title's own flat screens it is one, too.
pub(crate) fn menu_hangs() -> bool {
    menu_in_world() != 0
        && active()
        && DISPLAY_MODE.load(Ordering::Relaxed) == 0
        && !MENU_FAILED.load(Ordering::Relaxed)
        && !vivr::selected()
        && camera_hook_recently_live()
        && !menu_screen_open()
        && !photo_mode_open()
        && !flat_cutscene()
}
/// Whether the settings menu is open: the hands and buttons are for it alone.
pub fn menu_open() -> bool {
    crate::overlay::menu_shown()
}

pub fn head_tracking_live() -> bool {
    (HEAD_LIVE.load(Ordering::Relaxed) || fake_head_enabled()) && DISPLAY_MODE.load(Ordering::Relaxed) == 0 && !crate::overlay::menu_flat()
}

/// True only during live head-tracked VR gameplay (false on Pause Menu, Map, Photo Studio,
/// Title Screen, Cutscenes, F10 overlay, and 3D Screen modes) so `vrcam` and `mouselook`
/// hand 100% of camera orientation, FOV, Depth of Field, and stick input back to the title.
pub fn head_on_live() -> bool {
    (HEAD_ON.load(Ordering::Acquire) || fake_head_enabled())
        && DISPLAY_MODE.load(Ordering::Relaxed) == 0
        && !crate::overlay::menu_flat()
        && !menu_screen_open()
        && !photo_mode_open()
}
pub fn stereo_on_live() -> bool {
    (STEREO_ON.load(Ordering::Acquire) || fake_head_enabled())
        && !crate::overlay::menu_flat()
        && !menu_screen_open()
        && !photo_mode_open()
}

/// Optional automated frame capture (`LARP_VR_CAPTURE_DIR=<dir>`) for offline visual verification
/// of Left/Right stereo frames (both real and DLSS-FG generated) directly from the VR ring slot.
fn maybe_capture_vr_slot(
    host: &crate::host::Host,
    slot_tex: &ID3D12Resource,
    copy_fence: &ID3D12Fence,
    copy_fval: u64,
    explicit_eye: Option<usize>,
    fg_frac: f32,
) {
    static CAP_DIR: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
    let Some(dir) = CAP_DIR.get_or_init(|| {
        std::env::var_os("LARP_VR_CAPTURE_DIR")
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from)
    }) else {
        return;
    };
    static SEEN_EYE1: AtomicBool = AtomicBool::new(false);
    static CAPTURED: AtomicU32 = AtomicU32::new(0);
    let max_count: u32 = std::env::var("LARP_VR_CAPTURE_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(6);
    if CAPTURED.load(Ordering::Relaxed) >= max_count {
        return;
    }
    let Some(cam) = crate::dlssfg::current_camera() else {
        return;
    };
    if !head_tracking_live() {
        return;
    }
    let eye = explicit_eye.map_or(cam.near.to_bits() & 1, |e| (e & 1) as u32);
    if eye == 1 {
        SEEN_EYE1.store(true, Ordering::Relaxed);
    }
    if stereo_true() && !SEEN_EYE1.load(Ordering::Relaxed) {
        return;
    }
    // Wait until past the 27-deg intro cutscene so we capture live 90-deg gameplay!
    if cam.fov_degrees < 70.0 {
        return;
    }
    let start_frame: u64 = std::env::var("LARP_VR_CAPTURE_START")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(400);
    let sr_n = crate::dlss::sr_dispatches();
    if sr_n < start_frame {
        return;
    }
    let idx = CAPTURED.fetch_add(1, Ordering::Relaxed);
    if idx >= max_count {
        return;
    }
    // Wait for the VR ring copy to finish first.
    unsafe {
        if copy_fence.GetCompletedValue() < copy_fval {
            if let Ok(ev) = windows::Win32::System::Threading::CreateEventW(None, false, false, None) {
                let _ = copy_fence.SetEventOnCompletion(copy_fval, ev);
                let _ = windows::Win32::System::Threading::WaitForSingleObject(ev, 5000);
                let _ = windows::Win32::Foundation::CloseHandle(ev);
            }
        }
    }
    if idx == 0 {
        crate::dlss::probe_stereo_mvec(host);
    }
    let _ = std::fs::create_dir_all(dir);
    let kind = if fg_frac < 0.999 { "gen" } else { "real" };
    let out_path = dir.join(format!("f{idx:03}_eye{eye}_{kind}.bmp"));
    if let Err(e) = dump_slot_bmp(host, slot_tex, &out_path) {
        vr_log(&format!("vr: capture {out_path:?} failed: {e}"));
    } else {
        vr_log(&format!("vr: captured {out_path:?} (sr={sr_n}, eye={eye}, kind={kind})"));
    }
}

fn dump_slot_bmp(
    host: &crate::host::Host,
    slot_tex: &ID3D12Resource,
    path: &std::path::Path,
) -> Result<(), String> {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    };
    let desc = unsafe { slot_tex.GetDesc() };
    let w = desc.Width as u32;
    let h = desc.Height;
    let fmt = desc.Format;
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut num_rows = 0u32;
    let mut row_bytes = 0u64;
    let mut total_bytes = 0u64;
    unsafe {
        host.device.GetCopyableFootprints(
            &desc,
            0,
            1,
            0,
            Some(&mut footprint),
            Some(&mut num_rows),
            Some(&mut row_bytes),
            Some(&mut total_bytes),
        );
    }
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
    let buf_desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: total_bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut rb: Option<ID3D12Resource> = None;
    unsafe {
        host.device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buf_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut rb)
            .map_err(|e| format!("readback alloc: {e}"))?;
    }
    let rb = rb.ok_or_else(|| "readback none".to_owned())?;
    let alloc: ID3D12CommandAllocator = unsafe { host.device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }
        .map_err(|e| format!("alloc: {e}"))?;
    let list: ID3D12GraphicsCommandList = unsafe { host.device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None) }
        .map_err(|e| format!("list: {e}"))?;
    unsafe {
        let mut to_src = [D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(Some(slot_tex.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                    StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE,
                }),
            },
        }];
        list.ResourceBarrier(&to_src);
        let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(rb.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
        };
        let src_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(slot_tex.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        list.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
        let mut to_psr = [D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    pResource: std::mem::ManuallyDrop::new(Some(slot_tex.clone())),
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: D3D12_RESOURCE_STATE_COPY_SOURCE,
                    StateAfter: D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                }),
            },
        }];
        list.ResourceBarrier(&to_psr);
        let t0 = &mut *to_src[0].Anonymous.Transition;
        std::mem::ManuallyDrop::drop(&mut t0.pResource);
        std::mem::ManuallyDrop::drop(&mut to_src[0].Anonymous.Transition);
        let t1 = &mut *to_psr[0].Anonymous.Transition;
        std::mem::ManuallyDrop::drop(&mut t1.pResource);
        std::mem::ManuallyDrop::drop(&mut to_psr[0].Anonymous.Transition);
        let mut dl = dst_loc;
        let mut sl = src_loc;
        std::mem::ManuallyDrop::drop(&mut dl.pResource);
        std::mem::ManuallyDrop::drop(&mut sl.pResource);
        list.Close().map_err(|e| format!("close: {e}"))?;
        let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| format!("fence: {e}"))?;
        let ev = windows::Win32::System::Threading::CreateEventW(None, false, false, None).map_err(|e| format!("event: {e}"))?;
        host.run_own(&list, &fence, 1).map_err(|e| format!("run_own: {e}"))?;
        if fence.GetCompletedValue() < 1 {
            let _ = fence.SetEventOnCompletion(1, ev);
            let _ = windows::Win32::System::Threading::WaitForSingleObject(ev, 5000);
        }
        let _ = windows::Win32::Foundation::CloseHandle(ev);
    }

    let mut mapped: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe { rb.Map(0, None, Some(&mut mapped)).map_err(|e| format!("map: {e}"))? };
    let pitch = footprint.Footprint.RowPitch as usize;
    let src_bytes = unsafe { std::slice::from_raw_parts(mapped as *const u8, total_bytes as usize) };
    let bmp_stride = ((w as usize) * 3 + 3) & !3;
    let pixel_bytes = bmp_stride * (h as usize);
    let file_size = 54 + pixel_bytes;
    let mut out = vec![0u8; file_size];
    out[0..2].copy_from_slice(b"BM");
    out[2..6].copy_from_slice(&(file_size as u32).to_le_bytes());
    out[10..14].copy_from_slice(&54u32.to_le_bytes());
    out[14..18].copy_from_slice(&40u32.to_le_bytes());
    out[18..22].copy_from_slice(&(w as i32).to_le_bytes());
    out[22..26].copy_from_slice(&(-(h as i32)).to_le_bytes()); // top-down BMP
    out[26..28].copy_from_slice(&1u16.to_le_bytes());
    out[28..30].copy_from_slice(&24u16.to_le_bytes());
    out[34..38].copy_from_slice(&(pixel_bytes as u32).to_le_bytes());

    for y in 0..(h as usize) {
        let srow = &src_bytes[y * pitch..y * pitch + (w as usize) * 4];
        let drow = &mut out[54 + y * bmp_stride..54 + y * bmp_stride + (w as usize) * 3];
        match fmt {
            DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => {
                for x in 0..(w as usize) {
                    drow[x * 3] = srow[x * 4];
                    drow[x * 3 + 1] = srow[x * 4 + 1];
                    drow[x * 3 + 2] = srow[x * 4 + 2];
                }
            }
            DXGI_FORMAT_R10G10B10A2_UNORM => {
                for x in 0..(w as usize) {
                    let v = u32::from_le_bytes([srow[x * 4], srow[x * 4 + 1], srow[x * 4 + 2], srow[x * 4 + 3]]);
                    let r = ((v & 0x3FF) >> 2) as u8;
                    let g = (((v >> 10) & 0x3FF) >> 2) as u8;
                    let b = (((v >> 20) & 0x3FF) >> 2) as u8;
                    drow[x * 3] = b;
                    drow[x * 3 + 1] = g;
                    drow[x * 3 + 2] = r;
                }
            }
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | _ => {
                for x in 0..(w as usize) {
                    drow[x * 3] = srow[x * 4 + 2];
                    drow[x * 3 + 1] = srow[x * 4 + 1];
                    drow[x * 3 + 2] = srow[x * 4];
                }
            }
        }
    }
    unsafe { rb.Unmap(0, None) };
    std::fs::write(path, &out).map_err(|e| format!("write: {e}"))?;
    Ok(())
}

pub fn take_head_delta() -> (f32, f32) {
    if !head_tracking_live() {
        return (0.0, 0.0);
    }
    let dy = HEAD_DYAW_URAD.swap(0, Ordering::AcqRel);
    let dp = HEAD_DPITCH_URAD.swap(0, Ordering::AcqRel);
    (dy as f32 * 1e-6, dp as f32 * 1e-6)
}

fn record_pose_sample(now_ms: u64, q: XrQuaternionf) {
    let mut h = POSE_HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    h.push_back((now_ms, q));
    while h.len() > 64 {
        h.pop_front();
    }
}

fn q_nlerp(a: XrQuaternionf, b: XrQuaternionf, t: f32) -> XrQuaternionf {
    let dot = a.x * b.x + a.y * b.y + a.z * b.z + a.w * b.w;
    let s = if dot < 0.0 { -1.0 } else { 1.0 };
    let u = 1.0 - t;
    let v = t * s;
    q_norm(XrQuaternionf {
        x: a.x * u + b.x * v,
        y: a.y * u + b.y * v,
        z: a.z * u + b.z * v,
        w: a.w * u + b.w * v,
    })
}

fn lookup_pose_at(target_ms: u64, fallback: XrQuaternionf) -> XrQuaternionf {
    let h = POSE_HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    if h.is_empty() {
        return fallback;
    }
    if target_ms <= h.front().unwrap().0 {
        return h.front().unwrap().1;
    }
    if target_ms >= h.back().unwrap().0 {
        return h.back().unwrap().1;
    }
    // Find bracketing samples (t0 <= target_ms <= t1) and smoothly interpolate
    // so OpenXR ATW never sees 11-14 ms discrete pose quantization steps.
    let mut prev: Option<(u64, XrQuaternionf)> = None;
    for &(t, q) in h.iter().rev() {
        if t <= target_ms {
            if let Some((t1, q1)) = prev {
                let span = t1.saturating_sub(t);
                if span > 0 {
                    let frac = (target_ms.saturating_sub(t) as f32 / span as f32).clamp(0.0, 1.0);
                    return q_nlerp(q, q1, frac);
                }
            }
            return q;
        }
        prev = Some((t, q));
    }
    fallback
}

pub fn clear_head_delta() {
    HEAD_DYAW_URAD.store(0, Ordering::Relaxed);
    HEAD_DPITCH_URAD.store(0, Ordering::Relaxed);
    CAM_REM_YAW_URAD.store(0, Ordering::Relaxed);
    CAM_REM_PITCH_URAD.store(0, Ordering::Relaxed);
}

// ---------------------------------------------------------------------------
// Depth snapshot passed from `crate::dlssfg` on each submitted upscaler dispatch
// ---------------------------------------------------------------------------

/// The recording order of the SR dispatch, independent of the order in
/// which the title submits its command lists. The camera tag wraps at 64.
#[derive(Clone, Copy)]
pub(crate) struct MotionStamp {
    pub recording: u64,
    pub middle: Option<u8>,
}

#[derive(Clone)]
pub(crate) struct DepthSnapshot {
    pub reset: bool,
    pub depth: Option<Arc<ID3D12Resource>>,
    pub motion: Option<Arc<ID3D12Resource>>,
    pub motion_stamp: Option<MotionStamp>,
    pub motion_scale: [f32; 2],
    pub jitter: [f32; 2],
    pub vectors_jittered: bool,
    pub render: [u32; 2],
    pub near: f32,
    pub far: f32,
    pub fov_rad: f32,
    pub depth_inverted: bool,
    /// Actual in-game camera pitch (radians, +up / -down) read from the title's live Camera matrix,
    /// used for closed-loop absolute horizon locking so pitch never drifts after fights/animations.
    pub game_pitch_rad: Option<f32>,
    /// Live 4x4 `grcViewport` camera matrix (rows: right, up, back, world pos) for AER ASW motion reprojection.
    pub cam_mtx: Option<[[f32; 4]; 4]>,
    /// Monotonic sequence number assigned in `update_depth` for `CS_Splat` caching.
    pub seq: u64,
}

// The producer, pending eye queues and VR GPU submission each hold a lease.
type CopyPool = Mutex<Vec<Arc<ID3D12Resource>>>;
static VR_DEPTH_RING: CopyPool = Mutex::new(Vec::new());
static VR_MOTION_RING: CopyPool = Mutex::new(Vec::new());
// Raw AFW/OSR copies and writable SR guides can have different formats.
// They coexist on the same frame and must not evict each other's slots.
static VR_CABIN_RING: CopyPool = Mutex::new(Vec::new());

pub(crate) fn afw_enabled() -> bool {
    stereo_aer() && !alternate_selected() && crate::dlssfg::generated_each() == 0
}

pub(crate) fn valid_afw_vectors(vectors: &ID3D12Resource, render: [u32; 2]) -> bool {
    let d = unsafe { vectors.GetDesc() };
    d.Dimension == D3D12_RESOURCE_DIMENSION_TEXTURE2D
        && d.SampleDesc.Count == 1 && d.MipLevels == 1 && d.DepthOrArraySize == 1
        && render[0] > 0 && render[1] > 0
        && d.Width >= u64::from(render[0]) && d.Height >= render[1]
        && stereo::motion_format(d.Format).is_some()
}

// Hybrid must never fall through to presenting two unrelated raw eyes.
// Keep stereo with current depth alone during a history reset. If the game
// stops supplying depth, hold one consistent eye for both views temporarily.
#[derive(Clone, Copy, PartialEq, Debug)]
enum HybridPath { Pair, Fresh, Shared }
fn hybrid_path(pair:bool, depth:bool)->HybridPath {
    if pair { HybridPath::Pair } else if depth { HybridPath::Fresh } else { HybridPath::Shared }
}
#[derive(Default)]
struct HybridFov { last:Option<(u64,f32)> }
impl HybridFov {
    fn observe(&mut self,now:u64,measured:f32,has_depth:bool)->f32 {
        if !has_depth && let Some((at,prev))=self.last
            && now.saturating_sub(at)<120 && (measured-prev).abs()>0.12 {
            return prev;
        }
        self.last=Some((now,measured));
        measured
    }
}

fn afw_pair(old: &DepthSnapshot, new: &DepthSnapshot, hybrid:bool) -> bool {
    old.seq.checked_add(1) == Some(new.seq)
        && old.render == new.render
        && old.depth_inverted == new.depth_inverted
        && (old.fov_rad - new.fov_rad).abs() < 0.01
        && (old.near - new.near).abs() < 0.001
        && old.depth.is_some() && new.depth.is_some()
        && (if hybrid { !new.reset } else { new.motion.is_some() })
}

#[derive(Default)]
struct SubmittedDepth {
    seq: u64,
    snapshot: Option<DepthSnapshot>,
}
static LATEST_DEPTH: Mutex<SubmittedDepth> = Mutex::new(SubmittedDepth { seq: 0, snapshot: None });

pub(crate) fn invalidate_depth() {
    let mut g = LATEST_DEPTH.lock().unwrap_or_else(|e| e.into_inner());
    g.seq += 1;
    g.snapshot = None;
}

pub(crate) fn record_vr_copy(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    src: &ID3D12Resource,
    motion: bool,
) -> Option<Arc<ID3D12Resource>> {
    let dst = lease_vr_copy(device, src, motion, false)?;
    unsafe {
        list.ResourceBarrier(&[transition(
            &dst,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_COPY_DEST,
        )]);
        list.CopyResource(dst.as_ref(), src);
        list.ResourceBarrier(&[transition(
            &dst,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
        )]);
    }
    Some(dst)
}

// Cabin synthesis writes directly to a motion lease. Its lifetime and
// capacity limits are identical to the regular SR vector snapshot.
pub(crate) fn lease_vr_copy(
    device: &ID3D12Device,
    src: &ID3D12Resource,
    motion: bool,
    writable: bool,
) -> Option<Arc<ID3D12Resource>> {
    let desc = unsafe { src.GetDesc() };
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
    let flags = if writable {
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
    } else {
        desc.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL
    };
    // The VR copy is sampled as an SRV even when the game supplied a typed DSV.
    use windows::Win32::Graphics::Dxgi::Common::*;
    let format = match desc.Format {
        DXGI_FORMAT_D32_FLOAT => DXGI_FORMAT_R32_TYPELESS,
        DXGI_FORMAT_D16_UNORM => DXGI_FORMAT_R16_TYPELESS,
        DXGI_FORMAT_D24_UNORM_S8_UINT => DXGI_FORMAT_R24G8_TYPELESS,
        DXGI_FORMAT_D32_FLOAT_S8X24_UINT => DXGI_FORMAT_R32G8X24_TYPELESS,
        // Queued guides can cross an F10 switch. Both paths accept the typed
        // SRV format and CopyResource preserves the original motion samples.
        other if motion && (matches!(stereo_mode(), 2 | AFW_FG_STEREO) || (native_stereo() && native_dlss())) =>
            stereo::motion_format(other).unwrap_or(other),
        other => other,
    };
    let pool = match (motion, writable) {
        (true, true) => &VR_CABIN_RING,
        (true, false) => &VR_MOTION_RING,
        (false, _) => &VR_DEPTH_RING,
    };
    let mut slots = pool.lock().unwrap_or_else(|e| e.into_inner());
    // Two six-frame queues plus in-flight work. Skip under pressure instead of
    // overwriting an input still being sampled on another command queue.
    slots.retain(|res| {
        let d = unsafe { res.GetDesc() };
        d.Width == desc.Width && d.Height == desc.Height && d.Format == format
            && (d.Flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL) == (flags & D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL)
            && (!writable || d.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS))
    });
    let dst = if let Some(idle) = slots.iter().find(|r| Arc::strong_count(r) == 1) {
        idle.clone()
    } else {
        if slots.len() >= 16 {
            return None;
        }
        let tex = Arc::new(create_copy_texture_with_flags(
            device, desc.Width as u32, desc.Height, format, flags,
        ).ok()?);
        slots.push(tex.clone());
        tex
    };
    Some(dst)
}

pub(crate) fn update_depth(mut snap: DepthSnapshot) {
    if !active() {
        return;
    }
    let mut g = LATEST_DEPTH.lock().unwrap_or_else(|e| e.into_inner());
    // Publish the sequence and its textures in the same critical section.
    g.seq += 1;
    if RESET_NEXT_GUIDE.swap(false, Ordering::AcqRel) {
        snap.reset = true;
    }
    snap.seq = g.seq;
    g.snapshot = Some(snap);
}

fn latest_depth() -> Option<DepthSnapshot> {
    LATEST_DEPTH.lock().unwrap_or_else(|e| e.into_inner()).snapshot.clone()
}

// ---------------------------------------------------------------------------
// Quaternion & orientation math (OpenXR right-handed Y-up, -Z forward)
// ---------------------------------------------------------------------------

fn q_norm(q: XrQuaternionf) -> XrQuaternionf {
    let l = (q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w).sqrt();
    if l < 1e-6 {
        XrQuaternionf::IDENTITY
    } else {
        XrQuaternionf { x: q.x / l, y: q.y / l, z: q.z / l, w: q.w / l }
    }
}

fn q_conj(q: XrQuaternionf) -> XrQuaternionf {
    XrQuaternionf { x: -q.x, y: -q.y, z: -q.z, w: q.w }
}

fn q_mul(a: XrQuaternionf, b: XrQuaternionf) -> XrQuaternionf {
    XrQuaternionf {
        x: a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        y: a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        z: a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        w: a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    }
}

fn q_rotate(q: XrQuaternionf, v: [f32; 3]) -> [f32; 3] {
    let tx = 2.0 * (q.y * v[2] - q.z * v[1]);
    let ty = 2.0 * (q.z * v[0] - q.x * v[2]);
    let tz = 2.0 * (q.x * v[1] - q.y * v[0]);
    [
        v[0] + q.w * tx + (q.y * tz - q.z * ty),
        v[1] + q.w * ty + (q.z * tx - q.x * tz),
        v[2] + q.w * tz + (q.x * ty - q.y * tx),
    ]
}

fn q_to_mat3(q: XrQuaternionf) -> [f32; 9] {
    let q = q_norm(q);
    let (x, y, z, w) = (q.x, q.y, q.z, q.w);
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let (xy, xz, yz) = (x * y, x * z, y * z);
    let (wx, wy, wz) = (w * x, w * y, w * z);
    [
        1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz),       2.0 * (xz + wy),
        2.0 * (xy + wz),       1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx),
        2.0 * (xz - wy),       2.0 * (yz + wx),       1.0 - 2.0 * (xx + yy),
    ]
}

/// Extracts `(yaw, pitch, roll)` in radians from an OpenXR orientation quaternion.
/// `yaw > 0` = looking left (+Y), `pitch > 0` = looking up (+X), `roll > 0` = tilting left (+Z).
pub(crate) fn quat_to_ypr(q: XrQuaternionf) -> (f32, f32, f32) {
    let m = q_to_mat3(q);
    let fx = -m[2];
    let fy = -m[5];
    let fz = -m[8];
    let yaw = (-fx).atan2(-fz);
    let pitch = fy.clamp(-1.0, 1.0).asin();
    // Right = col0 = (m[0], m[3], m[6]), Up = col1 = (m[1], m[4], m[7]).
    // Tilting head left (+Z) raises right vector (+m[3] > 0).
    let roll = m[3].atan2(m[4]);
    (yaw, pitch, roll)
}

fn wrap_pi(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

fn q_from_z_roll(roll: f32) -> XrQuaternionf {
    let h = roll * 0.5;
    XrQuaternionf { x: 0.0, y: 0.0, z: h.sin(), w: h.cos() }
}

// ---------------------------------------------------------------------------
// Async VR producer (Host::present) -> dedicated OpenXR consumer thread
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct SharedFrame {
    color: ID3D12Resource,
    ui: Option<ID3D12Resource>,
    format: DXGI_FORMAT,
    width: u32,
    height: u32,
    depth: Option<DepthSnapshot>,
    live_fov_rad: Option<f32>,
    stamped_q: Option<(u32, XrQuaternionf)>,
    aim: HeadAim,
    is_gen: bool,
    alternate_input: Option<alternate_input::Pass>,
    native_stamp: Option<native_pair::Stamp>,
    fence_val: u64,
    pose_ms: u64,
    slot: usize,
}

unsafe impl Send for SharedFrame {}

struct VrMailbox {
    copy_fence: ID3D12Fence,
    /// Queue of recently copied frames (newest at back). `vr_worker_thread` ONLY picks frames whose
    /// `copy_fence` has ALREADY completed on GPU so `vr_queue` NEVER stalls on the title's 30-40 ms frames!
    latest: Mutex<std::collections::VecDeque<SharedFrame>>,
    /// Per-eye queues of recently copied frames for True Stereo (AER) mode (newest at back).
    aer_eyes: Mutex<[std::collections::VecDeque<SharedFrame>; 2]>,
    /// Index of the `CopyRing` slot currently being read by `vr_queue` (`u32::MAX` = none).
    active_slot: AtomicU32,
    /// `CopyRing` slots currently being read for AER Left/Right eyes (`u32::MAX` = none).
    active_aer_slots: [AtomicU32; 2],
}

unsafe impl Send for VrMailbox {}
unsafe impl Sync for VrMailbox {}

const COPY_SLOTS: usize = 8;

struct CopyRing {
    hud_probe: vehicle_hud::Probe,
    cover: cover::Probe,
    ring: [Option<ID3D12Resource>; COPY_SLOTS],
    dims: (u32, u32, i32),
    ui_ring: [Option<ID3D12Resource>; COPY_SLOTS],
    ui_dims: (u32, u32, i32),
    /// Per-eye cached `(ui_src_ptr, copied_ui_tex)` so DLSS-FG `Kept` frames reuse the exact
    /// 33 MB `3840x2160` UI copy already done by their preceding `Generated` frame!
    last_ui: [Option<(usize, ID3D12Resource)>; 2],
    /// Holds COM references to source textures (`shown`, `ui_plane`) until `sent[slot]` completes on GPU,
    /// preventing D3D12 device-hung crashes when Frame Generation is toggled off or swapchain resizes.
    held: [Vec<ID3D12Resource>; COPY_SLOTS],
    allocs: [ID3D12CommandAllocator; COPY_SLOTS],
    lists: [ID3D12GraphicsCommandList; COPY_SLOTS],
    sent: [u64; COPY_SLOTS],
    present_serial: u64,
    next: usize,
    fence_val: u64,
    mailbox: Arc<VrMailbox>,
}

static COPIES_DONE: AtomicU64 = AtomicU64::new(0);
static COPIES_SKIPPED: AtomicU64 = AtomicU64::new(0);
static FG_GEN_COPIES: AtomicU64 = AtomicU64::new(0);
static FG_REAL_COPIES: AtomicU64 = AtomicU64::new(0);
/// Monotonic frame pose timestamp guard & live smoothed real-frame interval (ms) so ATW
/// automatically matches 18/30/60/120 FPS render latency and never jumps backwards between
/// DLSS-FG `Kept` and `Generated` frames.
static LAST_SUBMIT_POSE_MS: AtomicU64 = AtomicU64::new(0);
static LAST_REAL_SUBMIT_MS: AtomicU64 = AtomicU64::new(0);
static LIVE_REAL_DT_MS: AtomicU64 = AtomicU64::new(25);

unsafe impl Send for CopyRing {}

static COPY_RING: Mutex<Option<CopyRing>> = Mutex::new(None);
static WORKER_STARTED: AtomicBool = AtomicBool::new(false);

fn create_copy_texture_with_flags(
    device: &ID3D12Device,
    width: u32,
    height: u32,
    format: DXGI_FORMAT,
    flags: D3D12_RESOURCE_FLAGS,
) -> Result<ID3D12Resource, String> {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: width as u64,
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    };
    let mut out: Option<ID3D12Resource> = None;
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            None,
            &mut out,
        )
    }
    .map_err(|e| format!("vr copy texture create failed: {e}"))?;
    out.ok_or_else(|| "vr copy texture returned None".to_string())
}

fn create_copy_texture(device: &ID3D12Device, width: u32, height: u32, format: DXGI_FORMAT) -> Result<ID3D12Resource, String> {
    create_copy_texture_with_flags(device, width, height, format, D3D12_RESOURCE_FLAG_NONE)
}

/// Non-blocking handoff called from `Host::present` / `dlssfg::show`.
/// Copies `shown` (and optional `ui_plane`) into a 4-slot GPU ring on `host`'s graphics queue
/// and returns immediately without ever calling OpenXR on the game's present thread.
pub(crate) fn submit_frame(
    host: &Host,
    shown: &ID3D12Resource,
    shown_state: D3D12_RESOURCE_STATES,
    ui_plane: Option<(&ID3D12Resource, D3D12_RESOURCE_STATES)>,
    format: DXGI_FORMAT,
    fg_age_ms: u64,
) {
    submit_frame_inner(host, shown, Some(shown_state), ui_plane.map(|(r, s)| (r, Some(s))), &[], &[], format, fg_age_ms, 1.0, None, None);
}

/// Variant of [`submit_frame`] from Dual Per-Eye DLSS-FG carrying the explicit eye (`0` = Left, `1` = Right),
/// exact interpolation fraction (`fg_frac`), and bit-exact frame-bound OpenXR render pose `exact_q`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn submit_frame_eye(
    host: &Host,
    shown: &ID3D12Resource,
    shown_state: D3D12_RESOURCE_STATES,
    ui_plane: Option<(&ID3D12Resource, D3D12_RESOURCE_STATES)>,
    format: DXGI_FORMAT,
    fg_age_ms: u64,
    fg_frac: f32,
    explicit_eye: Option<usize>,
    exact_q: Option<(u32, [f32; 4])>,
) {
    submit_frame_inner(host, shown, Some(shown_state), ui_plane.map(|(r, s)| (r, Some(s))), &[], &[], format, fg_age_ms, fg_frac, explicit_eye, exact_q);
}

/// Variant of [`submit_frame`] for `Host::present` (when Frame Generation is off and `shown` has a
/// title-tracked resource state bracketed via `crate::barriers::bracket`).
pub(crate) fn submit_frame_bracketed(
    host: &Host,
    shown: &ID3D12Resource,
    ui_plane: Option<&ID3D12Resource>,
    pre_barriers: &[crate::barriers::Texture],
    post_barriers: &[crate::barriers::Texture],
    format: DXGI_FORMAT,
) {
    submit_frame_inner(host, shown, None, ui_plane.map(|r| (r, None)), pre_barriers, post_barriers, format, 0, 1.0, None, None);
}

#[allow(clippy::too_many_arguments)]
fn submit_frame_inner(
    host: &Host,
    shown: &ID3D12Resource,
    shown_state: Option<D3D12_RESOURCE_STATES>,
    ui_plane: Option<(&ID3D12Resource, Option<D3D12_RESOURCE_STATES>)>,
    pre_barriers: &[crate::barriers::Texture],
    post_barriers: &[crate::barriers::Texture],
    format: DXGI_FORMAT,
    fg_age_ms: u64,
    fg_frac: f32,
    explicit_eye: Option<usize>,
    exact_q: Option<(u32, [f32; 4])>,
) {
    if !active() {
        return;
    }

    let mut ring_guard = COPY_RING.lock().unwrap_or_else(|e| e.into_inner());
    if ring_guard.is_none() {
        let init = (|| -> Result<CopyRing, String> {
            let mut allocs_v = Vec::with_capacity(COPY_SLOTS);
            let mut lists_v = Vec::with_capacity(COPY_SLOTS);
            for i in 0..COPY_SLOTS {
                let (a, l) = unsafe {
                    let a: ID3D12CommandAllocator = host
                        .device
                        .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                        .map_err(|e| format!("vr copy alloc{i}: {e}"))?;
                    let l: ID3D12GraphicsCommandList = host
                        .device
                        .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &a, None)
                        .map_err(|e| format!("vr copy list{i}: {e}"))?;
                    let _ = l.Close();
                    (a, l)
                };
                allocs_v.push(a);
                lists_v.push(l);
            }
            let fence: ID3D12Fence = unsafe {
                host.device
                    .CreateFence(0, D3D12_FENCE_FLAG_NONE)
                    .map_err(|e| format!("vr copy fence: {e}"))?
            };
            let allocs: [ID3D12CommandAllocator; COPY_SLOTS] = allocs_v.try_into().ok().unwrap();
            let lists: [ID3D12GraphicsCommandList; COPY_SLOTS] = lists_v.try_into().ok().unwrap();
            let mailbox = Arc::new(VrMailbox {
                copy_fence: fence,
                latest: Mutex::new(std::collections::VecDeque::with_capacity(4)),
                aer_eyes: Mutex::new([
                    std::collections::VecDeque::with_capacity(4),
                    std::collections::VecDeque::with_capacity(4),
                ]),
                active_slot: AtomicU32::new(u32::MAX),
                active_aer_slots: [AtomicU32::new(u32::MAX), AtomicU32::new(u32::MAX)],
            });
            if !WORKER_STARTED.swap(true, Ordering::AcqRel) {
                let device = host.device.clone();
                let mb = Arc::clone(&mailbox);
                let src_desc = unsafe { shown.GetDesc() };
                let src_max_dim = (src_desc.Width as u32).max(src_desc.Height);
                let _ = std::thread::Builder::new()
                    .name("larp-vr".into())
                    .spawn(move || vr_worker_thread(device, mb, src_max_dim));
            }
            Ok(CopyRing {
                hud_probe: vehicle_hud::Probe::default(),
                cover: cover::Probe::default(),
                ring: std::array::from_fn(|_| None),
                dims: (0, 0, 0),
                ui_ring: std::array::from_fn(|_| None),
                ui_dims: (0, 0, 0),
                last_ui: [None, None],
                held: std::array::from_fn(|_| Vec::new()),
                allocs,
                lists,
                sent: [0; COPY_SLOTS],
                present_serial: 0,
                next: 0,
                fence_val: 0,
                mailbox,
            })
        })();
        match init {
            Ok(r) => *ring_guard = Some(r),
            Err(e) => {
                tracing::warn!(error = %e, "vr: copy ring init failed");
                return;
            }
        }
    }

    let Some(ring) = ring_guard.as_mut() else { return };
    let desc = unsafe { shown.GetDesc() };
    let w = desc.Width as u32;
    let h = desc.Height;
    let fmt = desc.Format;

    // Pick a slot whose previous copy has finished on GPU AND is not currently being read by `vr_queue`!
    let completed = unsafe { ring.mailbox.copy_fence.GetCompletedValue() };
    ring.hud_probe.retire(completed);
    ring.cover.retire(completed);
    if ui_plane.is_none() {
        ring.cover.none();
    }
    // Increment even on a skipped copy. Two consecutive fence values alone
    // would otherwise hide a gap between the alternating renders.
    ring.present_serial = ring.present_serial.wrapping_add(1);
    let native = alternate_selected();
    let mut pending = native.then(|| ring.mailbox.aer_eyes.lock().unwrap_or_else(|e| e.into_inner()));
    let active_vr = ring.mailbox.active_slot.load(Ordering::Acquire) as usize;
    let active_l = ring.mailbox.active_aer_slots[0].load(Ordering::Acquire) as usize;
    let active_r = ring.mailbox.active_aer_slots[1].load(Ordering::Acquire) as usize;
    let mut chosen = None;
    for step in 0..COPY_SLOTS {
        let cand = (ring.next + step) % COPY_SLOTS;
        if cand != active_vr && cand != active_l && cand != active_r && ring.sent[cand] <= completed {
            chosen = Some(cand);
            break;
        }
    }
    let Some(slot) = chosen else {
        COPIES_SKIPPED.fetch_add(1, Ordering::Relaxed);
        return; // All slots busy; skip without stalling the game!
    };
    // Pinning and eviction share the eye queue lock. Never let a queued
    // alternating frame outlive the contents of its copy slot.
    if let Some(eyes) = pending.as_mut() {
        for eye in eyes.iter_mut() { eye.retain(|f| f.slot != slot); }
    }
    drop(pending);
    // Previous GPU copy in this slot is finished; safe to release held source COM refs.
    ring.held[slot].clear();

    if ring.dims != (w, h, fmt.0) || ring.ring[slot].is_none() {
        if ring.dims != (w, h, fmt.0) {
            ring.ring = std::array::from_fn(|_| None);
            ring.dims = (w, h, fmt.0);
        }
        match create_copy_texture_with_flags(
            &host.device,
            w,
            h,
            fmt,
            windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ) {
            Ok(tex) => ring.ring[slot] = Some(tex),
            Err(e) => {
                tracing::warn!(error = %e, "vr: copy texture allocation failed");
                return;
            }
        }
    }

    // Deduplicate 33 MB `3840x2160` UI copies on the title's main GPU queue:
    // - In Synced Sequential, Pass 1 (Right eye) never reads its own UI (`aer_pair` locks to Pass 0).
    // - With DLSS-FG, `Kept` shares the exact same `pictures.over` as its preceding `Generated` frame.
    let ui_eye = explicit_eye.unwrap_or(0) & 1;
    // Only skip Pass-1 (Right eye) UI copy during live 3D stereo gameplay (`camera_hook_recently_live()`);
    // in the title's pause/settings menus, `vr_worker_thread` displays `mailbox.latest` directly so
    // every frame MUST keep its UI plane or menus will flash at 30-60 Hz!
    let skip_right_synced_ui = stereo_synced() && explicit_eye == Some(1) && camera_hook_recently_live() && !crate::overlay::menu_flat();
    let mut reused_ui: Option<ID3D12Resource> = None;
    let ui_copy = if skip_right_synced_ui {
        None
    } else if let Some((ui_src, ui_state)) = ui_plane {
        let src_ptr = ui_src.as_raw() as usize;
        if fg_frac >= 0.999 {
            if let Some((cached_ptr, cached_tex)) = ring.last_ui[ui_eye].take() {
                if cached_ptr == src_ptr {
                    reused_ui = Some(cached_tex);
                }
            }
        }
        if reused_ui.is_some() {
            None
        } else {
            let udesc = unsafe { ui_src.GetDesc() };
            let uw = udesc.Width as u32;
            let uh = udesc.Height;
            let ufmt = udesc.Format;
            if ring.ui_dims != (uw, uh, ufmt.0) || ring.ui_ring[slot].is_none() {
                if ring.ui_dims != (uw, uh, ufmt.0) {
                    ring.ui_ring = std::array::from_fn(|_| None);
                    ring.ui_dims = (uw, uh, ufmt.0);
                    ring.last_ui = [None, None];
                }
                if let Ok(tex) = create_copy_texture(&host.device, uw, uh, ufmt) {
                    ring.ui_ring[slot] = Some(tex);
                }
            }
            let copy = ring.ui_ring[slot].as_ref().map(|udst| (ui_src, ui_state, udst));
            if fg_frac < 0.999 {
                if let Some((_, _, udst)) = copy {
                    ring.last_ui[ui_eye] = Some((src_ptr, udst.clone()));
                }
            } else {
                ring.last_ui[ui_eye] = None;
            }
            copy
        }
    } else {
        ring.last_ui[ui_eye] = None;
        None
    };

    let dst = ring.ring[slot].as_ref().unwrap();
    let alloc = &ring.allocs[slot];
    let list = &ring.lists[slot];

    let mut vr_hud_bufs: Option<Vec<ID3D12Resource>> = None;
    let mut dump_req_out: Option<(ID3D12Resource, u32, std::path::PathBuf)> = None;
    let rec = unsafe {
        alloc.Reset().and_then(|()| list.Reset(alloc, None)).and_then(|()| {
            if !pre_barriers.is_empty() {
                crate::barriers::record_textures(list, pre_barriers);
            }
            let mut pre = Vec::with_capacity(4);
            if let Some(st) = shown_state {
                if (st.0 & D3D12_RESOURCE_STATE_COPY_SOURCE.0) == 0 {
                    pre.push(transition(shown, st, D3D12_RESOURCE_STATE_COPY_SOURCE));
                }
            }
            pre.push(transition(dst, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST));
            if let Some((ui_src, ui_state, udst)) = ui_copy {
                if let Some(ust) = ui_state {
                    if (ust.0 & D3D12_RESOURCE_STATE_COPY_SOURCE.0) == 0 {
                        pre.push(transition(ui_src, ust, D3D12_RESOURCE_STATE_COPY_SOURCE));
                    }
                }
                pre.push(transition(udst, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST));
            }
            list.ResourceBarrier(&pre);
            list.CopyResource(dst, shown);
            if let Some((ui_src, _, udst)) = ui_copy {
                list.CopyResource(udst, ui_src);
                // Sample the separate UI in COPY_SOURCE before HUD composition or FG.
                ring.hud_probe.record(&host.device, list, ui_src, ring.fence_val + 1);
                ring.cover.record(&host.device, list, ui_src, ring.fence_val + 1);
            }
            // Optional one-shot lossless GPU frame dump (`LARP_VR_DUMP_PPM=<path>`,
            // `LARP_VR_DUMP_DELAY_S=78`) for offline visual quality verification.
            if fg_frac >= 0.999 && dump_should_fire() {
                dump_req_out = create_dump_readback(&host.device, list, shown, fmt, w, h);
            }
            // Composite the live in-game Performance Overlay / Pipeline Banner directly inside
            // VR (`dst`, in `COPY_DEST`) while keeping full head-tracked 3D VR active!
            if crate::overlay::hud_only_shown() {
                // The title draws its start and loading screens in the interface plane, which
                // the headset lays over `dst`: the progress goes onto that plane's copy.
                let flat = !STEREO_ON.load(Ordering::Acquire) && crate::overlay::screen_shown();
                let top = match ui_copy {
                    Some((_, _, udst)) => Some((udst, ring.ui_dims)),
                    None => ui_plane.is_none().then_some((dst, (w, h, fmt.0))),
                };
                let top = top.filter(|_| flat).and_then(|(t, (tw, th, f))| Some((t, tw, th, crate::host::swap_format(DXGI_FORMAT(f))?)));
                // A reused copy has it already.
                let on_screen = top.is_some() || flat && reused_ui.is_some();
                vr_hud_bufs = crate::overlay::record_vr_hud(host, list, dst, fmt, w, h, on_screen);
                if let Some((top, tw, th, tfmt)) = top
                    && let Some(buf) = crate::overlay::record_vr_screen(host, list, top, tfmt, tw, th)
                {
                    vr_hud_bufs.get_or_insert_default().push(buf);
                }
            }
            let mut post = Vec::with_capacity(4);
            if let Some(st) = shown_state {
                if (st.0 & D3D12_RESOURCE_STATE_COPY_SOURCE.0) == 0 {
                    post.push(transition(shown, D3D12_RESOURCE_STATE_COPY_SOURCE, st));
                }
            }
            post.push(transition(dst, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE));
            if let Some((ui_src, ui_state, udst)) = ui_copy {
                if let Some(ust) = ui_state {
                    if (ust.0 & D3D12_RESOURCE_STATE_COPY_SOURCE.0) == 0 {
                        post.push(transition(ui_src, D3D12_RESOURCE_STATE_COPY_SOURCE, ust));
                    }
                }
                post.push(transition(udst, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE));
            }
            list.ResourceBarrier(&post);
            if !post_barriers.is_empty() {
                crate::barriers::record_textures(list, post_barriers);
            }
            list.Close()
        })
    };
    if let Err(e) = rec {
        ring.hud_probe.cancel(ring.fence_val + 1);
        ring.cover.cancel(ring.fence_val + 1);
        tracing::warn!(error = %e, "vr: copy list record failed");
        return;
    }

    // Keep source COM references alive until `fval` completes on GPU!
    ring.held[slot].push(shown.clone());
    if let Some((ui_src, _, _)) = ui_copy {
        ring.held[slot].push(ui_src.clone());
    }
    if let Some(bufs) = vr_hud_bufs {
        ring.held[slot].extend(bufs);
    }

    ring.fence_val += 1;
    let fval = ring.fence_val;
    if let Err(e) = host.run_own(list, &ring.mailbox.copy_fence, fval) {
        ring.hud_probe.cancel(fval);
        ring.cover.cancel(fval);
        ring.held[slot].clear();
        tracing::warn!(error = %e, "vr: copy submit failed");
        return;
    }
    ring.sent[slot] = fval;
    ring.next = (slot + 1) % COPY_SLOTS;
    COPIES_DONE.fetch_add(1, Ordering::Relaxed);
    if fg_frac < 0.999 {
        FG_GEN_COPIES.fetch_add(1, Ordering::Relaxed);
    } else {
        FG_REAL_COPIES.fetch_add(1, Ordering::Relaxed);
    }
    if fval == 1 {
        vr_log(&format!("vr: first game frame copied into VR ring ({w}x{h}, fmt={})", fmt.0));
    }
    if let Some((rb_buf, row_pitch, path)) = dump_req_out {
        finish_dump_readback(&ring.mailbox.copy_fence, fval, &rb_buf, row_pitch, fmt, w, h, &path);
    }
    if let Some(slot_tex) = ring.ring[slot].as_ref() {
        maybe_capture_vr_slot(host, slot_tex, &ring.mailbox.copy_fence, fval, explicit_eye, fg_frac);
    }

    let now_submit_ms = elapsed_ms();
    if fg_frac >= 0.999 {
        let prev_real = LAST_REAL_SUBMIT_MS.swap(now_submit_ms, Ordering::Relaxed);
        if prev_real != 0 {
            let dt = now_submit_ms.saturating_sub(prev_real).clamp(10, 90);
            let old = LIVE_REAL_DT_MS.load(Ordering::Relaxed);
            let ema = (old * 7 + dt) / 8;
            LIVE_REAL_DT_MS.store(ema.clamp(10, 90), Ordering::Relaxed);
        }
    }
    // Keep `pose_ms` strictly monotonically non-decreasing so `Generated(0)` following `Kept`
    // can NEVER step backwards in time and cause 60Hz sawtooth pose-jump judder!
    let raw_pose_ms = now_submit_ms.saturating_sub(fg_age_ms);
    let prev_pose_ms = LAST_SUBMIT_POSE_MS.load(Ordering::Relaxed);
    let pose_ms = raw_pose_ms.max(prev_pose_ms);
    LAST_SUBMIT_POSE_MS.store(pose_ms, Ordering::Relaxed);
    // A native FG endpoint can be flushed *after* head tracking resumes.
    // It may be shown on the flat screen but must never consume the next
    // real eye's stamp or feed an interpolated image into optical history.
    let flat_submit = alternate_input::flat_submit(native, screen_view(), explicit_eye);
    let candidate = if flat_submit { None } else { latest_depth() };
    let dseq = candidate.as_ref().map_or(0, |d| d.seq);
    let depth_fresh = !flat_submit && LAST_AER_DEPTH_SEQ.swap(dseq, Ordering::AcqRel) != dseq;
    let metadata = candidate.as_ref().filter(|d| native && depth_fresh
        && (d.depth.is_none() || native_stereo() || d.motion_stamp.is_some() || scope_dof_wants_depth())
        && d.near.is_finite() && d.near > 0.0 && d.far > d.near)
        .map(|d| (d.near, d.fov_rad, d.reset));
    // Alternate Hybrid can lease both same-eye SR motion and depth.
    // Its stamp remains valid for optical fallback even when the copy failed.
    let depth = if native {
        candidate.filter(|_| metadata.is_some() && (!native_stereo() || native_rate() > 1 || late_warp::wants_depth())).map(|mut d| {
            // A reset can also be requested after recording (e.g. recenter).
            if d.reset { d.motion = None; }
            d
        })
    } else {
        candidate.filter(|_| needs_depth_copy()
            && (depth_fresh || fg_age_ms > 0 || crate::dlssfg::generated_each() > 0))
    };
    let live_cam = crate::dlssfg::current_camera();
    let live_fov_rad = metadata.map(|m| m.1).or_else(|| live_cam
        .map(|c| c.fov_degrees)
        .filter(|f| f.is_finite() && (1.5..=160.0).contains(f))
        .map(f32::to_radians));
    // Prefer the bit-exact frame-bound `exact_q` passed directly by `dlssfg` (100% synchronized
    // to `pictures.kept` & `pictures.generated` with 0ms error and zero async `LATEST_DEPTH` race!).
    // When DLSS-FG is off (`Host::present`), read `d.near` directly from the synchronously presented frame.
    let space = local_epoch();
    let stamped_q = if let Some((epoch, q)) = exact_q {
        Some((epoch, q_norm(XrQuaternionf { x: q[0], y: q[1], z: q[2], w: q[3] })))
    } else if let Some((near, _, _)) = metadata {
        lookup_stamped_pose(near).map(|q| (space, q))
    } else if let Some(ref d) = depth {
        lookup_stamped_pose(d.near).map(|q| (space, q))
    } else if let Some(cam) = live_cam {
        lookup_stamped_pose_prev(cam.near.abs().max(0.001)).map(|q| (space, q))
    } else {
        None
    };

    let swap = aer_swap_eyes();
    let frame_obj = SharedFrame {
        color: dst.clone(),
        ui: reused_ui.or_else(|| ui_copy.map(|(_, _, udst)| udst.clone())),
        format,
        width: w,
        height: h,
        depth: depth.clone(),
        live_fov_rad,
        stamped_q,
        aim: metadata.map_or(HeadAim::NONE, |m| pose_lead::lookup(m.0)),
        is_gen: fg_frac < 0.999,
        // Camera guesses are valid for the original stereo fallback only.
        // Never feed them back into either eye's optical history.
        native_stamp: metadata.and_then(|m|dual::stamp(m.0)),
        alternate_input: (native && metadata.is_some() && explicit_eye.is_none() && fg_age_ms == 0 && fg_frac >= 0.999
            && !screen_view() && !crate::overlay::menu_flat()).then_some(alternate_input::Pass {
                serial: ring.present_serial,
                swap,
                reset: metadata.is_some_and(|m| m.2),
            }),
        fence_val: fval,
        pose_ms,
        slot,
    };

    // The picture before it stays for as long as the title's camera is away.
    if frame_obj.aim.is_unseen() {
        return;
    }

    // In True Stereo (AER or Synced Sequential):
    // - When Dual Per-Eye DLSS-FG is active (`explicit_eye == Some(e)`), BOTH real (`fg_age_ms == 0`)
    //   and generated (`fg_age_ms > 0`) frames belong cleanly to eye `e` and feed `aer_eyes[e]`!
    // - Otherwise, only real frames (`fg_age_ms == 0`) go into `aer_eyes[eye]` using the bit-0 eye tag.
    if stereo_true() && !flat_submit && (explicit_eye.is_some() || fg_age_ms == 0) {
        let raw_eye = if let Some(e) = explicit_eye {
            e & 1
        } else if let Some((near, _, _)) = metadata {
            (near.to_bits() & 1) as usize
        } else if depth_fresh {
            if let Some(ref d) = depth {
                (d.near.to_bits() & 1) as usize
            } else {
                (AER_FALLBACK_EYE.fetch_add(1, Ordering::Relaxed) & 1) as usize
            }
        } else if let Some(cam) = live_cam {
            ((cam.near.abs().max(0.001).to_bits() & 1) ^ 1) as usize
        } else {
            (AER_FALLBACK_EYE.fetch_add(1, Ordering::Relaxed) & 1) as usize
        };
        let eye = raw_eye ^ usize::from(swap);
        PICTURE_EYE.store(eye, Ordering::Relaxed);
        let mut aer = ring.mailbox.aer_eyes.lock().unwrap_or_else(|e| e.into_inner());
        aer[eye].push_back(frame_obj.clone());
        while aer[eye].len() > 6 {
            aer[eye].pop_front();
        }
    } else if !stereo_true() {
        PICTURE_EYE.store(BOTH_EYES, Ordering::Relaxed);
        let mut aer = ring.mailbox.aer_eyes.lock().unwrap_or_else(|e| e.into_inner());
        if !aer[0].is_empty() || !aer[1].is_empty() {
            aer[0].clear();
            aer[1].clear();
        }
    }
    let mut latest = ring.mailbox.latest.lock().unwrap_or_else(|e| e.into_inner());
    latest.push_back(frame_obj);
    while latest.len() > 4 {
        latest.pop_front();
    }
}

// ---------------------------------------------------------------------------
// Dedicated OpenXR + Stereo compute worker thread
// ---------------------------------------------------------------------------

fn release_vr_input() {
    *VR_CONTROLLER.lock().unwrap_or_else(|e| e.into_inner()) = VrControllerState::default();
    set_kerosene_menu_open(false);
    HEAD_ON.store(false, Ordering::Release);
    HUD_QUAD_ACTIVE.store(false, Ordering::Release);
    RADIAL_WHEEL_OPEN.store(false, Ordering::Release);
    MENU_SCREEN_OPEN.store(false, Ordering::Release);
    PHOTO_MODE_OPEN.store(false, Ordering::Release);
}

fn vr_worker_thread(device: ID3D12Device, mailbox: Arc<VrMailbox>, src_max_dim: u32) {
    struct ReleaseOnExit;
    impl Drop for ReleaseOnExit {
        fn drop(&mut self) { release_vr_input(); }
    }
    let _release = ReleaseOnExit;
    vr_log("vr: starting dedicated OpenXR worker thread");
    tracing::info!("vr: starting dedicated OpenXR worker thread");
    // Advisory check adapted from VODKA v0.9.0-rc.2 (#4897, #3906): RTSS overlay hooks
    // can crash when paired with DLSS Frame Generation (`sl.dlss_g`).
    #[cfg(windows)]
    if pd_fg_selected() && framegen::backend() == 0 {
        let rtss_loaded = unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleA(windows::core::s!("RTSSHooks64.dll")).is_ok()
        };
        if rtss_loaded {
            let msg = "vr: WARNING: RTSSHooks64.dll (RivaTuner Statistics Server) is loaded alongside DLSS Frame Generation; this can cause sl.dlss_g crashes. Disable RTSS hooking for larp.exe if unstable.";
            vr_log(msg);
            tracing::warn!("{msg}");
        }
    }

    // Create a dedicated D3D12 direct command queue for OpenXR so vrcompositor
    // never contends with larp's main graphics queue.
    let vr_queue: ID3D12CommandQueue = match unsafe {
        let make_queue = |priority| device.CreateCommandQueue::<ID3D12CommandQueue>(&D3D12_COMMAND_QUEUE_DESC {
            Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
            Priority: priority,
            ..Default::default()
        });
        if pd_fg_selected() || alternate_selected() {
            use windows::Win32::Graphics::Direct3D12::D3D12_COMMAND_QUEUE_PRIORITY_HIGH;
            make_queue(D3D12_COMMAND_QUEUE_PRIORITY_HIGH.0).inspect(|_| {
                vr_log(if alternate_selected() { "vr: Alternate AER high priority display queue" }
                    else if osr_selected() { "vr: OSR FG high priority display queue" }
                    else { "vr: AFW FG high priority display queue" });
            }).or_else(|_| make_queue(0))
        } else {
            make_queue(0)
        }
    } {
        Ok(q) => q,
        Err(e) => {
            vr_log(&format!("vr: failed to create dedicated D3D12 queue: {e}"));
            tracing::warn!(error = %e, "vr: failed to create dedicated D3D12 queue");
            return;
        }
    };
    vr_log("vr: dedicated D3D12 queue created");

    let eye_scale = EYE_SCALE_X100.load(Ordering::Relaxed) as f32 * 0.01;
    let session = OpenXrSession::new(&device, &vr_queue, eye_scale, src_max_dim);
    proton::forget_keys();
    let mut xr = match session {
        Ok(s) => s,
        Err(e) => {
            vr_log(&format!("vr: OpenXR init failed: {e}"));
            tracing::warn!(error = %e, "vr: OpenXR init failed; continuing in flat mode");
            return;
        }
    };
    vr_log(&format!(
        "vr: OpenXR session created: eye={}x{}, fmt={}, uav={}, images={}",
        xr.eyes[0].width,
        xr.eyes[0].height,
        xr.eyes[0].format.0,
        xr.eyes[0].uav_capable,
        xr.eyes[0].images.len()
    ));

    let eye_w = xr.eyes[0].width;
    let eye_h = xr.eyes[0].height;
    let need_staging = !xr.eyes[0].uav_capable;
    let mut stereo = match StereoResources::new(&device, eye_w, eye_h, 1920, 1080, need_staging, xr.eyes[0].format) {
        Ok(s) => s,
        Err(e) => {
            vr_log(&format!("vr: stereo pipeline init failed: {e}"));
            tracing::warn!(error = %e, "vr: stereo pipeline init failed");
            return;
        }
    };
    vr_log("vr: stereo resources created");

    let (allocator, list, fence, fence_event) = match unsafe {
        let alloc: ID3D12CommandAllocator = device
            .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
            .map_err(|e| format!("alloc: {e}"))
            .and_then(|a| Ok(a))
            .unwrap();
        let list: ID3D12GraphicsCommandList = device
            .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
            .unwrap();
        let _ = list.Close();
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
        let ev = windows::Win32::System::Threading::CreateEventW(None, false, false, None).unwrap();
        Ok::<_, String>((alloc, list, fence, ev))
    } {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(error = %e, "vr: worker D3D12 objects failed");
            return;
        }
    };

    HEAD_LIVE.store(true, Ordering::Release);
    let mut fence_val = 0u64;
    let level = level_recenter();
    let mut center = center::Center::default();
    let mut ref_quat: Option<XrQuaternionf> = None;
    let mut last_game_pitch: Option<f32> = None;
    let mut recenter_level_frames: u32 = 0;
    let mut recenter_anchor_frames: u32 = 0;
    let mut overlay_ref_quat: Option<XrQuaternionf> = None;
    let mut ref_pos: Option<[f32; 3]> = None;
    let mut hold_pos: [f32; 3] = [0.0; 3];
    let mut ads_six_dof_scale: f32 = 1.0;
    let mut last_ypr: Option<(f32, f32)> = None;
    let mut last_veh_aim_yp: Option<(f32, f32)> = None;
    let mut was_head_on = false;
    let mut swing_melee = SwingMelee::new();
    let mut reach = holster::Reach::default();
    let mut wheel = steering::Wheel::default();
    let mut flight = flying::Controls::default();
    let mut seat_q = XrQuaternionf::IDENTITY;
    // Motion aim: when LT went down (`elapsed_ms`), and the last game aim sample used.
    let mut aim_start_ms: Option<u64> = None;
    let mut last_reticle_seq: u32 = 0;
    let mut aim_track = crosshair::Track::default();
    // Right stick turn, latched with hysteresis so a thumb resting on a VR stick never flickers it
    // (a flicker lets the first-person anchor absorb the body catch-up: the view drifts in yaw).
    let mut stick_latched = false;
    let mut gpu_inputs = Vec::<DepthSnapshot>::new();
    let mut osr = osr_selected();
    let mut osr_controller = ofxr_osr::Controller::default();
    let mut post = crate::dlssfg::afw::Interpolator::default();
    let mut optical: Option<framegen::Controller> = None;
    let mut paired: Option<native_pair::Native> = None;
    let mut alternate: Option<framegen::alternate::Pipeline> = None;
    let mut display_signal_failed = false;
    let mut hybrid_state = None;
    let mut hybrid_fov=HybridFov::default();
    let mut recovery_counts=[0u32;2];
    let mut last_projection = stereo_mode();
    let mut hybrid_error = false;
    let mut post_frames = 0u64;
    let mut ahead_enabled = parse_bool_env("LARP_VR_AFW_AHEAD", true);
    // Dropped (and joined) before the session and its loader.
    let mut waiter = ahead_enabled.then(openxr::FrameWaiter::new).flatten();
    // OFA also needs an AFW-only command list, even when
    // ahead-of-time DLSS evaluation is disabled. Neither list is shared live.
    let prep_commands = ahead::command_pair(&device).ok();
    let fg_restore = prep_commands.as_ref().and_then(|_| ahead::command_pair(&device).ok());
    let mut ahead_counts = [0u32; 4];
    let mut chained = 0u32;
    let mut discarded = 0u32;
    let mut period = cadence::Period::default();
    let mut eye_spacing = cadence::EyeSpacing::default();
    let mut meter = cadence::Meter::default();
    let mut midpoint_time = None;
    let mut governor = comfort::Governor::default();
    let mut crowd = comfort::Crowd::default();
    let mut trace = comfort::Trace::default();
    let (mut stall_logged_ms, mut stalls_unlogged) = (0u64, 0u32);
    let mut follow = comfort::Follow::default();
    let hud_quad_enabled = parse_bool_env("LARP_VR_HUD_QUAD", true);
    let mut wheel_pointer = wheel_pointer::WheelPointer::default();
    let mut hud_quad_failed = false;
    let mut last_hud_quad_key: Option<(u64, u32, u32, u32)> = None;
    let mut menu_anchor: Option<(u32, [f32; 3], f32, f32)> = None;
    let mut continuity = cadence::Continuity::default();
    let mut stereo_holds = 0u32;
    let mut misses = [0u32; 5];
    let mut deferred = 0u32;
    let mut repeated_real = 0u32;
    let mut prev_asw_left: Option<(u64, [f32; 3])> = None;
    let mut smooth_asw_vel: [f32; 3] = [0.0; 3];
    // Depth 3D zero-VRAM temporal hole-fill history: keeps one prior ring slot pinned in
    // `mailbox.active_aer_slots[1]` while in non-AER Depth 3D mode (cleared whenever AER is active).
    let mut d3d_prev_color: Option<(u32, ID3D12Resource, u32, u32, u64)> = None;
    let mut d3d_prev_depth: Option<DepthSnapshot> = None;
    let mut recenter_was_down = false;
    let mut prev_raw_head: Option<(XrQuaternionf, [f32; 3], bool, u64)> = None;
    // Adaptive One-Euro micro-jitter filters for 6DoF head position & camera orientation
    // (eliminates sub-mm / sub-0.05 deg tracker noise when looking straight at something,
    // while scaling cutoff up immediately on real head movement for zero lag).
    let mut filt_pos: Option<[f32; 3]> = None;
    let mut filt_pos_ms: u64 = 0;
    let mut filt_cam_q: Option<XrQuaternionf> = None;
    let mut lead = pose_lead::Lead::default();
    let mut late_track = late_warp::Track::default();
    let mut hand_track = late_hands::Track::default();
    let mut mirror_track = mirror_frames::Track::default();
    let mut jump = between::Jump::default();
    let mut mirror_round = 0u32;
    let mut exact = None;
    let mut pair_drawn = 0u64;
    let mut pair_cameras = None;
    // Whether the last pair could be redrawn: its upscaler left its depth.
    let mut late_warped = false;
    let mut late_report = late_warp::Report::default();
    let mut filt_cam_ms: u64 = 0;
    let mut scope_stab = ScopeStabilizer::default();
    let mut scope_stab_ms: u64 = 0;
    let mut zoom_stab_gen: u32 = 0;
    let mut scope_detail_hold_until_ms: u64 = 0;
    let mut gaze_filter = GazeFixationFilter::default();
    let mut last_atw_target_ms: u64 = 0;
    let mut last_warp_copy_val: u64 = 0;
    // Submission pacing over the last 300 submits: the same game frame shown again (repeat) or
    // game frames never shown (skipped). Steady at 1/2 refresh: half the submits repeat, none
    // skipped; drift between the game's clock and the headset's shows as uneven runs of both.
    let mut pace_last_copy: u64 = 0;
    let mut pace_repeats: u32 = 0;
    let mut pace_skipped: u64 = 0;
    let mut pace_run: u32 = 0;
    let mut pace_run_max: u32 = 0;
    let mut last_warp_roll: f32 = 0.0;
    vr_log("vr: geometric stereo uses rolled eye cameras (standard)");
    let mut aim_shift_cur: f32 = 0.0;
    let mut aim_shift_ms: u64 = 0;
    let mut warp_cache_hits: u64 = 0;
    let mut last_actions = None;
    let mut kerosene = kerosene_overlay::KeroseneOverlayState::default();
    // Our own panels take the same quad while that menu is closed.
    let mut sheet = crate::overlay::HeadSheet::default();
    let mut sheet_pixels = kerosene_overlay::KeroseneOverlayState::default();
    let (mut sheet_ready, mut sheet_failed) = (false, false);
    // The settings menu in the room, and which part of its picture is on the quad.
    let mut hung: Option<menu_sheet::Hung> = None;
    let (mut menu_part, mut was_hanging): (Option<[u32; 4]>, bool) = (None, false);
    // The button under the title's own menu is on the quad, lit or not.
    let mut button_drawn: Option<bool> = None;
    let mut menu_asked = 0;

    loop {
        if xr.exit_requested {
            tracing::info!("vr: OpenXR exit requested; stopping VR worker");
            break;
        }

        // Poll F8 recenter hotkey.
        let vk = RECENTER_VK.load(Ordering::Relaxed);
        let down = unsafe { (GetAsyncKeyState(vk) as u16 & 0x8000) != 0 };
        if down && !recenter_was_down {
            RECENTER_REQ.store(true, Ordering::Release);
            tracing::info!("vr: recentering headset view (F8)");
        }
        recenter_was_down = down;

        // A midpoint must be followed by its unmodified endpoint. Do not
        // overwrite either plugin texture while that endpoint is reserved.
        // Sample only once, before xrWaitFrame. A new menu request during
        // this tick will wait for the next one, including any AFW prepass.
        let requested_osr = osr_selected();
        let fg_request = framegen::Settings::selected();
        let can_prepare = !osr && !requested_osr && fg_request.is_none() && optical.is_none()
            && ahead_enabled && prep_commands.is_some() && last_projection == AFW_FG_STEREO
            && pd_fg_selected() && midpoint_time.is_none() && continuity.pinned()
            && crate::dlssfg::afw::running() && !crate::overlay::menu_flat()
            && head_tracking_enabled() && camera_hook_recently_live();
        let mut prepared = None;
        let mut prep_started = false;
        let mut pinned_pair = None;
        let frame = match xr.begin_frame(if can_prepare { waiter.as_mut() } else { None }, || {
            // No CPU wait for the producer or for the prior VR command list.
            if unsafe { fence.GetCompletedValue() } < fence_val { return false; }
            let Some(eyes) = ahead::pin(&mailbox, pace_last_copy) else { return false };
            let ipd = IPD_MM_X10.load(Ordering::Relaxed) as f32 * 0.0001 * world_scale();
            let baseline = if aer_swap_eyes() { -ipd } else { ipd };
            if baseline == 0.0 { return true; }
            gpu_inputs.clear();
            gpu_inputs.extend(eyes.iter().filter_map(|eye| eye.depth.clone()));
            let (allocator, list) = prep_commands.as_ref().unwrap();
            let submit = (|| -> windows::core::Result<()> {
                unsafe {
                    allocator.Reset()?;
                    list.Reset(allocator, None)?;
                    prepared = ahead::record(&device, &vr_queue, list, &mut post, &eyes, baseline);
                    list.Close()?;
                    let cmd = list.cast()?;
                    crate::host::time_hitch(crate::host::HITCH_XR_SUBMIT, || vr_queue.ExecuteCommandLists(&[Some(cmd)]));
                    fence_val += 1;
                    vr_queue.Signal(&fence, fence_val)?;
                }
                Ok(())
            })();
            if let Err(err) = submit {
                vr_log(&format!("vr: early AFW submission disabled: {err}"));
                ahead_enabled = false;
                post.interrupt();
                prepared = None;
            }
            prep_started = prepared.is_some();
            if prep_started { pinned_pair = Some(eyes); }
            true
        }) {
            Ok(Some(f)) => {
                note_headset_frame(std::time::Instant::now());
                f
            }
            Ok(None) => {
                // No renderable XR frame. Do not leave a held trigger or stick latched.
                release_vr_input();
                last_actions = None;
                if prep_started { post.interrupt(); discarded += 1; }
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) => {
                if prep_started { post.interrupt(); discarded += 1; }
                release_vr_input();
                last_actions = None;
                vr_log(&format!("vr: OpenXR begin_frame failed: {e}"));
                tracing::warn!(error = %e, "vr: OpenXR begin_frame failed");
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        };

        if prep_started {
            ahead_counts[0] += 1;
            if unsafe { fence.GetCompletedValue() } >= fence_val { ahead_counts[1] += 1; }
        }
        let work = (pacing_trace()!=0).then(std::time::Instant::now);
        let mut stages = comfort::Stages::new();
        // Poll OpenXR VR controllers (sticks, triggers, grips, buttons, and hand poses).
        let cs = xr.poll_controllers(frame.predicted_display_time);
        if last_actions != Some(cs.active) {
            vr_log(&format!("vr: controller activity={} XR state={} frame={}",
                cs.active, xr.session_state, FRAMES_SUBMITTED.load(Ordering::Relaxed)));
            last_actions = Some(cs.active);
        }
        *VR_CONTROLLER.lock().unwrap_or_else(|e| e.into_inner()) = cs;
        rush::note(frame.predicted_display_time, [(cs.left_pos_valid, cs.left_pos), (cs.right_pos_valid, cs.right_pos)].map(|(seen, p)| (cs.active && seen).then_some([p.x, p.y, p.z])));
        if pose_export::enabled() {
            let hands = xr.locate_hands(frame.predicted_display_time);
            let mut flags = 0;
            if third_person_active() {
                flags |= pose_export::FLAG_THIRD_PERSON;
            }
            if in_vehicle() {
                flags |= pose_export::FLAG_IN_VEHICLE;
            }
            if larp_arms() {
                flags |= pose_export::FLAG_LARP_SKELETAL_IK;
            }
            if crate::overlay::menu_shown() {
                flags |= pose_export::FLAG_MENU_SHOWN;
            }
            pose_export::publish(pose_export::build(&frame, &cs, &hands, flags));
        }

        let head_q = q_norm(frame.views[0].pose.orientation);
        *LATEST_HEAD_Q.lock().unwrap_or_else(|e| e.into_inner()) = head_q;
        let raw_head_pos = [
            0.5 * (frame.views[0].pose.position.x + frame.views[1].pose.position.x),
            0.5 * (frame.views[0].pose.position.y + frame.views[1].pose.position.y),
            0.5 * (frame.views[0].pose.position.z + frame.views[1].pose.position.z),
        ];
        let now_ms = elapsed_ms();
        {
            let menu_open = crate::overlay::menu_shown();
            let base_armed = cs.active
                && motion_controls()
                && !menu_open
                && !in_vehicle()
                && !in_cutscene()
                && camera_hook_recently_live();
            // Fists that hit for themselves need no button.
            let unarmed = attachment_axis().is_none() && hand_fists() == 0;
            let swing_armed = [
                base_armed && unarmed && cs.left_trigger >= 0.45,
                base_armed && (unarmed || (melee_in_hand() && hand_blades() == 0)) && cs.right_trigger >= 0.45,
            ];
            let hands = [
                cs.left_pos_valid.then_some([cs.left_pos.x, cs.left_pos.y, cs.left_pos.z]),
                cs.right_pos_valid.then_some([cs.right_pos.x, cs.right_pos.y, cs.right_pos.z]),
            ];
            if swing_melee.update(now_ms, swing_armed, raw_head_pos, hands).is_some() {
                SWING_MELEE_UNTIL_MS.store(now_ms + SwingMelee::PULSE_MS, Ordering::Relaxed);
            }
            let last_ms = VR_RUMBLE_LAST_MS.load(Ordering::Relaxed);
            let stale = now_ms.saturating_sub(last_ms) > 500;
            let (mut l_amp, mut r_amp) = if !cs.active || stale || menu_open {
                (0.0f32, 0.0f32)
            } else {
                let packed = VR_RUMBLE_LEVELS.load(Ordering::Relaxed);
                (
                    ((packed >> 16) & 0xFFFF) as f32 / f32::from(u16::MAX),
                    (packed & 0xFFFF) as f32 / f32::from(u16::MAX),
                )
            };
            if cs.active && !menu_open {
                let (sl, sr) = swing_melee.haptic_boost(now_ms);
                l_amp = l_amp.max(sl);
                r_amp = r_amp.max(sr);
            }
            // At the wheel of a car a pistol is drawn at the hip as well.
            let wears = base_armed || (in_vehicle() && vehicle_hands() != 0 && cs.active && motion_controls() && !menu_open && !in_cutscene() && camera_hook_recently_live() && !flying::in_craft());
            let hand = (holsters() != 0 && wears && cs.right_pos_valid && frame.position_valid)
                .then(|| [cs.right_pos.x - raw_head_pos[0], cs.right_pos.y - raw_head_pos[1], cs.right_pos.z - raw_head_pos[2]]);
            r_amp = r_amp.max(reach.step(hand, head_q, now_ms));
            let buzz = wheel.step([cs.left_grip, cs.right_grip].map(|grip| cs.active && grip && !menu_open), hands, seat_q, now_ms);
            (l_amp, r_amp) = (l_amp.max(buzz[0]), r_amp.max(buzz[1]));
            let buzz = flight.step([cs.left_grip, cs.right_grip].map(|grip| cs.active && grip && !menu_open), [cs.left_trigger, cs.right_trigger], cs.grips, seat_q, now_ms);
            (l_amp, r_amp) = (l_amp.max(buzz[0]), r_amp.max(buzz[1]));
            if cs.active && !menu_open {
                (l_amp, r_amp) = (l_amp.max(pulsing(0)), r_amp.max(pulsing(1)));
            }
            xr.apply_haptics(l_amp, r_amp, now_ms);
        }
        let recentered = if level {
            // A runtime can also jump LOCAL without an event. Only compare consecutive
            // live samples; a tracking dropout or a long frame is not a recenter.
            let mut space_changed = frame.space_changed;
            if frame.raw_orientation_valid {
                if let Some((pq, pp, pos_ok, t)) = prev_raw_head
                    && now_ms.saturating_sub(t) <= 50
                {
                    let dot = (pq.x*head_q.x + pq.y*head_q.y + pq.z*head_q.z + pq.w*head_q.w).abs().min(1.0);
                    let angle = 2.0 * dot.acos();
                    let distance = if frame.raw_position_valid && pos_ok {
                        (raw_head_pos[0]-pp[0]).hypot(raw_head_pos[1]-pp[1]).hypot(raw_head_pos[2]-pp[2])
                    } else {
                        0.0
                    };
                    if !space_changed && (angle > 0.78 || distance > 0.35) {
                        space_changed = true;
                        vr_log(&format!("vr: LOCAL pose jump ({:.1} deg, {distance:.2} m)", angle.to_degrees()));
                    }
                }
                prev_raw_head = Some((head_q, raw_head_pos, frame.raw_position_valid, now_ms));
            } else {
                prev_raw_head = None;
            }
            let requested = RECENTER_REQ.swap(false, Ordering::AcqRel);
            if space_changed {
                // While waiting for valid tracking, never apply the old LOCAL
                // heading to the new coordinate system.
                center.heading = None;
                overlay_ref_quat = None;
                let mut ring = CAM_POSE_RING.lock().unwrap_or_else(|e| e.into_inner());
                // Measured in the space that ends here.
                *SIX_DOF_EYE.lock().unwrap_or_else(|e| e.into_inner()) = None;
                LOCAL_EPOCH.fetch_add(1, Ordering::AcqRel);
                ring.fill(None);
            }
            let recentered = center.update(
                requested || space_changed,
                frame.raw_orientation_valid.then_some(frame.views[0].pose.orientation),
                frame.raw_position_valid.then_some(raw_head_pos),
                six_dof(),
            );
            if recentered || space_changed {
                filt_pos = None;
                filt_cam_q = None;
                last_ypr = None;
                aim_start_ms = None;
                aim_shift_cur = 0.0;
                GUN_AIM_DECOUPLED.store(false, Ordering::Release);
                crosshair::set_title_aim(None);
                clear_head_delta();
                for a in &SIX_DOF_OFFSET_01MM { a.store(0, Ordering::Relaxed); }
                for a in &ROOM_STEP_STICK_1E4 { a.store(0, Ordering::Relaxed); }
                ref_pos = None;
                POSE_HISTORY.lock().unwrap_or_else(|e| e.into_inner()).clear();
                last_atw_target_ms = 0;
                last_warp_copy_val = 0;
                prev_asw_left = None;
                smooth_asw_vel = [0.0; 3];
                RESET_NEXT_GUIDE.store(true, Ordering::Release);
            }
            recentered
        } else {
            false
        };
        let head_pos = if frame.position_valid {
            if let Some(fp) = filt_pos {
                let dt = (now_ms.saturating_sub(filt_pos_ms) as f32 * 0.001).clamp(0.002, 0.1);
                let dx = raw_head_pos[0] - fp[0];
                let dy = raw_head_pos[1] - fp[1];
                let dz = raw_head_pos[2] - fp[2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                if dist > 0.35 {
                    filt_pos = Some(raw_head_pos);
                    filt_pos_ms = now_ms;
                    raw_head_pos
                } else {
                    // One-Euro adaptive alpha: min_cutoff=1.5 Hz when still, beta=20.0 when moving.
                    let speed = dist / dt;
                    let cutoff = 1.5 + 20.0 * speed;
                    let tau = 1.0 / (std::f32::consts::TAU * cutoff);
                    let alpha = (dt / (dt + tau)).clamp(0.05, 1.0);
                    let next = [fp[0] + dx * alpha, fp[1] + dy * alpha, fp[2] + dz * alpha];
                    filt_pos = Some(next);
                    filt_pos_ms = now_ms;
                    next
                }
            } else {
                filt_pos = Some(raw_head_pos);
                filt_pos_ms = now_ms;
                raw_head_pos
            }
        } else {
            filt_pos = None;
            raw_head_pos
        };
        let menu_open = crate::overlay::menu_shown();
        let overlay_open = menu_open && !menu_hangs();
        let hanging = menu_open && !overlay_open;
        let modes = FrameModes { display: DISPLAY_MODE.load(Ordering::Relaxed), stereo: stereo_mode() };
        let mut pose_snapped = false;
        if level {
            if recentered {
                let generation = RECENTER_GEN.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
                if frame.raw_position_valid {
                    ref_pos = Some(raw_head_pos);
                    hold_pos = raw_head_pos;
                }
                if overlay_open {
                    overlay_ref_quat = Some(head_q);
                }
                let (yaw, pitch, roll) = quat_to_ypr(head_q);
                vr_log(&format!(
                    "vr: level recenter #{generation} display_ns={} yaw={:.2} live_pitch={:.2} live_roll={:.2} xyz={raw_head_pos:.3?}",
                    frame.predicted_display_time, yaw.to_degrees(), pitch.to_degrees(), roll.to_degrees()
                ));
            }
            record_pose_sample(now_ms, head_q);
            if ref_pos.is_none() && frame.raw_position_valid {
                ref_pos = Some(head_pos);
                hold_pos = head_pos;
            }
        } else {
            if frame.orientation_valid {
                if let Some((pq, pp, ppos_ok, _)) = prev_raw_head {
                    let dot = (pq.x * head_q.x + pq.y * head_q.y + pq.z * head_q.z + pq.w * head_q.w)
                        .abs()
                        .min(1.0);
                    let ang = 2.0 * dot.acos();
                    let pos_jump = if frame.position_valid && ppos_ok {
                        let dx = head_pos[0] - pp[0];
                        let dy = head_pos[1] - pp[1];
                        let dz = head_pos[2] - pp[2];
                        (dx * dx + dy * dy + dz * dz).sqrt()
                    } else {
                        0.0
                    };
                    if ang > 0.78 || pos_jump > 0.35 {
                        pose_snapped = true;
                        vr_log(&format!(
                            "vr: OpenXR system recenter pose-snap detected (ang={:.1} deg, pos={:.2} m)",
                            ang.to_degrees(),
                            pos_jump
                        ));
                    }
                }
                prev_raw_head = Some((head_q, head_pos, frame.position_valid, now_ms));
            } else {
                prev_raw_head = None;
            }
            if RECENTER_REQ.swap(false, Ordering::AcqRel) || pose_snapped || ref_quat.is_none() {
                RECENTER_GEN.fetch_add(1, Ordering::Relaxed);
                recenter_level_frames = 45;
                // Re-anchor `ref_quat` and `overlay_ref_quat` for ~200 ms (15 frames) so if
                // `REFERENCE_SPACE_CHANGE_PENDING` arrived before the runtime snapped the pose,
                // we still lock onto the exact post-snap gaze.
                recenter_anchor_frames = 15;
                ref_quat = Some(head_q);
                if frame.position_valid {
                    ref_pos = Some(head_pos);
                    hold_pos = head_pos;
                }
                if overlay_open {
                    overlay_ref_quat = Some(head_q);
                }
                last_ypr = None;
                aim_start_ms = None;
                GUN_AIM_DECOUPLED.store(false, Ordering::Release);
                clear_head_delta();
                if let Ok(mut h) = POSE_HISTORY.lock() {
                    h.clear();
                }
                last_atw_target_ms = 0;
                record_pose_sample(now_ms, head_q);
            } else {
                record_pose_sample(now_ms, head_q);
                if recenter_anchor_frames > 0 {
                    recenter_anchor_frames -= 1;
                    ref_quat = Some(head_q);
                    if overlay_open {
                        overlay_ref_quat = Some(head_q);
                    }
                    if frame.position_valid {
                        ref_pos = Some(head_pos);
                        hold_pos = head_pos;
                    }
                    last_ypr = None;
                    RECENTER_GEN.fetch_add(1, Ordering::Relaxed);
                    clear_head_delta();
                }
            }
            if ref_pos.is_none() && frame.position_valid {
                ref_pos = Some(head_pos);
                hold_pos = head_pos;
            }
        }
        if frame.predicted_display_period > 0 {
            let ns = period.observe(frame.predicted_display_period as u64, true);
            let was = DISPLAY_PERIOD_NS.swap(ns, Ordering::Relaxed);
            // A runtime's spacewarp (VD SSW, ASW) may halve the app's rate: log what it reports.
            if was == 0 || (was as i64 - ns as i64).unsigned_abs() > 200_000 {
                vr_log(&format!(
                    "vr: headset frame period {:.2} ms ({:.1} Hz), FPS lock {}",
                    ns as f64 * 1e-6,
                    1e9 / ns as f64,
                    lock_label()
                ));
            }
        }
        // When the F10 overlay opens, anchor it directly in front of the user's current gaze
        // as a room-fixed panel; on close, resync so VR resumes immediately.
        if overlay_open {
            if overlay_ref_quat.is_none() {
                overlay_ref_quat = Some(head_q);
                clear_head_delta();
            }
        } else if overlay_ref_quat.is_some() {
            overlay_ref_quat = None;
            last_ypr = None;
            clear_head_delta();
        }
        let active_ref = if overlay_open {
            overlay_ref_quat.unwrap_or(head_q)
        } else {
            if level { center.heading.unwrap_or(head_q) } else { ref_quat.unwrap_or(XrQuaternionf::IDENTITY) }
        };
        seat_q = active_ref;
        // Native Stereo shows a picture several refreshes after its camera pose was read. Aim that
        // pose at the refresh that will show it (`pose_lead`). An external body mod reads the
        // measured head, so its arms need the camera there too.
        let lead_mode = if was_head_on && paired.is_some() && !external_arms() { head_lead() } else { 0 };
        if frame.space_changed || pose_snapped { lead.reset(); }
        let now_ns = frame.predicted_display_time;
        let ahead_ns = lead.advance(now_ns, DISPLAY_PERIOD_NS.load(Ordering::Relaxed), lead_mode);
        let led_q = (ahead_ns > 0 && frame.raw_orientation_valid && !pose_snapped)
            .then(|| xr.head_orientation_at(now_ns + ahead_ns)).flatten()
            .map(|led| lead.aim(now_ns, ahead_ns, head_q, led));
        lead.note_head(now_ns, head_q);
        let drive_q = led_q.unwrap_or(head_q);
        // Smooth tiny sub-0.05 deg IMU/optical micro-tremor on the quaternion driving the title's
        // camera (OpenXR ATW still uses raw `head_q` for 0-latency display warp).
        let cam_head_q = if frame.orientation_valid && !pose_snapped {
            if let Some(fq) = filt_cam_q {
                let dt = (now_ms.saturating_sub(filt_cam_ms) as f32 * 0.001).clamp(0.002, 0.1);
                let dot = (fq.x * drive_q.x + fq.y * drive_q.y + fq.z * drive_q.z + fq.w * drive_q.w)
                    .abs()
                    .min(1.0);
                let ang = 2.0 * dot.acos();
                if ang > 0.35 {
                    filt_cam_q = Some(drive_q);
                    filt_cam_ms = now_ms;
                    drive_q
                } else {
                    let ang_vel = ang / dt; // rad/s
                    let cutoff = 3.5 + 45.0 * ang_vel;
                    let tau = 1.0 / (std::f32::consts::TAU * cutoff);
                    let alpha = (dt / (dt + tau)).clamp(0.12, 1.0);
                    let nq = nlerp_pose([fq.x, fq.y, fq.z, fq.w], [drive_q.x, drive_q.y, drive_q.z, drive_q.w], alpha);
                    let next = XrQuaternionf { x: nq[0], y: nq[1], z: nq[2], w: nq[3] };
                    filt_cam_q = Some(next);
                    filt_cam_ms = now_ms;
                    next
                }
            } else {
                filt_cam_q = Some(drive_q);
                filt_cam_ms = now_ms;
                drive_q
            }
        } else {
            filt_cam_q = Some(drive_q);
            filt_cam_ms = now_ms;
            drive_q
        };
        let photo_open = photo_mode_open();
        let camera_recent = camera_hook_recently_live();
        let panel_menu = menu_screen_open();
        let panel_cutscene = in_cutscene();
        let stereo_on = camera_recent
            && !panel_menu
            && !photo_open
            && !flat_cutscene()
            && !overlay_open;
        let head_on = modes.display == 0 && stereo_on;

        let rel_q = q_norm(q_mul(q_conj(active_ref), cam_head_q));
        let (raw_yaw, raw_pitch, roll) = quat_to_ypr(rel_q);
        let zoom_fov_live = (head_on && !overlay_open && !panel_cutscene).then(zoom_fov_deg).flatten();
        let tp_pre_aim = third_person_active() && third_person_aiming();
        if head_on && !overlay_open && zoom_fov_live.is_none() && !tp_pre_aim {
            gaze_filter.observe(cs.eye_gaze_valid, cs.eye_gaze_tan, now_ms);
            let live_eye = scope_eye_entry_offset(gaze_filter.fixation(now_ms, 250), roll);
            LIVE_EYE_ENTRY_URAD[0].store((live_eye.0 * 1e6).round() as i32, Ordering::Relaxed);
            LIVE_EYE_ENTRY_URAD[1].store((live_eye.1 * 1e6).round() as i32, Ordering::Relaxed);
        } else if tp_pre_aim && zoom_fov_live.is_none() {
            if now_ms.saturating_sub(gaze_filter.last_valid_ms) > 600 {
                LIVE_EYE_ENTRY_URAD[0].store(0, Ordering::Relaxed);
                LIVE_EYE_ENTRY_URAD[1].store(0, Ordering::Relaxed);
            }
        } else if !head_on || overlay_open {
            gaze_filter.reset();
            LIVE_EYE_ENTRY_URAD[0].store(0, Ordering::Relaxed);
            LIVE_EYE_ENTRY_URAD[1].store(0, Ordering::Relaxed);
        }
        let eye_entry = latched_scope_entry_offset();
        let recenter_gen = RECENTER_GEN.load(Ordering::Relaxed);
        let stab_dt = if scope_stab_ms > 0 {
            (now_ms.saturating_sub(scope_stab_ms) as f32 * 0.001).clamp(0.002, 0.1)
        } else {
            1.0 / 90.0
        };
        scope_stab_ms = now_ms;
        let (yaw, pitch, scope_stab_active, scope_stab_entered, scope_stab_exited) = scope_stab.update(
            zoom_fov_live,
            zoom_display_vfov_deg(cam_fov_deg()),
            scope_stab_mode(),
            scope_pitch_deg(),
            eye_entry,
            stab_dt,
            raw_yaw,
            raw_pitch,
            recenter_gen,
            frame.orientation_valid && !pose_snapped,
        );
        if scope_stab_entered && let Some(zf) = zoom_fov_live {
            last_ypr = Some((yaw, pitch));
            vr_log(&format!(
                "vr: scope entry (fov={zf:.1} deg, fp={}, stab={}, dof={}, detail={}, eye_snap=[{:+.2}, {:+.2}] deg, raw=[{:+.2}, {:+.2}, roll={:+.2}] -> out=[{:+.2}, {:+.2}] deg)",
                !third_person_active(),
                scope_stab_mode(),
                scope_dof_mode(),
                scope_detail_mode(),
                eye_entry.0.to_degrees(),
                eye_entry.1.to_degrees(),
                raw_yaw.to_degrees(),
                raw_pitch.to_degrees(),
                roll.to_degrees(),
                yaw.to_degrees(),
                pitch.to_degrees(),
            ));
        }
        let detail_boost = effective_scope_detail_boost(
            scope_detail_mode(),
            zoom_fov_live.is_some(),
            now_ms,
            &mut scope_detail_hold_until_ms,
        );
        SCOPE_DETAIL_ACTIVE.store(detail_boost, Ordering::Relaxed);
        if scope_stab_exited {
            zoom_stab_gen = zoom_stab_gen.wrapping_add(1);
            last_ypr = Some((yaw, pitch));
        }
        // While scope stabilization is active, keep OpenXR ATW bound to raw `head_q` so stabilized
        // or 1/M-scaled camera lag never pushes the scope image off-screen into black borders.
        let atw_stamp_q = if scope_stab_active { head_q } else { cam_head_q };
        let vr_stick = if cs.active { cs.right_x.abs().max(cs.right_y.abs()) } else { 0.0 };
        stick_latched = if stick_latched { vr_stick > 0.15 } else { vr_stick > 0.30 };
        let right_stick_active = GAMEPAD_RIGHT_STICK_ACTIVE.load(Ordering::Relaxed) || stick_latched;
        *HEAD_DRIVE_STATE.lock().unwrap_or_else(|e| e.into_inner()) = HeadDriveState {
            head_q: [atw_stamp_q.x, atw_stamp_q.y, atw_stamp_q.z, atw_stamp_q.w],
            yaw,
            pitch,
            roll,
            right_stick_active,
            recenter_gen,
            local_epoch: local_epoch(),
            zoom_gen: zoom_stab_gen,
            scope_stabilized: scope_stab_active,
            zoom_active: scope_stab.active,
            aim: HeadAim::new(now_ns, head_q, local_epoch()),
        };
        if head_on != was_head_on && vivr::selected() {
            static TRANSITIONS: AtomicU32 = AtomicU32::new(0);
            let n = TRANSITIONS.fetch_add(1, Ordering::Relaxed);
            if n < 32 || n % 100 == 0 {
                vr_log(&format!("vr: VIVR transition #{n} head={head_on} camera_recent={camera_recent} menu={panel_menu} photo={photo_open} overlay={overlay_open} cutscene={panel_cutscene} display={}", modes.display));
            }
        }
        HEAD_ON.store(head_on, Ordering::Release);
        STEREO_ON.store(stereo_on, Ordering::Release);
        static PREV_PHOTO_OPEN: AtomicBool = AtomicBool::new(false);
        if PREV_PHOTO_OPEN.swap(photo_open, Ordering::Relaxed) != photo_open {
            vr_log(&format!(
                "vr: photo_mode={photo_open} (menu={}, cutscene={}, head_on={head_on})",
                menu_screen_open(),
                in_cutscene()
            ));
        }
        // Re-zero 6DoF origin whenever gameplay head-tracking starts (so headset sitting on desk
        // during loading never leaves the player 0.75 m too tall!).
        if head_on && !was_head_on && (if level { frame.raw_position_valid } else { frame.position_valid }) {
            ref_pos = Some(head_pos);
            hold_pos = head_pos;
        }
        if larp_arms() || IK_LIVE.load(Ordering::Relaxed) {
            // The title places the hands relative to its camera, so they need the camera's pose.
            let view_q = if led_q.is_some() { cam_head_q } else { head_q };
            // The hands as well are drawn where they will be when the picture is shown.
            let hands = if hand_lead() != 0 && ahead_ns > 0 && !in_vehicle() && !SCOPE_OPEN.load(Ordering::Relaxed) {
                let led = xr.grips_at(now_ns + ahead_ns);
                [0usize, 1].map(|k| cs.grips[k].map(|now| led[k].map_or(now, |led| pose_lead::hand(now, led))))
            } else {
                cs.grips
            };
            update_grips([cs.grips, hands],raw_head_pos,view_q,head_on && frame.position_valid && frame.orientation_valid && cs.active);
        }
        let period_ns = DISPLAY_PERIOD_NS.load(Ordering::Relaxed);
        let real = FG_REAL_COPIES.load(Ordering::Relaxed);
        // Synced stereo produces two eye copies per game frame.
        let paced = head_on && !stereo_synced() && frame.should_render;
        let reading = comfort::Reading::take(frame.predicted_display_time, real, period_ns);
        governor.frame(paced, reading);
        crowd.frame(paced, reading);
        let (local_yaw, local_pitch, _) = quat_to_ypr(head_q);
        let (ref_yaw, _, _) = quat_to_ypr(active_ref);
        let hud_mode = if head_on && frame.orientation_valid { hud_follow() } else { 0 };
        let pull_to_gaze = radial_wheel_open() || ADS_HELD.load(Ordering::Relaxed);
        let (hud_panel_yaw, hud_panel_pitch) = follow.update_pose(
            hud_mode,
            frame.predicted_display_time,
            RECENTER_GEN.load(Ordering::Relaxed),
            (local_yaw, local_pitch),
            (ref_yaw, 0.0),
            pull_to_gaze,
        );
        let hud_delta = if hud_mode == 0 {
            [0.0; 2]
        } else {
            [
                wrap_pi(local_yaw - hud_panel_yaw).clamp(-1.5, 1.5).tan(),
                (local_pitch - hud_panel_pitch).clamp(-1.5, 1.5).tan(),
            ]
        };
        was_head_on = head_on;
        let vehicle_aim = !panel_cutscene && vehicle_hud::sync(head_on && !panel_cutscene && frame.orientation_valid);
        let mut six_dof_eye = None;
        let rot_mat = if head_on && frame.orientation_valid {
            let dead_rad = if scope_stab_active {
                0.0
            } else {
                (HEAD_DEAD_X100.load(Ordering::Relaxed) as f32 * 0.01).to_radians()
            };
            let gain = head_gain();
            let in_veh = in_vehicle();
            // Motion aim automatically whenever a weapon is equipped in first-person.
            // Left trigger is left completely free for in-game actions.
            let weapon_out = larp_arms() && !third_person_active() && attachment_axis().is_some();
            let gun_aiming = !in_veh
                && !panel_cutscene
                && motion_controls()
                && !external_arms()
                && cs.right_aim_valid
                && weapon_out;
            // Right-Hand Point-to-Shoot Drive-By: inside a vehicle with motion controls,
            // holding Left Grip (LB, native drive-by aim/fire) steers the drive-by reticle
            // directly from the right VR controller while RT stays Gas and head look stays free.
            // With one job per hand that grip steers, and the weapon in the hand points by itself.
            let veh_hand_aiming = in_veh
                && !one_job_per_hand()
                && !panel_cutscene
                && motion_controls()
                && cs.right_aim_valid
                && (cs.left_grip || cs.left_bumper);
            let mut dy_head = 0.0f32;
            let mut dp_head = 0.0f32;
            if let Some((ly, lp)) = last_ypr {
                let dy = wrap_pi(yaw - ly);
                let dp = pitch - lp;
                if dy.abs() > dead_rad || dp.abs() > dead_rad {
                    dy_head = dy;
                    dp_head = dp;
                    last_ypr = Some((yaw, pitch));
                }
            } else {
                last_ypr = Some((yaw, pitch));
            }
            let gamepad_aiming = GAMEPAD_AIMING.load(Ordering::Relaxed)
                || (cs.active && (cs.left_trigger > 0.15 || cs.right_trigger > 0.15));
            // Zoomed sniper scopes / binoculars are always first-person optical views driven by
            // `vrcam`'s exact `FP_ANCHOR` + `ScopeStabilizer` rather than `tp_aiming` mousehook deltas.
            let tp_aiming = !in_veh
                && !panel_cutscene
                && third_person_active()
                && gamepad_aiming
                && !gun_aiming
                && zoom_fov_live.is_none();
            THIRD_PERSON_AIMING.store(tp_aiming, Ordering::Relaxed);
            let (dy_add, mut dp_add) = if gun_aiming {
                last_veh_aim_yp = None;
                // Match the drawn attachment when present. Keep the original
                // controller mapping for sessions without skeletal tracking.
                let started = *aim_start_ms.get_or_insert(now_ms);
                let mut d_aim_y = 0.0f32;
                let mut d_aim_p = 0.0f32;
                let seq = AIM_RETICLE_SEQ.load(Ordering::Acquire);
                if now_ms.saturating_sub(started) >= 100
                    && seq != last_reticle_seq
                    && let Some(have) = crosshair::title_aim_in_room()
                {
                    last_reticle_seq = seq;
                    // Both in the room: seen from the head, each of its turns would shake the aim.
                    let by_hand = hand_aims();
                    let want = match attachment().filter(|_| cs.active && !by_hand) {
                        // Off to the side or behind, like a hand that hangs down: the title keeps its aim.
                        Some((axis, room)) => room.filter(|_| axis[1] > 0.15),
                        None if by_hand && hand_points(1).is_none_or(|way| way[1] < 0.15) => None,
                        None => {
                            const AIM_DIST_M: f32 = 12.0;
                            let hand = if cs.right_pos_valid && frame.position_valid {
                                [cs.right_pos.x - head_pos[0], cs.right_pos.y - head_pos[1], cs.right_pos.z - head_pos[2]]
                            } else {
                                [0.0; 3]
                            };
                            let dir = q_rotate(q_norm(cs.right_aim_quat), [0.0, 0.0, -1.0]);
                            Some(std::array::from_fn(|i| hand[i] + dir[i] * AIM_DIST_M))
                        }
                    };
                    if let Some([left, up]) = want.and_then(|want| crosshair::turn(have, want)) {
                        if seq % 30 == 0 {
                            vr_log(&format!("vr: model camera error degrees=({:.2},{:.2})", -left.to_degrees(), up.to_degrees()));
                        }
                        // Half the error per game sample: settles in a few frames without overshoot
                        // (the next sample may still predate this turn).
                        const AIM_LOOP_GAIN: f32 = 0.5;
                        if left.abs() > 0.0015 {
                            d_aim_y = (left * AIM_LOOP_GAIN).clamp(-0.25, 0.25);
                        }
                        if up.abs() > 0.0015 {
                            d_aim_p = (up * AIM_LOOP_GAIN).clamp(-0.25, 0.25);
                        }
                    }
                }
                GUN_AIM_DECOUPLED.store(true, Ordering::Release);
                if GAMEPAD_RIGHT_STICK_ACTIVE.load(Ordering::Relaxed) {
                    (0.0, d_aim_p * gain)
                } else {
                    (d_aim_y * gain, d_aim_p * gain)
                }
            } else if veh_hand_aiming {
                // Right-Hand Point-to-Shoot Drive-By: feed right controller angular delta into
                // the game's drive-by aim while keeping the head view decoupled so you can
                // watch the road and point out the window independently.
                aim_start_ms = None;
                crosshair::set_title_aim(None);
                let (ay, ap, _) = quat_to_ypr(q_norm(cs.right_aim_quat));
                let (d_aim_y, d_aim_p) = if let Some((lay, lap)) = last_veh_aim_yp {
                    (wrap_pi(ay - lay).clamp(-0.35, 0.35), (ap - lap).clamp(-0.35, 0.35))
                } else {
                    (0.0, 0.0)
                };
                last_veh_aim_yp = Some((ay, ap));
                GUN_AIM_DECOUPLED.store(true, Ordering::Release);
                (d_aim_y * gain, d_aim_p * gain)
            } else if third_person_active() && !tp_aiming && !vehicle_aim {
                last_veh_aim_yp = None;
                // Third-Person VR (exploring): do NOT pump head rotation into `mousehook` (which
                // orbits the camera on a boom arm like stick rotation). Instead, `vrcam` rotates
                // the camera IN PLACE by exact 1:1 head `(yaw, pitch)`, keeping the right stick
                // free to orbit. When aiming (`tp_aiming`), we fall through to direct aim-aligned
                // camera tracking so the title's reticle and bullet trajectory match 100%!
                aim_start_ms = None;
                GUN_AIM_DECOUPLED.store(false, Ordering::Release);
                crosshair::set_title_aim(None);
                (0.0, 0.0)
            } else if tp_aiming || vehicle_aim {
                last_veh_aim_yp = None;
                aim_start_ms = None;
                GUN_AIM_DECOUPLED.store(false, Ordering::Release);
                crosshair::set_title_aim(None);
                (dy_head * gain, dp_head * gain)
            } else {
                last_veh_aim_yp = None;
                // First-Person VR: `vrcam` locks `camFrame[0..3]` directly to exact 1:1 OpenXR
                // `(anchor_yaw + hd.yaw, hd.pitch)` (native VR zero-lag turning) and publishes
                // the closed-loop body-catchup residual to `mousehook` via `set_cam_residual`.
                aim_start_ms = None;
                GUN_AIM_DECOUPLED.store(false, Ordering::Release);
                crosshair::set_title_aim(None);
                (0.0, 0.0)
            };
            // One-shot horizon pitch leveling right after VR Recenter (never runs during normal
            // up/down head movement so vertical look has zero bounce or overshoot!).
            if !level && recenter_level_frames > 0 && !gun_aiming && !right_stick_active && !third_person_active() && !in_veh {
                recenter_level_frames -= 1;
                if let Some(gp) = last_game_pitch {
                    let err = (pitch - gp).clamp(-1.2, 1.2);
                    if err.abs() > 0.03 {
                        let corr = (err * 0.06).clamp(-0.035, 0.035);
                        dp_add += corr * gain;
                    } else {
                        recenter_level_frames = 0;
                    }
                }
            }
            if dy_add != 0.0 || dp_add != 0.0 {
                let dy_u = (dy_add * 1e6).round().clamp(-1_500_000.0, 1_500_000.0) as i32;
                let dp_u = (dp_add * 1e6).round().clamp(-1_500_000.0, 1_500_000.0) as i32;
                HEAD_DYAW_URAD.fetch_add(dy_u, Ordering::Relaxed);
                HEAD_DPITCH_URAD.fetch_add(dp_u, Ordering::Relaxed);
            }
            // True in-engine 6DoF head position offset (VIVR 1 cm TAA dead zone) published to `larp-hle::vrcam`,
            // plus true roomscale follow-step walking (smoothly pulls horizontal `ref_pos` so stepping
            // forward stops when you stop, with no stuck-joystick drift or ±1.25 m room wall).
            // Smoothly center 6DoF translation to 0 while aiming down sights / looking through
            // scopes so the camera stays centered behind the sights instead of drifting
            // sideways/downward into the rifle barrel or shearing on head turns. Not with the weapon in
            // the player's own hand.
            let ads_focus = !in_veh
                && !panel_cutscene
                && !overlay_open
                && (zoom_fov_live.is_some() || (!sights_by_hand() && !third_person_active() && ADS_HELD.load(Ordering::Relaxed)));
            let target_6dof = if ads_focus { 0.0 } else { 1.0 };
            let step_6dof = (stab_dt / 0.14).clamp(0.02, 1.0);
            ads_six_dof_scale = if (target_6dof - ads_six_dof_scale).abs() <= step_6dof {
                target_6dof
            } else {
                ads_six_dof_scale + step_6dof.copysign(target_6dof - ads_six_dof_scale)
            };
            if frame.position_valid && six_dof() {
                if let Some(mut rp) = ref_pos {
                    let dx = head_pos[0] - hold_pos[0];
                    let dy = head_pos[1] - hold_pos[1];
                    let dz = head_pos[2] - hold_pos[2];
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                    // 1 cm hold-and-drag dead zone for rock-solid TAA & shadows, 3.5 cm behind the
                    // title's sights. Late Head Warp makes up the difference in the picture, so there
                    // it only has to swallow tracking noise.
                    let dead_m: f32 = if scope_stab_active || ads_focus {
                        0.035
                    } else if late_warped && native_stereo() {
                        0.002
                    } else {
                        0.01
                    };
                    if dist > dead_m {
                        let s = (dist - dead_m) / dist;
                        hold_pos[0] += dx * s;
                        hold_pos[1] += dy * s;
                        hold_pos[2] += dz * s;
                    }
                    let (rsx, rsy) = if roomstep_enabled() && !vivr::selected() && !in_veh && !overlay_open && !scope_stab_active && !ads_focus {
                        let dt_s = (period_ns as f32 * 1e-9).clamp(0.002, 0.05);
                        advance_room_step(&mut rp, hold_pos, head_q, dt_s)
                    } else {
                        (0.0, 0.0)
                    };
                    ref_pos = Some(rp);
                    ROOM_STEP_STICK_1E4[0].store((rsx * 10_000.0).round() as i32, Ordering::Relaxed);
                    ROOM_STEP_STICK_1E4[1].store((rsy * 10_000.0).round() as i32, Ordering::Relaxed);
                    let delta_room = [
                        hold_pos[0] - rp[0],
                        hold_pos[1] - rp[1],
                        hold_pos[2] - rp[2],
                    ];
                    let d_cam = if level {
                        center::camera_offset(
                            cam_head_q, delta_room, !third_person_active() && !in_veh,
                        )
                    } else {
                        // The title adds the offset along its camera's axes.
                        let view_q = if led_q.is_some() { cam_head_q } else { head_q };
                        let (_, _, head_roll) = quat_to_ypr(view_q);
                        let head_no_roll = q_norm(q_mul(view_q, q_from_z_roll(-head_roll)));
                        q_rotate(q_conj(head_no_roll), delta_room)
                    };
                    let ws = world_scale();
                    let mut published = [0.0f32; 3];
                    let mut reached = true;
                    for i in 0..3 {
                        let v = (d_cam[i] * ws * ads_six_dof_scale).clamp(-1.25, 1.25);
                        reached &= v == d_cam[i] * ws;
                        published[i] = v;
                        SIX_DOF_OFFSET_01MM[i].store((v * 10_000.0).round() as i32, Ordering::Relaxed);
                    }
                    // On foot the title adds the offset along level axes. Unless it was made for those,
                    // looking up or down puts the camera beside the head: Late Head Warp starts there.
                    let camera_at = if !level && !third_person_active() && !in_veh {
                        center::level_place(cam_head_q, rp, d_cam)
                    } else {
                        hold_pos
                    };
                    six_dof_eye = reached.then_some((published, camera_at));
                }
            } else {
                for a in &SIX_DOF_OFFSET_01MM {
                    a.store(0, Ordering::Relaxed);
                }
                for a in &ROOM_STEP_STICK_1E4 {
                    a.store(0, Ordering::Relaxed);
                }
            }
            // Mono and depth stereo still apply roll in the display warp.
            q_to_mat3(q_from_z_roll(roll))
        } else {
            last_ypr = Some((yaw, pitch));
            ads_six_dof_scale = 1.0;
            AIM_EYE_BIAS_1E4.store(0, Ordering::Relaxed);
            aim_start_ms = None;
            GUN_AIM_DECOUPLED.store(false, Ordering::Release);
            for a in &SIX_DOF_OFFSET_01MM {
                a.store(0, Ordering::Relaxed);
            }
            for a in &ROOM_STEP_STICK_1E4 {
                a.store(0, Ordering::Relaxed);
            }
            // F10 overlay / menus / title screen / 3D Screen mode: room-fixed 3D window.
            q_to_mat3(rel_q)
        };

        *SIX_DOF_EYE.lock().unwrap_or_else(|e| e.into_inner()) = six_dof_eye;

        let base_ipd_m = (IPD_MM_X10.load(Ordering::Relaxed) as f32 * 0.0001) * world_scale();
        let zoom_fov = (head_on && !overlay_open && !panel_cutscene).then(zoom_fov_deg).flatten();
        let ipd_m = base_ipd_m * zoom_ipd_scale_for(scope_3d_mode(), zoom_fov, zoom_display_vfov_deg(cam_fov_deg()));
        let use_aer = stereo_true() && stereo_on && ipd_m > 1e-5;
        let flat = stereo_true() && (!stereo_on || ipd_m <= 1e-5);
        let screen_changed = SCREEN_VIEW.swap(flat, Ordering::AcqRel) != flat;
        if screen_changed && stereo_mode()==DUAL_PASS {
            // Discard any unmatched pre-cutscene camera.
            dual::reset();
        }
        let baseline = if aer_swap_eyes() { -ipd_m } else { ipd_m };
        // pin() ran only after the previous display fence retired. If these
        // exact eyes are still current, the GPU can order both passes while
        // the CPU records the warp. Keep all leases until its final fence.
        let chain = modes.stereo == AFW_FG_STEREO && use_aer && afw_enabled()
            && prepared.as_ref().is_some_and(|p| {
                ahead::consecutive(pace_last_copy, p.ids, unsafe { mailbox.copy_fence.GetCompletedValue() })
                    && p.matches(Some(p.ids), &StereoConstants { afw_baseline: baseline, ..Default::default() })
            });
        if chain {
            chained += 1;
        } else if prepared.is_some() {
            // An unseen prepass must not become the next interpolation anchor.
            pinned_pair = None;
            prepared = None;
            post.interrupt();
            discarded += 1;
        }
        stages.mark("input");
        if !chain && fence_val > 0 {
            unsafe {
                if fence.GetCompletedValue() < fence_val {
                    let _ = fence.SetEventOnCompletion(fence_val, fence_event);
                    windows::Win32::System::Threading::WaitForSingleObject(fence_event, 2000);
                }
            }
            let completed = unsafe { fence.GetCompletedValue() };
            if completed == u64::MAX || completed < fence_val {
                // Never recycle a source or rewrite the OSR descriptor table
                // while the preceding display submission is still in flight.
                vr_log(&format!("vr: reconstruction display fence {completed}/{fence_val}, stopping VR worker"));
                break;
            }
            gpu_inputs.clear();
            mailbox.active_slot.store(u32::MAX, Ordering::Release);
            // Keep both source slots protected until the endpoint decision below.
            if midpoint_time.is_none() && !continuity.pinned() {
                mailbox.active_aer_slots[0].store(u32::MAX, Ordering::Release);
                mailbox.active_aer_slots[1].store(u32::MAX, Ordering::Release);
            }
        }

        stages.mark("display_fence");
        let projection=modes.stereo;
        // The display fence has retired for Alternate. Keep the provider
        // allocated but discard both eye queues and any pending 3/4 sample.
        if matches!(projection,ALTERNATE_AER|DUAL_PASS) && screen_changed {
            if let Some(fg) = &mut alternate { fg.interrupt(); }
            let mut eyes = mailbox.aer_eyes.lock().unwrap_or_else(|e| e.into_inner());
            for eye in eyes.iter_mut() { eye.clear(); }
            drop(eyes);
            midpoint_time = None;
            continuity = cadence::Continuity::default();
            for slot in &mailbox.active_aer_slots { slot.store(u32::MAX, Ordering::Release); }
            meter.publish(elapsed_ms(), None);
            vr_log(if flat { "vr: Alternate AER paused for single-image presentation" }
                else { "vr: Alternate AER resuming with new eye histories" });
        }
        let switching = osr != requested_osr && matches!(projection, 2 | AFW_FG_STEREO);
        if switching {
            // Neither direction can chain an AFW prepass. At this point
            // the display fence covers all reads of both providers' outputs.
            debug_assert!(!chain && gpu_inputs.is_empty());
            osr = requested_osr;
            pd::invalidate();
            osr_controller.detach();
            stereo.invalidate_cache();
            if let Some(fg) = &mut optical {
                fg.report_timing(FRAMES_SUBMITTED.load(Ordering::Relaxed));
                fg.interrupt();
            }
            misses = [0; 5];
            recovery_counts = [0; 2];
            deferred = 0;
            repeated_real = 0;
            stereo_holds = 0;
            vr_log(&format!("vr: live reconstruction -> {} stereo={projection} fence={fence_val}",
                if osr { "OSR" } else { "AFW" }));
        }
        let use_osr = osr && matches!(projection, 2 | AFW_FG_STEREO);
        if use_osr { osr_controller.initialize(); }
        let hybrid=matches!(projection,HYBRID|HYBRID_FG);
        let selected = fg_request.filter(|_| projection == AFW_FG_STEREO);
        // An explicitly requested XeSS swap chain already owns presentation.
        let ofxr_aer = matches!(projection,ALTERNATE_AER|DUAL_PASS) && !crate::xefg::presents();
        let native_settings = (ofxr_aer && native_stereo()).then(||(native_rate().max(1),if native_dlss(){0}else{framegen::alternate_resolution()}));
        let alternate_settings = (ofxr_aer && native_settings.is_none()).then(|| {
            let (output, guided) = framegen::alternate_mode();
            (output, if guided { framegen::alternate_resolution() } else { 0 }, guided)
        });
        let post_selected = ofxr_aer || matches!(projection, AFW_FG_STEREO | HYBRID_FG);
        let native_changed = paired.as_ref().map(|x|x.settings) != native_settings;
        if native_changed || optical.as_ref().map(framegen::Controller::settings) != selected
            || alternate.as_ref().map(framegen::alternate::Pipeline::settings) != alternate_settings {
            // Mode changes cross a retired fence. Drain old output references
            // before initializing a different provider or multiplier.
            post = Default::default();
            drop(optical.take());
            drop(alternate.take());
            drop(paired.take());
            paired=native_settings.map(native_pair::Native::new);
            alternate = alternate_settings.map(|(n, q, guided)| framegen::alternate::Pipeline::new(n, q, guided));
            optical = selected.map(framegen::Controller::new);
            stereo.invalidate_cache();
            midpoint_time = None;
            continuity = cadence::Continuity::default();
            meter.publish(elapsed_ms(), None);
        }
        // If a PD guide is lost, do not expose the raw mismatched AER pair.
        // Use the same single-frame depth fallback as Hybrid for this tick.
        let guarded_stereo=hybrid || (matches!(projection,2|AFW_FG_STEREO) && afw_enabled());
        if native_changed || switching || (projection!=last_projection && gpu_inputs.is_empty()) {
            osr_controller.invalidate();
            // Never pair frames across reconstruction methods; release all mode-specific
            // VRAM buffers (NGX DLSS-G features/outputs, Kestrel Hybrid textures, ahead
            // prepass, and stale queued snapshots) immediately after fence retirement.
            post=Default::default();
            hybrid_state=None;
            hybrid_error=false;
            prepared=None;
            pinned_pair=None;
            midpoint_time=None;
            mailbox.active_aer_slots[0].store(u32::MAX, Ordering::Release);
            mailbox.active_aer_slots[1].store(u32::MAX, Ordering::Release);
            if let Ok(mut g) = mailbox.aer_eyes.lock() {
                for q in g.iter_mut() {
                    // A frozen Synced pass must never prime the alternating timeline.
                    if matches!(projection,ALTERNATE_AER|DUAL_PASS) || matches!(last_projection,ALTERNATE_AER|DUAL_PASS) {
                        q.clear();
                    } else {
                        while q.len() > 1 { q.pop_front(); }
                    }
                }
            }
            meter.publish(elapsed_ms(),None);
            continuity = cadence::Continuity::default();
            if projection != last_projection {
                vr_log(&format!("vr: cleared mode buffers (stereo {last_projection} -> {projection})"));
            }
            last_projection=projection;
        }
        if !post_selected && gpu_inputs.is_empty() && post.has_resources() {
            meter.publish(elapsed_ms(), None);
            post = Default::default();
        }
        // Snapshot latest ALREADY-COMPLETED game frame(s) so `vr_queue` NEVER stalls waiting on
        // the title's 25-40 ms main graphics queue! Every 72/90Hz OpenXR frame finishes in < 0.5 ms!
        let copy_done = unsafe { mailbox.copy_fence.GetCompletedValue() };
        let pick_ready = |q: &mut std::collections::VecDeque<SharedFrame>| -> Option<SharedFrame> {
            // Trim older completed frames so at most one completed frame remains ahead of in-flight ones.
            while q.len() >= 2 && q[1].fence_val <= copy_done {
                q.pop_front();
            }
            q.iter().rev().find(|f| f.fence_val <= copy_done).cloned().or_else(|| q.front().cloned())
        };

        let previous_midpoint = midpoint_time.take();
        let mut selected_ids = None;
        let mut native_input = None;
        let mut native_aim = HeadAim::NONE;
        let mut picture_tilt = 0.0;
        let mut picture_lens = None;
        let mut picture_ahead = None;
        let mut native_guides = [None, None];
        let mut alternate_pass = None;
        let mut alternate_guide = None;
        let mut held_stereo = false;
        let mut afw_old = None;
        let mut recovery=HybridPath::Pair;
        if !hybrid || !use_aer { hybrid_fov=HybridFov::default(); }
        let aer_pair = if use_aer {
            let mut g = mailbox.aer_eyes.lock().unwrap_or_else(|e| e.into_inner());
            // pick_ready leaves the selected pair at the queue fronts. When the
            // next copy is one refresh early, leave it queued for the next midpoint.
            // Keep a valid stereo endpoint through a short guide dropout. Never
            // copy a stale guide onto new color, or hold through a cut/resize.
            let endpoint = if let Some([l, r]) = pinned_pair.take() {
                // Keep these inputs at the queue fronts for the following
                // real endpoint, even if another copy arrived during setup.
                for (q, id) in g.iter_mut().zip([l.fence_val, r.fence_val]) {
                    while q.front().is_some_and(|f| f.fence_val < id) { q.pop_front(); }
                }
                Some((l,r))
            } else if projection == AFW_FG_STEREO && continuity.pinned()
                && let (Some(l), Some(r)) = (g[0].front(), g[1].front())
                && let Some(next) = g.iter().flatten().filter(|f| f.fence_val <= copy_done)
                    .max_by_key(|f| f.fence_val)
                && (next.width, next.height, next.format) == (l.width, l.height, l.format)
                && next.depth.as_ref().is_none_or(|d| !d.reset && d.motion.is_none()
                    && l.depth.as_ref().is_some_and(|old| old.render == d.render
                        && (old.fov_rad - d.fov_rad).abs() < 0.01))
                && next.live_fov_rad.zip(l.live_fov_rad).is_none_or(|(a,b)| (a-b).abs() < 0.01)
                && continuity.hold([l.fence_val, r.fence_val], next.fence_val,
                    frame.predicted_display_time, DISPLAY_PERIOD_NS.load(Ordering::Relaxed))
            {
                held_stereo = true;
                Some((l.clone(), r.clone()))
            } else if post_selected && !ofxr_aer
                && let Some(time) = previous_midpoint
                && let (Some(l), Some(r)) = (g[0].front(), g[1].front())
                && l.fence_val.max(r.fence_val) == pace_last_copy
                && let Some(next) = g.iter().flatten().filter(|f| f.fence_val <= copy_done)
                    .max_by_key(|f| f.fence_val)
                && (next.width, next.height, next.format) == (l.width, l.height, l.format)
                && cadence::endpoint_due(time, frame.predicted_display_time,
                    DISPLAY_PERIOD_NS.load(Ordering::Relaxed), pace_last_copy, next.fence_val)
            {
                deferred += 1;
                Some((l.clone(), r.clone()))
            } else {
                None
            };
            let (ready_l, ready_r) = if let Some((l, r)) = endpoint {
                (Some(l), Some(r))
            } else if let Some(fg)=&paired {
                if let Some(([l,r], pass)) = native_pair::select(&g,copy_done,aer_swap_eyes(),fg.drain(),local_epoch()){
                    let cameras = l.native_stamp.and_then(|s| dual::cameras(s.pair));
                    if cameras.is_some() || pair_drawn != pass.serial {
                        pair_cameras = cameras;
                    }
                    let camera = cameras.map(|c| c[0]);
                    native_input=Some(alternate_input::Pass { reset: pass.reset | jump.at(pass.serial, camera), ..pass });
                    native_aim=l.aim;
                    mirror_track.pair(l.native_stamp.and_then(|s| Some(mirror_frames::Shown {
                        pair: s.pair, places: l.aim.mirrors(), cameras: dual::cameras(s.pair)?,
                    })));
                    native_guides=[l.depth.clone(),r.depth.clone()];
                    (Some(l),Some(r))
                }else{ (None,None) }
            } else if ofxr_aer && alternate_input::tagged(&g, copy_done) {
                // Untagged frames take the ordinary two-eye AER path below.
                // A 2x tick may have already published the quarter phases. Its
                // mixed endpoint is due next, even if a new eye is slightly early.
                let drain = previous_midpoint.filter(|&time| {
                    let dt = frame.predicted_display_time.saturating_sub(time);
                    dt > 0 && (dt as u64) < DISPLAY_PERIOD_NS.load(Ordering::Relaxed) * 3 / 2
                }).map(|_| pace_last_copy);
                let previous_2x = alternate.as_ref().and_then(|fg| fg.running_2x_serial())
                    .map(|serial| (pace_last_copy, serial));
                if let Some(pick) = alternate_input::select_for_display(&g, copy_done, aer_swap_eyes(), drain, previous_2x) {
                    let [l, r] = pick.eyes;
                    alternate_pass = Some((pick.pass, pick.catch_up));
                    (Some(l), Some(r))
                } else {
                    (None, None)
                }
            } else if stereo_synced() {
                // Atomic double-buffered stereo pair lock for Synced Sequential Stereo:
                // Never display `(L_{N+1}, R_N)` while `R_{N+1}` is still rendering! Pick the
                // latest completed Pass-1 eye (`second`), then pair it with the latest completed
                // Pass-0 eye (`first`) whose `fence_val < second.fence_val` so BOTH eyes flip
                // atomically from `(L_N, R_N)` -> `(L_{N+1}, R_{N+1})` on the exact same VR frame!
                let swap = usize::from(aer_swap_eyes());
                let first_idx = swap;
                let second_idx = 1 ^ swap;
                let second = pick_ready(&mut g[second_idx]);
                let first = if let Some(ref s) = second {
                    // Match `f.is_gen == s.is_gen` within the SAME stereo cycle (`fence_val` delta <= 3)
                    // so `R_N_gen` NEVER pairs with a stale `L_{N-1}_gen` from an earlier frame when
                    // `L_N_gen` was dropped by the frame pacer (which caused periodic stereo/FOV pulsing)!
                    g[first_idx]
                        .iter()
                        .rev()
                        .find(|f| {
                            f.fence_val <= copy_done
                                && f.fence_val < s.fence_val
                                && s.fence_val.saturating_sub(f.fence_val) <= 3
                                && f.is_gen == s.is_gen
                        })
                        .cloned()
                        .or_else(|| {
                            g[first_idx]
                                .iter()
                                .rev()
                                .find(|f| f.fence_val <= copy_done && f.fence_val < s.fence_val)
                                .cloned()
                        })
                        .or_else(|| pick_ready(&mut g[first_idx]))
                } else {
                    pick_ready(&mut g[first_idx])
                };
                if swap == 0 { (first, second) } else { (second, first) }
            } else {
                (pick_ready(&mut g[0]), pick_ready(&mut g[1]))
            };
            match (ready_l, ready_r) {
                (Some(ref fl), Some(ref fr))
                    if fl.width == fr.width
                        && fl.height == fr.height
                        && fl.pose_ms.abs_diff(fr.pose_ms) <= 300 =>
                {
                    selected_ids = Some([fl.fence_val, fr.fence_val]);
                    mailbox.active_aer_slots[0].store(fl.slot as u32, Ordering::Release);
                    mailbox.active_aer_slots[1].store(fr.slot as u32, Ordering::Release);
                    let stale_eye: u32 = if fl.fence_val < fr.fence_val { 0 } else { 1 };
                    picture_tilt = fl.aim.tilt();
                    picture_lens = fl.aim.lens();
                    let (stale, fresh) = if stale_eye == 0 { (fl, fr) } else { (fr, fl) };
                    // Both Alternate providers consume only the fresh eye's corrected SR motion.
                    // Keep it independent of the AFW, depth ASW and Kestrel flags.
                    if alternate_settings.is_some() && alternate_pass.is_some() {
                        alternate_guide = fresh.depth.clone().map(|mut guide| {
                            if !framegen::alternate::matches_middle(&guide, stale.depth.as_ref()) {
                                guide.motion = None;
                            }
                            guide
                        });
                    }
                    if (chain || afw_enabled()) && fresh.pose_ms.saturating_sub(stale.pose_ms) <= 250
                        && let (Some(old), Some(new)) = (&stale.depth, &fresh.depth)
                        && afw_pair(old, new, hybrid)
                    {
                        afw_old = Some(old.clone());
                    }
                    if guarded_stereo {
                        recovery=hybrid_path(afw_old.is_some(),fresh.depth.as_ref().is_some_and(|d| d.depth.is_some()));
                        if projection == AFW_FG_STEREO && recovery != HybridPath::Pair {
                            let reason = match (&stale.depth, &fresh.depth) {
                                (_, None) => 0,
                                (None, _) => 1,
                                (Some(a), Some(b)) if a.seq + 1 != b.seq => 2,
                                (_, Some(b)) if b.motion.is_none() => 3,
                                _ => 4,
                            };
                            misses[reason] += 1;
                        }
                        if recovery==HybridPath::Fresh {
                            afw_old=fresh.depth.clone();
                        }
                    }
                    let dt_game_ms = fresh.pose_ms.saturating_sub(stale.pose_ms).clamp(8, 80);
                    let mut asw_l = [0.0f32; 3];
                    let mut asw_r = [0.0f32; 3];
                    if !guarded_stereo && afw_old.is_none() && crate::dlssfg::generated_each() == 0 && ofxr_allow_asw() {
                        // Compute smooth camera-local velocity strictly from consecutive LEFT-eye
                        // frames (`fl_curr - fl_prev`) instead of cross-eye `fl - fr`, so Synced
                        // Sequential (`dt = 0` on Pass 1) never oscillates between 0 and 2x or
                        // judders the Right eye!
                        if let Some(ref ld) = fl.depth {
                            if let Some(lm) = ld.cam_mtx {
                                let pos = [lm[3][0], lm[3][1], lm[3][2]];
                                if let Some((pt, pp)) = prev_asw_left {
                                    let dt_ms = fl.pose_ms.saturating_sub(pt);
                                    if (8..=150).contains(&dt_ms) {
                                        let dw = [pos[0] - pp[0], pos[1] - pp[1], pos[2] - pp[2]];
                                        let d2 = dw[0] * dw[0] + dw[1] * dw[1] + dw[2] * dw[2];
                                        if d2.is_finite() && d2 > 2.5e-5 && d2 < 4.0 {
                                            let dot = |a: [f32; 3], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                                            let dt_s = dt_ms as f32 * 0.001;
                                            let nv = [dot(dw, lm[0]) / dt_s, dot(dw, lm[1]) / dt_s, -dot(dw, lm[2]) / dt_s];
                                            for i in 0..3 {
                                                smooth_asw_vel[i] = smooth_asw_vel[i] * 0.5 + nv[i] * 0.5;
                                            }
                                        } else {
                                            for i in 0..3 {
                                                smooth_asw_vel[i] *= 0.5;
                                            }
                                        }
                                        prev_asw_left = Some((fl.pose_ms, pos));
                                    } else if dt_ms > 150 {
                                        smooth_asw_vel = [0.0; 3];
                                        prev_asw_left = Some((fl.pose_ms, pos));
                                    }
                                } else {
                                    prev_asw_left = Some((fl.pose_ms, pos));
                                }
                            }
                        }
                        // Use unified pair age in Synced Sequential so Left & Right stay 100% locked together.
                        let age_l = (now_ms.saturating_sub(fl.pose_ms) as f32 * 0.001).clamp(0.0, 0.055);
                        let age_r = if stereo_synced() {
                            age_l
                        } else {
                            (now_ms.saturating_sub(fr.pose_ms) as f32 * 0.001).clamp(0.0, 0.055)
                        };
                        for i in 0..3 {
                            asw_l[i] = (smooth_asw_vel[i] * age_l).clamp(-0.35, 0.35);
                            asw_r[i] = (smooth_asw_vel[i] * age_r).clamp(-0.35, 0.35);
                        }
                    } else {
                        smooth_asw_vel = [0.0; 3];
                        prev_asw_left = None;
                    }
                    // Always lock the UI plane to Pass 0 (`fl.ui`) across all AER modes (Synced
                    // Sequential, Alternate, AFW, Kestrel Hybrid and raw AER) so 3D-projected HUD
                    // prompts never alternate between Left-eye and Right-eye projections on every
                    // game frame (which causes horizontal double vision in AFW / AER).
                    let pair_ui = fl.ui.clone().or_else(|| fr.ui.clone());
                    if recovery==HybridPath::Shared {
                        // Normally use the left image even on a right-eye tick.
                        // Do not freeze on a stale left queue after a cut.
                        let one = if ahead::shared_left(pace_last_copy, fl.fence_val,
                            fresh.pose_ms.saturating_sub(fl.pose_ms)) { fl } else { fresh };
                        Some((one.color.clone(),None,one.ui.clone(),one.format,one.width,one.height,
                            None,one.live_fov_rad,one.fence_val,one.pose_ms,one.pose_ms,one.stamped_q,None,
                            dt_game_ms,[0.;3],[0.;3],2u32))
                    } else { Some((
                        fl.color.clone(),
                        Some(fr.color.clone()),
                        pair_ui,
                        fresh.format,
                        fresh.width,
                        fresh.height,
                        if ofxr_aer && !scope_dof_wants_depth() { None } else { fresh.depth.clone() },
                        fresh.live_fov_rad,
                        fl.fence_val.max(fr.fence_val),
                        fl.pose_ms,
                        fr.pose_ms,
                        fl.stamped_q,
                        fr.stamped_q,
                        dt_game_ms,
                        asw_l,
                        asw_r,
                        stale_eye,
                    )) }
                }
                _ => None,
            }
        } else {
            None
        };
        if let Some(fg)=&mut paired && (native_input.is_none() || aer_pair.is_none()){fg.interrupt();}
        if let Some(fg) = &mut alternate && (alternate_pass.is_none() || aer_pair.is_none()) {
            fg.interrupt();
        }
        if guarded_stereo && use_aer && aer_pair.is_none() {recovery=HybridPath::Shared;}
        if (previous_midpoint.is_some() || continuity.pinned()) && aer_pair.is_none() {
            continuity = cadence::Continuity::default();
            mailbox.active_aer_slots[0].store(u32::MAX, Ordering::Release);
            mailbox.active_aer_slots[1].store(u32::MAX, Ordering::Release);
        }
        let src_snap = if aer_pair.is_some() {
            aer_pair
        } else {
            // Use `pick_ready` (already-completed GPU copy) for Depth 3D & Mono too, so `vr_queue`
            // NEVER stalls on the title's 25-55 ms main GPU queue and misses OpenXR's display deadline!
            let mut g = mailbox.latest.lock().unwrap_or_else(|e| e.into_inner());
            // Depth 3D / Mono with the title's DLSS-FG under the FPS lock: every picture (real or
            // generated) is meant for exactly one refresh, so take them in order: the oldest
            // finished copy after the one shown last, not the newest. Two copies finishing in the
            // same refresh (a late GPU copy behind the title's work) then show one after the other
            // instead of one twice and the next never. A backlog of three jumps to the newest.
            let in_order = crate::dlssfg::generated_each() > 0 && fps_lock_period().is_some();
            let picked = if in_order && pace_last_copy != 0 {
                let ahead: Vec<usize> = (0..g.len())
                    .filter(|&i| g[i].fence_val > pace_last_copy && g[i].fence_val <= copy_done)
                    .collect();
                let pick = match ahead.len() {
                    0 => g.iter().rposition(|f| f.fence_val <= pace_last_copy),
                    1 | 2 => ahead.first().copied(),
                    _ => ahead.last().copied(),
                };
                match pick {
                    Some(i) => {
                        let f = g[i].clone();
                        // Keep the pick (a repeat may need it) and everything after it.
                        g.drain(..i);
                        Some(f)
                    }
                    None => pick_ready(&mut g),
                }
            } else {
                pick_ready(&mut g)
            };
            picked.map(|f| {
                picture_tilt = f.aim.tilt();
                mailbox.active_slot.store(f.slot as u32, Ordering::Release);
                (
                    f.color.clone(),
                    None,
                    f.ui.clone(),
                    f.format,
                    f.width,
                    f.height,
                    f.depth.clone(),
                    f.live_fov_rad,
                    f.fence_val,
                    f.pose_ms,
                    f.pose_ms,
                    f.stamped_q,
                    None,
                    16u64,
                    [0.0; 3],
                    [0.0; 3],
                    2u32,
                )
            })
        };

        let mut atw_render_q = head_q;
        // Set only when this frame's eye textures have actually been queued.
        let mut displayed_roll = None;
        let mut alternate_poses = None;
        let mut alternate_source_poses = [head_q; 2];
        let submit_fovs = [frame.views[0].fov, frame.views[1].fov];
        // Set once this refresh was redrawn for the head pose it is submitted with.
        let mut late_shift = None;
        let mut midpoint_q = None;
        let mut submitted_pair = None;
        if let Some((color, color_r, ui_tex, format, src_w, src_h, depth_snap, live_fov_rad, copy_val, pose_ms_l, pose_ms_r, stamped_l, stamped_r, dt_game_ms, asw_l, asw_r, asw_stale)) = src_snap {
            if !level {
                last_game_pitch = depth_snap.as_ref().and_then(|d| d.game_pitch_rad).or_else(|| {
                    crate::dlssfg::current_camera().and_then(|cam| {
                        let m = cam.matrix;
                        let up = [m[1][0], m[1][1], m[1][2]];
                        let back = [m[2][0], m[2][1], m[2][2]];
                        let fwd_up = if up[2].abs() >= up[1].abs() { -back[2] } else { -back[1] };
                        let p = fwd_up.clamp(-1.0, 1.0).asin();
                        p.is_finite().then_some(p)
                    })
                });
            }
            let space = local_epoch();
            let stamped_l = center::current_pose(stamped_l, space);
            let stamped_r = center::current_pose(stamped_r, space);
            // Native OpenXR hardware ATW (`render_poses = atw_render_q`) for silky-smooth Depth 3D + DLSS-FG
            // AND unified AER ATW: in AER, `asw_qr` rotates ONLY the older eye into the newer eye's exact
            // frame (`q_fresh`) so OpenXR's hardware ATW warps both eyes cleanly together!
            let atw_ms = ATW_DELAY_MS.load(Ordering::Relaxed) as i64;
            let live_dt = LIVE_REAL_DT_MS.load(Ordering::Relaxed) as i64;
            // Adaptive render-to-present latency: scales automatically with live game frame time
            // (`live_dt`: ~17 ms at 60 FPS, ~33 ms at 30 FPS, ~55 ms at 18 FPS) plus the user's
            // `atw_delay_ms - 35` fine-tune offset so new frames never jump backwards at any FPS!
            let eff_atw_ms = if color_r.is_some() {
                (atw_ms.max(dt_game_ms as i64)).max(0) as u64
            } else {
                let trim = atw_ms - 35;
                (live_dt + trim).clamp(0, 120) as u64
            };
            let mut asw_qr = [0.0f32, 0.0, 0.0, 1.0];
            if head_on && frame.orientation_valid {
                if color_r.is_some() {
                    if stereo_synced() {
                        // In Synced Sequential Stereo, Pass 1 (Right eye) runs with `dt = 0` and
                        // shares Pass 0's (Left eye's) exact head pose — use the exact frame-bound
                        // `stamped_l` directly for 0ms-error OpenXR hardware ATW!
                        let raw_target = pose_ms_l.saturating_sub(eff_atw_ms);
                        let target_ms = raw_target.max(last_atw_target_ms);
                        last_atw_target_ms = target_ms;
                        atw_render_q = stamped_l.unwrap_or_else(|| lookup_pose_at(target_ms, head_q));
                    } else {
                        let raw_l = pose_ms_l.saturating_sub(eff_atw_ms);
                        let raw_r = pose_ms_r.saturating_sub(eff_atw_ms);
                        let q_l = stamped_l.unwrap_or_else(|| lookup_pose_at(raw_l, head_q));
                        let q_r = stamped_r.unwrap_or_else(|| lookup_pose_at(raw_r, head_q));
                        alternate_source_poses = [q_l, q_r];
                        let (q_stale, q_fresh) = if asw_stale == 0 { (q_l, q_r) } else { (q_r, q_l) };
                        atw_render_q = q_fresh;
                        if post_selected && !ofxr_aer { midpoint_q = Some((q_stale, q_fresh)); }
                        if asw_stale < 2 && pose_ms_l != pose_ms_r {
                            // Both geometric views already include the roll at render time.
                            let q_f2s = q_norm(q_mul(q_conj(q_stale), q_fresh));
                            asw_qr = [q_f2s.x, q_f2s.y, q_f2s.z, q_f2s.w];
                        }
                    }
                } else {
                    // Depth 3D & Mono: use the bit-exact frame-bound `stamped_l` (from `dlssfg`
                    // `pictures.pose_q` when FG is on, or `view.near` when FG is off) — 0.00 deg
                    // pose error between rendered frame and OpenXR ATW, eliminating all head-turn judder!
                    let raw_target = pose_ms_l.saturating_sub(eff_atw_ms);
                    let target_ms = raw_target.max(last_atw_target_ms);
                    last_atw_target_ms = target_ms;
                    atw_render_q = stamped_l.unwrap_or_else(|| lookup_pose_at(target_ms, head_q));
                }
            }
            if let Some(pass) = native_input {
                late_track.pair(pass.serial, native_aim.eye(space));
                hand_track.pair(pass.serial, native_aim.hands(space));
                pair_drawn = pass.serial;
            }
            // Through a rifle's scope the picture is as narrow as its lens, and does not go with the head.
            let lens = picture_lens.filter(|_| head_on && !overlay_open && modes.display == 0 && color_r.is_some());
            picture_ahead = lens.filter(|l| l.ahead).map(|l| l.tilt);
            let late_guides = (late_warp() != 0 && lens.is_none() && native_input.is_some() && color_r.is_some() && head_on
                && !overlay_open && frame.orientation_valid && frame.position_valid)
                .then(|| late_warp::Guides::of(&native_guides)).flatten();
            if native_input.is_some() { late_warped = late_guides.is_some(); }
            let (rw, rh) = depth_snap
                .as_ref()
                .map(|d| (d.render[0].max(1), d.render[1].max(1)))
                .unwrap_or((src_w.max(1), src_h.max(1)));

            // Keep the work textures across missing-depth frames. Reallocating
            // two full-resolution eye buffers twice during a cut causes a hitch.
            let (rw,rh)=if recovery==HybridPath::Shared && depth_snap.is_none(){
                (stereo.rw,stereo.rh)
            }else{(rw,rh)};
            if stereo.rw != rw || stereo.rh != rh {
                if fence_val > 0 {
                    unsafe {
                        if fence.GetCompletedValue() < fence_val {
                            let _ = fence.SetEventOnCompletion(fence_val, fence_event);
                            windows::Win32::System::Threading::WaitForSingleObject(fence_event, 2000);
                        }
                    }
                }
                if let Ok(s) = StereoResources::new(&device, eye_w, eye_h, rw, rh, need_staging, xr.eyes[0].format) {
                    stereo = s;
                }
            }

            let aspect = src_w as f32 / src_h.max(1) as f32;
            SCENE_ASPECT_X10000.store((aspect * 10_000.0).round().clamp(5000.0, 40_000.0) as u32, Ordering::Relaxed);
            let fallback_fov = {
                let cf = cam_fov_deg();
                if head_on && cf >= 55.0 { cf.to_radians() } else { 70.0_f32.to_radians() }
            };
            let min_vfov = if zoom_fov.is_some() { 0.02 } else { 0.45 };
            let vfov = live_fov_rad
                .or_else(|| depth_snap.as_ref().map(|d| d.fov_rad))
                .filter(|&f| f.is_finite() && (min_vfov..=2.8).contains(&f))
                .or_else(|| zoom_fov.map(f32::to_radians))
                .unwrap_or(fallback_fov);
            let vfov=if guarded_stereo && use_aer {
                let measured=depth_snap.as_ref().map(|d|d.fov_rad)
                    .filter(|v|(min_vfov..=2.8).contains(v));
                hybrid_fov.observe(now_ms,vfov,measured.is_some() && recovery!=HybridPath::Shared)
            }else{vfov};
            let whole_vfov = vfov;
            let vfov = lens.and_then(|_| scope::vfov(live_fov_rad)).unwrap_or(vfov);
            // While looking through zoomed binoculars or weapon scopes (< 30 deg), display the
            // magnified image across the full headset FOV (`fallback_fov`) instead of shrinking
            // into a tiny ~28 deg box between 25.8-29.9 deg and snapping at 25.8 deg. Also hold
            // `fallback_fov` across the 1-frame GPU pipeline lag when exiting zoom so the exit
            // frame never flashes a squished ~30 deg box before returning to 95 deg.
            let display_vfov = if zoom_fov.is_some()
                || (!own_scopes() && head_on && !in_cutscene() && !overlay_open && whole_vfov < 0.70)
            {
                fallback_fov
            } else {
                whole_vfov
            };
            {
                static LAST_FOV_BITS: AtomicU32 = AtomicU32::new(0);
                static FOV_LOG_CNT: AtomicU32 = AtomicU32::new(0);
                if head_on && !overlay_open {
                    let prev_bits = LAST_FOV_BITS.swap(vfov.to_bits(), Ordering::Relaxed);
                    if prev_bits != 0 {
                        let prev_f = f32::from_bits(prev_bits);
                        if (vfov - prev_f).abs() > 0.025 && FOV_LOG_CNT.fetch_add(1, Ordering::Relaxed) < 12 {
                            vr_log(&format!(
                                "vr: FOV jump during head_on: {:.1} -> {:.1} deg (aer={}, src={src_w}x{src_h})",
                                prev_f.to_degrees(),
                                vfov.to_degrees(),
                                color_r.is_some()
                            ));
                        }
                    }
                }
            }
            let ui_aspect = ui_tex.as_ref().map(|ui| {
                let udesc = unsafe { ui.GetDesc() };
                (udesc.Width.max(1) as f32) / (udesc.Height.max(1) as f32)
            });
            let fixed_tw = FIXED_TW_X1000.load(Ordering::Relaxed) as f32 * 0.001;
            let fscale = fov_scale();
            let (base_tw, base_th) = modes.tangents(display_vfov, aspect, overlay_open, head_on, fixed_tw, fscale, hfov_clamp_deg(), menu_screen_deg());
            let (whole_tw, whole_th) = menu_panel_tangents(base_tw, base_th, head_on, in_cutscene(), photo_open, overlay_open, modes.display, ui_aspect);
            let (tw, th) = lens.map_or((whole_tw, whole_th), |l| (l.half * aspect, l.half));

            let [out_l, in_l, top_l, bot_l] = native_eye_tangents(submit_fovs[0]);
            let [in_r, out_r, top_r, bot_r] = native_eye_tangents(submit_fovs[1]);
            *XR_EYE_FOVS.lock().unwrap_or_else(|e| e.into_inner()) = Some([
                [submit_fovs[0].angleLeft, submit_fovs[0].angleRight, submit_fovs[0].angleUp, submit_fovs[0].angleDown],
                [submit_fovs[1].angleLeft, submit_fovs[1].angleRight, submit_fovs[1].angleUp, submit_fovs[1].angleDown],
            ]);

            let dx = frame.views[1].pose.position.x - frame.views[0].pose.position.x;
            let dy = frame.views[1].pose.position.y - frame.views[0].pose.position.y;
            let dz = frame.views[1].pose.position.z - frame.views[0].pose.position.z;
            let xr_ipd_mm = (dx * dx + dy * dy + dz * dz).sqrt() * 1000.0;
            if frame.position_valid && let Some(value) = eye_spacing.observe(xr_ipd_mm) {
                IPD_MM_X10.store(value, Ordering::Relaxed);
            }

            if cs.eye_gaze_valid && tw > 0.05 && th > 0.05 {
                let u = (0.5 + cs.eye_gaze_tan[0] / (2.0 * tw)).clamp(0.10, 0.90);
                let v = (0.5 - cs.eye_gaze_tan[1] / (2.0 * th)).clamp(0.10, 0.90);
                let cur_u = EYE_GAZE_UV_X10000[0].load(Ordering::Relaxed) as f32 * 1e-4;
                let cur_v = EYE_GAZE_UV_X10000[1].load(Ordering::Relaxed) as f32 * 1e-4;
                let was_live = EYE_GAZE_LIVE.swap(true, Ordering::Relaxed);
                LAST_EYE_GAZE_MS.store(now_ms, Ordering::Relaxed);
                // Saccade hysteresis deadzone (+/- 6% of screen): hold the DLSS subrect 100%
                // static during fixations & micro-saccades so NGX DLSS temporal AA stays razor
                // sharp and rock-solid, only shifting when your gaze moves > 6%!
                if !was_live || (u - cur_u).abs() > 0.06 || (v - cur_v).abs() > 0.06 {
                    EYE_GAZE_UV_X10000[0].store((u * 10_000.0).round() as u32, Ordering::Relaxed);
                    EYE_GAZE_UV_X10000[1].store((v * 10_000.0).round() as u32, Ordering::Relaxed);
                    if !was_live {
                        vr_log(&format!("vr: live OpenXR eye tracking active (gaze_uv=[{u:.2}, {v:.2}])"));
                    }
                }
            } else if EYE_GAZE_LIVE.load(Ordering::Relaxed)
                && now_ms.saturating_sub(LAST_EYE_GAZE_MS.load(Ordering::Relaxed)) > 1500
            {
                // Hold last gaze through blinks (< 1.5 s); only fall back to center if untracked > 1.5 s.
                EYE_GAZE_LIVE.store(false, Ordering::Relaxed);
            }
            let f_eye = (eye_w as f32 * 0.5) / tw;
            // Depth 3D shifts directly in display eye pixels (`disparity = f_eye * ipd / z`), so
            // retinal disparity already matches normal gameplay at `base_ipd_m` unless `2D (Flat)` is selected.
            let depth_ipd_m = if !stereo_true() && zoom_fov.is_some() && scope_3d_mode() == 0 {
                base_ipd_m
            } else {
                ipd_m
            };
            let k = f_eye * depth_ipd_m;
            let cap = (CAP_PX.load(Ordering::Relaxed) as f32) * (eye_w as f32 / 1920.0);

            let is_hdr = matches!(
                format,
                windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R10G10B10A2_UNORM
                    | windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16G16B16A16_FLOAT
            ) && crate::hdr::hdr_enabled();

            let mut flags = 0u32;
            if is_hdr {
                flags |= F_HDR;
            }
            if HOLE_MIRROR.load(Ordering::Relaxed) {
                flags |= F_HOLE_MIRROR;
            }
            if CATMULL_ROM.load(Ordering::Relaxed) {
                flags |= F_CATMULL_ROM;
            }
            if depth_snap.as_ref().is_none_or(|d| d.depth_inverted) {
                flags |= F_DEPTH_INVERTED;
            }
            if EDGE_GUIDE.load(Ordering::Relaxed) {
                flags |= F_EDGE_GUIDE;
            }
            let afw = afw_old.as_ref().zip(depth_snap.as_ref());
            if use_osr && (afw.is_none() || recovery != HybridPath::Pair) {
                osr_controller.invalidate();
            }
            if afw.is_some() {
                flags |= stereo::F_AFW;
                if !use_osr && hybrid_fill()!=0 { flags |= stereo::F_HYBRID; }
            }
            let has_depth_tex = depth_snap.as_ref().is_some_and(|d| d.depth.is_some());
            if color_r.is_some() {
                flags &= !F_EDGE_GUIDE;
                flags |= F_AER;
                if head_on && !overlay_open && asym_aer_cant_active() {
                    flags |= stereo::F_ASYM_CANT;
                }
            } else if recovery==HybridPath::Shared || stereo_mono() || !has_depth_tex || ipd_m <= 1e-5 {
                flags |= F_FLAT;
            }
            // Ambient peripheral fill disabled: keep pure 1-layer opaque OpenXR at tight 0.5° FOV
            // for maximum foreground clarity and rock-solid SteamVR/VD ATW.
            let (ui_tw, ui_th) = match ui_aspect {
                Some(ua) => ui_tangents(tw, th, ua),
                None => (tw, th),
            };
            if xr.eyes[0].format != windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM_SRGB {
                flags |= F_OUT_LINEAR;
            }
            let in_veh_now = in_vehicle();
            // In a vehicle the title's aim stays with the view, and the shots with the barrel.
            let barrel_in_vehicle = attachment_axis()
                .filter(|_| in_veh_now && !seated_arms() && larp_arms() && !third_person_active())
                .map(|[r, f, u]| (f > 0.2).then(|| (r / f, u / f)));
            // Draw only the title camera sample in the same scene coordinates
            // as the image. Preserve the measured position during camera movement.
            let show = head_on && !panel_cutscene && !menu_open && (!in_veh_now || barrel_in_vehicle.is_some()) && motion_controls() && !radial_wheel_open();
            let unarmed_fists = larp_arms() && !third_person_active() && attachment_axis().is_none();
            let sampled = match barrel_in_vehicle {
                Some(at) => at.is_some(),
                None => !unarmed_fists && title_aim().is_some(),
            };
            let attached = larp_arms() && !third_person_active() && cs.active
                && attachment_axis().is_some();
            // VIVR paints the raycast hit in the UI texture itself. Never
            // add LARP's camera marker on top of the external hand aim.
            let vivr_hud = vivr::selected() && head_on && !panel_cutscene && !overlay_open && !radial_wheel_open();
            let marker = if vivr_hud { F_HIDE_UI_CENTER } else { marker_flags(show, sampled, attached) };
            flags |= marker;
            if aim_dot() == 0 || marks::arrow_shown() || NO_CROSSHAIR.load(Ordering::Relaxed) {
                // The title's own flat crosshair stays hidden too.
                flags &= !F_RETICLE;
            }

            // 3D OpenXR world-space quad (`LOCAL` space):
            // 1. Gameplay HUD (`want_hud_quad`): renders GTA VI's UI at full 100% 4K sharpness
            //    at 2.0 m with smooth Head/Lazy/Room tracking, while ALWAYS keeping isolated
            //    center aiming reticles camera-locked in `CS_Warp` at `hud_scale()` pinpoint size.
            // 2. Pause Menu / Main Menu / Pause Map (`want_menu_quad`): composites `src + ui_tex`
            //    at matching UV onto a gaze-anchored 4K 3D panel at 2.0 m (with 6DoF lean-in and
            //    clean dark surround behind it). 3D Cutscenes stay on the un-cropped 1.08:1 screen.
            let covered = cover::covered() && ui_tex.is_some();
            let want_hud_quad = hud_quad_enabled
                && !hud_quad_failed
                && head_on
                && !covered
                && !overlay_open
                && frame.orientation_valid
                && ui_tex.is_some();
            let want_menu_quad = hud_quad_enabled
                && !hud_quad_failed
                && (!head_on || covered)
                && (!in_cutscene() || photo_open || covered)
                && !overlay_open
                && modes.display == 0
                && frame.orientation_valid;
            let mut hud_quad_upload: Option<(ID3D12Resource, DXGI_FORMAT, bool, u32, bool)> = None;
            let mut hud_quad_new_key: Option<(u64, u32, u32, u32)> = None;
            let mut hud_quad_ready = false;
            let mut menu_quad_ready = false;
            let mut menu_quad_geom: Option<(openxr::XrPosef, f32, f32)> = None;
            let mut split_reticle = false;

            if want_hud_quad && let Some(ref ui) = ui_tex {
                menu_anchor = None;
                // Keep isolated center aiming reticles camera-locked in `CS_Warp` across all
                // `HUD Follow` modes (Head/Lazy/Room) so head-tracked & gamepad aiming always
                // align 1:1 with the rendered weapon & world pose (never drifting on the quad).
                split_reticle = !panel_cutscene && !radial_wheel_open() && (marker & F_HIDE_UI_CENTER) == 0;
                let mut hq_flags = 0u32;
                if (marker & F_HIDE_UI_CENTER) != 0 {
                    hq_flags |= F_HIDE_UI_CENTER;
                    if vivr_hud { hq_flags |= stereo::HUD_VIVR; }
                }
                if split_reticle {
                    hq_flags |= stereo::F_FOLLOW;
                }
                if native_selected() && cover::veiled() {
                    hq_flags |= stereo::F_VEIL;
                }
                let udesc = unsafe { ui.GetDesc() };
                let ui_w = (udesc.Width as u32).max(1);
                let ui_h = udesc.Height.max(1);
                let key = (copy_val, ui_w, ui_h, hq_flags);
                if last_hud_quad_key == Some(key) {
                    hud_quad_ready = true;
                } else {
                    match xr.acquire_hud_quad_image(ui_w, ui_h) {
                        Ok((q_tex, q_fmt, q_rt)) => {
                            hud_quad_upload = Some((q_tex, q_fmt, q_rt, hq_flags, false));
                            hud_quad_new_key = Some(key);
                            hud_quad_ready = true;
                        }
                        Err(e) => {
                            hud_quad_failed = true;
                            vr_log(&format!("vr: 3D HUD quad unavailable, falling back to in-shader UI: {e}"));
                        }
                    }
                }
            } else if want_menu_quad {
                let mut hq_flags = F_HAS_UI;
                if is_hdr {
                    hq_flags |= F_HDR;
                }
                if photo_open {
                    // Preserve native `src` aspect (pillarbox/letterbox inside the 16:9 quad) so
                    // Photo Studio's live viewfinder matches the saved PNG 1:1 with zero stretch.
                    hq_flags |= F_FLAT;
                }
                let (qw, qh) = match ui_tex.as_ref() {
                    Some(ui) => {
                        let udesc = unsafe { ui.GetDesc() };
                        ((udesc.Width as u32).max(1), udesc.Height.max(1))
                    }
                    None => (3840, 2160),
                };
                let key = (copy_val, qw, qh, hq_flags);
                if last_hud_quad_key == Some(key) {
                    menu_quad_ready = true;
                } else {
                    match xr.acquire_hud_quad_image(qw, qh) {
                        Ok((q_tex, q_fmt, q_rt)) => {
                            hud_quad_upload = Some((q_tex, q_fmt, q_rt, hq_flags, true));
                            hud_quad_new_key = Some(key);
                            menu_quad_ready = true;
                        }
                        Err(e) => {
                            hud_quad_failed = true;
                            vr_log(&format!("vr: 3D Menu quad unavailable, falling back to cinema screen: {e}"));
                        }
                    }
                }
            } else {
                menu_anchor = None;
            }

            let mut ui_scale = 1.0;
            let mut wheel_quad = None;
            if hud_quad_ready {
                // Keep the scope/binocular overlay dead-centered on the 3D optical axis while zoomed
                // instead of applying the -5.5 deg gameplay HUD drop (which offsets the scope crosshair).
                let pitch_bias = if zoom_fov.is_some() { 0.0 } else { HUD_QUAD_PITCH_BIAS_RAD };
                let (quad_pose, quad_w, quad_h, _) = hud_quad_pose_and_size(
                    head_pos,
                    if zoom_fov.is_some() { local_yaw } else { hud_panel_yaw },
                    if zoom_fov.is_some() { local_pitch } else { hud_panel_pitch + pitch_bias },
                    hud_scale(),
                    ui_aspect.unwrap_or(16.0 / 9.0),
                );
                xr.set_hud_quad(true, quad_pose, quad_w, quad_h);
                wheel_quad = Some((quad_pose, quad_w, quad_h));
                HUD_QUAD_ACTIVE.store(true, Ordering::Release);
                if native_selected() && cover::veiled() {
                    flags |= stereo::F_VEIL;
                }
                if split_reticle {
                    // `F_FOLLOW` without `F_HAS_UI` tells `CS_Warp` to composite ONLY the
                    // isolated center aiming reticle at `hud_scale()` pinpoint size, locked
                    // strictly to camera center `(0, 0)`.
                    flags |= stereo::F_FOLLOW;
                    ui_scale = hud_scale().clamp(0.30, 1.00);
                }
            } else if menu_quad_ready {
                let rec_gen = RECENTER_GEN.load(Ordering::Relaxed);
                let (_, anchor_pos, anchor_yaw, anchor_pitch) = match menu_anchor {
                    Some(a) if a.0 == rec_gen => a,
                    _ => {
                        let a = (rec_gen, head_pos, local_yaw, local_pitch.clamp(-0.55, 0.55));
                        menu_anchor = Some(a);
                        a
                    }
                };
                let (quad_pose, quad_w, quad_h) = menu_quad_pose_and_size(
                    anchor_pos,
                    anchor_yaw,
                    (anchor_pitch + HUD_QUAD_PITCH_BIAS_RAD).clamp(-0.65, 0.55),
                    menu_screen_deg(),
                    ui_aspect.unwrap_or(16.0 / 9.0),
                );
                xr.set_hud_quad(true, quad_pose, quad_w, quad_h);
                menu_quad_geom = Some((quad_pose, quad_w, quad_h));
                HUD_QUAD_ACTIVE.store(true, Ordering::Release);
            } else {
                xr.set_hud_quad(false, openxr::XrPosef::IDENTITY, 1.0, 1.0);
                HUD_QUAD_ACTIVE.store(false, Ordering::Release);
                last_hud_quad_key = None;
                if ui_tex.is_some() {
                    flags |= F_HAS_UI;
                    if hud_delta != [0.; 2] {
                        flags |= stereo::F_FOLLOW;
                        ui_scale = f32::from_bits(pack_f16x2(hud_delta[0] / (2. * ui_tw), hud_delta[1] / (2. * ui_th)));
                    }
                }
            }
            // VR Map / Menu pointer: intersect the right controller's aim ray with either
            // our 3D Menu/Map quad in `LOCAL` space or the fallback floating screen (`z = -2 m`).
            let mut map_hit_uv: Option<[f32; 2]> = None;
            let button = menu_quad_geom.filter(|_| laser_menu() != 0 && menu_button::offered()).map(menu_button::under);
            let mut title_spot: Option<[f32; 3]> = None;
            let mut on_button = false;
            if !head_on && !overlay_open && cs.active && cs.right_aim_valid {
                if let Some((q_pose, q_w, q_h)) = menu_quad_geom {
                    let ray_org = if cs.right_pos_valid && frame.position_valid {
                        [cs.right_pos.x, cs.right_pos.y, cs.right_pos.z]
                    } else {
                        let off = q_rotate(q_norm(head_q), [0.2, -0.25, -0.3]);
                        [head_pos[0] + off[0], head_pos[1] + off[1], head_pos[2] + off[2]]
                    };
                    let ray_dir = q_rotate(q_norm(cs.right_aim_quat), [0.0, 0.0, -1.0]);
                    let meets = menu_button::meets(ray_org, ray_dir, (q_pose, q_w, q_h), button);
                    (map_hit_uv, on_button) = (meets.panel, meets.button);
                    title_spot = meets.spot.filter(|_| button.is_some() && cs.right_pos_valid && frame.position_valid);
                } else if ui_tw > 1e-3 && ui_th > 1e-3 {
                    let a = frame.views[0].pose.position;
                    let b = frame.views[1].pose.position;
                    let mid = [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5];
                    let inv = q_conj(q_norm(atw_render_q));
                    let org = if cs.right_pos_valid && frame.position_valid {
                        q_rotate(inv, [cs.right_pos.x - mid[0], cs.right_pos.y - mid[1], cs.right_pos.z - mid[2]])
                    } else {
                        [0.2, -0.25, -0.3]
                    };
                    let dir = q_rotate(inv, q_rotate(q_norm(cs.right_aim_quat), [0.0, 0.0, -1.0]));
                    const SCREEN_Z: f32 = -2.0;
                    if dir[2] < -0.05 {
                        let t = (SCREEN_Z - org[2]) / dir[2];
                        if t > 0.05 && t < 10.0 {
                            let tx = (org[0] + t * dir[0]) / (-SCREEN_Z);
                            let ty = (org[1] + t * dir[1]) / (-SCREEN_Z);
                            let u = 0.5 + tx / (2.0 * ui_tw);
                            let v = 0.5 - ty / (2.0 * ui_th);
                            if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                                map_hit_uv = Some([u, v]);
                            }
                        }
                    }
                }
            }
            menu_button::publish(on_button);
            *MAP_POINTER_UV.lock().unwrap_or_else(|e| e.into_inner()) =
                map_hit_uv.map(|uv| (uv, std::time::Instant::now()));
            // The crosshair of the picture that is shown: seen from the head it is shown to, and where
            // the shot went when it was drawn. An in-between picture gets its own below.
            let by_picture = native_input.is_some();
            if let Some(pass) = native_input {
                aim_track.pair(pass.serial, native_aim.line(space));
            }
            let hands_now = cs.grips.map(|g| g.map(|g| ([g.position.x, g.position.y, g.position.z], g.orientation)));
            let late_moves = (late_hands() != 0 && late_guides.is_some()).then(|| hand_track.moves(hands_now)).flatten();
            let crosshair_at = |line: Option<crosshair::Line>, drawn: XrQuaternionf| {
                let [a, b] = [0, 1].map(|i| frame.views[i].pose.position);
                let head = if late_guides.is_some() { head_q } else { drawn };
                // Without real eyes the display warp turns the picture to the side, and the crosshair with it.
                let roll = if use_aer || late_guides.is_some() { 0.0 } else { quat_to_ypr(q_mul(q_conj(active_ref), head)).2 };
                crosshair::place(line, [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5], q_mul(head, q_from_z_roll(-roll)))
            };
            let line = if by_picture { aim_track.line(None) } else { crosshair::line() };
            // Late Hands: along with the weapon, whichever picture is on show.
            let line = line.map(|line| late_moves.as_ref().map_or(line, |m| line.with(m)));
            let (reticle_tx, reticle_ty, reticle_depth) = match crosshair_at(line, atw_render_q).filter(|_| flags & F_RETICLE != 0) {
                Some(at) => at,
                None => {
                    flags &= !F_RETICLE;
                    (0.0, 0.0, 1.0)
                }
            };
            static PREV_MARKER: AtomicU32 = AtomicU32::new(0);
            let source = u32::from(flags & F_RETICLE != 0);
            if PREV_MARKER.swap(source, Ordering::Relaxed) != source {
                vr_log(&format!("vr: reticle source={} HUD_layer={} offset=({reticle_tx:.3},{reticle_ty:.3})", ["off","camera"][source as usize],ui_tex.is_some()));
            }

            let (warp_tw, warp_th) = if menu_quad_ready { (0.0, 0.0) } else { (tw, th) };
            let clamp_tw = warp_tw;
            let clamp_th = warp_th;
            // Aiming eye: ease the eye split toward the chosen dominant eye while ADS / zoomed
            // (~120 ms), so that eye sits dead-center behind iron sights, red dots, and rifle
            // optics across BOTH Depth 3D AND Alternate AER / Synced / Dual Pass! With real eyes and
            // the weapon in the player's own hand, its sights are where the eyes see them.
            let aim_target = if head_on
                && !overlay_open
                && !in_veh_now
                && !panel_cutscene
                && (flags & F_FLAT) == 0
                && (zoom_fov.is_some()
                    || (!third_person_active()
                        && ADS_HELD.load(Ordering::Relaxed)
                        && ((flags & F_AER) == 0 || !sights_by_hand())))
            {
                match aim_eye() {
                    1 => 0.5,
                    2 => -0.5,
                    _ => 0.0,
                }
            } else {
                0.0
            };
            {
                let now = elapsed_ms();
                let dt = now.saturating_sub(aim_shift_ms).min(100) as f32;
                aim_shift_ms = now;
                let step = dt / 120.0 * 0.5;
                let diff = aim_target - aim_shift_cur;
                aim_shift_cur += diff.clamp(-step, step);
                AIM_EYE_BIAS_1E4.store((aim_shift_cur * 10_000.0).round() as i32, Ordering::Relaxed);
            }
            // Hand markers, in the render pose's head frame (eyes at -/+ eye_half on x).
            let mut hand_r = [0u32; 3];
            let mut hand_l = [0u32; 2];
            let eye_half = {
                let a = frame.views[0].pose.position;
                let b = frame.views[1].pose.position;
                0.5 * ((b.x - a.x).powi(2) + (b.y - a.y).powi(2) + (b.z - a.z).powi(2)).sqrt()
            };
            if head_on && !panel_cutscene && !menu_open && cs.active && hand_markers() {
                let a = frame.views[0].pose.position;
                let b = frame.views[1].pose.position;
                let mid = [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5];
                let inv = q_conj(q_norm(if late_guides.is_some() { head_q } else { atw_render_q }));
                // Snapped to 3 mm so a still hand keeps the warp's cached eye images (a moving
                // hand re-warps each refresh, which costs one full CS_Warp per refresh).
                let local = |p: XrVector3f| {
                    let v = q_rotate(inv, [p.x - mid[0], p.y - mid[1], p.z - mid[2]]);
                    v.map(|c| (c / 0.003).round() * 0.003)
                };
                if cs.right_pos_valid {
                    let c = local(cs.right_pos);
                    let fwd = if cs.right_aim_valid {
                        q_rotate(q_norm(cs.right_aim_quat), [0.0, 0.0, -0.15])
                    } else {
                        [0.0, 0.0, 0.0]
                    };
                    let tip = local(XrVector3f {
                        x: cs.right_pos.x + fwd[0],
                        y: cs.right_pos.y + fwd[1],
                        z: cs.right_pos.z + fwd[2],
                    });
                    hand_r = [pack_f16x2(c[0], c[1]), pack_f16x2(c[2], tip[0]), pack_f16x2(tip[1], tip[2])];
                    flags |= F_HANDS;
                }
                if cs.left_pos_valid {
                    let c = local(cs.left_pos);
                    hand_l = [pack_f16x2(c[0], c[1]), pack_f16x2(c[2], 0.0)];
                    flags |= F_HANDS;
                }
            }
            // The settings menu's pointer: the same markers, a beam from the controller to the screen
            // and a spot where it ends.
            let pointed = (overlay_open && laser_menu() != 0 && cs.active && cs.right_aim_valid && cs.right_pos_valid
                && frame.orientation_valid)
                .then(|| {
                    let [a, b] = [0, 1].map(|i| frame.views[i].pose.position);
                    let hand = [cs.right_pos.x - (a.x + b.x) * 0.5, cs.right_pos.y - (a.y + b.y) * 0.5, cs.right_pos.z - (a.z + b.z) * 0.5];
                    menu_pointer::hit(hand, cs.right_aim_quat, head_q, active_ref, [tw, th])
                })
                .flatten();
            // The same where it hangs in the room. Its spot is on the menu's own layer: that is over
            // the picture, and hides the end of the beam.
            let between = {
                let [a, b] = [0, 1].map(|i| frame.views[i].pose.position);
                [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5]
            };
            let menu_half = menu_sheet::half(menu_screen_deg());
            if !hanging {
                hung = None;
            } else if frame.orientation_valid {
                hung = Some(menu_sheet::Hung::follow(hung, between, head_q, RECENTER_GEN.load(Ordering::Relaxed), now_ms));
            }
            let in_room = hung.filter(|_| laser_menu() != 0 && cs.active && cs.right_aim_valid && cs.right_pos_valid)
                .and_then(|h| h.pointed([cs.right_pos.x, cs.right_pos.y, cs.right_pos.z], cs.right_aim_quat, menu_half));
            menu_pointer::publish(pointed.map(|p| (p.uv, (src_w, src_h))).or(in_room.map(|(uv, _)| (uv, menu_sheet::WHOLE))));
            let pointed = pointed.map(|p| (p.hand, p.spot)).or_else(|| {
                let head = if late_guides.is_some() { head_q } else { atw_render_q };
                in_room.map(|(_, spot)| [[cs.right_pos.x, cs.right_pos.y, cs.right_pos.z], spot].map(|at| wheel_pointer::in_head(at, between, head)))
                    .map(|[hand, spot]| (hand, spot))
            }).or_else(|| title_spot.map(|spot| {
                let [hand, spot] = [[cs.right_pos.x, cs.right_pos.y, cs.right_pos.z], spot].map(|at| wheel_pointer::in_head(at, between, head_q));
                (hand, spot)
            }));
            if let Some((hand, spot)) = pointed {
                hand_r = [pack_f16x2(hand[0], hand[1]), pack_f16x2(hand[2], spot[0]), pack_f16x2(spot[1], spot[2])];
                hand_l = [pack_f16x2(spot[0], spot[1]), pack_f16x2(spot[2], 0.0)];
                flags |= F_HANDS;
            }
            // And the one on the weapon wheel.
            let points = head_on && !menu_open && wheel_laser() != 0 && radial_wheel_open()
                && cs.active && cs.right_aim_valid && cs.right_pos_valid && frame.orientation_valid;
            let hand = [cs.right_pos.x, cs.right_pos.y, cs.right_pos.z];
            if let Some(spot) = wheel_pointer.step(hand, cs.right_aim_quat, wheel_quad.filter(|_| points)) {
                let [a, b] = [0, 1].map(|i| frame.views[i].pose.position);
                let eyes = [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5];
                let head = if late_guides.is_some() { head_q } else { atw_render_q };
                let [hand, spot] = [hand, spot].map(|p| wheel_pointer::in_head(p, eyes, head));
                hand_r = [pack_f16x2(hand[0], hand[1]), pack_f16x2(hand[2], spot[0]), pack_f16x2(spot[1], spot[2])];
                hand_l = [pack_f16x2(spot[0], spot[1]), pack_f16x2(spot[2], 0.0)];
                flags |= F_HANDS;
            }
            // Marks on what the hands can take, while nothing else is drawn with these.
            if head_on && !menu_open && flags & (F_HANDS | F_RETICLE) == 0 && frame.orientation_valid {
                let [a, b] = [0, 1].map(|i| frame.views[i].pose.position);
                let eyes = [(a.x + b.x) * 0.5, (a.y + b.y) * 0.5, (a.z + b.z) * 0.5];
                if let Some(marks) = marks::packed(eyes, if late_guides.is_some() { head_q } else { atw_render_q }) {
                    (hand_r, hand_l) = marks;
                    flags |= F_HANDS;
                }
            }
            let with_depth = |hand_l: u32, depth: f32| hand_l & 0xffff | f16_bits(crosshair::packed(depth)) << 16;
            if flags & F_RETICLE != 0 {
                hand_l[1] = with_depth(hand_l[1], reticle_depth);
            }
            // Suppress sub-0.17 deg IMU roll jitter on repeated game frames so `StereoResources`
            // hits its cached eye textures and skips redundant 72/90Hz `CS_Splat` + `CS_Warp`!
            // Geometric eyes are rendered in headset axes. This also covers
            // single-eye recovery while the second real eye is unavailable.
            let eff_roll = if use_aer {
                0.0
            } else if head_on && !overlay_open && copy_val == last_warp_copy_val && (roll - last_warp_roll).abs() < 0.003 {
                last_warp_roll
            } else {
                last_warp_copy_val = copy_val;
                last_warp_roll = roll;
                roll
            };
            let eff_rot = if menu_quad_ready {
                [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
            } else if head_on && !overlay_open {
                q_to_mat3(q_from_z_roll(eff_roll))
            } else {
                rot_mat
            };
            let mut constants = StereoConstants {
                src_w,
                src_h,
                rw,
                rh,
                eye_w,
                eye_h,
                sx: src_w as f32 / rw as f32,
                sy: src_h as f32 / rh as f32,
                near_z: depth_snap.as_ref().map_or(0.05, |d| d.near.max(0.001)),
                k,
                cap,
                tw: warp_tw,
                th: warp_th,
                out_l,
                in_l,
                top_l,
                bot_l,
                in_r,
                out_r,
                top_r,
                bot_r,
                rot: eff_rot,
                sharp: sharpness(),
                white_nits: 250.0,
                gamma_lift: gamma_lift(),
                edge_fade: (EDGE_FADE_X10.load(Ordering::Relaxed) as f32 * 0.1).to_radians(),
                roll_rad: if head_on { eff_roll } else { 0.0 },
                // Unused without F_RETICLE. High flag bits already carry AER depth.
                reticle_tx: if vivr_hud { stereo::VIVR_UI_TAG } else { reticle_tx },
                flags,
                tag_hi: 0,
                far_z: depth_snap.as_ref().map_or(10000.0, |d| d.far.max(1.0)),
                // In AER the Depth 3D convergence and aiming offsets are unused.
                conv_px: if let Some((_, d)) = afw { d.motion_scale[0] } else if stereo_converged() && (flags & F_FLAT) == 0 { (k / 3.0).min(cap * 0.45) } else { 0.0 },
                asw_l,
                asw_stale_eye: asw_stale,
                asw_r,
                asw_qr,
                reticle_ty,
                clamp_tw,
                clamp_th,
                // HUD centering is now applied directly on the title's 3840x2160 HUD render pass in
                // `draw.rs::hud_viewport()` (covers both SDR & HDR without double-shrinking).
                ui_scale,
                aim_shift: afw.map_or(
                    if (flags & (F_FLAT | F_AER)) == 0 { aim_shift_cur } else { 0.0 },
                    |(_, d)| d.motion_scale[1],
                ),
                hand_r,
                hand_l,
                // The menu's screen has no depth, so neither has the pointer on it.
                eye_half: if overlay_open { 0.0 } else { eye_half },
                afw_baseline: baseline,
            };
            if head_on && !overlay_open && native_stereo() && flags & (F_AER | F_FLAT) != 0 {
                view_tilt::mark(&mut constants, picture_tilt);
            }
            scope::mark(&mut constants, lens);
            if head_on && !overlay_open && modes.display == 0 && late_guides.is_none() {
                late_warp::Shift::carry_on(&mut constants);
            }

            stages.mark("prepare");
            let kerosene_upload = if kerosene.poll() {
                let (kw, kh) = kerosene.dims();
                match xr.acquire_quad_image(kw, kh) {
                    Ok((q_tex, q_fmt)) => Some((q_tex, q_fmt)),
                    Err(e) => {
                        static LOGGED_QUAD_ERR: AtomicBool = AtomicBool::new(false);
                        if !LOGGED_QUAD_ERR.swap(true, Ordering::Relaxed) {
                            vr_log(&format!("vr: Kerosene quad acquire failed: {e}"));
                        }
                        None
                    }
                }
            } else {
                None
            };
            if kerosene.visible() {
                let (kw, kh) = kerosene.dims();
                xr.set_quad_visible(true, kw as f32 / kh.max(1) as f32);
            } else {
                xr.set_quad_visible(false, 1.0);
            }
            let mut sheet_upload = None;
            let button = button.filter(|_| !hanging && !sheet_failed && !kerosene.visible());
            if button.is_none() {
                button_drawn = None;
            }
            let opened = hanging && !was_hanging;
            if hanging != was_hanging {
                (sheet, sheet_ready, menu_part, was_hanging) = (crate::overlay::HeadSheet::default(), false, None, hanging);
                menu_asked = now_ms;
            }
            if hanging {
                if let Some(drawn) = menu_sheet::ask(opened).filter(|_| !kerosene.visible()) {
                    let [_, _, w, h] = drawn.at;
                    let high = h + menu_sheet::SPOT;
                    sheet_pixels.hold(w, high, drawn.pixels);
                    match xr.acquire_quad_image(w, high) {
                        Ok(image) => (sheet_upload, menu_part) = (Some(image), Some(drawn.at)),
                        Err(e) => {
                            MENU_FAILED.store(true, Ordering::Relaxed);
                            vr_log(&format!("vr: the menu gets its flat screen: {e}"));
                        }
                    }
                }
                if menu_part.is_none() && now_ms.saturating_sub(menu_asked) > 3000 {
                    // Open and not to be seen it would be a trap.
                    MENU_FAILED.store(true, Ordering::Relaxed);
                    vr_log("vr: the menu gets its flat screen: it was not painted");
                }
            } else if let Some((pose, w, h)) = button {
                (sheet, sheet_ready) = (crate::overlay::HeadSheet::default(), false);
                let [across, down] = menu_button::SIZE;
                if button_drawn != Some(on_button) && let Some(pixels) = menu_button::picture(on_button) {
                    let high = down + menu_sheet::SPOT;
                    sheet_pixels.hold(across, high, pixels);
                    match xr.acquire_quad_image(across, high) {
                        Ok(image) => (sheet_upload, button_drawn) = (Some(image), Some(on_button)),
                        Err(e) => {
                            (sheet_failed, button_drawn) = (true, None);
                            vr_log(&format!("vr: no button under the title's menu: {e}"));
                        }
                    }
                }
                if button_drawn.is_some() {
                    let spot = title_spot.map(|[x, y, z]| {
                        let pose = openxr::XrPosef { orientation: pose.orientation, position: openxr::XrVector3f { x, y, z } };
                        (pose, menu_sheet::SPOT_SIZE, menu_sheet::SPOT)
                    });
                    xr.hang_in_room(pose, [w, h], [across, down], spot);
                }
            } else if kerosene.visible() || !head_on || overlay_open || sheet_failed || head_panels() == 0 {
                // Another picture may have been on the quad since.
                (sheet, sheet_ready) = (crate::overlay::HeadSheet::default(), false);
            } else {
                use crate::overlay::SheetNow;
                match sheet.step((src_w, src_h), format, false) {
                    SheetNow::Empty => sheet_ready = false,
                    SheetNow::Same => {}
                    SheetNow::New(pixels) => {
                        let [_, _, w, h] = sheet.at;
                        sheet_pixels.hold(w, h, pixels);
                        match xr.acquire_quad_image(w, h) {
                            Ok(image) => sheet_upload = Some(image),
                            Err(e) => {
                                (sheet_failed, sheet_ready) = (true, false);
                                vr_log(&format!("vr: panels stay in the picture: {e}"));
                            }
                        }
                    }
                }
            }
            if let (true, Some(part), Some(hung)) = (sheet_ready || sheet_upload.is_some(), menu_part, &hung) {
                let (pose, size) = hung.panel(part, menu_half);
                let spot = in_room.map(|(uv, _)| hung.spot(uv, menu_half));
                xr.hang_in_room(pose, size, [part[2], part[3]], spot.map(|(pose, size)| (pose, size, menu_sheet::SPOT)));
            } else if !hanging && button.is_none() && (sheet_ready || sheet_upload.is_some()) {
                // As large as in the title's picture, and as far off its middle.
                const FAR: f32 = 1.6;
                let [x, y, w, h] = sheet.at.map(|v| v as f32);
                let (a, b) = (2.0 * whole_tw * FAR / src_w.max(1) as f32, 2.0 * whole_th * FAR / src_h.max(1) as f32);
                let middle = [(x + w * 0.5 - src_w as f32 * 0.5) * a, (src_h as f32 * 0.5 - y - h * 0.5) * b, -FAR];
                xr.hang_quad(true, middle, [w * a, h * b]);
            }
            crate::overlay::sheet_shows(sheet_ready || hanging);

            stages.mark("menu_capture");
            let xr_eye_l = &xr.eyes[0].images[frame.image_indices[0] as usize];
            let xr_eye_r = &xr.eyes[1].images[frame.image_indices[1] as usize];
            let depth_seq = depth_snap.as_ref().map_or(0, |d| d.seq);

            let mut prediction_active=false;
            let mut hybrid_active = false;
            let mut pd_active = false;
            let mut osr_active = false;
            let mut midpoint = false;
            // Position of the generated pair, including all three 4x fractions.
            let mut midpoint_t = 0.5f32;
            let mut own_depth = None;
            let mut d3d_prior_active = false;
            let rec = (|| -> Result<bool, String> {
                unsafe {
                    allocator.Reset().map_err(|e| format!("alloc reset: {e}"))?;
                    list.Reset(&allocator, None).map_err(|e| format!("list reset: {e}"))?;
                }
                let mut c = constants;
                let mut left = &color;
                let mut right = color_r.as_ref();
                let mut restore_afw = None;
                let mut d3d_old_depth: Option<&ID3D12Resource> = None;
                if use_aer {
                    if d3d_prev_color.take().is_some() && (!ofxr_aer || selected_ids.is_none()) {
                        mailbox.active_aer_slots[0].store(u32::MAX, Ordering::Release);
                        mailbox.active_aer_slots[1].store(u32::MAX, Ordering::Release);
                    }
                    d3d_prev_depth = None;
                } else if (c.flags & F_FLAT) == 0 && right.is_none() {
                    if let (Some((_, prev_tex, pw, ph, prev_cv)), Some(prev_d), Some(cur_d)) = (
                        d3d_prev_color.as_ref(),
                        d3d_prev_depth.as_ref(),
                        depth_snap.as_ref(),
                    ) && *pw == src_w
                        && *ph == src_h
                        && *prev_cv < copy_val
                        && prev_d.render == cur_d.render
                        && let Some(pd_res) = prev_d.depth.as_deref()
                    {
                        right = Some(prev_tex);
                        d3d_old_depth = Some(pd_res);
                        c.flags |= stereo::F_D3D_PRIOR;
                        d3d_prior_active = true;
                    }
                }
                let reconstructed;
                let generated;
                let hybrid_output;
                if let Some(fg) = &mut paired && let Some(pass) = native_input && let Some(r) = right {
                    let poses = [atw_render_q; 2];
                    let input = framegen::alternate::Input {
                        serial: pass.serial, fresh: usize::from(pass.swap), fov: vfov,
                        baseline, space, poses, reset: pass.reset, catch_up: false,
                    };
                    gpu_inputs.extend(native_guides.iter().flatten().cloned());
                    alternate_poses = Some(poses);
                    let timing = (frame.predicted_display_time, DISPLAY_PERIOD_NS.load(Ordering::Relaxed),
                        pose_ms_l.max(pose_ms_r));
                    let pair = between::Picture {
                        serial: pass.serial, real: [left, r], guides: &native_guides, ahead: exact_frames() & 1 == 0,
                        marked: exact_frames() > 2, clean: clean_edges() != 0,
                        apart: if clean_edges() > 1 && c.tw > 0.0 { baseline / (2.0 * c.tw) } else { 0.0 }, deep: late_guides.is_some() && exact_depth() != 0,
                    };
                    let own = if exact_frames() != 0 && native_rate() > 1 && !native_dlss() {
                        between::Between::offer(&mut exact, &device, &pair)
                    } else {
                        exact = None;
                        native_pair::Own::Off
                    };
                    generated = fg.display(&device, &vr_queue, Some(&list), input, [left, r], &native_guides, timing, own)
                        .map(|(pair, t)| {
                            alternate_poses = Some(pair.poses);
                            midpoint = true;
                            midpoint_t = t;
                            pair.images
                        });
                    if let Some(exact) = &mut exact {
                        if exact.record(&device, &list, &pair, generated.is_some().then_some(midpoint_t)) {
                            own_depth = exact.depth();
                        }
                    }
                    if let Some(pair) = &generated {
                        if mirror_frames() != 0 {
                            mirror_frames::record(&device, &list, &mut mirror_round, &mirror_frames::Picture {
                                made: [&pair[0], &pair[1]], real: [left, r], guides: &native_guides,
                                mirrors: mirror_track.both(), t: midpoint_t, tangents: [c.tw, c.th],
                            });
                        }
                        left = &pair[0];
                        right = Some(&pair[1]);
                    }
                    if midpoint && c.flags & F_RETICLE != 0
                        && late_moves.is_none()
                        && let Some((x, y, depth)) = crosshair_at(aim_track.line(Some(midpoint_t)), alternate_poses.map_or(atw_render_q, |p| p[0]))
                    {
                        (c.reticle_tx, c.reticle_ty, c.hand_l[1]) = (x, y, with_depth(c.hand_l[1], depth));
                    }
                    c.asw_stale_eye = 2;
                    c.asw_qr = [0., 0., 0., 1.];
                } else if let Some(fg) = &mut alternate && let Some((pass, catch_up)) = alternate_pass && let Some(r) = right {
                    let input = framegen::alternate::Input {
                        serial: pass.serial, fresh: 1 - asw_stale as usize,
                        fov: vfov, baseline, space, poses: alternate_source_poses, reset: pass.reset, catch_up,
                    };
                    // Lease the pool slot through the display fence even when a later
                    // stereo command fails after the provider has queued its work.
                    gpu_inputs.extend(alternate_guide.iter().cloned());
                    generated = fg.display(&device, &vr_queue, Some(&list), input, [left, r], alternate_guide.as_ref()).map(|pair| {
                        alternate_poses = Some(pair.poses);
                        midpoint = pair.extra;
                        pair.images
                    });
                    if let Some(pair) = &generated {
                        left = &pair[0];
                        right = Some(&pair[1]);
                        // Both images are already time matched. A second stale-eye
                        // rotation would make a moving head see different scenes.
                        c.asw_stale_eye = 2;
                        c.asw_qr = [0., 0., 0., 1.];
                    }
                } else if hybrid && let Some((old,fresh))=afw && let Some(r)=right {
                    let history=recovery==HybridPath::Pair;
                    let newest=if asw_stale==0 {r}else{left};
                    let inputs=if history {[left,r]}else{[newest,newest]};
                    if !history && post_selected {
                        if hybrid || fresh.reset { post.interrupt(); } else { post.guide_gap(); } // sequence checked on resume
                    }
                    match stereo::hybrid::Hybrid::record(&mut hybrid_state,&device,&list,inputs,old,fresh,&c,(history && post_selected).then_some(&mut post)) {
                        Ok(result)=>{
                            hybrid_output=result;
                            if asw_stale==0 { left=&hybrid_output.0; } else { right=Some(&hybrid_output.0); }
                            if let Some(pair)=&hybrid_output.1 {
                                left=&pair[0];right=Some(&pair[1]);midpoint=true;
                                midpoint_t=post.fraction();
                            }
                            c.asw_stale_eye=2;
                            c.flags |= 1<<16; // distinguish cached Hybrid and AFW images
                            hybrid_active=true;
                        }
                        Err(reason)=>{
                            if !hybrid_error {vr_log(&format!("vr: Hybrid unavailable, using one shared image: {reason}"));hybrid_error=true;}
                            c.flags &= !(stereo::F_AFW|stereo::F_HYBRID|F_AER);
                            c.flags |= F_FLAT;
                            right=None;
                            recovery=HybridPath::Shared;
                            if let Some(q)=stamped_l {atw_render_q=q;}
                        }
                    }
                } else if !hybrid && recovery == HybridPath::Fresh {
                    // Never allocate Kestrel Hybrid's 5 full-res textures (~180 MB VRAM) as a
                    // transient fallback while PureDark AFW is already resident; fall back
                    // directly to a zero-allocation shared view for this tick.
                    if post_selected {
                        post.guide_gap();
                    }
                    c.flags &= !(stereo::F_AFW|stereo::F_HYBRID|F_AER);
                    c.flags |= F_FLAT;
                    right = None;
                    if let Some(q) = stamped_l { atw_render_q = q; }
                } else if !hybrid && matches!(projection,2|AFW_FG_STEREO) && let Some((old, fresh)) = afw && let Some(r) = right {
                    let current = if asw_stale == 0 { r } else { left };
                    let early = prepared.take();
                    debug_assert!(early.as_ref().is_none_or(|p| Some(p.ids) == selected_ids));
                    reconstructed = if use_osr {
                        osr_controller.render(&device, &vr_queue, &mailbox.copy_fence, copy_val, current,
                            fresh, &c, dt_game_ms as f32, &mut gpu_inputs)
                    } else if let Some(pair) = &early {
                        ahead_counts[2] += 1;
                        Some(pair.other.clone())
                    } else if optical.is_some()
                        && let (Some((alloc, pre)), Some((undo_alloc, undo))) = (&prep_commands, &fg_restore) {
                        // AFW normally records on the final warp list. Our FG DLL
                        // submits its own work, so enqueue both clean eyes first.
                        unsafe {
                            alloc.Reset().map_err(|e|format!("AFW allocator reset: {e}"))?;
                            pre.Reset(alloc,None).map_err(|e|format!("AFW list reset: {e}"))?;
                        }
                        let other = pd::record(&device, &vr_queue, pre, current, fresh, &c,
                            if asw_stale == 0 { left } else { r }, old);
                        unsafe {
                            // pd_prepare leaves the filled texture in ALL_SHADER_RESOURCE.
                            // The DLL captures both inputs as NON_PIXEL_SHADER_RESOURCE.
                            // Prepare the inverse barrier before submitting anything, so
                            // a later failure in the final HUD/blit pass cannot strand it.
                            if let Some(texture) = &other {
                                use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_ALL_SHADER_RESOURCE as ALL;
                                pre.ResourceBarrier(&[transition(texture,ALL,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
                                undo_alloc.Reset().map_err(|e|format!("AFW restore allocator: {e}"))?;
                                undo.Reset(undo_alloc,None).map_err(|e|format!("AFW restore list: {e}"))?;
                                undo.ResourceBarrier(&[transition(texture,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,ALL)]);
                                undo.Close().map_err(|e|format!("AFW restore close: {e}"))?;
                                restore_afw = Some(undo.cast().map_err(|e|format!("AFW restore cast: {e}"))?);
                            }
                            pre.Close().map_err(|e|format!("AFW list close: {e}"))?;
                            let cmd=pre.cast().map_err(|e|format!("AFW list cast: {e}"))?;
                            if copy_val > copy_done {
                                vr_queue.Wait(&mailbox.copy_fence,copy_val).map_err(|e|format!("AFW input wait: {e}"))?;
                            }
                            crate::host::time_hitch(crate::host::HITCH_XR_SUBMIT, || vr_queue.ExecuteCommandLists(&[Some(cmd)]));
                        }
                        other
                    } else {
                        pd::record(&device, &vr_queue, &list, current, fresh, &c, if asw_stale == 0 { left } else { r }, old)
                    };
                    if let Some(other) = &reconstructed {
                        if asw_stale == 0 { left = other; } else { right = Some(other); }
                        if post_selected {
                            generated = if let Some(fg) = &mut optical {
                                if use_osr || restore_afw.is_some() {
                                    let result = fg.interpolate(&device, &vr_queue, fresh, 1-asw_stale,
                                        c.afw_baseline, [left, right.unwrap()]);
                                    if let Some(cmd) = restore_afw {
                                        unsafe { crate::host::time_hitch(crate::host::HITCH_XR_SUBMIT, || vr_queue.ExecuteCommandLists(&[Some(cmd)])); }
                                    }
                                    result.map(|(pair,t)| {
                                            midpoint_t = t;
                                            pair
                                        })
                                } else {
                                    fg.disable("AFW command list unavailable");
                                    None
                                }
                            } else if use_osr {
                                osr_fg::interpolate(&mut post, &list, fresh, old, &c, [left, right.unwrap()])
                            } else if let Some(pair) = early {
                                ahead_counts[3] += u32::from(pair.generated.is_some());
                                pair.generated
                            } else {
                                pd::interpolate(&mut post, &list, fresh, &c)
                            };
                            if let Some(pair) = &generated {
                                left = &pair[0];
                                right = Some(&pair[1]);
                                midpoint = true;
                                if optical.is_none() { midpoint_t = post.fraction(); }
                            }
                        }
                        // Keep F_AFW to bypass the one-depth translation pass.
                        // No stale eye remains, so neither eye runs native gather.
                        c.asw_stale_eye = 2;
                        pd_active = !use_osr;
                        osr_active = use_osr;
                    } else if use_osr {
                        // Warm-up/errors display real eyes. Never run native
                        // gather or fall through to the AFW plugin for OSR.
                        c.asw_stale_eye = 2;
                    }
                }
                if post_selected && !ofxr_aer && !pd_active && !osr_active && !hybrid_active {
                    if let Some(fg) = &mut optical { fg.interrupt(); }
                    if !hybrid && use_aer && recovery == HybridPath::Shared {
                        post.guide_gap();
                    } else {
                        post.interrupt();
                    }
                }
                if (hybrid_active || pd_active) && camera_prediction()!=0 && head_on && !overlay_open {
                    // Track the actual age of the generated pair at 2x, 3x and 4x.
                    let age=now_ms.saturating_sub(pose_ms_l.max(pose_ms_r))
                        + if midpoint && optical.is_some() {
                            (dt_game_ms as f32 * (1.0-midpoint_t)).round() as u64
                        } else if midpoint {dt_game_ms/2} else {0}
                        + (frame.predicted_display_period.max(0) as u64 / 2_000_000);
                    if let Some((pos,angles))=prediction::offset(age) {
                        prediction_active=true;
                        c.flags |= stereo::F_PREDICT;
                        // Prediction is measured before applying the geometric eye rotation.
                        c.asw_l = if use_aer { display_roll::eye_axes(pos, active_ref, atw_render_q) } else { pos };
                        c.asw_r = if use_aer { display_roll::eye_axes(angles, active_ref, atw_render_q) } else { angles };
                    }
                }
                // The plugin masks its reconstructed endpoint, but DLSS can
                // interpolate trails back onto that endpoint's foreground.
                // Never overwrite DLSS-FG midpoints on the 1.35 m vehicle cockpit — keep
                // DLSS-FG active in vehicles and only apply the raw-eye overlay on foot.
                let distance = if !use_osr && !in_vehicle() && afw_near() != 0 { pd::bypass_distance() } else { 0.0 };
                let real_eyes = if pd_active && distance > 0.0 {
                    color_r.as_ref().map(|r| [&color, r])
                } else { None };
                if real_eyes.is_some() {
                    // Upper 15 bits are distance in millimetres (incl. world scale).
                    c.flags |= ((distance * 1000.).round() as u32) << 17;
                }
                if head_on && !overlay_open && use_aer && has_depth_tex && !ofxr_aer {
                    let submitted_q = if midpoint && !ofxr_aer {
                        midpoint_q.map_or(atw_render_q, |(a, b)| q_nlerp(a, b, midpoint_t))
                    } else { atw_render_q };
                    let axis = q_rotate(q_mul(q_conj(submitted_q), head_q), [0., 0., -1.]);
                    aim_hud::project(&mut c, vfov, axis);
                }
                if let Some(guides) = &late_guides {
                    let drawn_q = alternate_poses.map_or(atw_render_q, |poses| poses[0]);
                    let drawn = (drawn_q, late_track.drawn_from(midpoint.then_some(midpoint_t)));
                    let spacing = if aer_swap_eyes() { -ipd_m } else { ipd_m };
                    let scale = world_scale();
                    let shift = late_warp::Shift::new((drawn.0, drawn.1.filter(|_| !waterline())), (head_q, raw_head_pos), spacing, scale);
                    // Only the search smears what is near over what is beside it.
                    let smeared = midpoint && !paired.as_ref().is_some_and(native_pair::Native::own);
                    shift.apply(&mut c, guides, drawn, (atw_render_q, late_track.drawn_from(None)), smeared, spacing, scale);
                    if let (Some(moves), Some(p)) = (&late_moves, drawn.1) {
                        stereo.late_hands = hand_track.late(moves, &late_hands::Picture {
                            head: (drawn.0, p), pair: (atw_render_q, late_track.drawn_from(None).unwrap_or(p)), tilt: view_tilt::of(&c), scale, spacing, eyes: [c.asw_l, c.asw_r], view: [c.tw, c.th],
                            between: midpoint.then_some(midpoint_t), jitter: guides.jitter, backdrop: hand_background() != 0 && pair_cameras.is_some(),
                        });
                        let head = (atw_render_q, late_track.drawn_from(None).unwrap_or(p));
                        stereo.behind = pair_cameras.filter(|_| hand_background() != 0).map(|cameras| backdrop::Shown {
                            scene: backdrop::Scene { cameras, rides: in_vehicle().then_some(head), tilt: view_tilt::of(&c), scale, spacing, view: [c.tw, c.th] },
                            between: midpoint.then_some(midpoint_t),
                        });
                    }
                    late_shift = Some(shift);
                }
                stereo.pair_drawn = if native_input.is_some() { pair_drawn } else { 0 };
                stereo.own_depth = own_depth.take();
                // The hands and what they leave behind come from what was really drawn.
                let real_eyes = real_eyes.or_else(|| color_r.as_ref().filter(|_| stereo.late_hands.is_some()).map(|r| [&color, r]));
                let late_depth = late_guides.as_ref().map(|g| g.depth.each_ref().map(|d| d.as_ref()));
                let scope_dof_bits = if has_depth_tex && head_on && !overlay_open {
                    scope_dof_packed_bits(scope_dof_mode(), zoom_fov, zoom_display_vfov_deg(cam_fov_deg()))
                } else {
                    0
                };
                c.asw_stale_eye = (c.asw_stale_eye & 3) | scope_dof_bits;
                let hit = stereo.record(
                    &device,
                    &list,
                    left,
                    right,
                    late_depth.map(|d| d[0]).or(depth_snap.as_ref().and_then(|d| d.depth.as_deref())),
                    afw.and_then(|(_, d)| d.motion.as_deref()),
                    late_depth.map(|d| d[1]).or(afw.and_then(|(old, _)| old.depth.as_deref()).or(d3d_old_depth)),
                    ui_tex.as_ref(),
                    real_eyes,
                    [xr_eye_l, xr_eye_r],
                    c,
                    // The generated and real pair have the same source ID.
                    // A zero ID bypasses the cache and cannot match the next real pair.
                    if midpoint || (use_osr && !osr_active) { 0 } else { copy_val },
                    depth_seq,
                )?;
                if let Some((ref q_tex, q_fmt, q_rt, hq_flags, is_menu)) = hud_quad_upload {
                    let q_src = is_menu.then_some(left);
                    if let Err(e) = stereo.record_hud_quad(
                        &device,
                        &list,
                        q_src,
                        ui_tex.as_ref(),
                        q_tex,
                        q_fmt,
                        q_rt,
                        hq_flags,
                        c.gamma_lift,
                        c.white_nits,
                    ) {
                        // Allocation can fail before recording any quad commands.
                        // Still close and submit the valid eye work so the command
                        // list can be reset for the in-shader fallback next frame.
                        hud_quad_failed = true;
                        vr_log(&format!("vr: HUD upload unavailable: {e}"));
                    }
                }
                if let Some((ref q_tex, q_fmt)) = kerosene_upload
                    && let Err(e) = kerosene.upload_to(&device, &list, q_tex, q_fmt)
                {
                    vr_log(&format!("vr: Kerosene overlay upload failed: {e}"));
                }
                if let Some((ref q_tex, q_fmt)) = sheet_upload {
                    sheet_pixels.upload_to(&device, &list, q_tex, q_fmt)?;
                }
                unsafe { list.Close().map_err(|e| format!("list close: {e}"))? };
                Ok(hit)
            })();

            // Submit writes on the OpenXR queue before handing either quad
            // back to the compositor. Release waited images even on failure,
            // but never display or cache an upload we didn't submit.
            let rec = rec.and_then(|hit| unsafe {
                let cmd_list = list.cast().map_err(|e| format!("command list: {e}"))?;
                if copy_val > copy_done {
                    vr_queue.Wait(&mailbox.copy_fence, copy_val).map_err(|e| format!("copy wait: {e}"))?;
                }
                crate::host::time_hitch(crate::host::HITCH_XR_SUBMIT, || vr_queue.ExecuteCommandLists(&[Some(cmd_list)]));
                if head_on && frame.orientation_valid && !use_aer {
                    displayed_roll = Some(eff_roll);
                }
                Ok(hit)
            });
            if hud_quad_upload.is_some() {
                let released = xr.release_hud_quad_image();
                if rec.is_ok() && released.is_ok() && !hud_quad_failed {
                    last_hud_quad_key = hud_quad_new_key;
                } else {
                    if let Err(e) = released { vr_log(&format!("vr: {e}")); }
                    hud_quad_failed = true;
                    last_hud_quad_key = None;
                    xr.set_hud_quad(false, openxr::XrPosef::IDENTITY, 1.0, 1.0);
                    HUD_QUAD_ACTIVE.store(false, Ordering::Release);
                }
            }
            if kerosene_upload.is_some() {
                xr.release_quad_image();
                if rec.is_err() { xr.set_quad_visible(false, 1.0); }
            }
            if sheet_upload.is_some() {
                xr.release_quad_image();
                sheet_ready = rec.is_ok() && button_drawn.is_none();
                if rec.is_err() {
                    xr.set_quad_visible(false, 1.0);
                    // Painted once more for the next one.
                    (sheet, was_hanging, button_drawn) = (crate::overlay::HeadSheet::default(), false, None);
                }
            }
            stages.mark("framegen_warp");

            match rec {
                Err(e) => {
                    // The DLL may already have submitted its own list. Retire
                    // its guide leases even when recording the final blit fails.
                    if (use_osr && osr_controller.has_inputs()) || optical.is_some() || alternate.is_some() || paired.is_some() {
                        if let Some(fg)=&mut paired {fg.interrupt();}
                        if let Some(fg) = &mut alternate { fg.interrupt(); }
                        if let Some(fg) = &mut optical {
                            fg.interrupt();
                            gpu_inputs.extend(depth_snap.iter().cloned());
                            gpu_inputs.extend(afw_old.iter().cloned());
                        }
                        if let Err(e) = unsafe { vr_queue.Signal(&fence, fence_val + 1) } {
                            display_signal_failed = true;
                            vr_log(&format!("vr: reconstruction recovery fence failed: {e}"));
                            break;
                        }
                        fence_val += 1;
                        osr_controller.invalidate();
                        if post_selected { post.interrupt(); }
                    }
                    vr_log(&format!("vr: stereo record failed: {e}"));
                    tracing::warn!(error = %e, "vr: stereo record failed");
                }
                Ok(cache_hit) => {
                if cache_hit {
                    warp_cache_hits += 1;
                }
                unsafe {
                    // Never publish a fence value that the queue failed to signal.
                    if let Err(e) = vr_queue.Signal(&fence, fence_val + 1) {
                        display_signal_failed = true;
                        vr_log(&format!("vr: display fence failed: {e}"));
                        break;
                    }
                    fence_val += 1;
                }
                let pinned = if projection == AFW_FG_STEREO && (pd_active || osr_active) { selected_ids } else { None };
                continuity.observe(pinned, frame.predicted_display_time);
                stereo_holds += u32::from(held_stereo);
                // Each in-between pair of a 3x set counts as its own image.
                let midpoint_k = if midpoint { ((midpoint_t * 8.0).round() as u64).min(15) } else { 0 };
                if post_selected && (!ofxr_aer || alternate_poses.is_some()) {
                    submitted_pair = Some((copy_val * 16 + midpoint_k, midpoint));
                }
                midpoint_time = midpoint.then_some(frame.predicted_display_time);
                if post_selected && !midpoint && previous_midpoint.is_none() && copy_val == pace_last_copy {
                    repeated_real += 1;
                }
                if midpoint {
                    post_frames += 1;
                    atw_render_q = midpoint_q.map_or(atw_render_q, |(a, b)| q_nlerp(a, b, midpoint_t));
                }
                if native_input.is_some() && late_warp() != 0 { late_report.add(late_shift.as_ref()); }
                if let Some(pass) = native_input && head_on && frame.raw_orientation_valid {
                    lead.shown(pose_lead::Shown {
                        pair: pass.serial, midpoint, time: now_ns, aim: native_aim,
                        drawn: atw_render_q, head: head_q, space: local_epoch(),
                    });
                }
                gpu_inputs.extend(depth_snap.iter().cloned());
                gpu_inputs.extend(afw_old.iter().cloned());
                if d3d_prior_active {
                    gpu_inputs.extend(d3d_prev_depth.iter().cloned());
                }
                if !use_aer && (constants.flags & F_FLAT) == 0 && has_depth_tex {
                    let cur_slot = mailbox.active_slot.load(Ordering::Acquire);
                    let need_advance = d3d_prev_color
                        .as_ref()
                        .is_none_or(|(_, _, pw, ph, pcv)| *pw != src_w || *ph != src_h || *pcv < copy_val);
                    if need_advance && cur_slot < COPY_SLOTS as u32 {
                        // Move the slot that was just read on the submitted command list into
                        // `active_aer_slots[0]` so the producer cannot overwrite it in flight,
                        // and pin the newly recorded slot in `active_aer_slots[1]` for next frame.
                        let just_used = mailbox.active_aer_slots[1].swap(cur_slot, Ordering::AcqRel);
                        mailbox.active_aer_slots[0].store(just_used, Ordering::Release);
                        d3d_prev_color = Some((cur_slot, color.clone(), src_w, src_h, copy_val));
                        d3d_prev_depth = depth_snap.clone();
                    }
                }
                match recovery {
                    HybridPath::Fresh=>recovery_counts[0]+=1,
                    HybridPath::Shared=>recovery_counts[1]+=1,
                    _=>{}
                }
                let n = FRAMES_SUBMITTED.fetch_add(1, Ordering::Relaxed) + 1;
                if work.is_some() && n.is_multiple_of(90) {
                    if let Some(fg) = &mut optical { fg.report_timing(n); }
                    if crate::xr::enabled() {
                        use crate::xr::{gi, reflections::{self, Kind}};
                        // Independent snapshots. Never hold a game lock across another
                        // lock or across file I/O. None means a busy lane, not a reset.
                        vr_log(&format!(
                            "vr: RT totals #{n} ms={} head={head_on} pd_afw={pd_active} tier={} cam[seen,allowed,untagged,invalid,gi_first,sr_first,miss]={:?} GI[dispatch,same,errors]={:?} refl[seen,allowed,dispatch,remap,errors] opaque={:?} alpha={:?}",
                            elapsed_ms(), adaptive_tier(), gi::camera::counters(), gi::counters(),
                            reflections::counters(Kind::Opaque), reflections::counters(Kind::Alpha)
                        ));
                    }
                }
                if pace_last_copy != 0 {
                    if copy_val == pace_last_copy {
                        pace_repeats += 1;
                        pace_run += 1;
                        pace_run_max = pace_run_max.max(pace_run);
                    } else {
                        pace_run = 0;
                        if copy_val > pace_last_copy + 1 {
                            pace_skipped += copy_val - pace_last_copy - 1;
                        }
                    }
                }
                pace_last_copy = copy_val;
                if n % 300 == 0 {
                    vr_log(&format!(
                        "vr: pacing (last 300 submits): repeats={pace_repeats}, skipped={pace_skipped}, longest repeat run={pace_run_max}, lock={}",
                        lock_label()
                    ));
                    if guarded_stereo {
                        let path=if hybrid {"Hybrid"}else if use_osr {"OSR"}else{"AFW"};
                        vr_log(&format!("vr: {path} recovery last 300 submits: current depth only={}, shared view={}",recovery_counts[0],recovery_counts[1]));
                    }
                    recovery_counts=[0;2];
                    if use_osr { osr_controller.report(); }
                    if post_selected {
                        if let Some(fg) = &paired { fg.report(); }
                        if let Some(line) = lead.line(head_lead()) { vr_log(&line); }
                        if let Some(line) = late_report.line() { vr_log(&line); }
                        if let Some(fg) = &alternate { fg.report(); }
                        if !ofxr_aer {
                            let resets = post.take_resets();
                            vr_log(&format!("vr: FG history restarts [start, sequence, eye, spacing, FOV, timeout]={resets:?}, IPD={:.1}mm filtered_samples={}",ipd_mm(),eye_spacing.suppressed));
                        }
                        let path = if paired.is_some() { "Native Stereo" } else if ofxr_aer { "Alternate AER" } else if use_osr { "OSR" } else { "AFW" };
                        vr_log(&format!("vr: {path} FG last 300 submits: early copies deferred={deferred}, real repeats={repeated_real}, stereo holds={stereo_holds}"));
                        if use_osr {
                            vr_log(&format!("vr: OSR missing guides [current, previous, sequence, vectors, view]={misses:?}"));
                        } else if projection == AFW_FG_STEREO {
                            vr_log(&format!("vr: AFW ahead [prepared, ready at acquire, consumed, midpoints]={ahead_counts:?}"));
                            vr_log(&format!("vr: queued without CPU fence wait={chained}, superseded or invalid={discarded}"));
                            chained = 0;
                            discarded = 0;
                            ahead_counts = [0; 4];
                            vr_log(&format!("vr: AFW guides [gaze moves preserved, full resets, missing vectors]={:?}", crate::dlssfg::take_afw_guide_stats()));
                            vr_log(&format!("vr: AFW missing guides [current, previous, sequence, vectors, view]={misses:?} near_setting={}", afw_near()));
                        }
                        misses = [0; 5];
                        stereo_holds = 0;
                    }
                    eye_spacing.suppressed=0;
                    vr_log(&format!("vr: skeletal IK enabled={} first_person={} vehicle={} grips={:?} head_live={head_on}",tracked_hands(),!third_person_active(),in_vehicle(),cs.grips.map(|g|g.is_some())));
                    deferred = 0;
                    repeated_real = 0;
                    pace_repeats = 0;
                    pace_skipped = 0;
                    pace_run_max = 0;
                }
                if n == 1 || n % 300 == 0 {
                    let copied = COPIES_DONE.load(Ordering::Relaxed);
                    let skipped = COPIES_SKIPPED.load(Ordering::Relaxed);
                    let fg_gen = FG_GEN_COPIES.load(Ordering::Relaxed);
                    let fg_real = FG_REAL_COPIES.load(Ordering::Relaxed);
                    let fg_each = crate::dlssfg::generated_each();
                    let shown = cadence::shown_fps().unwrap_or(0.0);
                    let off = six_dof_offset();
                    let (gaze, et) = eye_gaze_uv();
                    let display_id=modes.display;
                    if hybrid_active && let Some((old,d))=afw {
                        let delta = d.cam_mtx.zip(old.cam_mtx).map(|(a,b)| {
                            let side=if asw_stale==0 {-1.0}else{1.0};
                            (0..3).map(|i|(b[3][i]-a[3][i])*a[0][i]).sum::<f32>()*side*1000.
                        });
                        vr_log(&format!("vr: Hybrid guides seq={} stale={} mv={} scale={:?} jittered={} near={:.5} far={:.1} inverted={} depth_fov={:.2} lateral_mm={delta:?}",
                            d.seq,asw_stale,d.motion.is_some(),d.motion_scale,d.vectors_jittered,d.near,d.far,d.depth_inverted,d.fov_rad.to_degrees()));
                    }
                    let vram_str = crate::cardmem::figures().map_or_else(
                        || "n/a".to_string(),
                        |f| format!("{}/{}MB(sys={},tgt={})", f.used >> 20, f.budget >> 20, f.system >> 20, f.target() >> 20),
                    );
                    vr_log(&format!(
                        "vr: submitted frame #{n} (src={src_w}x{src_h}, ren={rw}x{rh}, eye={eye_w}x{eye_h}, fov={:.0}, head={}, stereo={}, ofxr={}, afw={}, pd_afw={pd_active}, osr={osr_active}, hybrid={hybrid_active}, prediction={prediction_active}, post_fg_selected={post_selected}, midpoints={post_frames}, post_fps={shown:.1}, fg={fg_each} [gen={fg_gen}/real={fg_real}], vram={vram_str}, cheeky={}%, vrs={}, et={}[{:.2},{:.2}], depth={}, aer={}, copied={copied}, skipped={skipped}, cache_hits={warp_cache_hits}, pos_ok={}, off=[{:.3},{:.3},{:.3}], ctrl={}, display={display_id}, tangents=[{tw:.4},{th:.4}])",
                        vfov.to_degrees(),
                        head_on,
                        stereo_mode(),
                        ofxr_mode(), afw.is_some() && !use_osr,
                        foveated_dlss_pct(),
                        vrs_mode(),
                        u8::from(et),
                        gaze[0], gaze[1],
                        has_depth_tex,
                        color_r.is_some(),
                        frame.position_valid,
                        off[0], off[1], off[2],
                        cs.active,
                    ));
                    tracing::info!(src_w, src_h, eye_w, eye_h, "vr: stereo frame submitted to OpenXR");
                }
                }
            }
        } else {
            xr.set_hud_quad(false, openxr::XrPosef::IDENTITY, 1.0, 1.0);
            HUD_QUAD_ACTIVE.store(false, Ordering::Release);
            last_hud_quad_key = None;
            menu_anchor = None;
        }

        let mut render_poses = [frame.views[0].pose, frame.views[1].pose];
        if head_on {
            let poses = display_roll::submit(
                alternate_poses.unwrap_or([atw_render_q; 2]), active_ref, displayed_roll,
            );
            // A late-warped pair was redrawn for this very pose.
            let poses = if late_shift.is_some() { [head_q; 2] } else { poses };
            let poses = picture_ahead.map_or(poses, |tilt| [scope::ahead(head_q, tilt); 2]);
            render_poses[0].orientation = poses[0];
            render_poses[1].orientation = poses[1];
        }
        stages.mark("submit");
        let ended = crate::host::time_hitch(crate::host::HITCH_XR_END, || xr.end_frame(&frame, render_poses, submit_fovs));
        stages.mark("end_frame");
        if work.is_some() { stages.report(&mut stall_logged_ms, &mut stalls_unlogged); }
        if let Err(e) = ended {
            if HUD_QUAD_ACTIVE.swap(false, Ordering::AcqRel) {
                hud_quad_failed = true;
                last_hud_quad_key = None;
                xr.set_hud_quad(false, openxr::XrPosef::IDENTITY, 1.0, 1.0);
            }
            vr_log(&format!("vr: OpenXR end_frame failed: {e}"));
            tracing::warn!(error = %e, "vr: OpenXR end_frame failed");
        } else {
            trace.record(frame.predicted_display_time,period_ns,real,work);
            if post_selected { meter.publish(elapsed_ms(), submitted_pair); }
            static LOGGED_END: AtomicBool = AtomicBool::new(false);
            if !LOGGED_END.swap(true, Ordering::Relaxed) {
                vr_log("vr: first xrEndFrame succeeded!");
            }
        }
    }

    meter.publish(elapsed_ms(), None);
    HEAD_LIVE.store(false, Ordering::Release);
    HEAD_ON.store(false, Ordering::Release);
    HUD_QUAD_ACTIVE.store(false, Ordering::Release);
    RADIAL_WHEEL_OPEN.store(false, Ordering::Release);
    MENU_SCREEN_OPEN.store(false, Ordering::Release);
    PHOTO_MODE_OPEN.store(false, Ordering::Release);
    // A null fence event waits indefinitely. Never turn a display timeout
    // into an unbounded wait, or destroy a still-referenced output batch.
    // After an OSR -> AFW switch in mode 2 neither post processor owns
    // resources, but the queue can still be reading the last stereo pair.
    if fence_val != 0 || display_signal_failed {
        unsafe {
            if !display_signal_failed && fence.GetCompletedValue() < fence_val
                && fence.SetEventOnCompletion(fence_val, fence_event).is_ok() {
                windows::Win32::System::Threading::WaitForSingleObject(fence_event, 2000);
            }
            if (display_signal_failed || fence.GetCompletedValue() < fence_val)
                && device.GetDeviceRemovedReason().is_ok() {
                vr_log("vr: display queue failed to retire, retaining live GPU resources until process exit");
                std::mem::forget((optical, alternate, paired, post, osr_controller, gpu_inputs, hybrid_state, prep_commands,
                    exact, fg_restore, stereo, list, allocator, fence, vr_queue, mailbox, xr));
                return;
            }
        }
    }
    unsafe { let _ = windows::Win32::Foundation::CloseHandle(fence_event); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hybrid_recovery_replays_depth_dropout_and_fov_spike() {
        let mut fov=HybridFov::default();
        let normal=90f32.to_radians();
        let spike=39.2f32.to_radians();
        for (time,pair,depth,angle,path) in [
            (0,true,true,normal,HybridPath::Pair),
            (14,false,false,spike,HybridPath::Shared),
            (28,false,false,normal,HybridPath::Shared),
            (42,false,true,normal,HybridPath::Fresh),
            (56,true,true,normal,HybridPath::Pair)
        ] {
            assert_eq!(hybrid_path(pair,depth),path);
            assert_eq!(fov.observe(time,angle,depth),normal);
        }
        assert_eq!(fov.observe(200,spike,false),spike);
        assert_eq!(fov.observe(214,normal,true),normal);
    }

    #[test]
    fn immersive_turns_keep_camera_scale_in_every_stereo_mode() {
        let aspect = 2688.0 / 2496.0;
        let fov = 90f32.to_radians();
        for stereo in 0..=8 {
            let modes = FrameModes { display: 0, stereo };
            let (tw,th) = modes.tangents(fov,aspect,false,true,0.,1.,0,0);
            assert!((th-1.).abs()<1e-6 && (tw-aspect).abs()<1e-6);
            // Project stationary points into the title's 90-degree image
            // after a turn, then back to the headset through the warp.
            for deg in [-40f32,-20.,0.,15.,35.] {
                let angle=deg.to_radians();
                let ndc=angle.tan()/aspect;
                assert!(((ndc*tw).atan()-angle).abs()<1e-5);
                assert!(((angle.tan()*th).atan()-angle).abs()<1e-5);
            }
            for (display,scale) in [(1,0.60),(2,0.85),(3,1.15),(4,1.50)] {
                let theater=FrameModes{display,stereo};
                let (_,height)=theater.tangents(fov,aspect,false,false,0.,1.,0,0);
                assert!((height-scale).abs()<1e-6);
            }
            assert_eq!(modes.tangents(fov,aspect,false,true,1.2,1.,0,0),(1.2,1.2/aspect));
            assert!((modes.tangents(fov,aspect,true,false,0.,1.,0,0).1-0.70).abs()<1e-6);
            // The F10 menu follows a larger Menu & Cutscene Screen and ignores a smaller one.
            assert!((modes.tangents(fov,aspect,true,false,0.,1.,0,55).1-0.70).abs()<1e-6);
            assert!((modes.tangents(fov,aspect,true,false,0.,1.,0,80).1-40f32.to_radians().tan()).abs()<1e-6);
        }
    }

    #[test]
    fn scope_3d_scales_ipd_inversely_with_optical_magnification() {
        // Outside scopes: always 1.0 in every mode.
        for mode in 0..=2 {
            assert_eq!(zoom_ipd_scale_for(mode, None, 95.0), 1.0);
            assert_eq!(zoom_ipd_scale_for(mode, Some(40.0), 95.0), 1.0);
        }
        // Matched 3D (mode 0): scale * magnification == 1.0 across rifle sight, binocular & sniper zoom levels.
        for zf in [35.0_f32, 28.0, 15.0, 8.0] {
            let scale = zoom_ipd_scale_for(0, Some(zf), 95.0);
            let mag = (95.0_f32 * 0.5).to_radians().tan() / (zf * 0.5).to_radians().tan();
            assert!((scale * mag - 1.0).abs() < 1e-5, "zf={zf} scale={scale} mag={mag}");
        }
        // 2D Flat (mode 1): 0.0 while zoomed.
        assert_eq!(zoom_ipd_scale_for(1, Some(15.0), 95.0), 0.0);
        // Unscaled (mode 2): 1.0 while zoomed.
        assert_eq!(zoom_ipd_scale_for(2, Some(15.0), 95.0), 1.0);
        // Aiming Eye shifts preserve exact total IPD while putting the dominant eye at 0.0.
        let ipd = 0.062_f32;
        assert_eq!(eye_shifts_for(ipd, 0.0), [-0.031, 0.031]);
        let [rl, rr] = eye_shifts_for(ipd, 0.5);
        assert!((rr).abs() < 1e-6 && (rr - rl - ipd).abs() < 1e-6);
        let [ll, lr] = eye_shifts_for(ipd, -0.5);
        assert!((ll).abs() < 1e-6 && (lr - ll - ipd).abs() < 1e-6);
    }

    #[test]
    fn scope_stabilizer_modes_suppress_heartbeat_and_handle_variable_zoom() {
        let dt = 1.0 / 90.0;
        // 1. Matched (mode 0): suppresses 0.12 deg heartbeat to 0, applies Scope Pitch Offset,
        //    scales deliberate turns by 1/M, and produces zero jump on variable zoom 20 -> 8 deg.
        let mut s = ScopeStabilizer::default();
        let pitch_trim = -2.5_f32;
        let (y0, p0, act, entered, ex) = s.update(Some(20.0), 95.0, 0, pitch_trim, (0.0, 0.0), dt, 0.2, 0.1, 1, true);
        assert!(act && entered && !ex);
        assert!((y0 - 0.2).abs() < 1e-6);
        assert!((p0 - (0.1 + pitch_trim.to_radians())).abs() < 1e-6);
        // Simulate 0.12 deg heartbeat pulse inside the 0.15 deg tremor cone: reticle stays frozen.
        let hb = 0.12_f32.to_radians();
        for i in 0..30 {
            let phase = (i as f32 * 0.4).sin() * hb;
            let (y, p, _, _, _) = s.update(Some(20.0), 95.0, 0, pitch_trim, (0.0, 0.0), dt, 0.2 + phase, 0.1 + phase * 0.5, 1, true);
            assert!((y - 0.2).abs() < 1e-6 && (p - p0).abs() < 1e-6, "heartbeat leaked: dy={}", (y - 0.2).to_degrees());
        }
        // Deliberate 10 deg yaw pan settles close to 10 deg * gain(20, 95).
        let pan = 10.0_f32.to_radians();
        let mut y_pan = y0;
        for _ in 0..180 {
            let (y, _, _, _, _) = s.update(Some(20.0), 95.0, 0, pitch_trim, (0.0, 0.0), dt, 0.2 + pan, 0.1, 1, true);
            y_pan = y;
        }
        let expected_gain = scope_zoom_gain_for(20.0, 95.0);
        let actual_delta = wrap_pi(y_pan - y0);
        assert!(actual_delta > 0.5 * pan * expected_gain && actual_delta <= pan * expected_gain + 1e-3);
        // Variable zoom 20 deg -> 8 deg at the same head angle must not jump.
        let (y_zoomed, _, _, _, _) = s.update(Some(8.0), 95.0, 0, pitch_trim, (0.0, 0.0), dt, 0.2 + pan, 0.1, 1, true);
        assert!((y_zoomed - y_pan).abs() < 1e-4, "variable zoom jumped: {} -> {}", y_pan, y_zoomed);
        // Exiting zoom returns raw orientation and signals `exited = true` once.
        let (y_exit, p_exit, act_exit, _, exited) = s.update(None, 95.0, 0, pitch_trim, (0.0, 0.0), dt, 0.2 + pan, 0.1, 1, true);
        assert!(!act_exit && exited);
        assert!((y_exit - (0.2 + pan)).abs() < 1e-6 && (p_exit - 0.1).abs() < 1e-6);

        // 2. Fluid-head OIS (mode 1): freezes 0.15 deg heartbeat at 8 deg zoom, damps small fine
        //    adjustments smoothly (~0.25x instead of jumping 1:1), and accelerates on faster pans.
        let mut ois = ScopeStabilizer::default();
        let _ = ois.update(Some(8.0), 95.0, 1, 0.0, (0.0, 0.0), dt, 0.0, 0.0, 1, true);
        let hb2 = 0.15_f32.to_radians();
        for i in 0..30 {
            let phase = (i as f32 * 0.4).sin() * hb2;
            let (y, p, _, _, _) = ois.update(Some(8.0), 95.0, 1, 0.0, (0.0, 0.0), dt, phase, phase, 1, true);
            assert!(y.abs() < 1e-6 && p.abs() < 1e-6, "OIS leaked heartbeat: y={}", y.to_degrees());
        }
        // Slow 2 deg/s fine nudge over 1 s must stay calmly damped (well below 1:1 jumpiness).
        let mut y_fine = 0.0;
        for i in 1..=90 {
            let raw = (2.0_f32 * (i as f32 / 90.0)).to_radians();
            let (y, _, _, _, _) = ois.update(Some(8.0), 95.0, 1, 0.0, (0.0, 0.0), dt, raw, 0.0, 1, true);
            y_fine = y;
        }
        assert!(
            y_fine > 0.15_f32.to_radians() && y_fine < 0.90_f32.to_radians(),
            "OIS fine move should be calm & damped, got {} deg",
            y_fine.to_degrees()
        );

        // 3. Locked (mode 2): completely ignores head motion while zoomed, honors eye-entry snap & pitch offset.
        let mut locked = ScopeStabilizer::default();
        let eye_snap = scope_eye_entry_offset(Some([0.05, -0.10]), 0.0);
        assert!(eye_snap.0 < 0.0 && eye_snap.1 < 0.0);
        let (yl0, pl0, _, ent_l, _) = locked.update(Some(8.0), 95.0, 2, -1.0, eye_snap, dt, 0.3, -0.1, 1, true);
        assert!(ent_l);
        let (yl, pl, act_l, _, _) = locked.update(Some(8.0), 95.0, 2, -1.0, (0.2, 0.2), dt, 0.8, 0.4, 1, true);
        assert!(act_l && (yl - yl0).abs() < 1e-6 && (pl - pl0).abs() < 1e-6);

        // 4. Off (mode 3): passes raw head orientation untouched (plus one-shot eye-entry snap & pitch offset).
        let mut off = ScopeStabilizer::default();
        let (yo, po, act_o, ent_o, ex_o) = off.update(Some(8.0), 95.0, 3, -2.0, (0.0, 0.0), dt, 0.8, 0.4, 1, true);
        assert!(!act_o && ent_o && !ex_o && (yo - 0.8).abs() < 1e-6 && (po - (0.4 - 2.0_f32.to_radians())).abs() < 1e-6);

        // 5. Scope DoF packing & Scope Detail Boost 2 s exit hold.
        assert_eq!(scope_dof_packed_bits(0, Some(8.0), 95.0), 0);
        assert_eq!(scope_dof_packed_bits(1, None, 95.0), 0);
        let subtle = scope_dof_packed_bits(1, Some(8.0), 95.0) >> 8;
        let high = scope_dof_packed_bits(2, Some(8.0), 95.0) >> 8;
        assert!(subtle > 40 && high > subtle && high <= 255);
        let mut hold = 0u64;
        assert_eq!(effective_scope_detail_boost(1, true, 10_000, &mut hold), 1);
        assert_eq!(effective_scope_detail_boost(1, false, 11_500, &mut hold), 1); // within 2 s hold
        assert_eq!(effective_scope_detail_boost(1, false, 12_100, &mut hold), 0); // restored after 2 s
        assert_eq!(effective_scope_detail_boost(0, true, 13_000, &mut hold), 0);

        // 6. GazeFixationFilter: passes steady VOR fixation 1:1, rejects +13 deg blink/saccade spike,
        //    and attenuates active eye sweeps.
        let mut gf = GazeFixationFilter::default();
        for i in 0..7u64 {
            gf.observe(true, [0.02, -0.07], 1000 + i * 11);
        }
        let steady = gf.fixation(1070, 250).unwrap();
        assert!((steady[0] - 0.02).abs() < 1e-4 && (steady[1] - (-0.07)).abs() < 1e-4);
        // Sudden 13 deg horizontal blink/saccade spike in one 11 ms tick must be rejected.
        gf.observe(true, [-0.23, -0.13], 1077);
        let after_spike = gf.fixation(1080, 250).unwrap();
        assert!((after_spike[0] - 0.02).abs() < 1e-4 && (after_spike[1] - (-0.07)).abs() < 1e-4);
        // Tight +/-0.18 rad (~10.3 deg) clamp protects against extreme peripheral glances.
        let (clamped_y, clamped_p) = scope_eye_entry_offset(Some([0.6, -0.6]), 0.0);
        assert!((clamped_y - (-0.18)).abs() < 1e-5 && (clamped_p - (-0.18)).abs() < 1e-5);
    }

    #[test]
    fn ui_tangents_preserve_aspect_without_clipping() {
        let ui = 3840.0 / 2160.0;
        for (tw, th) in [
            (1.1763, 1.0913), // 1.08:1 (2880x2672)
            (1.4551, 1.0913), // 4:3 (2560x1920)
            (1.9401, 1.0913), // 16:9
            (2.5464, 1.0913), // 21:9 ultrawide
        ] {
            let (utw, uth) = ui_tangents(tw, th, ui);
            assert!(utw <= tw + 1e-5 && uth <= th + 1e-5, "exceeded scene box: ({utw},{uth}) vs ({tw},{th})");
            assert!((utw / uth - ui).abs() < 1e-4, "wrong UI aspect: {}", utw / uth);
        }
    }

    #[test]
    fn hud_viewport_scale_skips_menus_and_compensates_gameplay_aspect() {
        let ui = 3840.0 / 2160.0;
        // Non-gameplay screens (pause menu, map, title, cutscenes) must never be shrunk by hud_scale.
        assert_eq!(hud_viewport_scale_for(false, 0.40, 2688.0 / 2496.0), None);
        // 1.08:1 gameplay at 0.40 -> compensated to ~0.6603 so vertical height equals 0.40 * th.
        let s_hmd = hud_viewport_scale_for(true, 0.40, 2688.0 / 2496.0).unwrap();
        assert!((s_hmd - 0.40 * ui / (2688.0 / 2496.0)).abs() < 1e-4);
        // 4:3 gameplay at 0.40 -> compensated to 0.5333.
        let s_43 = hud_viewport_scale_for(true, 0.40, 4.0 / 3.0).unwrap();
        assert!((s_43 - 0.40 * ui / (4.0 / 3.0)).abs() < 1e-4);
        // High hud_scale clamps smoothly to full width (None = 1.00, zero clipping).
        assert_eq!(hud_viewport_scale_for(true, 0.70, 2688.0 / 2496.0), None);
        // 16:9 is unchanged.
        assert!((hud_viewport_scale_for(true, 0.40, ui).unwrap() - 0.40).abs() < 1e-5);
    }

    #[test]
    fn cutscene_view_switches_between_full_vr_and_menu_screen_tangents() {
        let aspect = 2880.0 / 2672.0;
        let fov = 95f32.to_radians();
        let modes = FrameModes { display: 0, stereo: ALTERNATE_AER };
        let prev_cut = in_cutscene();
        let prev_view = cutscene_view();

        set_in_cutscene(true);
        set_cutscene_view(1);
        let (full_tw, full_th) = modes.tangents(fov, aspect, false, true, 0.0, 1.0, 0, 55);
        assert!((full_th - (fov * 0.5).tan()).abs() < 1e-5);
        assert!((full_tw - full_th * aspect).abs() < 1e-5);

        set_cutscene_view(0);
        let (scr_tw, scr_th) = modes.tangents(fov, aspect, false, false, 0.0, 1.0, 0, 55);
        assert!((scr_th - (55f32 * 0.5).to_radians().tan()).abs() < 1e-5);
        assert!((scr_tw - scr_th * aspect).abs() < 1e-5);
        let (scr_tw2, scr_th2) = modes.tangents(fov, aspect, false, true, 0.0, 1.0, 0, 55);
        assert!((scr_th2 - scr_th).abs() < 1e-5 && (scr_tw2 - scr_tw).abs() < 1e-5);

        set_in_cutscene(prev_cut);
        set_cutscene_view(prev_view);
    }

    #[test]
    fn menu_panel_widens_only_non_cutscene_floating_menus() {
        let ui = Some(3840.0 / 2160.0);
        let (tw, th) = (0.5606, 0.5206);
        // Pause menu / title / map: widens to 16:9 at menu_screen_deg height.
        let (mtw, mth) = menu_panel_tangents(tw, th, false, false, false, false, 0, ui);
        assert!((mth - th).abs() < 1e-5 && (mtw / mth - 16.0 / 9.0).abs() < 1e-4);
        // Cutscenes and Photo Studio keep native un-cropped 1.08:1 scene aspect.
        assert_eq!(menu_panel_tangents(tw, th, false, true, false, false, 0, ui), (tw, th));
        assert_eq!(menu_panel_tangents(tw, th, false, false, true, false, 0, ui), (tw, th));
        // Gameplay, F10 overlay, and 3D Screen stay untouched.
        assert_eq!(menu_panel_tangents(tw, th, true, false, false, false, 0, ui), (tw, th));
        assert_eq!(menu_panel_tangents(tw, th, false, false, false, true, 0, ui), (tw, th));
        assert_eq!(menu_panel_tangents(tw, th, false, false, false, false, 2, ui), (tw, th));
    }

    #[test]
    fn hud_quad_pose_faces_viewer_and_scales_cleanly() {
        let head = [0.2, 1.5, -0.3];
        // Straight ahead at hud_scale=0.40 -> 65 deg HFOV at 2.0 m, 16:9 aspect.
        let (pose, w, h, tw) = hud_quad_pose_and_size(head, 0.0, 0.0, 0.40, 16.0 / 9.0);
        assert!((pose.position.x - head[0]).abs() < 1e-5);
        assert!((pose.position.y - head[1]).abs() < 1e-5);
        assert!((pose.position.z - (head[2] - HUD_QUAD_DIST_M)).abs() < 1e-5);
        assert!((w / h - 16.0 / 9.0).abs() < 1e-4);
        assert!((2.0 * tw.atan().to_degrees() - 65.0).abs() < 1e-3);

        // Turning +90 deg left (+Y yaw) places quad at -X relative to head, facing back at head (+X).
        let (pose_l, _, _, _) = hud_quad_pose_and_size(head, std::f32::consts::FRAC_PI_2, 0.0, 0.40, 16.0 / 9.0);
        assert!((pose_l.position.x - (head[0] - HUD_QUAD_DIST_M)).abs() < 1e-4);
        assert!((pose_l.position.z - head[2]).abs() < 1e-4);
        let front = q_rotate(pose_l.orientation, [0.0, 0.0, 1.0]);
        assert!((front[0] - 1.0).abs() < 1e-4 && front[1].abs() < 1e-4 && front[2].abs() < 1e-4);

        // Pitching +30 deg up places quad above eye horizon while staying roll-level.
        let (pose_u, _, _, _) = hud_quad_pose_and_size(head, 0.0, 30.0_f32.to_radians(), 1.0, 16.0 / 9.0);
        assert!((pose_u.position.y - (head[1] + HUD_QUAD_DIST_M * 0.5)).abs() < 1e-4);
        let right = q_rotate(pose_u.orientation, [1.0, 0.0, 0.0]);
        assert!((right[0] - 1.0).abs() < 1e-4 && right[1].abs() < 1e-4);

        // 3D Menu/Map quad at default menu_screen_deg=55 stays ~65 deg wide (not 85.6 deg)
        // and intersects a forward controller ray dead-center at UV (0.5, 0.5).
        let (mpose, mw, mh) = menu_quad_pose_and_size(head, 0.0, 0.0, 55, 16.0 / 9.0);
        let m_hfov = 2.0 * (mw / (2.0 * HUD_QUAD_DIST_M)).atan().to_degrees();
        assert!((m_hfov - 64.9).abs() < 0.2, "unexpected menu hfov: {m_hfov}");
        assert!((mw / mh - 16.0 / 9.0).abs() < 1e-4);
        let hit = quad_ray_uv(head, [0.0, 0.0, -1.0], mpose, mw, mh).unwrap();
        assert!((hit[0] - 0.5).abs() < 1e-5 && (hit[1] - 0.5).abs() < 1e-5);
        // Ray pointing behind the viewer returns None.
        assert!(quad_ray_uv(head, [0.0, 0.0, 1.0], mpose, mw, mh).is_none());
    }

    #[test]
    fn aer_controls_afw_without_overwriting_the_frame_gen_preference() {
        for saved in 0..=6 {
            let pref = frame_gen_preference(saved);
            assert_eq!(pref, if saved <= 4 { saved } else { 0 });
            assert_eq!(effective_ofxr(2, pref), AFW_MODE);
            assert_eq!(effective_ofxr(5, pref), AFW_MODE);
            assert_eq!(effective_ofxr(6,pref),AFW_MODE);
            assert_eq!(effective_ofxr(7,pref),AFW_MODE);
            for other in [0, 1, 3, 4] {
                assert_eq!(effective_ofxr(other, pref), pref);
            }
        }
    }

    #[test]
    fn quat_ypr_identity_and_yaw_sign() {
        let (y, p, r) = quat_to_ypr(XrQuaternionf::IDENTITY);
        assert!(y.abs() < 1e-5 && p.abs() < 1e-5 && r.abs() < 1e-5);

        let half = 30.0_f32.to_radians() * 0.5;
        let q_left = XrQuaternionf { x: 0.0, y: half.sin(), z: 0.0, w: half.cos() };
        let (yl, pl, rl) = quat_to_ypr(q_left);
        assert!((yl - 30.0_f32.to_radians()).abs() < 1e-4);
        assert!(pl.abs() < 1e-4 && rl.abs() < 1e-4);

        let half_p = 20.0_f32.to_radians() * 0.5;
        let q_up = XrQuaternionf { x: half_p.sin(), y: 0.0, z: 0.0, w: half_p.cos() };
        let (yu, pu, ru) = quat_to_ypr(q_up);
        assert!((pu - 20.0_f32.to_radians()).abs() < 1e-4);
        assert!(yu.abs() < 1e-4 && ru.abs() < 1e-4);

        // Rotate +30 deg around +Z (tilt head left): roll should be +30 deg,
        // and `rot = R_z(+30)` maps head's +X ray to (+cos 30, +sin 30, 0) to keep horizon level.
        let half_r = 30.0_f32.to_radians() * 0.5;
        let q_tilt_left = XrQuaternionf { x: 0.0, y: 0.0, z: half_r.sin(), w: half_r.cos() };
        let (yr, pr, rr) = quat_to_ypr(q_tilt_left);
        assert!((rr - 30.0_f32.to_radians()).abs() < 1e-4, "expected +30 deg roll, got {}", rr.to_degrees());
        assert!(yr.abs() < 1e-4 && pr.abs() < 1e-4);
        let rot = q_to_mat3(q_from_z_roll(rr));
        // rot * (1, 0, 0) = (rot[0], rot[3], rot[6]) -> (+cos 30, +sin 30, 0)
        assert!((rot[0] - 30.0_f32.to_radians().cos()).abs() < 1e-4);
        assert!((rot[3] - 30.0_f32.to_radians().sin()).abs() < 1e-4);
    }

    #[test]
    fn room_step_follows_and_stops_when_player_stops() {
        let mut rp = [0.0, 1.7, 0.0];
        let id = XrQuaternionf::IDENTITY;
        // Inside 12 cm deadzone: silent.
        assert_eq!(advance_room_step(&mut rp, [0.05, 1.2, -0.05], id, 0.016), (0.0, 0.0));
        // Step 0.8 m forward (-Z): emits positive forward stick, pulls rp.z toward -0.8, keeps rp.y fixed.
        let (sx, sy) = advance_room_step(&mut rp, [0.0, 1.2, -0.8], id, 0.016);
        assert!(sx.abs() < 1e-4 && sy > 0.5, "sx={sx} sy={sy}");
        assert!(rp[2] < 0.0 && rp[1] == 1.7, "rp={rp:?}");
        // Standing still at -0.8: rp catches up and stick decays to zero (no stuck-joystick drift).
        for _ in 0..120 {
            advance_room_step(&mut rp, [0.0, 1.2, -0.8], id, 0.016);
        }
        assert_eq!(advance_room_step(&mut rp, [0.0, 1.2, -0.8], id, 0.016), (0.0, 0.0));
        assert!((rp[2] - (-0.8)).abs() <= 0.13, "rp={rp:?}");
        // Tracking jump (> 2.5 m): re-anchors without walking.
        assert_eq!(advance_room_step(&mut rp, [5.0, 1.2, -5.0], id, 0.016), (0.0, 0.0));
        assert_eq!((rp[0], rp[2]), (5.0, -5.0));
    }

    #[test]
    fn six_dof_room_delta_maps_to_camera_local_axes() {
        // Turn head 90 deg right (yaw = -90 deg around +Y) and lean +0.25 m East (+X in room).
        // In head's current local frame, +X room is forward (-Z local)!
        let half = (-90.0_f32).to_radians() * 0.5;
        let head_q = XrQuaternionf { x: 0.0, y: half.sin(), z: 0.0, w: half.cos() };
        let d_cam = q_rotate(q_conj(head_q), [0.25, 0.0, 0.0]);
        assert!(d_cam[0].abs() < 1e-4, "expected dx=0, got {}", d_cam[0]);
        assert!(d_cam[1].abs() < 1e-4, "expected dy=0, got {}", d_cam[1]);
        assert!((d_cam[2] + 0.25).abs() < 1e-4, "expected dz=-0.25 (forward), got {}", d_cam[2]);
    }

    #[test]
    fn in_shader_timewarp_aligns_both_eyes_to_head_q() {
        let q_y = |deg: f32| {
            let h = deg.to_radians() * 0.5;
            XrQuaternionf { x: 0.0, y: h.sin(), z: 0.0, w: h.cos() }
        };
        let q_l = q_y(0.0);
        let q_r = q_y(5.0);
        let head_q = q_y(10.0);

        let rot_l = q_to_mat3(q_norm(q_mul(q_conj(q_l), head_q)));
        let q_lr = q_norm(q_mul(q_conj(q_r), q_l));
        let ray = [0.0f32, 0.0, -1.0];
        let wr_l = [
            rot_l[0] * ray[0] + rot_l[1] * ray[1] + rot_l[2] * ray[2],
            rot_l[3] * ray[0] + rot_l[4] * ray[1] + rot_l[5] * ray[2],
            rot_l[6] * ray[0] + rot_l[7] * ray[1] + rot_l[8] * ray[2],
        ];
        // Looking 10 deg left of q_l (0 deg) samples left (-x) of Left image.
        assert!((wr_l[0] + 10.0_f32.to_radians().sin()).abs() < 1e-4);

        let wr_r = q_rotate(q_lr, wr_l);
        // Looking 10 deg left of world = 5 deg left of q_r (5 deg) samples left (-x) by 5 deg of Right image.
        assert!((wr_r[0] + 5.0_f32.to_radians().sin()).abs() < 1e-4);
    }

    #[test]
    fn pass1_reuse_mode_clamps_to_bool_range() {
        let saved = pass1_reuse_mode();
        set_pass1_reuse_mode(99);
        assert_eq!(pass1_reuse_mode(), 1);
        set_pass1_reuse_mode(0);
        assert_eq!(pass1_reuse_mode(), 0);
        set_pass1_reuse_mode(saved);
    }
}

fn dump_should_fire() -> bool {
    static CONFIG: OnceLock<Option<(std::path::PathBuf, std::time::Instant, u64)>> = OnceLock::new();
    static FIRED: AtomicBool = AtomicBool::new(false);
    if FIRED.load(Ordering::Relaxed) {
        return false;
    }
    let cfg = CONFIG.get_or_init(|| {
        let path = std::env::var_os("LARP_VR_DUMP_PPM")?;
        if path.is_empty() {
            return None;
        }
        let delay_s = std::env::var("LARP_VR_DUMP_DELAY_S")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(78);
        Some((std::path::PathBuf::from(path), std::time::Instant::now(), delay_s))
    });
    let Some((_, start, delay_s)) = cfg else {
        return false;
    };
    if start.elapsed().as_secs() < *delay_s {
        return false;
    }
    !FIRED.swap(true, Ordering::Relaxed)
}

fn create_dump_readback(
    device: &windows::Win32::Graphics::Direct3D12::ID3D12Device,
    list: &windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList,
    src: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    fmt: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
    w: u32,
    h: u32,
) -> Option<(windows::Win32::Graphics::Direct3D12::ID3D12Resource, u32, std::path::PathBuf)> {
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    let path = std::path::PathBuf::from(std::env::var_os("LARP_VR_DUMP_PPM")?);
    let row_pitch = (w * 4 + 255) & !255;
    let total_bytes = u64::from(row_pitch) * u64::from(h);
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: total_bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
        ..Default::default()
    };
    let mut rb: Option<ID3D12Resource> = None;
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut rb,
            )
            .ok()?;
    }
    let rb = rb?;
    let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(rb.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: fmt,
                    Width: w,
                    Height: h,
                    Depth: 1,
                    RowPitch: row_pitch,
                },
            },
        },
    };
    let src_loc = D3D12_TEXTURE_COPY_LOCATION {
        pResource: std::mem::ManuallyDrop::new(Some(src.clone())),
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    unsafe {
        list.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
        let _ = std::mem::ManuallyDrop::into_inner(dst_loc.pResource);
        let _ = std::mem::ManuallyDrop::into_inner(src_loc.pResource);
    }
    Some((rb, row_pitch, path))
}

fn finish_dump_readback(
    fence: &windows::Win32::Graphics::Direct3D12::ID3D12Fence,
    fval: u64,
    rb: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    row_pitch: u32,
    fmt: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
    w: u32,
    h: u32,
    path: &std::path::Path,
) {
    use windows::Win32::Graphics::Direct3D12::D3D12_RANGE;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while unsafe { fence.GetCompletedValue() } < fval && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    let mut ptr: *mut std::ffi::c_void = std::ptr::null_mut();
    let range = D3D12_RANGE {
        Begin: 0,
        End: (row_pitch as usize) * (h as usize),
    };
    if unsafe { rb.Map(0, Some(&range), Some(&mut ptr)) }.is_err() || ptr.is_null() {
        vr_log("vr: dump readback Map failed");
        return;
    }
    let is_bgra = fmt.0 == 87 || fmt.0 == 91;
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    let src_slice = unsafe {
        std::slice::from_raw_parts(ptr as *const u8, (row_pitch as usize) * (h as usize))
    };
    for y in 0..(h as usize) {
        let row = &src_slice[y * (row_pitch as usize)..y * (row_pitch as usize) + (w as usize) * 4];
        for px in row.chunks_exact(4) {
            if is_bgra {
                rgb.push(px[2]);
                rgb.push(px[1]);
                rgb.push(px[0]);
            } else {
                rgb.push(px[0]);
                rgb.push(px[1]);
                rgb.push(px[2]);
            }
        }
    }
    let empty = D3D12_RANGE { Begin: 0, End: 0 };
    unsafe { rb.Unmap(0, Some(&empty)) };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::File::create(path) {
        let header = format!("P6\n{w} {h}\n255\n");
        let _ = f.write_all(header.as_bytes());
        let _ = f.write_all(&rgb);
        vr_log(&format!("vr: dumped lossless GPU frame {w}x{h} (fmt={}) -> {}", fmt.0, path.display()));
    }
}

static WRIST_PITCH: AtomicI32 = AtomicI32::new(-15);
pub fn wrist_pitch_deg() -> i32 { WRIST_PITCH.load(Ordering::Relaxed) }
pub fn set_wrist_pitch_deg(deg: i32) { WRIST_PITCH.store(deg.clamp(-90,90), Ordering::Relaxed); }

// Take both hands and the head from the same xrLocateViews tick. Positions
// and axes are in the unrolled camera basis (+X right, +Y up, -Z ahead).
#[derive(Clone,Copy)]
pub struct GripSample {
    pub offset:[f32;3],
    pub forward:[f32;3],
    pub up:[f32;3],
}
static IK_LIVE: AtomicBool=AtomicBool::new(false);
/// As they are, and as the title draws them (`pose_lead::hand`).
static IK_POSES: Mutex<Option<(std::time::Instant,[[Option<GripSample>;2];2],XrQuaternionf)>>=Mutex::new(None);
/// A controller in the room: its place and its turn.
pub type RoomPose=([f32;3],[f32;4]);
/// Those that the ones drawn were made of.
static IK_ROOM: Mutex<[Option<RoomPose>;2]>=Mutex::new([None;2]);

fn wrist_tilt(side: usize) -> XrQuaternionf {
    let half_p = 0.5 * (wrist_pitch_deg() as f32).to_radians();
    let qp = XrQuaternionf { x: half_p.sin(), y: 0., z: 0., w: half_p.cos() };
    if side == 1 {
        // Compensate for the inward-left yaw of the right-hand weapon bone (~10 deg)
        // so both the gun barrel and red dot point straight along the controller aim axis.
        let half_y = 0.5 * (-10.0_f32).to_radians();
        let qy = XrQuaternionf { x: 0., y: half_y.sin(), z: 0., w: half_y.cos() };
        q_norm(q_mul(qy, qp))
    } else {
        qp
    }
}

/// `grips`: as they are, and as the title draws them.
fn update_grips(grips:[[Option<XrPosef>;2];2],center:[f32;3],head:XrQuaternionf,live:bool){
    let active=live && larp_arms() && !seated_arms() && !third_person_active();
    let level=q_norm(q_mul(head,q_from_z_roll(-quat_to_ypr(head).2)));
    let inv=q_conj(level);
    marks::head(center,level);
    let hands=grips.map(|grips|[0usize, 1].map(|side|{
        let pose=grips[side]?;
        let p=pose.position;
        let offset=q_rotate(inv,[p.x-center[0],p.y-center[1],p.z-center[2]]);
        let distance=offset.iter().map(|x| x*x).sum::<f32>();
        if !(0.0001..2.56).contains(&distance) {return None;}
        let tilt = wrist_tilt(side);
        let q=q_norm(q_mul(q_mul(inv,pose.orientation),tilt));
        Some(GripSample{offset:offset.map(|x| x*world_scale()),
            forward:q_rotate(q,[0.,0.,-1.]),up:q_rotate(q,[0.,1.,0.])})
    }));
    let room=grips[1].map(|g|g.map(|g|{let (p,q)=(g.position,g.orientation); ([p.x,p.y,p.z],[q.x,q.y,q.z,q.w])}));
    let mut poses=IK_POSES.lock().unwrap_or_else(|e|e.into_inner());
    *IK_ROOM.lock().unwrap_or_else(|e|e.into_inner())=room;
    *poses=active.then_some((std::time::Instant::now(),hands,level));
    drop(poses);
    IK_LIVE.store(active,Ordering::Release);
}

/// The hands as the title's camera sees them. They may be newer than the head it was placed by: the
/// turn in between is the head's, not theirs.
pub fn grip_samples()->Option<[Option<GripSample>;2]>{
    seen_by_title(0).map(|(hands,_)|hands)
}
/// As they are to be drawn, besides the controllers in the room that those were made of.
pub fn grip_samples_and_room()->Option<([Option<GripSample>;2],[Option<RoomPose>;2])>{
    seen_by_title(1)
}
fn seen_by_title(which:usize)->Option<([Option<GripSample>;2],[Option<RoomPose>;2])>{
    let (hands,level,room)={
        let poses=IK_POSES.lock().unwrap_or_else(|e|e.into_inner());
        let (when,hands,level)=(*poses)?;
        let hands=hands[which];
        if when.elapsed()>=Duration::from_millis(100) || !hands.iter().any(Option::is_some) {return None;}
        (hands,level,*IK_ROOM.lock().unwrap_or_else(|e|e.into_inner()))
    };
    let Some([x,y,z,w])=crosshair::camera_level() else {return Some((hands,room))};
    let turn=q_norm(q_mul(q_conj(XrQuaternionf{x,y,z,w}),level));
    let hands=hands.map(|hand|hand.map(|g|GripSample{offset:q_rotate(turn,g.offset),forward:q_rotate(turn,g.forward),up:q_rotate(turn,g.up)}));
    Some((hands,room))
}

pub fn grip_sample_frame()->Option<(std::time::Instant,[Option<GripSample>;2])>{
    let (when,[hands,_],_)=(*IK_POSES.lock().unwrap_or_else(|e|e.into_inner()))?;
    (when.elapsed()<Duration::from_millis(100) && hands.iter().any(Option::is_some)).then_some((when,hands))
}
