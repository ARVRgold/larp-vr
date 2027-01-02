//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). The menu takes the input
//! while open and through release of the closing press. Other held inputs
//! can delay handoff only briefly. Drawn by `larp_gpu::overlay`.

mod choice;
mod fov;
mod learn;
pub(crate) use learn::practising;
#[cfg(feature = "lab")]
pub(crate) use learn::practise_at;
pub(crate) use pointer::trigger_spent;
mod pointer;
mod start;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use larp_game::settings::{Page, Target, When};
use larp_gpu::overlay::{self, Band, Panel, Row, Span, Tone, advisor};

use crate::arm_ik::testing::{self, Tool};
use crate::modules::gameinput::mnk;
use crate::vehicle::AutoCenterMode;

use super::{Pick, QUEUED, State, file, save_choice, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// F7 switches the `first_person` option even when the menu is closed.
pub const FIRST_PERSON: u32 = 0x200;
/// Keep each host slot and the selected HID input distinct from Escape
/// until we compute navigation edges. Only the closing sources get a hold.
pub(crate) const PAD_BACK: u32 = 0x400;
pub(crate) const BACK_PADS: usize = 5;
pub(crate) const SCRIPT_BACK: u32 = PAD_BACK << BACK_PADS;
pub(crate) const VR_BACK: u32 = SCRIPT_BACK << 1;
const BACK_SOURCES: u32 = BACK | SCRIPT_BACK | VR_BACK | (((1 << BACK_PADS) - 1) * PAD_BACK);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct BackPads {
    pub held: u32,
    pub ids: [u64; BACK_PADS],
}

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);
/// Bound the wait for neutral input after closing (#1078, @oVolkra's #1118).
const SWALLOW_MAX: Duration = Duration::from_secs(2);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 3;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

const PICTURE_PAGE: usize = 0;
const HDR_FX_PAGE: usize = 1;
const UNTESTED_PAGE: usize = 2;
const CONTROLS_PAGE: usize = 3;
const VR_PAGE: usize = 4;
const VR_ADV_PAGE: usize = 5;
/// The headset's own pages: the first one shown there, and what every button does.
const START_PAGE: usize = 6;
const LEARN_PAGE: usize = 7;
const PAGE_COUNT: usize = 8;
const PAGE_NAMES: [&str; PAGE_COUNT] = ["Picture", "HDR & FX", "Untested", "Controls", "VR", "VR Adv", "Start", "Learn"];

/// The pages in the order of their tabs.
fn tabs() -> &'static [usize] {
    if larp_gpu::vr::active() {
        &[START_PAGE, LEARN_PAGE, VR_PAGE, VR_ADV_PAGE, PICTURE_PAGE, HDR_FX_PAGE, CONTROLS_PAGE, UNTESTED_PAGE]
    } else {
        &[PICTURE_PAGE, HDR_FX_PAGE, UNTESTED_PAGE, CONTROLS_PAGE, VR_PAGE, VR_ADV_PAGE]
    }
}

/// The page `step` tabs further (from the last to the first).
fn turn_page(s: &mut State, step: isize) {
    let tabs = tabs();
    let at = tabs.iter().position(|&page| page == s.menu.page).unwrap_or(0) as isize;
    s.menu.page = tabs[(at + step).rem_euclid(tabs.len() as isize) as usize];
}

const DAMPING_STEPS: &[u32] = &[0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180, 190, 200];
const HAND_STEERING_STEPS: &[u32] = &[0, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 175, 200];
/// After the whole view of the headset.
const VR_VFOV_CLAMP_STEPS: &[u32] = &[110, 105, 100, 95, 90, 85, 80, 75, 70, 65, 0];
const VR_SCALE_STEPS: &[f32] = &[0.50, 0.75, 0.85, 1.00, 1.15, 1.25, 1.50, 2.00];
const VR_SHARP_STEPS: &[f32] = &[0.0, 0.2, 0.4, 0.6, 0.8, 1.0];
const VR_FADE_STEPS: &[f32] = &[0.0, 1.5, 3.0, 5.0, 8.0];
const VR_MENU_SCREEN_STEPS: &[u32] = &[30, 35, 40, 45, 50, 55, 60, 70, 80, 90, 100, 0];
const VR_SCOPE_PITCH_STEPS: &[f32] = &[
    -6.0, -5.5, -5.0, -4.5, -4.0, -3.5, -3.0, -2.5, -2.0, -1.5, -1.0, -0.5,
    0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5, 5.0, 5.5, 6.0,
];
const VR_HUD_STEPS: &[f32] = &[0.30, 0.35, 0.40, 0.45, 0.50, 0.56, 0.62, 0.68, 0.75, 0.82, 0.90, 1.00];
const VR_FOV_DLSS_STEPS: &[u32] = &[100, 75, 65, 55, 45, 35, 25];

/// VR-tuned adaptation of the PS5 Pro quality preset (from larp-more-better).
/// Boots on Series X and raises crisp textures, surface detail, water, hair, and raster
/// shadows while skipping heavy VR GPU killers (Ray Reconstruction, ultra BVH, RT dynamic/LOD
/// shadows, unclamped full-res volumetrics, and tree tessellation) and turning motion blur off.
const PS5_PRO_VR_PRESET: &[(&str, &str)] = &[
    ("motion_blur", "off"),
    ("async_compute_enabled", "off"),
    ("tree_tessellation_enabled", "off"),
    ("texture_quality", "high"),
    ("ped_max_texture_quality", "high"),
    ("ped_prop_max_texture_quality", "high"),
    ("vehicle_max_texture_quality", "ultra"),
    ("vehicle_hd_count", "2"),
    ("weapon_max_texture_quality", "high"),
    ("decoration_resolution_shift", "0"),
    ("texture_streaming_quality", "medium"),
    ("timecycle_quality", "medium"),
    ("lighting_quality", "high"),
    ("particle_quality", "high"),
    ("subsurface_scatter_quality", "high"),
    ("tessellation", "high"),
    ("decal_quality", "high"),
    ("deepsurface_quality", "high"),
    ("pom_quality", "high"),
    ("damage_models_enabled", "on"),
    ("fur_display_quality", "high"),
    ("hair_gpu_memory_budget", "high"),
    ("hair_simulation_quality", "high"),
    ("map_msaa", "on"),
    ("water_quality", "high"),
    ("water_lighting_quality", "high"),
    ("water_simulation_quality", "high"),
    ("water_surface_wave_sim_quality", "high"),
    ("volumetrics_quality", "medium"),
    ("volumetrics_lighting_quality", "medium"),
    ("rt_directional_shadows", "low"),
    ("directional_shadow_quality", "medium"),
    ("local_shadow_quality", "medium"),
    ("shadow_soft_shadows", "medium"),
    ("shadow_alpha_shadow_quality", "medium"),
    ("shadow_alpha_tinted_shadows", "off"),
    ("shadow_grass_shadows", "medium"),
    ("shadow_long_shadows", "off"),
    ("shadow_particle_shadows", "off"),
    ("directional_screen_space_shadow_quality", "0"),
];

/// Only for the next start: in the game that runs these on top of another console's own ones leave
/// ghosts in the picture, and changed quickly after one another they stop it.
fn apply_ps5_pro_vr_preset(s: &mut State, enable: bool) {
    for &(key, val) in PS5_PRO_VR_PRESET {
        let Some(o) = s.opts.iter().position(|opt| opt.def.key == key) else {
            continue;
        };
        let set = s.opts[o].def.choices.iter().position(|c| c.text.eq_ignore_ascii_case(val));
        if enable {
            change_at(s, o, set, true);
        } else if s.opts[o].wanted == set {
            // What was changed by hand since then stays.
            change_at(s, o, None, true);
        }
    }
}

fn nearest_u32(steps: &[u32], val: u32) -> usize {
    steps.iter().enumerate().min_by_key(|(_, a)| a.abs_diff(val)).map_or(0, |(i, _)| i)
}

fn nearest_f32(steps: &[f32], val: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - val).abs().total_cmp(&(*b - val).abs()))
        .map_or(0, |(i, _)| i)
}

// Runtime IDs and values in the same display order as the VR launcher.
const VR_FG_BACKENDS: &[u32] = &[1, 0]; // OFA, DLSS
const VR_OFA_RESOLUTIONS: &[u32] = &[25, 50];
const VR_ALTERNATE_OUTPUTS: &[(&str, u32, bool)] = &[
    ("Hybrid 2x", 1, true), ("Hybrid 4x", 2, true),
    ("DLSS FG 2x", 1, false), ("DLSS FG 4x", 2, false),
];
// Alternate AER has its own saved mode. The optional nonlinear entry is
// still a launcher flag on mode 5, appended after the standard projections.
const ALTERNATE_AER_INDEX: usize = 8;
const NONLINEAR_INDEX: usize = ALTERNATE_AER_INDEX + 1;
pub(super) const DUAL_PASS_MODE: u32 = 10;
const NATIVE_OUTPUTS: [&str; 7] = ["Native 1x", "Hybrid 2x", "Hybrid 3x", "Hybrid 4x", "DLSS FG 2x", "DLSS FG 3x", "DLSS FG 4x"];

// The native mode has a stable runtime ID even when Nonlinear is hidden.
fn dual_pass_index(nonlinear: bool) -> usize {
    NONLINEAR_INDEX + usize::from(nonlinear)
}

fn stereo_choices(nonlinear: bool, dual_pass: bool) -> Vec<String> {
    let mut modes = vec![
        "Parallel (Depth 3D)".into(),
        "Converged (Depth 3D)".into(),
        "AER + Reconstruction".into(),
        "Synced Stereo (Non-AER)".into(),
        "Mono (2D VR)".into(),
        "AER + Reconstruction + FrameGen".into(),
        "Kestrel Hybrid".into(),
        "Kestrel Hybrid + DLSS FG".into(),
        "Alternate AER (OFXR)".into(),
    ];
    if nonlinear {
        modes.push("Nonlinear AFW + DLSS FG (Restart)".into());
    }
    if dual_pass {
        modes.push("Native Stereo (Dual Pass)".into());
    }
    if darner_native_available() {
        modes.push("Darner Native (Alt. AER, Restart)".into());
    }
    modes
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VrRow {
    FirstPerson,
    DisplayMode,
    ConsoleProfile,
    Resolution,
    AutoResScale,
    StereoMode,
    StereoModeAdv,
    ReconstructionFramework,
    AlternateOutput,
    NativeOutput,
    AerCabinSr,
    AerMotionRecovery,
    NonlinearOuter,
    NonlinearGrid,
    NonlinearGaze,
    OfxrMode,
    HairSync,
    AdaptiveLod,
    NativeDeferLists,
    SharedMotion,
    WaterDepth,
    ExactFrames,
    CleanEdges,
    AdaptiveCrowd,
    PacingTrace,
    LateTick,
    FreePairs,
    HudFollow,
    CameraPrediction,
    HeadLead,
    LateWarp,
    LateHands,
    HandBackground,
    HandLead,
    ViewTilt,
    AfwNear,
    AfwNearVeh,
    HybridFill,
    HybridReflect,
    HybridDebug,
    TrackedHands,
    WristPitch,
    FgBackend,
    FgHalfLock,
    OfaResolution,
    FoveatedDlss,
    CheekyPeriphDlaa,
    DlssNr,
    DlssNrStyle,
    Vrs,
    RayTracing,
    RtPerEye,
    AsymAer,
    RtHistoryFix,
    RtReflHistory,
    TimeOfDay,
    PerfOverlay,
    Fov,
    MenuScreen,
    MenuInWorld,
    CutsceneView,
    MotionControls,
    AimEye,
    AimHud3d,
    VehicleHeadAim,
    HandMarkers,
    ButtonLayout,
    HandSteering,
    HandThrottle,
    HandPaddle,
    HandFlying,
    FlightHands,
    PhoneHand,
    DpadMod,
    WeaponCalibration,
    WeaponSeat,
    VirtualStock,
    TwoHandGrab,
    LeftHandAims,
    ManualReload,
    RevolverReload,
    WeaponRecoil,
    RifleScope,
    ScopeUpright,
    ScopeZoom,
    ScopeDamping,
    Scope3d,
    ScopeStab,
    ScopePitch,
    ScopeDof,
    ScopeDetail,
    WeaponDamping,
    ReloadArrows,
    ShotgunPump,
    RifleBolt,
    WeaponSync,
    WeaponFingers,
    HandFingers,
    PistolSpin,
    BarrelShots,
    AimDot,
    BodyModel,
    BodyTurn,
    SnapTurn,
    Tunnel,
    HeldSize,
    PistolSize,
    PhoneControls,
    PhoneSize,
    PhoneTouch,
    Holsters,
    DrawAnywhere,
    HandGrab,
    HandGoods,
    HandMarks,
    HandDoors,
    HandPeople,
    HandFists,
    HandBlades,
    HandThrows,
    HandFishing,
    KnifeGrip,
    GunThreat,
    PeopleStagger,
    /// Something to test with.
    Test(Tool),
    HandClimb,
    HandSwim,
    HandChute,
    HandGestures,
    HandFood,
    CarMirrors,
    LaserMenu,
    WheelLaser,
    VehicleForward,
    VehicleHands,
    StickDrives,
    BikeLean,
    PlaneLean,
    VehicleLean,
    WeaponForward,
    WeaponUp,
    WeaponRight,
    WeaponPitch,
    WeaponYaw,
    WeaponRoll,
    SupportForward,
    SupportUp,
    SupportRight,
    SupportPitch,
    SupportYaw,
    SupportRoll,
    WeaponReset,
    WeaponSave,
    Recenter,
    WorldScale,
    HudScale,
    Sharpening,
    EdgeFade,
    ThrottleMirror,
    NoNudity,
}

const VR_ROWS: &[VrRow] = &[
    VrRow::FirstPerson,
    VrRow::DisplayMode,
    VrRow::Resolution,
    VrRow::AutoResScale,
    VrRow::StereoMode,
    VrRow::ReconstructionFramework,
    VrRow::AlternateOutput,
    VrRow::AsymAer,
    VrRow::NativeOutput,
    VrRow::NonlinearOuter,
    VrRow::NonlinearGrid,
    VrRow::NonlinearGaze,
    VrRow::OfxrMode,
    VrRow::FgBackend,
    VrRow::FgHalfLock,
    VrRow::OfaResolution,
    VrRow::AerCabinSr,
    VrRow::AerMotionRecovery,
    VrRow::Fov,
    VrRow::Sharpening,
    VrRow::TrackedHands,
    VrRow::WristPitch,
    VrRow::MotionControls,
    VrRow::AimEye,
    VrRow::AimHud3d,
    VrRow::VehicleHeadAim,
    VrRow::ButtonLayout,
    VrRow::HandSteering,
    VrRow::HandThrottle,
    VrRow::HandPaddle,
    VrRow::HandFlying,
    VrRow::FlightHands,
    VrRow::PhoneHand,
    VrRow::HandMarkers,
    VrRow::DpadMod,
    VrRow::WeaponSeat,
    VrRow::WeaponCalibration,
    VrRow::TwoHandGrab,
    VrRow::LeftHandAims,
    VrRow::ManualReload,
    VrRow::RevolverReload,
    VrRow::WeaponRecoil,
    VrRow::RifleScope,
    VrRow::ScopeUpright,
    VrRow::ScopeZoom,
    VrRow::ScopeDamping,
    VrRow::Scope3d,
    VrRow::ScopeStab,
    VrRow::ScopePitch,
    VrRow::ScopeDof,
    VrRow::ScopeDetail,
    VrRow::WeaponDamping,
    VrRow::ReloadArrows,
    VrRow::ShotgunPump,
    VrRow::RifleBolt,
    VrRow::WeaponSync,
    VrRow::WeaponFingers,
    VrRow::HandFingers,
    VrRow::PistolSpin,
    VrRow::BarrelShots,
    VrRow::AimDot,
    VrRow::BodyModel,
    VrRow::BodyTurn,
    VrRow::HeldSize,
    VrRow::PistolSize,
    VrRow::PhoneControls,
    VrRow::PhoneSize,
    VrRow::PhoneTouch,
    VrRow::Holsters,
    VrRow::DrawAnywhere,
    VrRow::HandGrab,
    VrRow::HandGoods,
    VrRow::HandMarks,
    VrRow::HandDoors,
    VrRow::HandPeople,
    VrRow::HandFists,
    VrRow::HandBlades,
    VrRow::HandThrows,
    VrRow::HandFishing,
    VrRow::KnifeGrip,
    VrRow::GunThreat,
    VrRow::PeopleStagger,
    VrRow::HandClimb,
    VrRow::HandSwim,
    VrRow::HandChute,
    VrRow::HandGestures,
    VrRow::HandFood,
    VrRow::CarMirrors,
    VrRow::LaserMenu,
    VrRow::WheelLaser,
    VrRow::VehicleForward,
    VrRow::VehicleHands,
    VrRow::StickDrives,
    VrRow::BikeLean,
    VrRow::PlaneLean,
    VrRow::VehicleLean,
    VrRow::VirtualStock,
    VrRow::Recenter,
    VrRow::AfwNear,
    VrRow::AfwNearVeh,
    VrRow::HybridReflect,
    VrRow::HybridDebug,
    VrRow::FoveatedDlss,
    VrRow::CheekyPeriphDlaa,
    VrRow::DlssNr,
    VrRow::DlssNrStyle,
    VrRow::WorldScale,
    VrRow::SnapTurn,
    VrRow::Tunnel,
    VrRow::HudScale,
    VrRow::MenuScreen,
    VrRow::MenuInWorld,
    VrRow::CutsceneView,
    VrRow::NoNudity,
];

const VR_ADV_ROWS: &[VrRow] = &[
    VrRow::StereoModeAdv,
    VrRow::Vrs,
    VrRow::HairSync,
    VrRow::AdaptiveLod,
    VrRow::NativeDeferLists,
    VrRow::SharedMotion,
    VrRow::WaterDepth,
    VrRow::AdaptiveCrowd,
    VrRow::RayTracing,
    VrRow::RtPerEye,
    VrRow::ConsoleProfile,
    VrRow::PerfOverlay,
    VrRow::TimeOfDay,
    VrRow::HudFollow,
    VrRow::CameraPrediction,
    VrRow::HeadLead,
    VrRow::LateWarp,
    VrRow::LateHands,
    VrRow::HandBackground,
    VrRow::HandLead,
    VrRow::ExactFrames,
    VrRow::CleanEdges,
    VrRow::ViewTilt,
    VrRow::RtHistoryFix,
    VrRow::RtReflHistory,
    VrRow::HybridFill,
    VrRow::EdgeFade,
    VrRow::ThrottleMirror,
    VrRow::PacingTrace,
    VrRow::LateTick,
    VrRow::FreePairs,
    VrRow::Test(Tool::Pistol),
    VrRow::Test(Tool::Revolver),
    VrRow::Test(Tool::Smg),
    VrRow::Test(Tool::Rifle),
    VrRow::Test(Tool::Shotgun),
    VrRow::Test(Tool::Sniper),
    VrRow::Test(Tool::MachineGun),
    VrRow::Test(Tool::Launcher),
    VrRow::Test(Tool::Thrown),
    VrRow::Test(Tool::Blade),
    VrRow::Test(Tool::Glasses),
    VrRow::Test(Tool::Rod),
    VrRow::Test(Tool::Ammo),
    VrRow::Test(Tool::Money),
    VrRow::Test(Tool::Car),
    VrRow::Test(Tool::Motorcycle),
    VrRow::Test(Tool::Boat),
    VrRow::Test(Tool::Plane),
    VrRow::Test(Tool::Helicopter),
    VrRow::Test(Tool::Travel),
    VrRow::Test(Tool::Unhurt),
    VrRow::Test(Tool::Police),
    VrRow::Test(Tool::Fireworks),
];

/// The Weapon Calibration submenu, opened from its row on the VR page.
const WEAPON_ROWS: &[VrRow] = &[
    VrRow::WeaponForward,
    VrRow::WeaponUp,
    VrRow::WeaponRight,
    VrRow::WeaponPitch,
    VrRow::WeaponYaw,
    VrRow::WeaponRoll,
    VrRow::SupportForward,
    VrRow::SupportUp,
    VrRow::SupportRight,
    VrRow::SupportPitch,
    VrRow::SupportYaw,
    VrRow::SupportRoll,
    VrRow::WeaponReset,
    VrRow::WeaponSave,
];

/// The rows of the submenu that show at once: few, so the weapon stays in sight.
const WEAPON_VISIBLE: usize = 8;

/// At the foot while a value is being chosen.
const EDIT_HINTS: &str = "Left/Right change it at once   A/Enter or B/Esc done";

const NO_WEAPON: &str = "Hold a weapon in your right hand first.";

/// The calibration field a submenu row edits: millimetres for the first three, then degrees,
/// up to `vr::WEAPON_CALIB_LIMITS[field]` either way.
fn weapon_field(r: VrRow) -> Option<usize> {
    Some(match r {
        VrRow::WeaponForward => 0,
        VrRow::WeaponUp => 1,
        VrRow::WeaponRight => 2,
        VrRow::WeaponPitch => 3,
        VrRow::WeaponYaw => 4,
        VrRow::WeaponRoll => 5,
        VrRow::SupportForward => 6,
        VrRow::SupportUp => 7,
        VrRow::SupportRight => 8,
        VrRow::SupportPitch => 9,
        VrRow::SupportYaw => 10,
        VrRow::SupportRoll => 11,
        _ => return None,
    })
}

fn weapon_choices(field: usize) -> Vec<String> {
    let lim = larp_gpu::vr::WEAPON_CALIB_LIMITS[field];
    let unit = if field % 6 < 3 { "mm" } else { "deg" };
    (-lim..=lim).map(|v| if v == 0 { format!("0 {unit}") } else { format!("{v:+} {unit}") }).collect()
}

/// The rows of a VR page as the menu shows them now, the open submenu's in their place.
fn vr_rows_shown(s: &State, page: usize) -> Vec<VrRow> {
    if page == VR_PAGE && s.menu.weapon_menu.is_some() { WEAPON_ROWS.to_vec() } else { vr_rows_for(page) }
}

fn open_weapon_menu(s: &mut State) {
    s.menu.weapon_menu = Some((s.menu.cursor[VR_PAGE], s.menu.top[VR_PAGE]));
    s.menu.cursor[VR_PAGE] = 0;
    s.menu.top[VR_PAGE] = 0;
    s.menu.weapon_from_start = false;
}

/// Leaves the submenu, back on the VR page's row that opened it.
fn leave_weapon_menu(s: &mut State) {
    if let Some((cursor, top)) = s.menu.weapon_menu.take() {
        overlay::hide_in_view();
        s.menu.cursor[VR_PAGE] = cursor;
        s.menu.top[VR_PAGE] = top;
    }
}

/// Writes what was calibrated to its file. Only what went wrong is said.
fn keep_weapons(s: &mut State) {
    if !larp_gpu::vr::weapon_calib_unsaved() {
        return;
    }
    match larp_gpu::vr::save_weapon_calib() {
        Ok((_, 0)) => {}
        Ok((_, lost)) => s.menu.note = Some(format!("{lost} weapons not identified: kept until you quit.")),
        Err(e) => s.menu.note = Some(format!("Could not save weapon_calibration.ini ({e}).")),
    }
}

fn fg_option_selected() -> bool {
    larp_gpu::vr::afw_fg_selected()
        || (!larp_gpu::vr::stereo_aer() && larp_gpu::vr::ofxr_allow_dlssfg())
}

fn vr_rows_for(page: usize) -> Vec<VrRow> {
    let mode = larp_gpu::vr::stereo_mode();
    let reconstruction = matches!(mode, 2 | 5);
    let osr = reconstruction && larp_gpu::vr::osr_selected();
    let pd_afw = reconstruction && !osr;
    let hybrid = larp_gpu::vr::hybrid_selected();
    let native = mode == DUAL_PASS_MODE;
    let alternate = mode == ALTERNATE_AER_INDEX as u32;
    if page == VR_ADV_PAGE {
        return VR_ADV_ROWS
            .iter()
            .copied()
            .filter(|row| match row {
                VrRow::HybridFill => pd_afw && !hybrid,
                VrRow::NativeDeferLists | VrRow::SharedMotion | VrRow::WaterDepth => native,
                VrRow::CameraPrediction => pd_afw,
                VrRow::HeadLead | VrRow::LateWarp | VrRow::LateHands | VrRow::HandBackground | VrRow::HandLead | VrRow::ViewTilt => native,
                VrRow::ExactFrames => native && larp_gpu::vr::native_rate() > 1 && !larp_gpu::vr::native_dlss(),
                VrRow::CleanEdges => native && larp_gpu::vr::native_rate() > 1 && !larp_gpu::vr::native_dlss() && larp_gpu::vr::exact_frames() != 0,
                VrRow::RtPerEye => !native && larp_gpu::xr::supported_mode(),
                VrRow::AsymAer => larp_gpu::vr::stereo_mode() == 8,
                VrRow::Test(_) => larp_gpu::vr::test_tools() != 0,
                VrRow::LateTick | VrRow::FreePairs => native,
                VrRow::RtHistoryFix | VrRow::RtReflHistory => {
                    !native && (!larp_gpu::xr::supported_mode() || !larp_gpu::vr::rt_per_eye())
                }
                _ => true,
            })
            .collect();
    }
    let aer = larp_gpu::vr::stereo_aer();
    let fg_on = fg_option_selected();
    let backend = larp_gpu::vr::framegen::backend();
    VR_ROWS
        .iter()
        .copied()
        .filter(|row| match row {
            VrRow::ReconstructionFramework | VrRow::AimHud3d => reconstruction,
            VrRow::AlternateOutput => alternate,
            VrRow::NativeOutput | VrRow::RifleScope | VrRow::ScopeUpright | VrRow::ScopeZoom | VrRow::ScopeDamping => native,
            VrRow::AsymAer => mode == 8,
            VrRow::AimEye => !larp_gpu::vr::own_scopes(),
            VrRow::VehicleHeadAim => vr_gamepad(),
            VrRow::AerCabinSr => reconstruction,
            VrRow::AerMotionRecovery => reconstruction || alternate,
            VrRow::OfxrMode => !aer && !native,
            VrRow::NonlinearOuter | VrRow::NonlinearGrid | VrRow::NonlinearGaze => mode == 5 && launcher_nonlinear_flag(),
            VrRow::FgBackend => mode == 5,
            VrRow::FgHalfLock => fg_on && !native,
            VrRow::OfaResolution => (alternate && larp_gpu::vr::framegen::alternate_hybrid()) || (native && larp_gpu::vr::native_rate() > 1 && !larp_gpu::vr::native_dlss() && larp_gpu::vr::exact_frames() == 0)
                || (mode == 5 && backend == 1),
            VrRow::AfwNear | VrRow::AfwNearVeh => pd_afw || hybrid,
            VrRow::HybridReflect => pd_afw || hybrid,
            VrRow::HybridDebug => hybrid,
            _ => true,
        })
        .collect()
}

fn resolution_opt(s: &State) -> Option<usize> {
    s.opts.iter().position(|o| o.def.key == "resolution")
}

/// Indices into `resolution`'s `choices` that are VR resolutions:
/// OpenXR Auto (first), 1.08:1 HMD-matched presets and 4:3 presets.
fn vr_resolution_indices(s: &State) -> Vec<usize> {
    let Some(o) = resolution_opt(s) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(auto_i) = s.opts[o].def.choices.iter().position(|c| c.text == "auto") {
        out.push(auto_i);
    }
    for (i, c) in s.opts[o].def.choices.iter().enumerate() {
        if c.text == "auto" {
            continue;
        }
        let Some((ws, hs)) = c.text.split_once('x') else { continue };
        let (Ok(w), Ok(h)) = (ws.parse::<u64>(), hs.parse::<u64>()) else { continue };
        if h == 0 {
            continue;
        }
        let ratio_x100 = (w * 100) / h;
        let is_hmd_108 = (106..=110).contains(&ratio_x100);
        let is_4_3 = w * 3 == h * 4;
        if is_hmd_108 || is_4_3 {
            out.push(i);
        }
    }
    out
}

fn vr_choices(s: &State, r: VrRow) -> Vec<String> {
    match r {
        VrRow::FirstPerson if larp_gpu::vr::vivr::launched() =>
            vec!["Third Person".into(), "First Person".into(), "VIVR First Person".into()],
        VrRow::FirstPerson => vec!["Third Person".into(), "First Person".into()],
        VrRow::DisplayMode => vec![
            "VR (Head Tracked)".into(),
            "3D Screen (Small)".into(),
            "3D Screen (Medium)".into(),
            "3D Screen (Large)".into(),
            "3D Screen (IMAX)".into(),
        ],
        VrRow::ConsoleProfile => {
            let runs = larp_gpu::vr::console_started() as usize;
            let all = [["Xbox Series X", "Xbox Series X (Restart)"], ["Xbox Series S", "Xbox Series S (Restart)"], ["PS5 Pro (VR-Tuned)", "PS5 Pro (VR-Tuned, Restart)"]];
            all.iter().enumerate().map(|(i, name)| name[usize::from(i != runs)].into()).collect()
        }
        VrRow::Resolution => {
            if let Some(o) = resolution_opt(s) {
                vr_resolution_indices(s)
                    .into_iter()
                    .map(|i| match s.opts[o].def.choices[i].text {
                        "auto" => "Auto (OpenXR)".to_owned(),
                        text => text.to_owned(),
                    })
                    .collect()
            } else {
                vec!["2688x2496".into()]
            }
        }
        VrRow::AutoResScale => (1..=100).map(|n| format!("{n}%")).collect(),
        VrRow::StereoMode => {
            let mut m = vec![
                "Alternate AER (OFXR)".into(),
                "Mono (2D VR)".into(),
            ];
            if larp_gpu::vr::dual_pass_available() {
                m.push("Native Stereo (Dual Pass)".into());
            }
            if darner_native_available() {
                m.push("Darner Native (Alt. AER, Restart)".into());
            }
            if is_legacy_stereo() {
                m.push("Advanced (see VR Adv)".into());
            }
            m
        }
        VrRow::StereoModeAdv => {
            let mut m = vec![
                "None (Use main VR mode)".into(),
                "Parallel (Depth 3D)".into(),
                "Converged (Depth 3D)".into(),
                "AER + Reconstruction".into(),
                "Synced Stereo (Non-AER)".into(),
                "AER + Reconstruction + FrameGen".into(),
                "Kestrel Hybrid".into(),
                "Kestrel Hybrid + DLSS FG".into(),
            ];
            if nonlinear_available() {
                m.push("Nonlinear AFW + DLSS FG (Restart)".into());
            }
            m
        }
        VrRow::NativeOutput => NATIVE_OUTPUTS.iter().map(|&name| name.into()).collect(),
        VrRow::NonlinearOuter => vec![
            "Mild (3/4 Outer)".into(),
            "Strong (1/2 Outer)".into(),
            "Extreme (1/4, Exp.)".into(),
        ],
        VrRow::NonlinearGrid => vec![
            "Columns (X Only)".into(),
            "2D Grid (9-Tile)".into(),
        ],
        VrRow::NonlinearGaze => vec![
            "Off (Centered)".into(),
            "On (Eye-Tracked)".into(),
        ],
        VrRow::ReconstructionFramework => vec!["AFW".into(), "OSR".into()],
        VrRow::AlternateOutput => VR_ALTERNATE_OUTPUTS.iter().map(|&(label, _, _)| label.into()).collect(),
        VrRow::OfxrMode => vec![
            "Auto (DLSS-FG)".into(),
            "DLSS-FG (Optical Flow)".into(),
            "DLSS-FG (Game MVs)".into(),
            "Depth ASW (No DLSS-FG)".into(),
            "ATW Only (No FG / ASW)".into(),
        ],
        VrRow::HairSync | VrRow::NativeDeferLists => vec!["Off".into(), "On".into()],
        VrRow::SharedMotion => vec!["Each Eye Its Own".into(), "Spray Alike".into(), "Spray and Wind Alike".into()],
        VrRow::WaterDepth => vec!["Flat".into(), "True Depth".into()],
        VrRow::ExactFrames => vec!["Searched For".into(), "By the Game's Motion".into(), "Ahead, Less Delay".into()],
        VrRow::CleanEdges => vec!["Before".into(), "Clean".into(), "Clean, Both Eyes".into()],
        VrRow::AdaptiveLod => vec!["Off".into(), "Grass and clutter".into(), "Grass, clutter + distance".into()],
        VrRow::AdaptiveCrowd => vec!["Off".into(), "Down to 70%".into(), "Down to 50%".into(), "Down to 30%".into()],
        VrRow::PacingTrace | VrRow::LateTick | VrRow::FreePairs => vec!["Off".into(), "On".into()],
        VrRow::HudFollow => vec!["Head (default)".into(), "Lazy".into(), "Room".into()],
        VrRow::AfwNear => ["Off", "0.50 m", "0.75 m", "1.00 m", "1.25 m", "1.50 m"].map(String::from).to_vec(),
        VrRow::AfwNearVeh => vec!["Off".into(), "On (1.35 m)".into()],
        VrRow::HybridReflect => vec!["Off".into(), "On".into(), "Debug (Magenta = Fixed, Cyan = Missed)".into()],
        VrRow::HybridDebug => vec!["Off".into(), "No reconstruction (flat)".into(), "Color paths".into()],
        VrRow::CameraPrediction | VrRow::HybridFill | VrRow::LateWarp | VrRow::LateHands | VrRow::HandBackground | VrRow::HandLead | VrRow::ViewTilt => vec!["Off".into(), "On".into()],
        VrRow::HeadLead => vec!["Off".into(), "Half".into(), "Full".into()],
        VrRow::WristPitch => (-18..=18).map(|i| match i {
            0 => "Auto (0 deg)".into(), _ => format!("{:+} deg", i*5)
        }).collect(),
        VrRow::TrackedHands => vec!["Off".into(), if larp_gpu::vr::larp_arms() && !crate::firstperson::on() {
            "Paused (third person)".into()
        } else { "On (first person)".into() }, if larp_gpu::vr::vivr::launched() { "VIVR".into() } else { "External mod (body mod arms)".into() }],
        VrRow::FgBackend => vec!["OFA".into(), "DLSS FrameGen".into()],
        VrRow::OfaResolution => VR_OFA_RESOLUTIONS.iter().map(|n| format!("{n}%")).collect(),
        VrRow::FgHalfLock => {
            // Live from the headset: Quest 3 runs 72/80/90/96/100/120/144 Hz.
            let at = |div: f32| match larp_gpu::vr::display_hz() {
                Some(hz) => format!("{:.0} fps @ {:.0} Hz", hz / div, hz),
                None => "headset-synced".to_owned(),
            };
            let mut options = vec![
                format!("2x ({})", at(2.0)),
                format!("3x ({})", at(3.0)),
            ];
            if larp_gpu::vr::stereo_mode() == 5 && larp_gpu::vr::framegen::backend() != 0 {
                options.push(format!("4x ({})", at(4.0)));
            }
            options
        }
        VrRow::FoveatedDlss => vec![
            "Off (100% Full)".into(),
            "Quality (75% Center)".into(),
            "Balanced (65% Center)".into(),
            "Performance (55% Center)".into(),
            "Aggressive (45% Center)".into(),
            "Ultra (35% - Eye-Tracked)".into(),
            "Extreme (25% - Eye-Tracked)".into(),
        ],
        VrRow::CheekyPeriphDlaa => vec![
            "Off (Karis AA)".into(),
            "On (Extra VRAM)".into(),
        ],
        VrRow::DlssNr => vec![
            "Off".into(),
            "Subtle (0.5x - Foveated)".into(),
            "Balanced (1.0x - Foveated)".into(),
            "Strong (1.5x - Foveated)".into(),
        ],
        VrRow::DlssNrStyle => vec![
            "Style A (Standard)".into(),
            "Style B (Natural)".into(),
            "Style C (Cinematic)".into(),
        ],
        VrRow::Vrs => vec![
            "Off (1x1 Native)".into(),
            "Quality (Eye-Tracked 2x2)".into(),
            "Balanced (Eye-Tracked 2x2)".into(),
            "Performance (Tight + 4x4 Edge)".into(),
        ],
        VrRow::RayTracing => vec![
            "Full (Console Default)".into(),
            "VR Clean (RT GI + Refl, Raster Shadows)".into(),
            "GI Only (No Refl / RT Shadows)".into(),
            "Off (All RT Disabled)".into(),
        ],
        VrRow::AerCabinSr | VrRow::AerMotionRecovery | VrRow::RtPerEye | VrRow::AsymAer => vec!["Off".into(), "On".into()],
        VrRow::RtHistoryFix => vec![
            "Off (Game Default)".into(),
            "Reflections Only (Keep GI History)".into(),
            "Reflections + GI (Grainy Shadows)".into(),
        ],
        VrRow::RtReflHistory => larp_gpu::vr::RT_REFL_HISTORY_STEPS
            .iter()
            .map(|&n| match n {
                0 => "Game Default".to_string(),
                1 => "1 Frame (No Accumulation)".to_string(),
                n => format!("{n} Frames"),
            })
            .collect(),
        VrRow::TimeOfDay => vec!["Auto".into(), "Morning (7:00)".into(), "Afternoon (14:00)".into(), "Evening (18:30)".into(), "Night (22:30)".into()],
        VrRow::PerfOverlay => vec!["Off".into(), "Small (One Line)".into(), "Medium (All Details)".into()],
        VrRow::MenuInWorld => vec!["Flat Screen".into(), "In the World".into()],
        VrRow::MenuScreen => VR_MENU_SCREEN_STEPS
            .iter()
            .map(|&d| match d {
                0 => "Follow Game FOV (old)".to_string(),
                55 => "55 deg (Default)".to_string(),
                d => format!("{d} deg"),
            })
            .collect(),
        VrRow::Scope3d => vec!["As Without It".into(), "Flat".into(), "Full Depth".into()],
        VrRow::ScopeStab => vec!["Head, Slower".into(), "Head, Calm".into(), "Right Stick Only".into(), "Off".into()],
        VrRow::ScopePitch => VR_SCOPE_PITCH_STEPS
            .iter()
            .map(|&d| {
                if d.abs() < 0.05 {
                    "0.0 deg (Default)".to_string()
                } else {
                    format!("{d:+.1} deg")
                }
            })
            .collect(),
        VrRow::ScopeDof => vec!["Off".into(), "Subtle".into(), "High".into()],
        VrRow::ScopeDetail => vec!["Off".into(), "Balanced".into(), "High".into()],
        VrRow::Fov => std::iter::once("Whole View".into()).chain(VR_VFOV_CLAMP_STEPS.iter().map(|&d| if d == 0 { "Game Default".into() } else { format!("{d} deg") })).collect(),
        VrRow::MotionControls => vec!["Off".into(), "On".into()],
        VrRow::VehicleHeadAim | VrRow::AimHud3d => vec!["Off".into(), "On".into()],
        VrRow::AimEye => vec!["Off (Both Eyes)".into(), "Right Eye".into(), "Left Eye".into()],
        VrRow::Holsters => vec!["Off".into(), "Last Weapon".into(), "Each Its Own".into()],
        VrRow::DrawAnywhere => vec!["Only at Its Place".into(), "Anywhere".into()],
        VrRow::VehicleHands => vec!["On the Wheel".into(), "Yours".into()],
        VrRow::HandMarkers | VrRow::LaserMenu | VrRow::WheelLaser | VrRow::VehicleForward | VrRow::StickDrives | VrRow::BikeLean | VrRow::HandGrab | VrRow::HandGoods | VrRow::HandMarks | VrRow::HandDoors | VrRow::HandClimb | VrRow::HandSwim | VrRow::HandGestures | VrRow::PhoneTouch | VrRow::HandFood | VrRow::HandThrottle | VrRow::HandPaddle => vec!["Off".into(), "On".into()],
        VrRow::PlaneLean => vec!["Off".into(), "Half".into(), "Full".into()],
        VrRow::VehicleLean => vec!["Off".into(), "Half".into(), "Full".into(), "As in the Launcher".into()],
        VrRow::HandPeople => vec!["Off".into(), "Hold in the Hand".into(), "Carry on the Shoulder".into()],
        VrRow::HandChute => vec!["Off".into(), "On".into(), "On, View Stays".into()],
        VrRow::FlightHands => vec!["As in the Cockpit".into(), "Stick on the Right".into(), "Stick on the Left".into()],
        VrRow::HandFists | VrRow::HandBlades | VrRow::HandThrows | VrRow::HandFishing | VrRow::GunThreat | VrRow::PeopleStagger => vec!["Off".into(), "On".into()],
        VrRow::KnifeGrip => vec!["Point Down, as the Game".into(), "Point Forward".into()],
        VrRow::ButtonLayout => vec!["Classic".into(), "One Job Per Hand".into()],
        VrRow::ScopeDamping | VrRow::WeaponDamping => DAMPING_STEPS.iter().map(|n| if *n == 0 { "Off".into() } else { format!("{n}%") }).collect(),
        VrRow::HandSteering | VrRow::HandFlying => HAND_STEERING_STEPS.iter().map(|n| if *n == 0 { "Off".into() } else { format!("{n}%") }).collect(),
        VrRow::DpadMod => vec!["Thumbrest".into(), "A + B Touch".into(), "Both (Thumbrest or A+B)".into(), "Off (Physical D-Pad)".into(), "Thumbrest (Idle Right Stick)".into(), "Right Stick Click (Hold)".into()],
        VrRow::Recenter => vec!["Recenter Now".into()],
        VrRow::WeaponCalibration => vec!["Open >".into()],
        VrRow::WeaponSeat => vec!["Tilted Down (Earlier)".into(), "As the Game Holds It".into()],
        VrRow::ManualReload => vec!["Off".into(), "On".into(), "On, Exact".into()],
        VrRow::WeaponFingers | VrRow::HandFingers | VrRow::PistolSpin | VrRow::BarrelShots => vec!["Off".into(), "On".into()],
        VrRow::AimDot => vec!["Off".into(), "Dot".into(), "Crosshair".into(), "Large Crosshair".into()],
        VrRow::RevolverReload => vec!["Round by Round".into(), "All Together".into()],
        VrRow::WeaponRecoil => vec!["Off".into(), "Light".into(), "Medium".into(), "Strong".into()],
        VrRow::RifleBolt => vec!["Automatic".into(), "To Reload".into(), "After Each Shot".into()],
        VrRow::ReloadArrows => vec!["Off".into(), "On".into()],
        VrRow::ShotgunPump => vec!["Automatic".into(), "By Hand".into()],
        VrRow::ScopeZoom => vec!["As the Game Has It".into(), "3x and 6x".into(), "4x and 8x".into(), "6x and 12x".into(), "8x and 16x".into()],
        VrRow::ScopeUpright => vec!["Turns With the Rifle".into(), "Always Upright".into()],
        VrRow::RifleScope => vec!["As the Game Has It".into(), "At Your Eye".into(), "Left Grip".into(), "Eye or Left Grip".into()],
        VrRow::WeaponSync => vec!["Last Hand Pose".into(), "Newest".into()],
        VrRow::BodyModel => vec!["Old Arms".into(), "New Arms".into(), "New Arms + Body".into()],
        VrRow::HeldSize | VrRow::PistolSize => (0..=4).map(|n| format!("{}%", 100 + 5 * n)).collect(),
        VrRow::CutsceneView => vec!["Wide Screen".into(), "True Size".into(), "Flat Screen".into()],
        VrRow::PhoneHand => vec!["Left Hand".into(), "Right Hand, B Opens".into()],
        VrRow::PhoneControls => vec!["D-Pad Modifier".into(), "Right Stick".into(), "Right Stick, B Opens".into()],
        VrRow::PhoneSize => (0..=5).map(|n| format!("{}%", 100 + 10 * n)).collect(),
        VrRow::SnapTurn => vec!["Smooth".into(), "30 Degrees".into(), "45 Degrees".into(), "60 Degrees".into()],
        VrRow::Tunnel => vec!["Off".into(), "A Little".into(), "Much".into()],
        VrRow::BodyTurn => vec!["Off".into(), "Past 45 Degrees".into(), "Always".into()],
        VrRow::CarMirrors => vec!["As Built".into(), "Turned to You".into(), "Turned and Curved".into()],
        VrRow::TwoHandGrab => vec!["Left Trigger".into(), "Automatic".into()],
        VrRow::LeftHandAims => (0..=10).map(|n| if n == 0 { "Off".into() } else { format!("{}%", n * 10) }).collect(),
        VrRow::VirtualStock => vec!["Off".into(), "Low".into(), "Medium".into(), "High".into()],
        VrRow::WeaponReset => vec!["Reset This Weapon".into()],
        VrRow::Test(tool) if tool.stays() => vec!["Off".into(), "On".into()],
        // First how the last one went; one of the guns is asked for, and never the value it has.
        VrRow::Test(tool) => std::iter::once(testing::said(tool).unwrap_or(tool.about().2)).chain(tool.list()).map(String::from).collect(),
        VrRow::WeaponSave => vec![if larp_gpu::vr::weapon_calib_unsaved() { "Save (unsaved changes)" } else { "Saved" }.into()],
        VrRow::WeaponForward | VrRow::WeaponUp | VrRow::WeaponRight | VrRow::WeaponPitch | VrRow::WeaponYaw | VrRow::WeaponRoll
        | VrRow::SupportForward | VrRow::SupportUp | VrRow::SupportRight | VrRow::SupportPitch | VrRow::SupportYaw | VrRow::SupportRoll => {
            weapon_field(r).map(weapon_choices).unwrap_or_default()
        }
        VrRow::WorldScale => VR_SCALE_STEPS.iter().map(|&v| format!("{v:.2}x")).collect(),
        VrRow::HudScale => VR_HUD_STEPS.iter().map(|&v| if v >= 0.99 { "100% (Full Edges)".into() } else { format!("{:.0}% (Centered)", v * 100.0) }).collect(),
        VrRow::Sharpening => VR_SHARP_STEPS.iter().map(|&v| format!("{:.0}%", v * 100.0)).collect(),
        VrRow::EdgeFade => VR_FADE_STEPS.iter().map(|&v| format!("{v:.1} deg")).collect(),
        VrRow::ThrottleMirror => vec!["Smooth".into(), "Twice a Second".into()],
        VrRow::NoNudity => vec!["Off".into(), "On (CERO Modesty)".into()],
    }
}

fn vr_current_idx(s: &State, r: VrRow) -> usize {
    use larp_gpu::vr;
    match r {
        VrRow::FirstPerson if vr::vivr::selected() => 2,
        VrRow::FirstPerson => usize::from(crate::firstperson::on()),
        VrRow::DisplayMode => (vr::display_mode() as usize).min(4),
        VrRow::ConsoleProfile => (vr::console_profile() as usize).min(2),
        VrRow::Resolution => resolution_opt(s).map_or(0, |o| {
            let indices = vr_resolution_indices(s);
            let default_pos = indices
                .iter()
                .position(|&i| s.opts[o].def.choices[i].text == "auto")
                .unwrap_or(0);
            let opt = &s.opts[o];
            let selected = match &opt.env {
                Some((text, _)) => opt.def.choices.iter().position(|c| c.text.eq_ignore_ascii_case(text)),
                None => opt.wanted,
            };
            let Some(real_idx) = selected else { return default_pos };
            indices.iter().position(|&i| i == real_idx).unwrap_or(default_pos)
        }),
        VrRow::AutoResScale => (vr::vr_auto_scale_pct().clamp(1, 100) - 1) as usize,
        VrRow::StereoMode => {
            let dp = vr::dual_pass_available();
            let dn = darner_native_available();
            if vr::stereo_mode() == ALTERNATE_AER_MODE {
                0
            } else if vr::stereo_mode() == 4 {
                1
            } else if vr::stereo_mode() == DUAL_PASS_MODE && dp {
                2
            } else if vr::stereo_mode() == 5 && launcher_darner_flag() {
                2 + usize::from(dp)
            } else if is_legacy_stereo() {
                2 + usize::from(dp) + usize::from(dn)
            } else {
                0
            }
        }
        VrRow::StereoModeAdv => {
            if vr::stereo_mode() == 5 && launcher_nonlinear_flag() && nonlinear_available() {
                8
            } else if vr::stereo_mode() == 5 && launcher_darner_flag() {
                0
            } else {
                match vr::stereo_mode() {
                    0 => 1,
                    1 => 2,
                    2 => 3,
                    3 => 4,
                    5 => 5,
                    6 => 6,
                    7 => 7,
                    _ => 0,
                }
            }
        }
        VrRow::ReconstructionFramework => vr::reconstruction_framework() as usize,
        VrRow::NativeOutput => vr::native_rate().clamp(1, 4) as usize - 1 + if vr::native_dlss(){3}else{0},
        VrRow::AlternateOutput => {
            let mode = (vr::framegen::alternate_output(), vr::framegen::alternate_hybrid());
            VR_ALTERNATE_OUTPUTS.iter().position(|&(_, output, hybrid)| (output, hybrid) == mode).unwrap_or(0)
        }
        VrRow::OfxrMode => (vr::ofxr_mode() as usize).min(4),
        VrRow::NonlinearOuter => launcher_env_i32("nonlinear_outer", 0).clamp(0, 2) as usize,
        VrRow::NonlinearGrid => launcher_env_i32("nonlinear_grid", 0).clamp(0, 1) as usize,
        VrRow::NonlinearGaze => usize::from(launcher_env_i32("nonlinear_gaze", 0) != 0),
        VrRow::HairSync => usize::from(vr::hair_sync()),
        VrRow::AdaptiveLod => vr::adaptive_lod() as usize,
        VrRow::NativeDeferLists => vr::native_defer_lists() as usize,
        VrRow::SharedMotion => vr::shared_motion() as usize,
        VrRow::WaterDepth => vr::water_depth() as usize,
        VrRow::AdaptiveCrowd => vr::adaptive_crowd() as usize,
        VrRow::PacingTrace => vr::pacing_trace() as usize,
        VrRow::LateTick => vr::late_tick() as usize,
        VrRow::FreePairs => vr::free_pairs() as usize,
        VrRow::HudFollow => vr::hud_follow() as usize,
        VrRow::CameraPrediction => vr::camera_prediction() as usize,
        VrRow::HeadLead => vr::head_lead() as usize,
        VrRow::LateWarp => vr::late_warp() as usize,
        VrRow::LateHands => vr::late_hands() as usize,
        VrRow::HandBackground => vr::hand_background() as usize,
        VrRow::HandLead => vr::hand_lead() as usize,
        // 3 and 4 are 1 and 2 with marks, from the file.
        VrRow::CleanEdges => vr::clean_edges() as usize,
        VrRow::ExactFrames => match vr::exact_frames() { n @ 0..=2 => n as usize, n => n as usize - 2 },
        VrRow::ViewTilt => vr::view_tilt() as usize,
        VrRow::AfwNear => vr::afw_near() as usize,
        VrRow::AfwNearVeh => vr::afw_near_veh() as usize,
        VrRow::HybridFill => vr::hybrid_fill() as usize,
        VrRow::HybridReflect => vr::hybrid_reflect() as usize,
        VrRow::HybridDebug => vr::hybrid_debug() as usize,
        VrRow::WristPitch => ((vr::wrist_pitch_deg()+90)/5) as usize,
        VrRow::TrackedHands => vr::tracked_hands() as usize,
        VrRow::FgBackend => nearest_u32(VR_FG_BACKENDS, vr::framegen::backend()),
        VrRow::OfaResolution if vr::alternate_selected() || vr::stereo_mode() == DUAL_PASS_MODE => nearest_u32(VR_OFA_RESOLUTIONS, vr::framegen::alternate_resolution()),
        VrRow::OfaResolution => nearest_u32(VR_OFA_RESOLUTIONS, vr::framegen::ofa_resolution()),
        VrRow::FgHalfLock if vr::stereo_mode() == 5 => vr::framegen::multiplier().saturating_sub(2) as usize,
        VrRow::FgHalfLock => usize::from(vr::fps_lock_mode() == 2),
        VrRow::FoveatedDlss => nearest_u32(VR_FOV_DLSS_STEPS, vr::foveated_dlss_pct()),
        VrRow::CheekyPeriphDlaa => usize::from(vr::cheeky_periph_dlaa()),
        VrRow::DlssNr => (vr::dlss_nr_mode() as usize).min(3),
        VrRow::DlssNrStyle => (vr::dlss_nr_style() as usize).min(2),
        VrRow::Vrs => (vr::vrs_mode() as usize).min(3),
        VrRow::RayTracing => (vr::rt_mode() as usize).min(3),
        VrRow::RtPerEye => usize::from(vr::rt_per_eye()),
        VrRow::AsymAer => usize::from(vr::asym_aer()),
        VrRow::AerCabinSr => usize::from(vr::aer_cabin_sr()),
        VrRow::AerMotionRecovery => usize::from(vr::aer_motion_recovery()),
        VrRow::RtHistoryFix => (vr::rt_history_fix() as usize).min(2),
        VrRow::RtReflHistory => larp_gpu::vr::RT_REFL_HISTORY_STEPS
            .iter()
            .position(|&n| n == vr::rt_refl_history())
            .unwrap_or(0),
        VrRow::TimeOfDay => (vr::time_of_day_mode() as usize).min(4),
        VrRow::PerfOverlay => larp_gpu::overlay::perf::size() as usize,
        VrRow::Fov => if vr::whole_view() != 0 && vr::vfov_clamp_deg() != 0 { 0 } else { 1 + nearest_u32(VR_VFOV_CLAMP_STEPS, vr::vfov_clamp_deg()) },
        VrRow::MenuInWorld => vr::menu_in_world() as usize,
        VrRow::MenuScreen => VR_MENU_SCREEN_STEPS.iter().position(|&d| d == vr::menu_screen_deg()).unwrap_or(5),
        VrRow::Scope3d => (vr::scope_3d_mode() as usize).min(2),
        VrRow::ScopeStab => (vr::scope_stab_mode() as usize).min(3),
        VrRow::ScopePitch => nearest_f32(VR_SCOPE_PITCH_STEPS, vr::scope_pitch_deg()),
        VrRow::ScopeDof => (vr::scope_dof_mode() as usize).min(2),
        VrRow::ScopeDetail => (vr::scope_detail_mode() as usize).min(2),
        VrRow::MotionControls => usize::from(vr::motion_controls()),
        VrRow::VehicleHeadAim => usize::from(vr::vehicle_hud::enabled()),
        VrRow::AimHud3d => usize::from(vr::aim_hud::enabled()),
        VrRow::AimEye => (vr::aim_eye() as usize).min(2),
        VrRow::HandMarkers => usize::from(vr::hand_markers()),
        VrRow::ButtonLayout => vr::button_layout() as usize,
        VrRow::HandSteering => nearest_u32(HAND_STEERING_STEPS, vr::hand_steering()),
        VrRow::HandFlying => nearest_u32(HAND_STEERING_STEPS, vr::hand_flying()),
        VrRow::FlightHands => vr::flight_hands() as usize,
        VrRow::DpadMod => (vr::dpad_mod_mode() as usize).min(5),
        VrRow::Recenter => 0,
        VrRow::VirtualStock => vr::virtual_stock() as usize,
        VrRow::TwoHandGrab => vr::two_hand_grab() as usize,
        VrRow::LeftHandAims => ((vr::left_hand_aims() + 5) / 10) as usize,
        VrRow::ManualReload => vr::manual_reload() as usize,
        VrRow::WeaponFingers => vr::weapon_fingers() as usize,
        VrRow::HandFingers => vr::hand_fingers() as usize,
        VrRow::PistolSpin => vr::pistol_spin() as usize,
        VrRow::BarrelShots => vr::barrel_shots() as usize,
        VrRow::AimDot => vr::crosshair_choice() as usize,
        VrRow::BodyModel => vr::body_ik() as usize,
        VrRow::SnapTurn => vr::snap_turn() as usize,
        VrRow::Tunnel => vr::tunnel() as usize,
        VrRow::BodyTurn => vr::body_turn() as usize,
        VrRow::HeldSize => vr::held_larger() as usize,
        VrRow::PistolSize => vr::pistol_larger() as usize,
        VrRow::WeaponSeat => vr::weapon_seat() as usize,
        VrRow::CutsceneView => vr::cutscene_view() as usize,
        VrRow::PhoneHand => vr::phone_hand() as usize,
        VrRow::PhoneControls => vr::phone_controls() as usize,
        VrRow::PhoneSize => vr::phone_larger() as usize,
        VrRow::PhoneTouch => vr::phone_touch() as usize,
        VrRow::Holsters => vr::holsters() as usize,
        VrRow::DrawAnywhere => vr::draw_anywhere() as usize,
        VrRow::HandGrab => vr::hand_grab() as usize,
        VrRow::HandGoods => vr::hand_goods() as usize,
        VrRow::HandMarks => vr::hand_marks() as usize,
        VrRow::HandDoors => vr::hand_doors() as usize,
        VrRow::HandThrottle => vr::hand_throttle() as usize,
        VrRow::HandPaddle => vr::hand_paddle() as usize,
        VrRow::HandPeople => vr::hand_people() as usize,
        VrRow::HandFists => vr::hand_fists() as usize,
        VrRow::HandBlades => vr::hand_blades() as usize,
        VrRow::HandThrows => vr::hand_throws() as usize,
        VrRow::HandFishing => vr::hand_fishing() as usize,
        VrRow::KnifeGrip => vr::knife_grip() as usize,
        VrRow::GunThreat => vr::gun_threat() as usize,
        VrRow::PeopleStagger => vr::people_stagger() as usize,
        VrRow::HandClimb => vr::hand_climb() as usize,
        VrRow::HandSwim => vr::hand_swim() as usize,
        VrRow::HandChute => vr::hand_chute() as usize,
        VrRow::HandGestures => vr::hand_gestures() as usize,
        VrRow::HandFood => vr::hand_food() as usize,
        VrRow::CarMirrors => vr::car_mirrors() as usize,
        VrRow::LaserMenu => vr::laser_menu() as usize,
        VrRow::WheelLaser => vr::wheel_laser() as usize,
        VrRow::VehicleForward => vr::vehicle_forward() as usize,
        VrRow::VehicleHands => vr::vehicle_hands() as usize,
        VrRow::StickDrives => vr::stick_drives() as usize,
        VrRow::BikeLean => vr::bike_lean() as usize,
        VrRow::PlaneLean => vr::plane_lean() as usize,
        VrRow::VehicleLean => vr::vehicle_lean() as usize,
        VrRow::ReloadArrows => vr::reload_arrows() as usize,
        VrRow::ShotgunPump => vr::shotgun_pump() as usize,
        VrRow::RifleBolt => vr::bolt_by_hand() as usize,
        VrRow::RifleScope => vr::rifle_scope() as usize,
        VrRow::ScopeUpright => vr::scope_upright() as usize,
        VrRow::ScopeZoom => vr::scope_zoom() as usize,
        VrRow::ScopeDamping => nearest_u32(DAMPING_STEPS, vr::scope_damping()),
        VrRow::WeaponDamping => nearest_u32(DAMPING_STEPS, vr::weapon_damping()),
        VrRow::WeaponSync => vr::weapon_sync() as usize,
        VrRow::WeaponRecoil => vr::weapon_recoil() as usize,
        VrRow::RevolverReload => vr::revolver_reload() as usize,
        VrRow::WeaponCalibration | VrRow::WeaponReset | VrRow::WeaponSave => 0,
        VrRow::Test(tool) => usize::from(tool.stays() && testing::is_on(tool)),
        VrRow::WeaponForward | VrRow::WeaponUp | VrRow::WeaponRight | VrRow::WeaponPitch | VrRow::WeaponYaw | VrRow::WeaponRoll
        | VrRow::SupportForward | VrRow::SupportUp | VrRow::SupportRight | VrRow::SupportPitch | VrRow::SupportYaw | VrRow::SupportRoll => {
            let id = s.menu.weapon_edit.unwrap_or_else(vr::current_weapon);
            weapon_field(r).map_or(0, |f| {
                (i32::from(vr::weapon_calib(id)[f]) + vr::WEAPON_CALIB_LIMITS[f]) as usize
            })
        }
        VrRow::WorldScale => nearest_idx(VR_SCALE_STEPS, vr::world_scale()),
        VrRow::HudScale => nearest_idx(VR_HUD_STEPS, vr::hud_scale()),
        VrRow::Sharpening => nearest_idx(VR_SHARP_STEPS, vr::sharpness()),
        VrRow::EdgeFade => nearest_idx(VR_FADE_STEPS, vr::edge_fade_deg()),
        VrRow::ThrottleMirror => usize::from(vr::throttle_desktop_mirror()),
        VrRow::NoNudity => usize::from(crate::modesty::enabled()),
    }
}

fn launcher_env_ini_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("larp").join("launcher_env.ini")
}

fn launcher_env_i32(key: &str, default: i32) -> i32 {
    let Ok(text) = std::fs::read_to_string(launcher_env_ini_path()) else {
        return default;
    };
    text.lines()
        .find_map(|line| {
            let (k, v) = line.split_once('=')?;
            k.trim().eq_ignore_ascii_case(key).then(|| v.trim().parse::<i32>().ok())?
        })
        .unwrap_or(default)
}

fn set_launcher_env_val(key: &str, val: &str) {
    let path = launcher_env_ini_path();
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut found = false;
    for line in existing.lines() {
        if let Some((k, _)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            lines.push(format!("{key} = {val}"));
            found = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !found {
        lines.push(format!("{key} = {val}"));
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, format!("{}\n", lines.join("\n")));
}

// Mode 5 is also used by the standard renderer. A saved preference from
// another installation must not relabel an OSR or OFA session as nonlinear.
fn nonlinear_available() -> bool {
    static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let installed = *INSTALLED.get_or_init(|| {
        std::env::current_exe().ok().and_then(|exe| {
            Some(exe.parent()?.join("nonlinear").join("larp.exe").is_file())
        }).unwrap_or(false)
    });
    installed && !larp_gpu::vr::osr_selected() && larp_gpu::vr::framegen::backend() == 0
}

const ALTERNATE_AER_MODE: u32 = 8;

fn is_legacy_stereo() -> bool {
    let m = larp_gpu::vr::stereo_mode();
    if m == 5 && launcher_darner_flag() {
        return false;
    }
    matches!(m, 0 | 1 | 2 | 3 | 5 | 6 | 7)
}

fn darner_native_available() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("darner-native").join("darner-native.exe").is_file()))
        .unwrap_or(false)
}

fn darner_index(nonlinear: bool, dual_pass: bool) -> usize {
    ALTERNATE_AER_INDEX + 1 + usize::from(nonlinear) + usize::from(dual_pass)
}

fn launcher_darner_flag() -> bool {
    darner_native_available() && launcher_env_i32("darner_native", 0) == 1
}

fn set_launcher_darner_flag(on: bool) {
    set_launcher_env_val("darner_native", if on { "1" } else { "0" });
}

fn launcher_nonlinear_flag() -> bool {
    nonlinear_available() && launcher_env_i32("nonlinear_renderer", 0) == 1
}

fn set_launcher_nonlinear_flag(on: bool) {
    set_launcher_env_val("nonlinear_renderer", if on { "1" } else { "0" });
}

fn vr_apply(s: &mut State, r: VrRow, idx: usize) {
    use larp_gpu::vr;
    match r {
        VrRow::FirstPerson if idx == 2 && vr::vivr::launched() => {
            vr_apply(s, VrRow::TrackedHands, 2);
            return;
        }
        VrRow::FirstPerson => {
            if let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson) {
                change(s,o,Some(usize::from(idx!=0)));
            }
        }
        VrRow::DisplayMode => vr::set_display_mode(idx as u32),
        VrRow::ConsoleProfile => {
            let prev = vr::console_profile();
            let next = (idx as u32).min(2);
            vr::set_console_profile(next);
            if next == 2 {
                apply_ps5_pro_vr_preset(s, true);
            } else if prev == 2 {
                apply_ps5_pro_vr_preset(s, false);
            }
        }
        VrRow::Resolution => {
            if let Some(o) = resolution_opt(s) {
                if s.opts[o].env.is_some() {
                    s.menu.note = Some("Fixed by LARP_RESOLUTION for this launch.".to_owned());
                    return;
                }
                let real_idx = vr_resolution_indices(s).get(idx).copied();
                change(s, o, real_idx);
            }
            return;
        }
        VrRow::AutoResScale => {
            vr::set_vr_auto_scale_pct((idx as u32 + 1).clamp(1, 100));
            s.menu.note = Some("Auto Resolution Scale saved — takes effect on next restart.".to_owned());
        }
        VrRow::StereoMode => {
            let nl = nonlinear_available();
            let dp = vr::dual_pass_available();
            let dn = darner_native_available();
            if idx == 0 {
                if nl { set_launcher_nonlinear_flag(false); }
                set_launcher_darner_flag(false);
                vr::set_stereo_mode(ALTERNATE_AER_MODE);
            } else if idx == 1 {
                if nl { set_launcher_nonlinear_flag(false); }
                set_launcher_darner_flag(false);
                vr::set_stereo_mode(4);
            } else if dp && idx == 2 {
                if vr::stereo_mode() != DUAL_PASS_MODE && vr::native_needs_restart() {
                    s.menu.note = Some("Choose Native Stereo in the launcher and restart to enable direct recording and per-eye lighting.".to_owned());
                    return;
                }
                if nl { set_launcher_nonlinear_flag(false); }
                set_launcher_darner_flag(false);
                vr::set_stereo_mode(DUAL_PASS_MODE);
            } else if dn && idx == 2 + usize::from(dp) {
                if nl { set_launcher_nonlinear_flag(false); }
                set_launcher_darner_flag(true);
                vr::set_stereo_mode(5);
                s.menu.note = Some("Darner Native saved — restart from the launcher to apply.".to_owned());
            }
        }
        VrRow::StereoModeAdv => {
            let nl = nonlinear_available();
            match idx {
                0 => {
                    if is_legacy_stereo() {
                        if nl { set_launcher_nonlinear_flag(false); }
                        set_launcher_darner_flag(false);
                        vr::set_stereo_mode(ALTERNATE_AER_MODE);
                    }
                }
                1 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(0); }
                2 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(1); }
                3 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(2); }
                4 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(3); }
                5 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(5); }
                6 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(6); }
                7 => { if nl { set_launcher_nonlinear_flag(false); } set_launcher_darner_flag(false); vr::set_stereo_mode(7); }
                8 if nl => {
                    set_launcher_darner_flag(false);
                    vr::set_stereo_mode(5);
                    set_launcher_nonlinear_flag(true);
                    s.menu.note = Some("Nonlinear AFW saved — restart from the launcher to apply.".to_owned());
                }
                _ => {}
            }
        }
        VrRow::NonlinearOuter => {
            let v = idx.min(2).to_string();
            set_launcher_env_val("nonlinear_outer", &v);
        }
        VrRow::NonlinearGrid => {
            let v = idx.min(1).to_string();
            set_launcher_env_val("nonlinear_grid", &v);
        }
        VrRow::NonlinearGaze => {
            let v = usize::from(idx != 0).to_string();
            set_launcher_env_val("nonlinear_gaze", &v);
        }
        VrRow::ReconstructionFramework => vr::set_reconstruction_framework(idx as u32),
        VrRow::OfxrMode => {
            vr::set_ofxr_mode(idx as u32);
            // When DLSS-FG is enabled in VR settings (modes 0..=2), also enable DLSS
            // Frame Generation in the main Picture settings menu if it is currently off.
            if idx <= 2 {
                if let Some(gen_o) = s.opts.iter().position(|o| o.def.target == Target::FrameGenerator) {
                    if s.opts[gen_o].wanted != Some(0) {
                        change(s, gen_o, Some(0)); // "dlss"
                    }
                }
                if let Some(fg_o) = s.opts.iter().position(|o| o.def.target == Target::FrameGeneration) {
                    if matches!(s.opts[fg_o].wanted, None | Some(0)) {
                        change(s, fg_o, Some(1)); // "2x"
                    }
                }
            }
        }
        VrRow::HairSync => vr::set_hair_sync(idx == 1),
        VrRow::AdaptiveLod => vr::set_adaptive_lod(idx as u32),
        VrRow::NativeDeferLists => vr::set_native_defer_lists(idx as u32),
        VrRow::SharedMotion => vr::set_shared_motion(idx as u32),
        VrRow::WaterDepth => vr::set_water_depth(idx as u32),
        VrRow::AdaptiveCrowd => vr::set_adaptive_crowd(idx as u32),
        VrRow::PacingTrace => vr::set_pacing_trace(idx as u32),
        VrRow::LateTick => vr::set_late_tick(idx as u32),
        VrRow::FreePairs => vr::set_free_pairs(idx as u32),
        VrRow::HudFollow => vr::set_hud_follow(idx as u32),
        VrRow::CameraPrediction => vr::set_camera_prediction(idx as u32),
        VrRow::HeadLead => vr::set_head_lead(idx as u32),
        VrRow::LateWarp => vr::set_late_warp(idx as u32),
        VrRow::LateHands => vr::set_late_hands(idx as u32),
        VrRow::HandBackground => vr::set_hand_background(idx as u32),
        VrRow::HandLead => vr::set_hand_lead(idx as u32),
        VrRow::ExactFrames => vr::set_exact_frames(idx as u32),
        VrRow::CleanEdges => vr::set_clean_edges(idx as u32),
        VrRow::ViewTilt => vr::set_view_tilt(idx as u32),
        VrRow::AfwNear => vr::set_afw_near(idx as u32),
        VrRow::AerCabinSr => vr::set_aer_cabin_sr(idx != 0),
        VrRow::AerMotionRecovery => vr::set_aer_motion_recovery(idx != 0),
        VrRow::AfwNearVeh => vr::set_afw_near_veh(idx as u32),
        VrRow::HybridFill => vr::set_hybrid_fill(idx as u32),
        VrRow::HybridReflect => vr::set_hybrid_reflect(idx as u32),
        VrRow::HybridDebug => vr::set_hybrid_debug(idx as u32),
        VrRow::WristPitch => vr::set_wrist_pitch_deg(idx.min(36) as i32*5-90),
        VrRow::TrackedHands => {
            if idx == 2 {
                if vr::vivr::launched() {
                    crate::firstperson::set(false);
                    vr::set_motion_controls(false);
                    vr::set_tracked_hands(2);
                    vr::save_settings();
                    s.menu.note = Some("VIVR controls the camera and arms. Allow a few seconds for the switch.".into());
                    return;
                }
                // An external body mod in mods\ moves the arms and aims with the hands:
                // larp-vr's IK and motion aim off, the camera mode left as it is.
                vr::set_motion_controls(false);
                vr::set_tracked_hands(2);
                s.menu.note = Some("An external body mod moves the arms (needs one in mods). Motion Controls turned off.".into());
                vr::save_settings();
                return;
            }
            if idx != 0 {
                if let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson) {
                    change(s,o,Some(1));
                }
                if !crate::firstperson::on() {
                    s.menu.note = Some("First Person is required. Check the camera setting.".into());
                    return;
                }
            }
            vr::set_tracked_hands(idx as u32);
        }
        VrRow::FgBackend => vr::framegen::set_backend(VR_FG_BACKENDS[idx.min(VR_FG_BACKENDS.len() - 1)]),
        VrRow::NativeOutput => {
            if vr::stereo_mode() == DUAL_PASS_MODE && idx < NATIVE_OUTPUTS.len() {
                vr::set_native_output(if idx>=4 {idx as u32-2} else {idx as u32+1},idx>=4);
            }
        }
        VrRow::AlternateOutput => {
            let &(_, output, hybrid) = VR_ALTERNATE_OUTPUTS.get(idx).unwrap_or(&VR_ALTERNATE_OUTPUTS[0]);
            vr::framegen::set_alternate_mode(output, hybrid);
        }
        VrRow::OfaResolution => {
            let resolution = VR_OFA_RESOLUTIONS[idx.min(VR_OFA_RESOLUTIONS.len() - 1)];
            if vr::alternate_selected() || vr::stereo_mode() == DUAL_PASS_MODE {
                vr::framegen::set_alternate_resolution(resolution);
            } else {
                vr::framegen::set_ofa_resolution(resolution);
            }
        }
        VrRow::FgHalfLock if vr::stereo_mode() == 5 => {
            vr::framegen::set_multiplier(idx as u32 + 2);
            if vr::framegen::backend() == 0 { vr::set_fps_lock_mode(idx as u32 + 1); }
        },
        VrRow::FgHalfLock => vr::set_fps_lock_mode(if idx == 1 { 2 } else { 1 }),
        VrRow::FoveatedDlss => vr::set_foveated_dlss_pct(VR_FOV_DLSS_STEPS[idx.min(VR_FOV_DLSS_STEPS.len() - 1)]),
        VrRow::CheekyPeriphDlaa => vr::set_cheeky_periph_dlaa(idx != 0),
        VrRow::DlssNr => vr::set_dlss_nr_mode(idx as u32),
        VrRow::DlssNrStyle => vr::set_dlss_nr_style(idx as u32),
        VrRow::Vrs => vr::set_vrs_mode(idx as u32),
        VrRow::RayTracing => {
            vr::set_rt_mode(idx as u32);
            // Sync the title's live (`When::Now`) native RT/screen-space shadow and water SSR toggles:
            // - Mode 0 (Full): all native RT shadows & water SSR at game defaults
            // - Mode 1 (VR Clean): native raster shadows (stops indoor/outdoor shadow jumping!)
            //   while keeping full RT GI + full RT & water reflections!
            // - Mode 2 (GI Only) / Mode 3 (Off): native raster shadows + water SSR off
            let shadow_val = if idx >= 1 { Some(0) } else { None };
            let ssr_val = if idx >= 2 { Some(0) } else { None };
            for (key, val) in [
                ("rt_local_shadows", shadow_val),
                ("rt_directional_shadows", shadow_val),
                ("rt_lod_light_shadows", shadow_val),
                ("rt_dynamic_shadows", shadow_val),
                ("directional_screen_space_shadow_quality", shadow_val),
                ("water_reflection_ssr", ssr_val),
            ] {
                if let Some(o) = s.opts.iter().position(|opt| opt.def.key == key) {
                    if s.opts[o].wanted != val {
                        change(s, o, val);
                    }
                }
            }
        }
        VrRow::RtPerEye => vr::set_rt_per_eye(idx != 0),
        VrRow::AsymAer => vr::set_asym_aer(idx != 0),
        VrRow::RtHistoryFix => vr::set_rt_history_fix(idx as u32),
        VrRow::RtReflHistory => {
            vr::set_rt_refl_history(vr::RT_REFL_HISTORY_STEPS[idx.min(vr::RT_REFL_HISTORY_STEPS.len() - 1)]);
        }
        VrRow::TimeOfDay => vr::set_time_of_day_mode(idx as u32),
        VrRow::PerfOverlay => {
            use larp_gpu::overlay::perf::{Size, set_size};
            set_size(match idx {
                1 => Size::Small,
                2 => Size::Medium,
                _ => Size::Off,
            });
        }
        VrRow::MenuInWorld => vr::set_menu_in_world(idx as u32),
        VrRow::MenuScreen => vr::set_menu_screen_deg(VR_MENU_SCREEN_STEPS[idx.min(VR_MENU_SCREEN_STEPS.len() - 1)]),
        VrRow::Scope3d => vr::set_scope_3d_mode(idx as u32),
        VrRow::ScopeStab => vr::set_scope_stab_mode(idx as u32),
        VrRow::ScopePitch => vr::set_scope_pitch_deg(VR_SCOPE_PITCH_STEPS[idx.min(VR_SCOPE_PITCH_STEPS.len() - 1)]),
        VrRow::ScopeDof => vr::set_scope_dof_mode(idx as u32),
        VrRow::ScopeDetail => vr::set_scope_detail_mode(idx as u32),
        VrRow::Fov => {
            vr::set_hfov_clamp_deg(0);
            let fixed = idx.checked_sub(1).map(|i| VR_VFOV_CLAMP_STEPS[i.min(VR_VFOV_CLAMP_STEPS.len() - 1)]);
            vr::set_whole_view(u32::from(fixed.is_none()));
            // What counts until the headset has said how much it shows.
            vr::set_vfov_clamp_deg(fixed.unwrap_or(95));
        }
        VrRow::MotionControls => vr::set_motion_controls(idx != 0),
        VrRow::VehicleHeadAim => vr::vehicle_hud::set_enabled(idx != 0),
        VrRow::AimHud3d => vr::aim_hud::set_enabled(idx != 0),
        VrRow::AimEye => vr::set_aim_eye(idx as u32),
        VrRow::HandMarkers => vr::set_hand_markers(idx != 0),
        VrRow::ButtonLayout => vr::set_button_layout(idx as u32),
        VrRow::HandSteering => vr::set_hand_steering(HAND_STEERING_STEPS[idx.min(HAND_STEERING_STEPS.len() - 1)]),
        VrRow::FlightHands => vr::set_flight_hands(idx as u32),
        VrRow::HandFlying => vr::set_hand_flying(HAND_STEERING_STEPS[idx.min(HAND_STEERING_STEPS.len() - 1)]),
        VrRow::DpadMod => vr::set_dpad_mod_mode(idx as u32),
        VrRow::Recenter => vr::recenter(),
        VrRow::WeaponCalibration => open_weapon_menu(s),
        VrRow::VirtualStock => vr::set_virtual_stock(idx as u32),
        VrRow::TwoHandGrab => vr::set_two_hand_grab(idx as u32),
        VrRow::LeftHandAims => vr::set_left_hand_aims(idx.min(10) as u32 * 10),
        VrRow::ManualReload => vr::set_manual_reload(idx as u32),
        VrRow::WeaponFingers => vr::set_weapon_fingers(idx as u32),
        VrRow::HandFingers => vr::set_hand_fingers(idx as u32),
        VrRow::PistolSpin => vr::set_pistol_spin(idx as u32),
        VrRow::BarrelShots => vr::set_barrel_shots(idx as u32),
        VrRow::AimDot => vr::set_crosshair_choice(idx as u32),
        VrRow::BodyModel => vr::set_body_ik(idx as u32),
        VrRow::SnapTurn => vr::set_snap_turn(idx as u32),
        VrRow::Tunnel => vr::set_tunnel(idx as u32),
        VrRow::BodyTurn => vr::set_body_turn(idx as u32),
        VrRow::HeldSize => vr::set_held_larger(idx as u32),
        VrRow::PistolSize => vr::set_pistol_larger(idx as u32),
        VrRow::WeaponSeat => vr::set_weapon_seat(idx as u32),
        VrRow::CutsceneView => vr::set_cutscene_view(idx as u32),
        VrRow::PhoneHand => vr::set_phone_hand(idx as u32),
        VrRow::PhoneControls => vr::set_phone_controls(idx as u32),
        VrRow::PhoneSize => vr::set_phone_larger(idx as u32),
        VrRow::PhoneTouch => vr::set_phone_touch(idx as u32),
        VrRow::Holsters => vr::set_holsters(idx as u32),
        VrRow::DrawAnywhere => vr::set_draw_anywhere(idx as u32),
        VrRow::HandGrab => vr::set_hand_grab(idx as u32),
        VrRow::HandGoods => vr::set_hand_goods(idx as u32),
        VrRow::HandMarks => vr::set_hand_marks(idx as u32),
        VrRow::HandDoors => vr::set_hand_doors(idx as u32),
        VrRow::HandThrottle => vr::set_hand_throttle(idx as u32),
        VrRow::HandPaddle => vr::set_hand_paddle(idx as u32),
        VrRow::HandPeople => vr::set_hand_people(idx as u32),
        VrRow::HandFists => vr::set_hand_fists(idx as u32),
        VrRow::HandBlades => vr::set_hand_blades(idx as u32),
        VrRow::HandThrows => vr::set_hand_throws(idx as u32),
        VrRow::HandFishing => vr::set_hand_fishing(idx as u32),
        VrRow::KnifeGrip => vr::set_knife_grip(idx as u32),
        VrRow::GunThreat => vr::set_gun_threat(idx as u32),
        VrRow::PeopleStagger => vr::set_people_stagger(idx as u32),
        VrRow::Test(tool) if tool.stays() => testing::set(tool, idx != 0),
        VrRow::Test(tool) if !tool.stays() => {
            if let Some(which) = idx.checked_sub(1) {
                testing::ask(tool, which);
            }
        }
        VrRow::Test(_) => {}
        VrRow::HandClimb => vr::set_hand_climb(idx as u32),
        VrRow::HandSwim => vr::set_hand_swim(idx as u32),
        VrRow::HandChute => vr::set_hand_chute(idx as u32),
        VrRow::HandGestures => vr::set_hand_gestures(idx as u32),
        VrRow::HandFood => vr::set_hand_food(idx as u32),
        VrRow::CarMirrors => vr::set_car_mirrors(idx as u32),
        VrRow::LaserMenu => vr::set_laser_menu(idx as u32),
        VrRow::WheelLaser => vr::set_wheel_laser(idx as u32),
        VrRow::VehicleForward => vr::set_vehicle_forward(idx as u32),
        VrRow::VehicleHands => vr::set_vehicle_hands(idx as u32),
        VrRow::StickDrives => vr::set_stick_drives(idx as u32),
        VrRow::BikeLean => vr::set_bike_lean(idx as u32),
        VrRow::PlaneLean => vr::set_plane_lean(idx as u32),
        VrRow::VehicleLean => vr::set_vehicle_lean(idx as u32),
        VrRow::ReloadArrows => vr::set_reload_arrows(idx as u32),
        VrRow::ShotgunPump => vr::set_shotgun_pump(idx as u32),
        VrRow::RifleBolt => vr::set_bolt_by_hand(idx as u32),
        VrRow::RifleScope => vr::set_rifle_scope(idx as u32),
        VrRow::ScopeUpright => vr::set_scope_upright(idx as u32),
        VrRow::ScopeZoom => vr::set_scope_zoom(idx as u32),
        VrRow::ScopeDamping => vr::set_scope_damping(DAMPING_STEPS[idx.min(DAMPING_STEPS.len() - 1)]),
        VrRow::WeaponDamping => vr::set_weapon_damping(DAMPING_STEPS[idx.min(DAMPING_STEPS.len() - 1)]),
        VrRow::WeaponSync => vr::set_weapon_sync(idx as u32),
        VrRow::WeaponRecoil => vr::set_weapon_recoil(idx as u32),
        VrRow::RevolverReload => vr::set_revolver_reload(idx as u32),
        VrRow::WeaponReset => {
            let id = vr::current_weapon();
            let undo = s.menu.weapon_reset.take().filter(|was| was.0 == id && !vr::weapon_is_calibrated(id));
            s.menu.note = Some(if id == 0 {
                NO_WEAPON
            } else if let Some((_, calib)) = undo {
                vr::set_weapon_calib(id, calib);
                "The weapon is back as it was."
            } else if vr::weapon_is_calibrated(id) {
                s.menu.weapon_reset = Some((id, vr::weapon_calib(id)));
                vr::reset_weapon_calib(id);
                "Weapon reset and saved. Press again to undo that."
            } else {
                vr::reset_weapon_calib(id);
                "Weapon reset and saved."
            }.to_owned());
            keep_weapons(s);
        }
        VrRow::WeaponSave => {
            s.menu.note = Some(match vr::save_weapon_calib() {
                Ok((n, 0)) => format!("Saved {n} weapons to weapon_calibration.ini, beside larp.exe."),
                Ok((n, lost)) => format!("Saved {n} weapons. {lost} not identified: kept until you quit."),
                Err(e) => format!("Could not save weapon_calibration.ini ({e})."),
            });
        }
        VrRow::WeaponForward | VrRow::WeaponUp | VrRow::WeaponRight | VrRow::WeaponPitch | VrRow::WeaponYaw | VrRow::WeaponRoll
        | VrRow::SupportForward | VrRow::SupportUp | VrRow::SupportRight | VrRow::SupportPitch | VrRow::SupportYaw | VrRow::SupportRoll => {
            // The weapon this edit began on, even if another is drawn meanwhile.
            let id = s.menu.weapon_edit.unwrap_or_else(vr::current_weapon);
            if let Some(f) = weapon_field(r) {
                let mut calib = vr::weapon_calib(id);
                let lim = vr::WEAPON_CALIB_LIMITS[f];
                calib[f] = (idx as i32 - lim).clamp(-lim, lim) as i16;
                vr::set_weapon_calib(id, calib);
            }
        }
        VrRow::WorldScale => vr::set_world_scale(VR_SCALE_STEPS[idx.min(VR_SCALE_STEPS.len() - 1)]),
        VrRow::HudScale => vr::set_hud_scale(VR_HUD_STEPS[idx.min(VR_HUD_STEPS.len() - 1)]),
        VrRow::Sharpening => vr::set_sharpness(VR_SHARP_STEPS[idx.min(VR_SHARP_STEPS.len() - 1)]),
        VrRow::EdgeFade => vr::set_edge_fade_deg(VR_FADE_STEPS[idx.min(VR_FADE_STEPS.len() - 1)]),
        VrRow::ThrottleMirror => vr::set_throttle_desktop_mirror(idx != 0),
        VrRow::NoNudity => {
            let on = idx != 0;
            vr::set_no_nudity(on);
            crate::modesty::set_enabled(on);
        }
    }
    if !matches!(r, VrRow::Recenter | VrRow::WeaponCalibration | VrRow::Test(_)) && !WEAPON_ROWS.contains(&r) {
        vr::save_settings();
    }
}

fn vr_row_meta(r: VrRow) -> (&'static str, &'static str) {
    let by_hand = larp_gpu::vr::one_job_per_hand();
    match r {
        VrRow::FirstPerson if larp_gpu::vr::vivr::launched() => ("Camera Perspective", "First Person uses this mod's camera and arms, VIVR First Person those of VIVR. Allow a few seconds for the change."),
        VrRow::FirstPerson => ("Camera Perspective", "First person shows the world through the character's eyes, with your own hands. Third person shows the character from behind. F7 on the keyboard does the same."),
        VrRow::DisplayMode => ("VR Display Mode", "VR puts you inside the world. The 3D Screen choices show the game on a screen in front of you instead, from small to cinema size, which is calmer if VR makes you feel unwell."),
        VrRow::ConsoleProfile => ("Console Profile", "Which console the game thinks it runs on, from the next start on. Series X is the usual look. Series S draws simpler things far away and is faster. PS5 Pro is tuned for VR: finer textures, water and hair without the heavy ray tracing. It sets about 40 picture settings; leaving it sets them back."),
        VrRow::Resolution => ("Resolution", "How sharp the picture is, per eye. Larger is sharper and costs some frame rate and video memory."),
        VrRow::AutoResScale => ("Auto Resolution Scale", "With Resolution on Auto: how much of the size your headset asks for is drawn, in percent. Less is softer and faster. Takes effect at the next start."),
        VrRow::NativeOutput => ("Native Output", "Adds pictures in between for smoother motion: 1x adds none, 2x to 4x show that many for each one drawn. With 20 to 25 drawn a second, 3x comes closest to a 72 Hz headset. Hybrid makes them from both eyes' movement and depth. DLSS FG uses NVIDIA's frame generation; 3x and 4x need a card with Multi Frame Generation."),
        VrRow::StereoModeAdv => ("Legacy / Advanced Stereo", "Older and experimental ways of making the 3D picture, such as Depth 3D, Synced and Kestrel. Choose None to go back to the main modes."),
        VrRow::StereoMode => ("Stereo Projection", "How the 3D picture is made. Native Stereo draws both eyes for every picture. Alternate AER draws the eyes in turn, which asks less of the PC. Mono shows both eyes the same flat picture. Older modes are in VR Adv, under Legacy / Advanced Stereo."),
        VrRow::AlternateOutput => ("AER Output", "Smoother motion for each eye: 2x fills in the eye that was not drawn, 4x also adds a picture for both eyes in between. DLSS FG 4x needs a card with Multi Frame Generation."),
        VrRow::AerCabinSr => ("DLSS cabin motion", "Keeps the inside of the car steady while you drive, in the AFW and OSR modes with DLSS. Works apart from OSR's own cabin correction."),
        VrRow::AerMotionRecovery => ("AER motion recovery", "Keeps patches sharp that DLSS would otherwise start anew, where the pixels around them agree about how they moved."),
        VrRow::ReconstructionFramework => ("Reconstruction Framework", "Two ways of making the picture for the eye that was not drawn. If you see halos or wobbling, try the other one: you can switch while you play. The first moments after it look rougher."),
        VrRow::NonlinearOuter => ("Nonlinear Outer Density", "How coarse the picture gets away from the middle of the view. Mild keeps the most detail, Strong and Extreme save more work. Applies when you start from the launcher."),
        VrRow::NonlinearGrid => ("Nonlinear Grid Layout", "Where the picture gets coarser: Columns only to the left and right (faster), 2D Grid also above and below. Applies when you start from the launcher."),
        VrRow::NonlinearGaze => ("Nonlinear Gaze Tracking", "Moves the sharp area to where you look. Needs a headset with eye tracking. Applies when you start from the launcher."),
        VrRow::OfxrMode => ("Frame Gen / OFXR", "What fills the time between two pictures in Depth 3D, Synced Stereo and Mono. The DLSS-FG choices make new pictures: 2x at FPS Lock 1/2, 3x at 1/3. ATW Only just turns the last picture with your head."),
        VrRow::HairSync => ("Hair Synchronization", "Reads the colour of hair earlier, so that it flashes less. It does not move the hair."),
        VrRow::AdaptiveCrowd => ("Adaptive Crowd & Traffic", "While the frame rate is too low and Adaptive LOD is not enough, fewer new people and cars appear. They come back slowly once the frame rate holds."),
        VrRow::AdaptiveLod => ("Adaptive LOD", "Draws less grass and fewer small objects while the frame rate is too low for your headset, and brings them back when it holds. Graphics settings you fixed yourself stay as they are."),
        VrRow::SharedMotion => ("Spray, Sparks and Wind", "Native Stereo only. Moves water spray, sparks, dust and the wind once for both eyes, so that both see the same and at the right speed. Off, each eye has its own drops, twice as fast."),
        VrRow::WaterDepth => ("Water and Marks", "Native Stereo only. True Depth shows waves, foam and the ground under water at their real distance, and lays blood, dirt and bullet holes on the ground and shadows on shop glass. Flat is how it was before: flat water, and marks and shadows that float."),
        VrRow::NativeDeferLists => ("Parallel Drawing", "Native Stereo only. Spreads the work of preparing both eyes over more of the processor. Best with all CPU cores chosen in the launcher. Does not change the picture."),
        VrRow::PacingTrace => ("Pacing diagnostics", "Writes timing details to the log, for finding out why something stutters. Leave it off for playing."),
        VrRow::FreePairs => ("More Than 30 Pairs a Second", "Native Stereo only. The game allows 60 pictures a second, and each eye takes one, which makes 30 for both. On: indoors and in quiet places it may draw more than that. Works with the frame-rate cap at 60; a lower cap stays as it is."),
        VrRow::LateTick => ("Low Input Delay", "Native Stereo only. Reads your head, hands and sticks just before each picture needs them instead of a frame early, so the game answers sooner. Does not change the picture."),
        VrRow::HudFollow => ("HUD follow", "How the map and messages move when you turn your head. Head: they stay in front of you. Lazy: they follow large turns smoothly. Room: they stay where you recentered."),
        VrRow::CameraPrediction => ("Camera Motion Prediction", "Experimental. Guesses how the game's camera moves next, for Hybrid and PureDark AFW. Turn it off if you notice edges shimmer."),
        VrRow::HeadLead => ("Head Latency Compensation", "Experimental, Native Stereo only. Draws each picture for where your head will be when you see it, so that the edge of the view keeps up with fast turns. Try Half if the view overshoots when you stop."),
        VrRow::LateWarp => ("Late Head Warp", "Native Stereo with DLSS only. Moves each picture to where your head is just before you see it, so that leaning and walking around keep up with you. Fills the edge that a fast turn uncovers."),
        VrRow::HandLead => ("Hand Prediction", "On foot the game draws your hands where they will be when you see the picture, not where they were. Off: they follow a little later, but never move too far."),
        VrRow::HandBackground => ("Background Behind Hands", "With Late Hands: what is behind your hands is remembered from the pictures before, so it is there already when a hand moves away. Off: it is filled in from around the hand."),
        VrRow::LateHands => ("Late Hands", "With Late Head Warp: your hands and weapons are shown where the controllers are just before you see the picture, and the crosshair goes with them. Costs a little frame rate while they move."),
        VrRow::CleanEdges => ("Moving Edges", "In the pictures in between. Clean: each point goes exactly where the game moves it, so that no bright bits stand along the edges of what moves. Both Eyes: what comes out from behind something near is also taken from the other eye, where that one sees it already, instead of guessed. Before: points are searched for, as it was until now."),
        VrRow::ExactFrames => ("Pictures In Between", "With Native Output Hybrid. By the Game's Motion: everything stands where the game says it was between two drawn pictures, so that nothing smears or tears beside a roof or a mirror while you drive. It also leaves the card more time to draw. Ahead: each drawn picture is shown at once and carried on from there, which takes away delay, but what comes out from behind something near is guessed. Searched For: found by comparing two pictures, as before."),
        VrRow::ViewTilt => ("View Tilt", "Native Stereo only. Headsets show more ground than sky, but the game draws as much of both. This leaves out the sky that you cannot see, which saves some work and video memory at the same sharpness."),
        VrRow::AfwNear => ("Disable AFW up close", "PureDark AFW and Kestrel Hybrid. Things nearer than this come from each eye's own last picture. Removes halos and trails around hands and close objects, but may make them judder."),
        VrRow::AfwNearVeh => ("Disable AFW in Vehicle", "PureDark AFW and Kestrel Hybrid. The same inside vehicles only, up to 1.35 m: the cabin and mirrors come from each eye's own picture. On foot nothing changes."),
        VrRow::HybridFill => ("Hybrid edge fill (experimental)", "Experimental. Looks in both eyes for the background that appears at the edges of near things. PureDark's own AFW is not changed."),
        VrRow::HybridReflect => ("Mirror & reflection fix", "PureDark AFW and Kestrel Hybrid. Keeps mirrors, windshields and reflections from jumping sideways in the eye that was not drawn. Debug tints what was fixed magenta and what was not cyan."),
        VrRow::HybridDebug => ("Kestrel debug view", "For finding halos in Kestrel Hybrid. No reconstruction: both eyes show the same flat picture; a halo that stays is not Kestrel's. Color paths: red/blue filled from the side, magenta/cyan from this eye's last picture, green far, yellow near."),
        VrRow::WeaponCalibration => ("Weapon Calibration", "Moves and turns a weapon in your right hand until it sits right. Hold the weapon, then open this. Every weapon keeps its own values."),
        VrRow::VirtualStock => ("Virtual Stock", "Steadies the aim while you hold a weapon with both hands. Higher is steadier; fast turns stay direct."),
        VrRow::ManualReload if by_hand => ("Manual Reload", "Take a new magazine from your left pocket with the left grip and lift it to the weapon. An empty weapon drops the old one by itself, else press B. Then draw the slide or bolt, or press B. Exact: nothing helps your hand."),
        VrRow::ManualReload => ("Manual Reload", "The right stick's click drops the magazine or opens the cylinder. Take a new load from your left pocket with the left trigger and lift it to the weapon. With an empty chamber draw the slide, or click again; a click closes a cylinder. Exact: nothing helps your hand."),
        VrRow::WeaponFingers => ("Weapon Hand Poses", "Fingers close around each weapon, its foregrip, magazine and slide."),
        VrRow::HandFingers => ("Fingers Follow Yours", "Your fingers in the game do what yours do on the controllers. Lift the index finger off the trigger to point, lift the thumb for a thumbs up, squeeze the grip to close the hand. With a gun, the index finger lies along it until you touch the trigger."),
        VrRow::PistolSpin => ("Spin Pistols", "Flick your wrist up or down with a pistol in your hand and it comes loose and spins on your finger. Keep it going with your wrist. Squeeze the grip or the trigger to catch it."),
        VrRow::BarrelShots => ("Shots From Barrel", "On: bullets go where the weapon's own sights point, and the red crosshair is there, too. Off: on foot they start at your eyes, as on a flat screen, so they land about a foot above the sights."),
        VrRow::AimDot => ("Crosshair", "Where the weapon points, in red, as far away as what you aim at. Turn it off to aim with the sights alone."),
        VrRow::PhoneControls if by_hand => ("Phone Controls", "Only for the Classic buttons. With One Job Per Hand choose the hand under Phone."),
        VrRow::PhoneControls => ("Phone Controls", "Right Stick: the phone's D-Pad while you hold it. B Opens: on foot with empty hands, tap B for the phone, twice for the map, hold it for B."),
        VrRow::PhoneSize => ("Phone Size", "How large the phone in your hand is drawn. A larger one also sits further from the hand."),
        VrRow::PhoneTouch => ("Touch the Phone", "Work the phone with a finger of your other, empty hand: stroke the screen to move, tap it to open, tap the phone's own button below the screen to go back. The finger points by itself near the phone."),
        VrRow::CarMirrors => ("Car Mirrors", "Turned to You: the mirrors follow your head and show both eyes the road behind you. Curved: they show nearly twice as much of it, and smaller, as real side mirrors do. As Built: the title aims the one in the middle when you get in."),
        VrRow::HandGrab => ("Pick Up Things", "With One Job Per Hand. Reach for a loose thing with an empty hand: the controller buzzes. Close the grip to take it, let go to put it down, let go in a swing to throw it. What is fixed to the world stays."),
        VrRow::HandDoors => ("Doors by Hand", "With One Job Per Hand. Take a door with an empty hand and close the grip: it follows your hand. Or push it open. A locked door stays shut; where the game offers to break it open, hit it hard. Off: doors open as you walk into them, which they always do."),
        VrRow::HandThrottle => ("Boat Throttle", "Close a grip at the lever beside the wheel of a boat and push it forward to go, pull it back to slow down and go astern. It stays where you leave it. A trigger or the left stick takes over from it. Off: only they drive."),
        VrRow::HandPaddle => ("Paddle By Hand", "Kayak: close both grips at the paddle and pull a blade back through the water: the kayak goes ahead and turns away from that side. Push it forward through the water to brake. Inflatable: pull your open hands back beside it. A trigger or the left stick paddles the game's way. Off: only they do."),
        VrRow::HandPeople => ("People by Hand", "With One Job Per Hand and empty hands. Close a grip on someone to grab them, and swing the other hand to hit them. Someone knocked out: a short squeeze searches them. Keep squeezing to hold them by that arm or leg and drag them along, or to lift them onto your shoulder."),
        VrRow::HandFists => ("Real Punches", "With empty hands. Hold a trigger to make a fist and hit someone: the punch lands where your hand does, and a fast one hurts more. Hold both fists up before your face to block. Off: a swing only starts the game's own punch."),
        VrRow::Test(tool) => (tool.about().0, tool.about().1),
        VrRow::HandBlades => ("Real Blades", "A knife or a club in your hand hits where it touches someone, and a fast swing hurts more. No button needed. X is still the game's own attack, also against cars and windows. Off: hold the trigger and swing, and the game strikes."),
        VrRow::HandFishing => ("Real Fishing", "At the water hold the left trigger, swing the rod back and then forward: that casts. Then your left hand has it: close the right grip at the crank and turn it. One short shake is a nibble. When it shakes on, jerk the rod up. Off: the right trigger casts, the right stick reels in."),
        VrRow::HandThrows => ("Real Throws", "Grenades, bottles and knives fly where your hand points when you pull the right trigger and let go. Swing your arm as you let go and they fly that way: the faster, the further. Off: they fly to where you look, as in the game."),
        VrRow::KnifeGrip => ("Knife Grip", "Point Forward: the blade stands up and ahead out of your fist. As the Game: it points down, for stabbing from above."),
        VrRow::GunThreat => ("Pointing Threatens", "Point a gun at someone and they notice: the game takes aim for as long as it is on them. Off: hold the left trigger to aim."),
        VrRow::PeopleStagger => ("People Stagger", "Run into someone, or they into you, and they stumble: the faster, the harder. At a walk you only stop. Off: people stand like posts."),
        VrRow::HandClimb => ("Ladders by Hand", "With One Job Per Hand. Walk up to a ladder to get on it. Then close a grip and pull your hand down to climb, hand over hand. Push it up to go down. The left stick works as well."),
        VrRow::HandGestures => ("Gestures", "With empty hands, look at someone and wave with an open hand: you greet them, or calm them down. Raise a hand with its back to them and pull its trigger: you give them the finger."),
        VrRow::HandChute => ("Parachute By Hand", "You have one when you leave an aircraft high up. Close a grip and pull down: it opens. Both grips then hold the steering lines: pull the left one to turn left, the right one to turn right, both to brake. The view turns with it, unless you choose that it stays."),
        VrRow::HandSwim => ("Swim With Your Arms", "In the water, pull your hands back towards you to swim where you look. Keep pulling to go faster. The left stick works as well."),
        VrRow::HandGoods => ("Goods on Shelves", "On: small things the game keeps fixed in place, like the goods in a shop, can be picked up too. What stands on them comes loose with them. Off: only things that already lie loose. Needs Pick Up Things."),
        VrRow::HandMarks => ("Mark What You Can Take", "With empty hands, a small white hand shows on things next to you that you can pick up. It turns pink when you can reach it: close the grip there. Needs Pick Up Things."),
        VrRow::HandFood => ("Eat with Your Hand", "With food or a drink in your hand, bring it to your mouth: each time you take a bite or a sip."),
        VrRow::Holsters => ("Holsters", "Each Its Own: pistols at your right hip, long guns behind your right shoulder, a second one on the other side, knives and grenades at your left hip. Close the right grip where it buzzes to draw. With a weapon in the hand it goes back, or to an empty place, where it stays from then on."),
        VrRow::DrawAnywhere => ("Draw a Weapon", "Only at Its Place: an empty hand draws at your hip or shoulder and nowhere else, also in a car. Anywhere: a short squeeze of the right grip draws the last weapon wherever your hand is. Putting it away works everywhere, and the grip held opens the weapon wheel."),
        VrRow::WheelLaser => ("Weapon Wheel Laser", "While the weapon wheel is open, point at what you want with the right controller and let go of the grip. The right stick works as well."),
        VrRow::VehicleForward => ("Face Forward in Vehicles", "When you get into a vehicle, the way you look at that moment becomes straight ahead in it, so you never sit there turned to the side."),
        VrRow::VehicleHands => ("Hands in Vehicles", "Yours: your hands go where you hold them. Close a grip at the steering wheel to take hold of it and steer. Anywhere else the left grip is the phone and the D-pad, the right one your weapon. On the Wheel: they stay on it until you take out the phone or a weapon."),
        VrRow::StickDrives => ("Drive With the Left Stick", "Push the left stick forward to drive and pull it back to brake and to reverse, as well as with the triggers. That leaves the triggers to your weapon."),
        VrRow::BikeLean => ("Lean to Steer", "On a motorcycle, lean your head and body to the side and it turns there, on top of the stick and your hands. Straight ahead is how you sat when you got on."),
        VrRow::PlaneLean => ("View Leans With Planes", "In a plane the view banks and pitches with it, as if you sat in it. Off: the horizon stays level."),
        VrRow::VehicleLean => ("View Leans With Others", "The same in cars, on motorcycles, in boats and helicopters. Off: the horizon stays level, which is easier on the stomach. Leaning to steer a motorcycle is a setting of its own."),
        VrRow::LaserMenu => ("Menu Laser Pointer", "Point at this menu with the right controller: the trigger chooses, the right stick scrolls."),
        VrRow::WeaponSeat => ("Gun Grip", "As the Game Holds It: the web of your thumb lies on the back of the grip and the barrel is in line with your forearm. Earlier versions tilted the barrel down by 10 degrees. Shots go where the barrel points."),
        VrRow::HeldSize => ("Held Item Size", "How large weapons, binoculars and other things in your hands are drawn."),
        VrRow::PistolSize => ("Pistol Size", "How large pistols and revolvers are drawn in your hand, on top of Held Item Size. The grip stays where it is."),
        VrRow::SnapTurn => ("Turning", "On foot in first person. Smooth: for as long as you hold the right stick. In degrees: each push turns you by that much at once, which makes fewer people dizzy. Your own head always turns the view as well."),
        VrRow::Tunnel => ("Narrow View While Moving", "Darkens the edge of the view while a stick walks or turns you, and opens it again when you stop. Against dizziness."),
        VrRow::BodyTurn => ("Body Follows Head", "Turns your body after your head, so that your shoulders stay behind your hands: past 45 degrees to a side, or always."),
        VrRow::RevolverReload => ("Revolver Reload", "Round by round, each into its own chamber, or all of them in one go as with a speedloader."),
        VrRow::WeaponRecoil => ("Weapon Recoil", "Each shot throws the weapon up and back in your hands. Held with both it stays steadier."),
        VrRow::ScopeUpright => ("Scope Crosshair", "Always Upright: the lines in a rifle's scope stay straight when your hand tilts the rifle to the side, which is easier to aim with. Turns With the Rifle: they tilt as on a real one. The same at your eye and with the left grip."),
        VrRow::RifleScope => ("Rifle Scope", "How you look through a rifle's scope. At Your Eye: raise it. Left Grip: hold the grip at the front of the rifle. The left trigger works with both. As the Game Has It: it follows your head. Needs Native Stereo."),
        VrRow::ScopeZoom => ("Scope Zoom", "How much a rifle's scope enlarges. In the game most go from 3x to 7x and the Fairview FF-50 from 5x to 12x. In the scope, left grip + left stick up changes between the two."),
        VrRow::ScopeDamping => ("Scope Damping", "Holds back the trembling of your hands while you look through a scope, which enlarges it. When you turn the rifle quickly it follows at once. More percent is calmer."),
        VrRow::Scope3d => ("Game's Scope: 3D", "The Game's Own Scope View, for when Rifle Scope does not work or is set to As the Game Has It. As Without It: things look as far apart as they do beside the scope. Full Depth is stronger than that and can strain the eyes."),
        VrRow::ScopeStab => ("Game's Scope: Steady", "The Game's Own Scope View. Head, Slower: it turns less than your head, as much as it enlarges. Head, Calm: trembling is held back more and quick turns follow. Right Stick Only: your head does not move it."),
        VrRow::ScopePitch => ("Game's Scope: Height", "The Game's Own Scope View. Aims it lower (-) or higher (+) than your head looks when you raise it, for how the headset sits on your face."),
        VrRow::ScopeDof => ("Game's Scope: Focus", "The Game's Own Scope View. What is at the crosshair is sharp, and what is much nearer or farther away is blurred."),
        VrRow::ScopeDetail => ("Game's Scope: Detail", "The Game's Own Scope View. Loads finer textures and models for far away while you look through it. Takes more video memory for that time."),
        VrRow::WeaponDamping => ("Weapon Damping", "Holds back the trembling of your hands in every gun you aim without a scope. When you turn it quickly it follows at once. More percent is calmer."),
        VrRow::RifleBolt if by_hand => ("Rifle Bolt", "Bolt-action rifles, with Manual Reload on. To Reload: empty, pull the bolt back with the left grip and the old magazine drops; pull it once more behind the new one. After Each Shot: before every next round as well. B works it too."),
        VrRow::RifleBolt => ("Rifle Bolt", "Bolt-action rifles, with Manual Reload on. To Reload: empty, pull the bolt back with the left trigger and the old magazine drops; pull it once more behind the new one. After Each Shot: before every next round as well. A click of the right stick works it too."),
        VrRow::ReloadArrows => ("Reload Arrows", "With Manual Reload: a blue arrow shows what your left hand does next, at the weapon or toward your pocket. The practice has it on."),
        VrRow::ShotgunPump if by_hand => ("Shotgun Pump", "By hand: after each shot pull the fore-end back and push it ahead with the left hand, or press B."),
        VrRow::ShotgunPump => ("Shotgun Pump", "By hand: after each shot pull the fore-end back and push it ahead with the left hand, or click the right stick."),
        VrRow::WeaponSync => ("Weapon Sync", "Newest keeps the weapon still in your hand while you walk. If it shakes, try the other."),
        VrRow::BodyModel => ("Body Model", "New Arms: shoulders, elbows and forearms that move like your own. New Arms + Body: also a body that leans and squats with you, with its feet on the ground. Old Arms are the earlier ones."),
        VrRow::LeftHandAims => ("Left Hand Aiming", "How much the left hand turns a long gun that both hands hold. Off: only the right hand aims, the left just holds on. 100%: the barrel points from the right hand to the left. Through a scope only the right hand aims."),
        VrRow::TwoHandGrab => ("Two-Hand Grip", "Left Trigger: bring the left hand to the weapon and hold its trigger; the hand locks to the weapon until you let go. Automatic: being near is enough."),
        VrRow::WeaponForward => ("Forward / Back", "Moves the weapon along your forearm (+ = away from the wrist). It moves live while you choose."),
        VrRow::WeaponUp => ("Up / Down", "Moves the weapon up or down relative to your hand (+ = up)."),
        VrRow::WeaponRight => ("Left / Right", "Moves the weapon sideways relative to your hand (+ = right)."),
        VrRow::WeaponPitch => ("Pitch", "Tilts the muzzle (+ = up)."),
        VrRow::WeaponYaw => ("Yaw", "Turns the muzzle left or right (+ = right)."),
        VrRow::WeaponRoll => ("Roll", "Rolls the weapon around its barrel (+ = clockwise seen from behind)."),
        VrRow::SupportForward => ("Left Hand: Forward / Back", "Moves the left hand along the barrel while it holds the weapon (+ = toward the muzzle). Grip the weapon with both hands to see it."),
        VrRow::SupportUp => ("Left Hand: Up / Down", "Moves the left hand up or down on the weapon (+ = up)."),
        VrRow::SupportRight => ("Left Hand: Left / Right", "Moves the left hand sideways on the weapon (+ = right)."),
        VrRow::SupportPitch => ("Left Hand: Pitch", "Tilts the left hand on the weapon (+ = fingers up)."),
        VrRow::SupportYaw => ("Left Hand: Yaw", "Turns the left hand on the weapon (+ = right)."),
        VrRow::SupportRoll => ("Left Hand: Roll", "Rolls the left hand around the barrel, to bring the palm under the weapon (+ = clockwise seen from behind)."),
        VrRow::WeaponReset => ("Reset", "Returns this weapon and the left hand on it to the default grip. Press it again right after to undo that."),
        VrRow::WeaponSave => ("Save", "Every change is saved by itself; this writes the file once more. It is weapon_calibration.ini beside larp.exe. To share it, others copy it into their own mod folder."),
        VrRow::WristPitch => ("Wrist Pitch", "Tilts both hands up or down until they match how you hold the controllers. Negative is down, positive is up. Aiming does not change."),
        VrRow::TrackedHands => ("6DoF Motion Controls", "On: your arms follow the controllers in first person on foot. External mod: a body mod in the mods folder moves body, arms and guns instead."),
        VrRow::FgBackend => ("Frame Generation", "What makes the pictures in between: OFA measures how the picture moves, DLSS FrameGen is NVIDIA's frame generation."),
        VrRow::OfaResolution if larp_gpu::vr::stereo_mode() == ALTERNATE_AER_INDEX as u32 => ("Hybrid Resolution", "How finely movement is measured for the pictures in between. 50% is more exact, 25% asks less of the card. Both eyes keep their full size."),
        VrRow::OfaResolution => ("OFA Resolution", "How finely movement is measured for the pictures in between. 50% is more exact, 25% asks less of the card."),
        VrRow::FgHalfLock if larp_gpu::vr::stereo_mode() == 5 => ("Multiplier", if larp_gpu::vr::framegen::backend() == 0 {
            "DLSS supports 2x. The 3x option requires an RTX 50 series GPU."
        } else {
            "2x, 3x and 4x add one, two or three frames per rendered frame."
        }),
        VrRow::FgHalfLock => ("DLSS Framegen", "Shows 2 or 3 pictures for each one drawn, in step with the headset: at 90 Hz, 2x draws 45 a second and 3x draws 30. 3x needs an RTX 50 card."),
        VrRow::FoveatedDlss => ("CheekyFoveated DLSS", "Runs DLSS only in the middle of the view, or where you look with eye tracking, which saves a lot of work. The smaller the middle, the faster, and the more of the edge gets softer."),
        VrRow::CheekyPeriphDlaa => ("Cheeky Peripheral DLAA", "Smooths the picture outside the Cheeky middle at half its size. Takes about 400 to 600 MB more video memory; Off takes none."),
        VrRow::DlssNr => ("Cheeky DLSS-NR", "An extra NVIDIA pass that sharpens and cleans the middle of the view. Costs much speed, and needs nvngx_dlssnr.dll in the dlss folder or the driver."),
        VrRow::DlssNrStyle => ("DLSS-NR Style", "Which look the DLSS-NR pass above gives the picture: Standard, Natural or Cinematic."),
        VrRow::Vrs => ("VR Variable Rate Shading", "Draws the edges of the view more coarsely, where you see less detail. Follows your eyes on a headset with eye tracking. Performance saves the most. Does nothing below 1280 x 720 per eye."),
        VrRow::RayTracing => ("VR Ray Tracing", "Real reflections, shadows and bounced light. Full is the console's own. The next two leave parts of it out, Off leaves out all of it: the fastest and plainest."),
        VrRow::RtPerEye => ("FIX RT GI and Reflection flickering", "Stops ray-traced light and reflections from flickering by keeping a history for each eye. Takes about 0.4 to 1.5 GB more video memory and a little speed: turn it off on a card with 8 to 12 GB."),
        VrRow::AsymAer => ("Asymmetric AER", "Alternate AER only. Points each eye's camera the way the headset's lens sits: about 15% fewer wasted pixels and a sharper picture, for no extra video memory."),
        VrRow::RtHistoryFix => ("RT Stereo History Fix", "AER and Synced Stereo only. Shortens the history of ray-traced light, so that one eye's picture does not ghost into the other. With GI as well, shadows get grainier."),
        VrRow::RtReflHistory => ("RT Reflection History", "How many pictures ray-traced reflections are smoothed over. 4 gives clean water with little ghosting, 1 does not smooth at all. Needs RT Stereo History Fix."),
        VrRow::TimeOfDay => ("Time of Day", "Sets the game's clock to morning, afternoon, evening or night at once."),
        VrRow::PerfOverlay => ("Frame Rate Counter (F9)", "Shows the frame rate inside the headset. Small is one line, Medium shows everything. F9 on the keyboard does the same."),
        VrRow::MenuScreen => ("Menu & Cutscene Screen", "How large the floating screen for the game's own menus and cutscenes is. Smaller is easier to take in at once. Follow Game FOV is the old behaviour."),
        VrRow::MenuInWorld => ("This Menu", "In the World: it hangs before you in the live game, and stays there when you look around. Look away for a moment and it comes after you. Flat Screen: the world goes away while it is open."),
        VrRow::Fov => ("FOV", "How much of the world is drawn. Whole View fills your headset. A smaller number is sharper, but the edges of the view are only a guess then."),
        VrRow::AimHud3d => ("3D Aim HUD", "AFW and OSR only. While you aim on foot or with Vehicle Head Aim, the crosshair sits as far away as the target, so that you do not see it double."),
        VrRow::VehicleHeadAim => ("Vehicle Head Aim", "Only for playing with a gamepad. With a weapon out in a vehicle you aim by looking at the target. Put the weapon away to look around freely."),
        VrRow::AimEye => ("Aiming Eye", "While you hold LT in first person, this eye sees exactly what the game's camera sees, so that sights and red dots line up. Choose your dominant eye. With a weapon in your own hand it is only for Depth 3D and the game's own scope view."),
        VrRow::HandMarkers => ("VR Hand Markers", "Shows a small ball at each controller and a short pointer on the right one, so that you can see where your hands are."),
        VrRow::MotionControls => ("Controller Aim", "With a weapon out in first person, the gun points where your right controller points. Needs 6DoF Motion Controls set to On."),
        VrRow::ButtonLayout => ("Button Layout", "One Job Per Hand: the right hand holds the weapon and its grip draws it. The left hand steers, holds the phone, and is the D-pad while you hold its grip. Classic: the buttons as they were before. The page Learn shows every button of the one you choose."),
        VrRow::CutsceneView => ("Cutscenes", "True Size: people are as large as in life and you look around as you like. Flat Screen: the film as its makers framed it, on a screen that stands still. Wide Screen: as before, a wide 3D picture in which everything is smaller."),
        VrRow::PhoneHand => ("Phone", "With One Job Per Hand. Left Hand: left grip + left stick up takes it out, the same grip and stick move on it, a click of that stick or A selects, Y or B goes back. Right Hand, B Opens: tap B with empty hands, the right stick moves on it, A selects, B goes back. Twice B is the map in both."),
        VrRow::HandSteering => ("Steering By Hand", "Take hold of the wheel with a grip and move your hand. Left hand: forward or up steers right, back or down steers left. The right hand does the opposite, and both together turn the wheel. Let go to drive straight. More percent: a smaller move steers more. The left stick steers too."),
        VrRow::FlightHands => ("Flying, Hands", "Which hand has the stick, and which one the power. As in the Cockpit: the right hand has the stick, but in planes where you sit on the left the throttle is between the seats. There the left hand has the stick and the right one the power."),
        VrRow::HandFlying => ("Flying By Hand", "Hold the right grip and tilt your hand: that is the stick. Hold the left one and move your hand for the power: up and down in a helicopter, forward and back in a plane. With both, the right trigger shoots. X and B turn the nose. More percent: a smaller move is enough. Off: only buttons."),
        VrRow::DpadMod if by_hand => ("D-Pad Modifier", "Only for the Classic buttons, and in aircraft. With One Job Per Hand you hold the left grip and use the left stick as the D-pad. In an aircraft you hold what is chosen here instead."),
        VrRow::DpadMod => ("D-Pad Modifier", "Turns the left stick into the game's D-pad while you hold it. Idle Right Stick: never while turning. Right Stick Click: a short click still reaches the game. Off: only a gamepad's own D-pad."),
        VrRow::Recenter if larp_gpu::vr::level_recenter() => ("Recenter VR View", "Makes the way you look now straight ahead and your place now the middle, and keeps the horizon level. At any time in the game: hold both grips and press Y (LB + RB + Y on a gamepad, or F8)."),
        VrRow::Recenter => ("Recenter VR View", "Makes the way you look now straight ahead. At any time in the game: hold both grips and press Y (LB + RB + Y on a gamepad)."),
        VrRow::WorldScale => ("World Scale", "How far apart your eyes are in the game. 1.00x is life size. More makes the world look smaller and its depth stronger, less does the opposite."),
        VrRow::HudScale => ("VR HUD Scale", "Moves the map, messages and the F9 overlay from the edges towards the middle of the view, where you can read them. Lower is closer to the middle."),
        VrRow::Sharpening => ("VR Sharpening", "Makes edges in the picture crisper. Too much gives them bright rims."),
        VrRow::EdgeFade => ("VR Edge Vignette", "Softens the outer edge of the view, by this many degrees. While you play, Late Head Warp takes its place."),
        VrRow::ThrottleMirror => ("Monitor Picture", "What the right eye sees, on the monitor. Smooth is for someone who watches or records; twice a second leaves the headset a little more speed."),
        VrRow::NoNudity => ("No Nudity (CERO)", "Turns on the game's own filter for nudity and keeps the English language."),
    }
}

const AIM_SENS_STEPS: &[f32] = &[
    0.0004, 0.0006, 0.0008, 0.0010, 0.0012, 0.0015, 0.0018, 0.0022, 0.0026, 0.0030, 0.0040, 0.0050,
    0.0060,
];

const STICK_SENS_STEPS: &[f32] = &[0.045, 0.075, 0.100, 0.135, 0.175, 0.220, 0.280, 0.350];

#[derive(Clone, Copy, Debug, PartialEq)]
enum ControlRow {
    PadSetting(usize),
    AimSensitivity,
    StickSensitivity,
    InvertY,
    SprintMode,
    KeyboardDriving,
    VehicleAutoCenter,
    NativeActions,
    WheelWeaponSwitch,
    AutoPadLayout,
    PromptStyle,
    Bind(usize),
    ResetDefaults,
}

fn control_rows(s: &State) -> Vec<ControlRow> {
    let mut rows: Vec<_> = on_page(s, CONTROLS_PAGE).into_iter().map(ControlRow::PadSetting).collect();
    rows.extend([
        ControlRow::AimSensitivity,
        ControlRow::StickSensitivity,
        ControlRow::InvertY,
        ControlRow::SprintMode,
        ControlRow::KeyboardDriving,
        ControlRow::VehicleAutoCenter,
        ControlRow::NativeActions,
        ControlRow::WheelWeaponSwitch,
        ControlRow::AutoPadLayout,
        ControlRow::PromptStyle,
    ]);
    for i in 0..mnk::CONTROLS.len() {
        rows.push(ControlRow::Bind(i));
    }
    rows.push(ControlRow::ResetDefaults);
    rows
}

#[cfg(test)]
pub(crate) fn first_binding_row() -> usize {
    let s = state();
    control_rows(s.as_ref().unwrap()).iter().position(|r| matches!(r, ControlRow::Bind(0))).unwrap()
}

fn nearest_idx(steps: &[f32], cur: f32) -> usize {
    steps
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - cur).abs().total_cmp(&(*b - cur).abs()))
        .map_or(0, |(i, _)| i)
}

#[derive(Debug)]
struct Rebind {
    control_idx: usize,
    /// Wait for the Enter/A press that started rebinding to be released first.
    wait_release: bool,
    /// A key already down when capture starts is not the player's next press.
    ignored: Vec<u8>,
}

impl Rebind {
    fn next_key(&mut self, raw_vks: &[u8]) -> Option<u8> {
        self.ignored.retain(|key| raw_vks.contains(key));
        let mut fresh = raw_vks.iter().copied().filter(|vk| *vk != 0 && !self.ignored.contains(vk));
        fresh.clone().find(|&vk| !matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)).or_else(|| fresh.next())
    }
}

struct CloseHold {
    /// Only closing buttons held continuously since close can outlast the deadline.
    sources: u32,
    deadline: Instant,
}

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; PAGE_COUNT],
    top: [usize; PAGE_COUNT],
    /// The first page lists the settings from A to Z and not by what they are about.
    by_name: bool,
    /// While a value is being chosen: the one shown, its index in the
    /// option's picks (0 the default on settings pages).
    edit: Option<usize>,
    /// Present only while the FOV row is visible on HDR & FX.
    slider: Option<fov::Slider>,
    /// While listening for a key or Mouse1..Mouse5 click to rebind.
    rebind: Option<Rebind>,
    /// What was held at the last poll.
    held: u32,
    back_ids: [u64; BACK_PADS],
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    swallow: Option<CloseHold>,
    /// A line for the next panel (status / feedback note).
    note: Option<String>,
    /// The advisor's generation the `Limiter:` row was drawn at
    /// (`larp_gpu::overlay::advisor::generation`).
    limiter_seen: u64,
    /// While Weapon Calibration is open: the VR page's cursor and top to return to.
    weapon_menu: Option<(usize, usize)>,
    /// It was opened from the first page and goes back there.
    weapon_from_start: bool,
    pointer: pointer::Pointer,
    /// The weapon in hand when the submenu was last drawn.
    weapon_seen: u32,
    /// The weapon being adjusted live.
    weapon_edit: Option<u32>,
    /// A weapon that was just reset, as it was before.
    weapon_reset: Option<(u32, [i16; larp_gpu::vr::WEAPON_CALIB_FIELDS])>,
    choices: choice::Choices,
    /// Practising the controls, and what a new player is told first.
    lesson: learn::Lesson,
}

/// Split `[picture]` only in F10. New settings stay on Picture unless routed here.
fn picture_page(key: &str) -> usize {
    match key {
        "hdr" | "hdr_peak_brightness" | "hdr_black_level" | "hdr_brightness" | "hdr_paper_white"
        | "gamma" | "first_person" | "first_person_fov" | "depth_of_field" | "vignette"
        | "aim_vignette" | "dark_edges" | "lens_flare" | "screen_overlay" | "heat_haze"
        | "nofilter_vignette" | "nofilter_color" | "nofilter_grain" | "nofilter_lens"
        | "weather_fix" | "motion_blur" | "motion_blur_limit"
        | "motion_blur_scale" | "scaling_mode" | "taa" | "sync_interval" | "rain_fix"
        | "panel_scale" | "perf_alerts" => HDR_FX_PAGE,
        "left_stick_sensitivity" | "left_stick_curve" | "right_stick_sensitivity" | "right_stick_curve" => CONTROLS_PAGE,
        _ => PICTURE_PAGE,
    }
}

/// The game is played with a gamepad: no controller is a hand or aims.
fn vr_gamepad() -> bool {
    larp_gpu::vr::tracked_hands() == 0 && !larp_gpu::vr::motion_controls()
}

/// Desktop-only or VR-duplicated `[picture]` keys hidden from F10 while VR is active.
fn hidden_in_vr(key: &str) -> bool {
    matches!(
        key,
        "resolution"
            | "display_mode"
            | "frame_generation"
            | "frame_generator"
            | "hdr"
            | "hdr_peak_brightness"
            | "hdr_black_level"
            | "hdr_brightness"
            | "hdr_paper_white"
            | "sync_interval"
            | "first_person"
            | "first_person_fov"
            | "panel_scale"
            // Not carried out for the headset's picture.
            | "neural_rendering"
            | "neural_rendering_scale"
            | "frame_warp"
            | "frame_warp_reach"
            | "vrs_enabled"
            // Nothing in the title reads them.
            | "desired_fps"
            | "graphics_quality_preset"
            | "texture_quality"
            | "sharpen_intensity"
    )
}

/// Visible option indices in the settings table's order.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    let vr_on = larp_gpu::vr::active();
    (0..s.opts.len())
        .filter(|&i| {
            let def = s.opts[i].def;
            if def.at_launch() || def.ini_only() || (vr_on && hidden_in_vr(def.key)) {
                return false;
            }
            match def.page {
                Page::Picture => picture_page(def.key) == page,
                Page::Untested => page == UNTESTED_PAGE,
            }
        })
        .collect()
}

fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// Hide Native when the active profile, output or backend cannot use it.
/// Recheck on confirmation too, in case the backend changed while editing.
fn hidden(def: &larp_game::settings::Setting, index: usize) -> bool {
    matches!(def.target, Target::UpscalerScale)
        && pick(index).is_some_and(|i| def.choices[i].value == 1.0)
        && !larp_gpu::dlss::native_available()
}

/// The next choice from `from` by `step` (1 or `n - 1`) of `n`, past those
/// the menu leaves out.
fn step_choice(def: &larp_game::settings::Setting, from: usize, step: usize, n: usize) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = (at + step) % n;
        if !hidden(def, at) {
            break;
        }
    }
    at
}

/// The menu's share of a poll of the input (without raw keyboard keys).
pub fn input(held: u32, anything: bool) -> bool {
    input_with_keys(held, anything, &[])
}

/// The menu's share of a poll of the input: `held` actions, `anything` pressed,
/// and `raw_vks` (currently held keyboard virtual keys for live key rebinding).
/// Returns true if the title is to get no input from this poll.
pub fn input_with_keys(held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    input_with_pad_ids(held, anything, raw_vks, [0; BACK_PADS]).0
}

/// Return full capture and the individual closing presses still hidden
/// from gameplay together, using the same poll and connection identities.
pub(crate) fn input_with_pad_ids(held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> (bool, u32) {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return (false, 0);
    };
    let taken = poll_with_pad_ids(s, held, anything, raw_vks, ids);
    (taken, s.menu.swallow.as_ref().map_or(0, |hold| hold.sources))
}

fn poll_with_pad_ids(s: &mut State, held: u32, anything: bool, raw_vks: &[u8], ids: [u64; BACK_PADS]) -> bool {
    // Retire a replaced connection permanently, even if it returns during grace.
    // Leave the navigation mask alone so uninterrupted B is still one Back edge.
    if let Some(hold) = &mut s.menu.swallow {
        for (slot, (&old, &new)) in s.menu.back_ids.iter().zip(&ids).enumerate() {
            if old != new {
                hold.sources &= !(PAD_BACK << slot);
            }
        }
    }
    s.menu.back_ids = ids;
    let mut taken = poll(s, held, anything, raw_vks);
    if ASKED.swap(false, Ordering::AcqRel) && !s.menu.open {
        open(s);
        taken = true;
    }
    learn::poll(s, Instant::now());
    taken
}

static ASKED: AtomicBool = AtomicBool::new(false);
/// Opens the menu with the next poll.
pub(crate) fn ask_open() {
    ASKED.store(true, Ordering::Release);
}

fn poll(s: &mut State, held: u32, anything: bool, raw_vks: &[u8]) -> bool {
    // Switching between Escape and B without releasing both is still one
    // Back action, but a different button must not prolong the closing press.
    let escape_pressed = held & BACK != 0 && s.menu.held & BACK == 0;
    let mut pressed = held & !s.menu.held & !BACK_SOURCES;
    if held & BACK_SOURCES != 0 && s.menu.held & BACK_SOURCES == 0 {
        pressed |= BACK;
    }
    s.menu.held = held;

    // F10 is reserved even while waiting for Enter/A to go up or capturing
    // a new binding. Neither a stuck key nor a simultaneous click can trap it.
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close_with(s, TOGGLE);
        } else {
            open(s);
        }
        return true;
    }

    // While listening for a rebind, capture the next keyboard key or Mouse1..Mouse5 click.
    if s.menu.open
        && let Some(rb) = &mut s.menu.rebind
    {
        // A fresh Escape cancels even on the exact poll that releases
        // Enter/A. Otherwise it becomes an ignored key and a later click
        // or keystroke can silently save a binding.
        if rb.wait_release && !escape_pressed {
            mnk::set_capturing_rebind(false);
            let _ = mnk::take_rebind_mouse_vk();
            if held & CONFIRM == 0 {
                rb.wait_release = false;
                rb.ignored.extend_from_slice(raw_vks);
                mnk::set_capturing_rebind(true);
            }
            return true;
        }
        let mouse = mnk::take_rebind_mouse_vk();
        let key_vk = if escape_pressed { Some(0x1b) } else { mouse.or_else(|| rb.next_key(raw_vks)) };
        if let Some(vk) = key_vk {
            mnk::set_capturing_rebind(false);
            let meta = mnk::CONTROLS[rb.control_idx];
            // The next poll uses rising edges against this poll's held mask.
            // The captured key cannot navigate or repeat until pressed again.
            s.menu.rebind = None;
            s.menu.repeat = None;
            if vk == 0x1B /* Esc */ {
                s.menu.note = Some("Rebind cancelled.".to_owned());
            } else if vk == 0x2E /* Delete */ {
                s.menu.note = Some(match mnk::set_binding(meta.key, None) {
                    Ok(path) => format!(
                        "Cleared {} (saved {}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Cleared {}, could not save ({e}).", meta.label),
                });
            } else {
                let name = mnk::vk_name(vk);
                s.menu.note = Some(match mnk::set_binding(meta.key, Some(vk)) {
                    Ok(path) => format!(
                        "Bound {} -> {name} ({}).",
                        meta.label,
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not bind {} -> {name} ({e}).", meta.label),
                });
            }
            show(s);
        }
        return true;
    }

    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == Target::FirstPerson)
    {
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if !s.menu.open {
        if let Some(hold) = &mut s.menu.swallow {
            hold.sources &= held;
            if anything && Instant::now() < hold.deadline {
                return true;
            }
            // The grace period is bounded even if Escape, F10 or a single
            // pad's B never comes up. GameInput filters just those sources.
            if hold.sources == 0 {
                s.menu.swallow = None;
            }
        }
        return false;
    }
    let now = Instant::now();
    let settled = choice::settle(s, now);
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    } else if pointer::poll(s, now) || settled {
        // What was pressed may have closed the menu.
        if s.menu.open {
            show(s);
        }
    } else if s.menu.weapon_menu.is_some() && s.menu.weapon_seen != larp_gpu::vr::current_weapon() {
        show(s);
    } else if fov::mouse(s) || s.menu.limiter_seen != advisor::generation() {
        // The `Limiter:` row follows the advisor's samples (twice a
        // second at most, only when its text changed).
        show(s);
    }
    true
}

fn open(s: &mut State) {
    if larp_gpu::vr::active() {
        s.menu.page = START_PAGE;
        (s.menu.cursor[START_PAGE], s.menu.top[START_PAGE], s.menu.by_name) = (0, 0, false);
        // While practising the first thing there is to stop.
        if s.menu.lesson.practice.is_some() {
            s.menu.page = LEARN_PAGE;
            (s.menu.cursor[LEARN_PAGE], s.menu.top[LEARN_PAGE]) = (0, 0);
        }
    }
    s.menu.open = true;
    s.menu.swallow = None;
    s.menu.pointer = pointer::Pointer::opened();
    s.menu.choices = choice::Choices::default();
    show(s);
}

fn close(s: &mut State) {
    // Opened by itself for someone new it says once more how it comes back.
    if s.menu.lesson.reminds() {
        s.menu.note = Some("Both grips + X closes this, and opens it again later. Or press the same once more.".to_owned());
        return;
    }
    close_with(s, BACK_SOURCES);
}

fn close_with(s: &mut State, sources: u32) {
    choice::finish(s);
    let (push, steps, drags) = std::mem::take(&mut s.menu.pointer.seen);
    if steps + drags > 0 || push.iter().any(|p| p.abs() > 0.2) {
        larp_gpu::vr::log_msg(&format!("vr: menu: stick at most {push:.2?}, {steps} steps by it, {drags} by dragging"));
    }
    s.menu.lesson.first = false;
    s.menu.slider = None;
    leave_weapon_menu(s);
    mnk::set_capturing_rebind(false);
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.rebind = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = Some(CloseHold {
        sources: s.menu.held & sources,
        deadline: Instant::now() + SWALLOW_MAX,
    });
    overlay::hide();
}

fn control_choice_count(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => AIM_SENS_STEPS.len(),
        ControlRow::StickSensitivity => STICK_SENS_STEPS.len(),
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::WheelWeaponSwitch => 2,
        ControlRow::SprintMode => mnk::SprintMode::ALL.len(),
        ControlRow::VehicleAutoCenter => 3,
        ControlRow::PromptStyle => mnk::PromptMode::ALL.len(),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_current_idx(row: ControlRow) -> usize {
    match row {
        ControlRow::AimSensitivity => nearest_idx(AIM_SENS_STEPS, mnk::aim_sensitivity()),
        ControlRow::StickSensitivity => nearest_idx(STICK_SENS_STEPS, mnk::stick_sensitivity()),
        ControlRow::InvertY => usize::from(mnk::invert_y()),
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .iter()
            .position(|&m| m == mnk::sprint_mode())
            .unwrap_or(0),
        ControlRow::KeyboardDriving => usize::from(mnk::keyboard_driving_setting()),
        ControlRow::VehicleAutoCenter => match mnk::vehicle_auto_center_mode() {
            AutoCenterMode::Off => 0,
            AutoCenterMode::Auto => 1,
            AutoCenterMode::On => 2,
        },
        ControlRow::NativeActions => usize::from(mnk::native_actions_enabled()),
        ControlRow::WheelWeaponSwitch => usize::from(mnk::wheel_weapon_switch_enabled()),
        ControlRow::AutoPadLayout => usize::from(mnk::auto_pad_layout_enabled()),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .iter()
            .position(|&m| m == mnk::prompt_mode())
            .unwrap_or(0),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => 0,
    }
}

fn control_choice_text(row: ControlRow, idx: usize) -> String {
    match row {
        ControlRow::AimSensitivity => {
            format!("{:.4}", AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)])
        }
        ControlRow::StickSensitivity => {
            format!("{:.3}", STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)])
        }
        ControlRow::InvertY
        | ControlRow::KeyboardDriving
        | ControlRow::NativeActions
        | ControlRow::AutoPadLayout
        | ControlRow::WheelWeaponSwitch => {
            if idx != 0 { "on" } else { "off" }.to_owned()
        }
        ControlRow::SprintMode => mnk::SprintMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::VehicleAutoCenter => match idx {
            0 => "off",
            1 => "auto (1.5s)",
            _ => "on",
        }
        .to_owned(),
        ControlRow::PromptStyle => mnk::PromptMode::ALL
            .get(idx)
            .copied()
            .unwrap_or_default()
            .as_str()
            .to_owned(),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => String::new(),
    }
}

fn apply_control_choice(s: &mut State, row: ControlRow, idx: usize) {
    let on = idx != 0;
    let saved = match row {
        ControlRow::AimSensitivity => mnk::set_aim_sensitivity(AIM_SENS_STEPS[idx.min(AIM_SENS_STEPS.len() - 1)]),
        ControlRow::StickSensitivity => mnk::set_stick_sensitivity(STICK_SENS_STEPS[idx.min(STICK_SENS_STEPS.len() - 1)]),
        ControlRow::InvertY => mnk::set_invert_y(on),
        ControlRow::SprintMode => mnk::set_sprint_mode(mnk::SprintMode::ALL.get(idx).copied().unwrap_or_default()),
        ControlRow::KeyboardDriving => mnk::set_keyboard_driving(on),
        ControlRow::VehicleAutoCenter => mnk::set_vehicle_auto_center_mode(match idx {
            0 => AutoCenterMode::Off,
            1 => AutoCenterMode::Auto,
            _ => AutoCenterMode::On,
        }),
        ControlRow::NativeActions => mnk::set_native_actions_enabled(on),
        ControlRow::WheelWeaponSwitch => mnk::set_wheel_weapon_switch_enabled(on),
        ControlRow::AutoPadLayout => mnk::set_auto_pad_layout(on),
        ControlRow::PromptStyle => mnk::set_prompt_mode(mnk::PromptMode::ALL.get(idx).copied().unwrap_or_default()),
        ControlRow::PadSetting(_) | ControlRow::Bind(_) | ControlRow::ResetDefaults => return,
    };
    s.menu.note = saved.err().map(|e| format!("Could not save bindings.ini ({e})."));
}

fn edit_setting(s: &mut State, o: usize, e: usize, act: u32) {
    if s.opts[o].def.target == Target::FirstPersonFov {
        fov::adjust(s, o, e, act);
    } else {
        choice::act(s, start::Item::Opt(o), act);
    }
}

fn act_on_controls(s: &mut State, act: u32) {
    let list = control_rows(s);
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let Some(&row) = list.get(at) else { return };
    s.menu.note = None;

    if let Some(e) = s.menu.edit {
        if let ControlRow::PadSetting(o) = row {
            edit_setting(s, o, e, act);
        } else {
            choice::act(s, start::Item::Control(row), act);
        }
        return;
    }

    if act & UP != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[CONTROLS_PAGE] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        turn_page(s, -1);
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        turn_page(s, 1);
    } else if act & CONFIRM != 0 {
        if let ControlRow::PadSetting(o) = row {
            choice::open(s, index(s.opts[o].wanted));
            return;
        }
        if !mnk::enabled() {
            s.menu.note = Some("Mouse & Keyboard inactive (check Enabled=1 or bindings.ini syntax).".to_owned());
            return;
        }
        match row {
            ControlRow::Bind(i) => {
                s.menu.rebind = Some(Rebind { control_idx: i, wait_release: true, ignored: Vec::new() });
                return;
            }
            ControlRow::ResetDefaults => {
                s.menu.note = Some(match mnk::reset_defaults() {
                    Ok(p) => format!(
                        "Reset controls to defaults ({}).",
                        p.file_name().and_then(|n| n.to_str()).unwrap_or("bindings.ini")
                    ),
                    Err(e) => format!("Could not reset bindings.ini ({e})."),
                });
            }
            _ => choice::open(s, control_current_idx(row)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }

    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

fn act_on_vr(s: &mut State, page: usize, act: u32) {
    let vr_rows = vr_rows_shown(s, page);
    let at = s.menu.cursor[page].min(vr_rows.len().saturating_sub(1));
    let row = vr_rows[at];
    let submenu = page == VR_PAGE && s.menu.weapon_menu.is_some();
    s.menu.note = None;
    if s.menu.edit.is_some() {
        choice::act(s, start::Item::Vr(row), act);
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + vr_rows.len() - 1) % vr_rows.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % vr_rows.len();
    } else if submenu && act & (LEFT | RIGHT) != 0 {
        // Left and Right adjust a value here once it is opened; the shoulders change tab.
    } else if act & (LEFT | PREV_PAGE) != 0 {
        leave_weapon_menu(s);
        turn_page(s, -1);
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        leave_weapon_menu(s);
        turn_page(s, 1);
    } else if act & CONFIRM != 0 {
        if matches!(row, VrRow::WeaponCalibration | VrRow::WeaponReset | VrRow::WeaponSave) {
            vr_apply(s, row, 0);
        } else if matches!(row, VrRow::Recenter) {
            larp_gpu::vr::recenter();
            s.menu.note = Some(if larp_gpu::vr::level_recenter() {
                "Recenter requested. Look forward with tracking active."
            } else {
                "VR view recentered."
            }.to_owned());
        } else if weapon_field(row).is_some() {
            let id = larp_gpu::vr::current_weapon();
            if id == 0 {
                s.menu.note = Some(NO_WEAPON.to_owned());
            } else {
                s.menu.weapon_edit = Some(id);
                choice::open(s, vr_current_idx(s, row));
            }
        } else {
            choice::open(s, vr_current_idx(s, row));
        }
    } else if act & BACK != 0 {
        if !submenu {
            close(s);
            return;
        }
        leave_weapon_menu(s);
        if std::mem::take(&mut s.menu.weapon_from_start) {
            s.menu.page = START_PAGE;
        }
    }
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let visible = if page == VR_PAGE && s.menu.weapon_menu.is_some() { WEAPON_VISIBLE } else { VISIBLE };
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + visible {
        *top = at + 1 - visible;
    }
}

fn act_on(s: &mut State, act: u32) {
    if s.menu.edit.is_some() && act & (PREV_PAGE | NEXT_PAGE) != 0 {
        choice::finish(s);
    }
    let page = s.menu.page;
    if matches!(page, START_PAGE | LEARN_PAGE) {
        start::act(s, act);
        return;
    }
    if page == CONTROLS_PAGE {
        act_on_controls(s, act);
        return;
    }
    if page == VR_PAGE || page == VR_ADV_PAGE {
        act_on_vr(s, page, act);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        edit_setting(s, o, e, act);
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        turn_page(s, -1);
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        turn_page(s, 1);
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => {
                let opt = &s.opts[o];
                let current = index(opt.wanted);
                // A saved Native may have come from a different profile.
                // Open on the effective choice without overwriting the file.
                let at = if hidden(opt.def, current) {
                    index(opt.def.choices.iter().position(|c| c.text == "quality"))
                } else {
                    current
                };
                choice::open(s, at);
            }
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
// A native camera choice also releases VIVR's scripted camera. VIVR
// observes skeletal_ik on disk, including when F7 bypasses vr_apply.
fn release_vivr(target: Target) {
    use larp_gpu::vr;
    if target == Target::FirstPerson && vr::vivr::selected() {
        vr::set_tracked_hands(u32::from(crate::firstperson::on()));
        vr::set_motion_controls(std::env::var_os("LARP_VIVR_PREVIOUS_AIM").is_none_or(|v| v != "0"));
        vr::save_settings();
    }
}

fn change(s: &mut State, o: usize, to: Pick) {
    change_at(s, o, to, false);
}

/// The same. `start`: the running game keeps what it has.
fn change_at(s: &mut State, o: usize, to: Pick, start: bool) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        // VIVR temporarily disables the native camera without changing the file.
        if opt.def.target == Target::FirstPerson {
            super::ours(opt.def.target, opt.written());
            release_vivr(opt.def.target);
        }
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    let text = to.map_or("default", |i| def.choices[i].text);
    if let Err(e) = save_choice(&s.path, &mut s.file, def, text) {
        // The FOV slider previews before confirmation. All other choices
        // remain unapplied until the save succeeds, so retry stays possible.
        if def.target == Target::FirstPersonFov {
            super::ours(def.target, opt.written());
        }
        s.menu.note = Some("Could not save settings.ini. Check file access and try again.".into());
        tracing::warn!(path = %s.path.display(), %e, "settings: menu choice not saved");
        return;
    }
    opt.wanted = to;
    let saved = format!("written to {}", s.path.display());
    let when = match if start { When::Start("the console") } else { opt.when(s.live) } {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    release_vivr(def.target);
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("now", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("restart", Tone::Later),
    }
}

/// Two bracket columns and one space after each tab's name.
fn tab_columns(tab: usize) -> std::ops::Range<f32> {
    let long = |pages: &[usize]| pages.iter().map(|&page| PAGE_NAMES[page].len() + 3).sum::<usize>();
    let Some(at) = tabs().iter().position(|&page| page == tab) else { return 0.0..0.0 };
    let start = 1 + long(&tabs()[..at]);
    start as f32..(start + long(&[tab])) as f32
}

/// Where the title's button for closing starts; only the pointer in the headset can press it.
const CLOSE_AT: u16 = 73;

/// The title and the tabs under it.
fn header(s: &State, page: usize) -> [Row; 2] {
    let mut title = vec![span(1, "Settings", Tone::Heading)];
    if pointer::there() {
        title.push(span(38, "Both grips + X opens and closes this", if s.menu.lesson.first { Tone::Later } else { Tone::Dim }));
        title.push(span(CLOSE_AT, "X", if s.menu.pointer.on_close() { Tone::Value } else { Tone::Heading }));
    }
    let tabs = tabs().iter().map(|&i| {
        let (name, at) = (PAGE_NAMES[i], tab_columns(i).start as u16);
        if i == page { span(at, format!("[{name}]"), Tone::Value) } else { span(at, format!(" {name} "), Tone::Dim) }
    });
    [row(Band::Title, title), row(Band::Tabs, tabs.collect())]
}

/// `text` in the rows that explain the setting the cursor is on.
fn about_rows(text: &str) -> impl Iterator<Item = Row> {
    let mut lines = wrap(text, overlay::menu_text_columns(COLUMNS - 2));
    lines.resize(ABOUT_ROWS, String::new());
    lines.into_iter().map(|line| row(Band::Plain, vec![span(1, line, Tone::Text)]))
}

/// Where the `Limiter:` row's text starts: after its label, the text has
/// [`advisor::SUMMARY_MOST`] columns.
const LIMITER_AT: u16 = 10;

/// What limits the frame rate now (`larp_gpu::overlay::advisor`), under
/// the title on every page, so opening F10 says what to change.
fn limiter_row() -> Row {
    let (text, tone) = advisor::limiter();
    row(Band::Plain, vec![span(1, "Limiter:", Tone::Dim), span(LIMITER_AT, text, tone)])
}

fn control_row_view(s: &State, r: ControlRow) -> (&'static str, String, &'static str, &'static str) {
    match r {
        ControlRow::PadSetting(o) => {
            let opt = &s.opts[o];
            (opt.def.label, opt.text(opt.wanted), when_text(opt.when(s.live)).0, opt.def.about)
        }
        ControlRow::AimSensitivity => (
            "Aim sensitivity",
            format!("{:.4}", mnk::aim_sensitivity()),
            "now",
            "1:1 native mouse sensitivity (rad/count). Hotkeys: [ / ] adjust live.",
        ),
        ControlRow::StickSensitivity => (
            "Mouse stick sensitivity",
            format!("{:.3}", mnk::stick_sensitivity()),
            "now",
            "Mouse-to-right-stick speed (used on weapon wheel and Alt RightStickMouse).",
        ),
        ControlRow::InvertY => (
            "Invert Y",
            if mnk::invert_y() { "on" } else { "off" }.to_owned(),
            "now",
            "Invert vertical 1:1 mouse aiming.",
        ),
        ControlRow::SprintMode => (
            "Sprint mode",
            mnk::sprint_mode().as_str().to_owned(),
            "now",
            "Optional Auto-Sprint mode: tap (auto-tap A), holda (hold A), click/hold (LS for Standard FPS).",
        ),
        ControlRow::KeyboardDriving => (
            "Keyboard driving",
            if mnk::keyboard_driving_setting() { "on" } else { "off" }.to_owned(),
            "now",
            "W/S gas/brake or throttle, Shift/Ctrl lean or pitch, Space handbrake/boat jump, Q/E yaw, G gear. F5 toggles.",
        ),
        ControlRow::VehicleAutoCenter => (
            "Vehicle auto-center",
            match mnk::vehicle_auto_center_mode() {
                AutoCenterMode::Off => "off",
                AutoCenterMode::Auto => "auto (1.5s)",
                AutoCenterMode::On => "on",
            }
            .to_owned(),
            if crate::vehicle::auto_center_hook_active() { "now" } else { "restart" },
            "Vehicle follow camera: auto (1.5s mouse hold), off (never), or on (stock). F8 cycles it, but in VR F8 recenters the view.",
        ),
        ControlRow::NativeActions => (
            "Native PC actions",
            if mnk::native_actions_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Direct PC native controls: wheel weapon switch, H headlights, G quick-throw, X shoulder, Ctrl dive, RMB car aim.",
        ),
        ControlRow::WheelWeaponSwitch => (
            "Wheel weapon switch",
            if mnk::wheel_weapon_switch_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Scroll wheel cycles weapons on foot and items inside Weapon Wheel (Map zoom and Menus unaffected).",
        ),
        ControlRow::AutoPadLayout => (
            "Automatic controller layout",
            if mnk::auto_pad_layout_enabled() { "on" } else { "off" }.to_owned(),
            "now",
            "Adapt on-foot keys to the controller layout. Turn off to send the buttons you mapped.",
        ),
        ControlRow::PromptStyle => (
            "Button prompts",
            mnk::prompt_mode().as_str().to_owned(),
            "restart",
            "The pictures of the buttons in the game's hints. auto: those of what you play with. quest: also the grips of VR controllers as LG and RG, and the D-pad with what you hold for it: T the thumbrest, R the right stick, LG the left grip. keys, xbox, playstation: always those.",
        ),
        ControlRow::Bind(i) => {
            let m = mnk::CONTROLS[i];
            let key = mnk::format_binding(m.key);
            let button = learn::button(m.key).filter(|_| larp_gpu::vr::active());
            (m.label, match button {
                // It says "(unbound)" itself.
                Some(button) if key.starts_with('(') => format!("{button}  {key}"),
                Some(button) => format!("{button}  ({key})"),
                None => key,
            }, "rebind", m.about)
        }
        ControlRow::ResetDefaults => (
            "Reset Mouse & Keyboard",
            "press Enter".to_owned(),
            "now",
            "Restore all default Mouse & Keyboard settings and bindings in bindings.ini.",
        ),
    }
}

fn show_controls(s: &State) {
    let list = control_rows(s);
    let at = s.menu.cursor[CONTROLS_PAGE].min(list.len().saturating_sub(1));
    let top = s.menu.top[CONTROLS_PAGE];
    let mut rows = Vec::new();
    rows.extend(header(s, CONTROLS_PAGE));
    rows.push(limiter_row());
    rows.push(row(
        Band::Plain,
        vec![
            span(1, if larp_gpu::vr::active() {
                "The button on your controllers, and the key in brackets."
            } else {
                "Controller and Mouse & Keyboard (use Classic for mouse input)."
            }, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());

    for slot in 0..VISIBLE {
        let Some(&item) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = top + slot == at;
        let (label, value, when, _) = control_row_view(s, item);
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let when_tone = match when {
            "restart" => Tone::Later,
            "rebind" => Tone::Dim,
            _ => Tone::Now,
        };
        let mut spans = vec![span(LABEL_AT, label, label_tone)];
        if selected && s.menu.rebind.is_some() {
            spans.push(span(VALUE_AT, "[ Press key... ]", Tone::Later));
            spans.push(span(WHEN_AT, "listening", Tone::Later));
        } else if let Some(e) = s.menu.edit.filter(|_| selected) {
            let value = match item {
                ControlRow::PadSetting(o) => s.opts[o].text(pick(e)),
                _ => control_choice_text(item, e),
            };
            spans.push(span(VALUE_AT, format!("< {value} >"), Tone::Value));
            spans.push(span(WHEN_AT, when, when_tone));
        } else {
            spans.push(span(VALUE_AT, value, Tone::Value));
            spans.push(span(WHEN_AT, when, when_tone));
        }
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }

    rows.push(rule());
    let about_text = list.get(at).map_or("", |&item| control_row_view(s, item).3);
    rows.extend(about_rows(about_text));

    let pad = match list.get(at) {
        Some(&ControlRow::PadSetting(o)) => Some(&s.opts[o]),
        _ => None,
    };
    let said = choice::said(s);
    let effect_text = if let Some((said, _)) = &said {
        said.clone()
    } else if pad.is_some() {
        "Saved to settings.ini. Applies during gameplay. Menus always use the original stick response.".to_owned()
    } else if s.menu.rebind.is_some() {
        "Press any keyboard key or Mouse1..Mouse5 to bind. Esc cancels; Delete clears.".to_owned()
    } else if let Some(ControlRow::Bind(i)) = list.get(at).copied() {
        format!("Default: {}. Applies immediately and saves to bindings.ini.", mnk::CONTROLS[i].default_text)
    } else {
        "Applies immediately and saves to bindings.ini. Hotkeys: F5 on-foot, F6 cursor, F8 auto-center, [/] sens.".to_owned()
    };
    let mut effect = wrap(&effect_text, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(
            Band::Plain,
            vec![span(1, line, if s.menu.rebind.is_some() { Tone::Later } else { said.as_ref().map_or(Tone::Now, |said| said.1) })],
        ));
    }

    let status = s.menu.note.clone().unwrap_or_else(|| {
        if let Some(o) = pad {
            return super::ours_status(o.def);
        }
        match mnk::bindings_path() {
            Some(p) => format!("File: {}", p.display()),
            None => "Inactive: Mouse & Keyboard disabled (LARP_MNK=0, Enabled=0, or invalid bindings.ini).".to_owned(),
        }
    });
    let max_status = (COLUMNS - 2) as usize;
    let status = if status.chars().count() > max_status {
        let tail: String = status
            .chars()
            .rev()
            .take(max_status - 3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        format!("...{tail}")
    } else {
        status
    };
    rows.push(row(Band::Plain, vec![span(1, status, Tone::Later)]));
    rows.push(rule());
    let hints = if s.menu.rebind.is_some() {
        "Press key or Mouse1-5   Esc cancel   Delete clear"
    } else if s.menu.edit.is_some() {
        EDIT_HINTS
    } else {
        "Up/Down move  Left/Right tab  Enter edit/rebind  Esc close  F10 hide"
    };
    rows.push(row(Band::Plain, vec![span(1, if s.menu.rebind.is_some() { hints } else { pointer::hints(hints, s.menu.edit.is_some()) }, Tone::Dim)]));
    overlay::show(Panel { columns: COLUMNS, rows });
}

/// The longest projection label, with edit arrows, needs 35 columns.
fn vr_value_at(item: VrRow) -> u16 {
    match item {
        VrRow::StereoMode => 22,
        VrRow::RtPerEye => 39,
        _ => VALUE_AT,
    }
}

/// The settings that the chosen button layout leaves out.
fn left_out(item: VrRow) -> bool {
    match item {
        VrRow::DpadMod | VrRow::PhoneControls => larp_gpu::vr::one_job_per_hand(),
        VrRow::HandSteering | VrRow::HandThrottle | VrRow::HandPaddle | VrRow::HandFlying | VrRow::FlightHands | VrRow::VehicleHands | VrRow::StickDrives | VrRow::BikeLean | VrRow::PhoneHand | VrRow::HandGrab | VrRow::HandGoods | VrRow::HandMarks | VrRow::HandDoors | VrRow::HandPeople | VrRow::GunThreat | VrRow::RifleScope | VrRow::ScopeUpright | VrRow::ScopeZoom | VrRow::ScopeDamping | VrRow::HandClimb | VrRow::HandFood => !larp_gpu::vr::one_job_per_hand(),
        _ => false,
    }
}

fn vr_when(item: VrRow) -> (&'static str, Tone) {
    match item {
        VrRow::HandSteering | VrRow::HandThrottle | VrRow::HandPaddle | VrRow::HandFlying | VrRow::FlightHands | VrRow::VehicleHands | VrRow::StickDrives | VrRow::BikeLean | VrRow::PhoneHand | VrRow::HandGrab | VrRow::HandGoods | VrRow::HandMarks | VrRow::HandDoors | VrRow::HandPeople | VrRow::GunThreat | VrRow::RifleScope | VrRow::ScopeUpright | VrRow::ScopeZoom | VrRow::ScopeDamping | VrRow::HandClimb | VrRow::HandFood if left_out(item) => ("not in Classic", Tone::Fixed),
        _ if left_out(item) => ("Classic only", Tone::Fixed),
        VrRow::Scope3d | VrRow::ScopeStab | VrRow::ScopePitch | VrRow::ScopeDof | VrRow::ScopeDetail if larp_gpu::vr::own_scopes() => ("see Rifle Scope", Tone::Fixed),
        VrRow::Resolution | VrRow::AutoResScale | VrRow::ConsoleProfile | VrRow::RtHistoryFix | VrRow::RtReflHistory | VrRow::RtPerEye | VrRow::NativeDeferLists
        | VrRow::ViewTilt | VrRow::NonlinearOuter | VrRow::NonlinearGrid | VrRow::NonlinearGaze => ("restart", Tone::Later),
        _ => ("now", Tone::Now),
    }
}

fn show_vr(s: &State, page: usize) {
    let vr_rows = vr_rows_shown(s, page);
    let submenu = page == VR_PAGE && s.menu.weapon_menu.is_some();
    let at = s.menu.cursor[page].min(vr_rows.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    rows.extend(header(s, page));
    let subtitle = if submenu {
        match larp_gpu::vr::current_weapon() {
            0 => "Weapon Calibration: no weapon in your right hand".to_owned(),
            id => format!("Weapon Calibration: weapon {id:08X}"),
        }
    } else if page == VR_ADV_PAGE {
        "Advanced PCVR settings (auto-saved to vr_settings.ini).".to_owned()
    } else {
        "Live PCVR settings (auto-saved to vr_settings.ini).".to_owned()
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, subtitle, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, vr_rows.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..if submenu { WEAPON_VISIBLE } else { VISIBLE } {
        let Some(&item) = vr_rows.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let selected = top + slot == at;
        let (label, _) = vr_row_meta(item);
        let choices = vr_choices(s, item);
        let cur = vr_current_idx(s, item).min(choices.len().saturating_sub(1));
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, label, label_tone)];
        let value_at = vr_value_at(item);
        if let Some(e) = s.menu.edit.filter(|_| selected) {
            let txt = choices.get(e).map(String::as_str).unwrap_or("");
            spans.push(span(value_at, format!("< {txt} >"), Tone::Value));
        } else {
            let txt = choices.get(cur).map(String::as_str).unwrap_or("");
            spans.push(span(value_at, txt.to_owned(), Tone::Value));
        }
        let (when_txt, when_tone) = vr_when(item);
        spans.push(span(WHEN_AT, when_txt, when_tone));
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }
    rows.push(rule());
    let about_text = vr_rows.get(at).map_or("", |&item| vr_row_meta(item).1);
    rows.extend(about_rows(about_text));
    let (note, tone) = s.menu.note.clone().map(|note| (note, Tone::Now)).or_else(|| choice::said(s)).unwrap_or_else(|| (if submenu {
        "Each weapon keeps its own values. They are saved by themselves."
    } else {
        "Settings marked restart take effect the next time you launch the game."
    }.to_owned(), Tone::Now));
    rows.push(row(Band::Plain, vec![span(1, note, tone)]));
    rows.push(rule());
    let hints = if s.menu.edit.is_some() {
        EDIT_HINTS
    } else if submenu {
        "Up/Down move   A/Enter select   B/Esc back to VR menu   F10 hide"
    } else {
        "Up/Down move  Left/Right tab  A/Enter edit  B/Esc close  F10 hide"
    };
    let hints = if submenu { hints } else { pointer::hints(hints, s.menu.edit.is_some()) };
    rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
    let panel = Panel { columns: COLUMNS, rows };
    if submenu && larp_gpu::vr::active() {
        // The middle panel would switch the headset to the flat menu screen and stop the
        // hands, leaving no weapon to calibrate.
        overlay::show_in_view(panel, 28);
        overlay::hide();
    } else {
        overlay::show(panel);
    }
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &mut State) {
    let page = s.menu.page;
    s.menu.limiter_seen = advisor::generation();
    s.menu.weapon_seen = larp_gpu::vr::current_weapon();
    let mut previous = s.menu.slider.take();
    if matches!(page, START_PAGE | LEARN_PAGE) {
        start::show(s);
        return;
    }
    if page == CONTROLS_PAGE {
        show_controls(s);
        return;
    }
    if page == VR_PAGE || page == VR_ADV_PAGE {
        show_vr(s, page);
        return;
    }
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    rows.extend(header(s, page));
    rows.push(limiter_row());
    let about_page = match page {
        PICTURE_PAGE => "Display, performance, upscaling, and world density.",
        HDR_FX_PAGE => "HDR, camera, screen effects, and overlay options.",
        UNTESTED_PAGE => "Read by the title; their effect on this host is not known.",
        _ => unreachable!("Controls has its own panel"),
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(1, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = top + slot == at;
        if opt.def.target == Target::FirstPersonFov {
            let edit = s.menu.edit.filter(|_| selected);
            rows.push(fov::row(opt, selected, edit));
            if selected || s.menu.edit.is_none() {
                s.menu.slider = Some(previous.take().unwrap_or_else(|| fov::Slider::new(top + slot, o)));
            }
            continue;
        }
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, opt.def.label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, text.clone(), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            (None, Some(e)) => {
                spans.push(span(
                    VALUE_AT,
                    format!("< {} >", opt.text(pick(e))),
                    Tone::Value,
                ));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
            (None, None) => {
                spans.push(span(VALUE_AT, opt.text(opt.wanted), Tone::Value));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    let selected = list.get(at).map(|&o| &s.opts[o]);
    rows.extend(about_rows(selected.map_or("", |o| o.def.about)));
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (
                format!("Fixed by {var}={text} in the environment; the file's value is not used."),
                Tone::Fixed,
                if o.def.target == Target::UpscalerScale {
                    super::ours_status(o.def)
                } else {
                    String::new()
                },
            ),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                // One that came with another choice waits for the next start with it.
                let running = if o.wanted != o.running && (o.queued.is_none() || !matches!(when, When::Now | When::Reset)) {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    super::ours_status(o.def)
                };
                let (said, tone) = choice::said(s).unwrap_or_else(|| (file::when(when), tone));
                (said, tone, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(1, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(1, line, Tone::Later)]));
    if s.menu.note.is_none() && s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                1,
                "No hooks for this build: the title's settings are not changed.",
                Tone::Fixed,
            )],
        );
    }
    rows.push(rule());
    let hints = if s.menu.edit.is_some() && selected.is_some_and(|o| o.def.target == Target::FirstPersonFov) {
        "Left/Right change   Down reset   A/Enter or B/Esc done"
    } else if s.menu.edit.is_some() {
        EDIT_HINTS
    } else {
        "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide"
    };
    rows.push(row(Band::Plain, vec![span(1, pointer::hints(hints, s.menu.edit.is_some()), Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open_menu() -> State {
        State {
            path: Default::default(),
            file: file::File::parse(""),
            opts: Vec::new(),
            menu: Menu { open: true, ..Menu::default() },
            manager: None,
            live: false,
            applied: false,
        }
    }

    pub(super) fn menu_with_options() -> State {
        let mut s = open_menu();
        s.opts = crate::settings::options(&s.path, &s.file);
        s
    }

    #[test]
    fn picture_hdr_fx_and_controls_partition_the_visible_picture_settings() {
        let s = menu_with_options();
        let keys = |page| {
            on_page(&s, page).into_iter().map(|i| s.opts[i].def.key).collect::<Vec<_>>()
        };
        let visible = |page| {
            larp_game::settings::SETTINGS.iter()
                .filter(|def| def.page == page && !def.at_launch() && !def.ini_only())
                .map(|def| def.key)
                .collect::<Vec<_>>()
        };
        let picture = keys(PICTURE_PAGE);
        let fx = keys(HDR_FX_PAGE);
        let controls = keys(CONTROLS_PAGE);
        let mut actual = [picture.as_slice(), fx.as_slice(), controls.as_slice()].concat();
        let mut expected = visible(Page::Picture);
        actual.sort_unstable();
        expected.sort_unstable();
        assert_eq!(actual, expected);
        assert!(actual.windows(2).all(|pair| pair[0] != pair[1]));
        assert_eq!(keys(UNTESTED_PAGE), visible(Page::Untested));
        assert_eq!(controls, [
            "left_stick_sensitivity", "left_stick_curve", "right_stick_sensitivity", "right_stick_curve",
        ]);

        let picture_after_res = if picture.first() == Some(&"resolution") { &picture[1..] } else { &picture[..] };
        assert!(picture_after_res.starts_with(&["display_mode", "frame_rate", "upscaler", "upscaler_mode"]));
        assert!(!picture.iter().any(|key| key.starts_with("hdr")));
        for key in ["ray_reconstruction", "frame_generation", "reflex"] {
            assert!(picture[..VISIBLE].contains(&key), "{key}");
        }
        assert!(fx.starts_with(&[
            "hdr", "hdr_peak_brightness", "hdr_black_level", "hdr_brightness", "hdr_paper_white",
        ]));
        for key in [
            "gamma", "first_person", "first_person_fov", "depth_of_field", "vignette",
            "aim_vignette", "dark_edges", "lens_flare", "screen_overlay", "heat_haze",
            "nofilter_vignette", "nofilter_color", "nofilter_grain", "nofilter_lens",
            "weather_fix", "motion_blur", "motion_blur_limit",
            "motion_blur_scale", "scaling_mode", "taa", "sync_interval", "rain_fix",
            "panel_scale", "perf_alerts",
        ] {
            assert!(fx.contains(&key), "{key}");
        }
        assert_eq!(picture_page("future_picture_option"), PICTURE_PAGE);
    }

    #[test]
    fn title_tabs_fit_with_room_between_spans_on_every_page() {
        let s = open_menu();
        for &page in tabs() {
            let [title, names] = header(&s, page);
            assert_eq!((title.band, title.spans[0].text.as_str()), (Band::Title, "Settings"));
            assert_eq!((names.band, names.spans.len()), (Band::Tabs, tabs().len()));
            let mut end = 0;
            for (tab, &of) in names.spans.iter().zip(tabs()) {
                assert!(tab.column > end, "{tab:?}");
                end = tab.column + tab.text.chars().count() as u16;
                assert!(end < COLUMNS, "{tab:?}");
                assert!(tab_columns(of).contains(&f32::from(tab.column + 1)));
                assert_eq!(tab.text.trim_matches([' ', '[', ']']), PAGE_NAMES[of]);
                assert_eq!(tab.tone, if of == page { Tone::Value } else { Tone::Dim });
            }
        }
    }

    #[test]
    fn page_keys_and_arrows_wrap_and_preserve_scroll_positions() {
        let mut s = menu_with_options();
        assert_eq!(s.menu.page, 0);
        for page in 0..tabs().len() {
            assert_eq!(s.menu.page, page);
            assert_eq!((s.menu.cursor[page], s.menu.top[page]), (0, 0));
            act_on(&mut s, UP);
            assert!(s.menu.cursor[page] > 0);
            act_on(&mut s, NEXT_PAGE);
        }
        assert_eq!(s.menu.page, 0);
        let positions = (s.menu.cursor, s.menu.top);
        for (action, order) in [
            (PREV_PAGE, [5, 4, 3, 2, 1, 0]),
            (RIGHT, [1, 2, 3, 4, 5, 0]),
            (LEFT, [5, 4, 3, 2, 1, 0]),
        ] {
            for page in order {
                act_on(&mut s, action);
                assert_eq!(s.menu.page, page);
                assert_eq!((s.menu.cursor, s.menu.top), positions);
            }
        }
    }

    #[test]
    fn fov_slider_activates_only_on_hdr_fx_while_its_row_is_visible() {
        let mut s = menu_with_options();
        show(&mut s);
        assert!(s.menu.slider.is_none());
        act_on(&mut s, NEXT_PAGE);
        show(&mut s);
        assert_eq!(s.menu.page, HDR_FX_PAGE);
        assert!(s.menu.slider.is_some());
        let row = on_page(&s, HDR_FX_PAGE)
            .iter()
            .position(|&i| s.opts[i].def.target == Target::FirstPersonFov)
            .unwrap();
        // Wrapping to the last row scrolls the slider out of mouse reach.
        act_on(&mut s, UP);
        show(&mut s);
        assert!(s.menu.top[HDR_FX_PAGE] > row);
        assert!(s.menu.slider.is_none());
        act_on(&mut s, DOWN);
        for _ in 0..row {
            act_on(&mut s, DOWN);
        }
        act_on(&mut s, CONFIRM);
        show(&mut s);
        assert!(s.menu.slider.is_some() && s.menu.edit.is_some());
        act_on(&mut s, CONFIRM);
        act_on(&mut s, NEXT_PAGE);
        show(&mut s);
        assert!(s.menu.slider.is_none());
        act_on(&mut s, PREV_PAGE);
        show(&mut s);
        assert_eq!(s.menu.cursor[HDR_FX_PAGE], row);
        assert!(s.menu.slider.is_some());
        overlay::hide();
    }

    #[test]
    fn controller_rows_save_at_once_and_reset_without_mouse_or_keyboard() {
        // Keep live stick settings, bindings and the overlay private to this test.
        const CHILD: &str = "LARP_TEST_PAD_MENU";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .env("LARP_MNK", "0")
                .output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && stdout.contains("1 passed;"), "{stdout}{}", String::from_utf8_lossy(&output.stderr));
            return;
        }
        assert!(!mnk::enabled());
        let mut s = menu_with_options();
        s.menu.page = CONTROLS_PAGE;
        let path = std::env::temp_dir().join(format!("larp-pad-menu-{}.ini", std::process::id()));
        let text = "[picture]\n; keep\nperf_alerts = auto\n";
        std::fs::write(&path, text).unwrap();
        s.file = file::File::parse(text);
        let rows = control_rows(&s);
        let options = on_page(&s, CONTROLS_PAGE);
        assert_eq!(options.len(), 4);
        for (at, o) in options.into_iter().enumerate() {
            assert!(matches!(rows[at], ControlRow::PadSetting(i) if i == o));
            assert_eq!(s.menu.cursor[CONTROLS_PAGE], at);
            assert!(super::super::ours_status(s.opts[o].def).contains("inactive"));
            let (_, value, when, _) = control_row_view(&s, rows[at]);
            assert_eq!(value, s.opts[o].text(None));
            assert_eq!(when, "now");
            act_on(&mut s, CONFIRM);
            assert_eq!(s.menu.edit, Some(0));
            // A file cannot be its own parent directory. Saving must fail,
            // and the row shows the value that still counts.
            let before = s.file.text();
            s.path = path.join("settings.ini");
            act_on(&mut s, LEFT);
            assert!(s.menu.note.as_deref().unwrap().contains("Could not save"));
            assert_eq!((s.menu.edit, s.opts[o].wanted, s.opts[o].running), (Some(0), None, None));
            assert_eq!(s.file.text(), before);
            act_on(&mut s, BACK);
            assert!(s.menu.open && s.menu.edit.is_none());
            // The step alone changes and saves it, and Back keeps it.
            s.path = path.clone();
            act_on(&mut s, CONFIRM);
            act_on(&mut s, LEFT);
            let last = s.opts[o].def.choices.len();
            assert_eq!((s.menu.edit, s.opts[o].wanted, s.opts[o].running), (Some(last), Some(last - 1), Some(last - 1)));
            show(&mut s);
            let saved = std::fs::read_to_string(&path).unwrap();
            assert_eq!(crate::settings::options(&path, &file::File::parse(&saved))[o].wanted, Some(last - 1));
            act_on(&mut s, BACK);
            assert_eq!((s.menu.open, s.menu.edit, s.opts[o].wanted), (true, None, Some(last - 1)));
            for action in [CONFIRM, RIGHT, CONFIRM] {
                act_on(&mut s, action);
            }
            assert_eq!(s.opts[o].wanted, None);
            for (direction, expected) in [(LEFT, Some(last - 1)), (RIGHT, None)] {
                for action in [CONFIRM, direction, CONFIRM] {
                    act_on(&mut s, action);
                }
                assert_eq!((s.opts[o].wanted, s.opts[o].running), (expected, expected));
                assert!(s.opts[o].queued.is_none());
                let saved = std::fs::read_to_string(&path).unwrap();
                assert!(saved.contains("; keep") && saved.contains("perf_alerts = auto"));
                assert_eq!(crate::settings::options(&path, &file::File::parse(&saved))[o].wanted, expected);
            }
            act_on(&mut s, DOWN);
        }
        act_on(&mut s, CONFIRM);
        assert!(s.menu.note.as_deref().unwrap().contains("Mouse & Keyboard inactive"));
        let first = rows.iter().position(|row| matches!(row, ControlRow::Bind(0))).unwrap();
        while s.menu.cursor[CONTROLS_PAGE] < first {
            act_on(&mut s, DOWN);
        }
        assert_eq!(s.menu.top[CONTROLS_PAGE] + VISIBLE, first + 1);
        show(&mut s);
        assert!(matches!(rows.last(), Some(ControlRow::ResetDefaults)));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn automatic_pad_layout_is_one_switch_outside_the_action_list() {
        let rows = control_rows(&menu_with_options());
        assert_eq!(rows.iter().filter(|r| matches!(r, ControlRow::AutoPadLayout)).count(), 1);
        assert_eq!(control_choice_count(ControlRow::AutoPadLayout), 2);
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 0), "off");
        assert_eq!(control_choice_text(ControlRow::AutoPadLayout, 1), "on");
        assert!(!mnk::CONTROLS.iter().any(|m| m.key == "AutoPadLayout"));
    }

    #[test]
    fn close_returns_gameplay_at_the_deadline_and_tracks_only_the_original_press() {
        for (action, keys) in [(TOGGLE, &[0x79][..]), (BACK, &[0x1b][..]), (PAD_BACK, &[][..])] {
            let mut s = open_menu();
            // Controls accepts Back without a settings file or picture rows.
            s.menu.page = CONTROLS_PAGE;
            assert!(poll(&mut s, action, true, keys));
            assert!(!s.menu.open);
            assert!(poll(&mut s, action, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            let mut moving = keys.to_vec();
            moving.push(b'W');
            assert!(!poll(&mut s, action | UP, true, &moving));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, action);
            assert!(!poll(&mut s, UP, true, b"W"));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, 0, false, &[]));
            assert!(!poll(&mut s, BACK, true, &[0x1b]));
        }
    }

    #[test]
    fn vr_back_closes_and_releases_other_input_before_timeout() {
        let mut s = open_menu();
        s.menu.page = CONTROLS_PAGE;
        assert!(poll(&mut s, VR_BACK, false, &[]));
        assert!(!s.menu.open);
        assert!(!poll(&mut s, VR_BACK | UP, false, &[]));
        assert_eq!(s.menu.swallow.as_ref().unwrap().sources, VR_BACK);
        assert!(!poll(&mut s, UP, false, &[]));
        assert!(s.menu.swallow.is_none());
        assert!(!poll(&mut s, VR_BACK, false, &[]));
    }

    #[test]
    fn closing_back_follows_only_continuous_visible_connections() {
        use crate::modules::gameinput::back_sample;
        let sample = |reports: &[(u64, bool)]| back_sample(true, Some((1, true)), true, reports);
        let hid = sample(&[(8, true)]);
        let replaced = sample(&[(7, true), (8, false)]);
        let disconnected = sample(&[(7, true)]);
        let overlap = back_sample(false, Some((1, true)), false, &[(8, true)]);
        let host = back_sample(false, Some((1, true)), false, &[]);
        let script = back_sample(false, None, true, &[]);
        let script_on_idle_pad = back_sample(false, Some((1, false)), true, &[]);
        assert_eq!(script_on_idle_pad.held, SCRIPT_BACK);
        let both = back_sample(false, Some((1, true)), true, &[]);
        assert_eq!(hid.held, PAD_BACK << 4);
        assert_eq!(sample(&[(7, false), (8, true)]).held, 0);
        assert_eq!(both.held, PAD_BACK | SCRIPT_BACK);
        assert_eq!(overlap.held, PAD_BACK | (PAD_BACK << 4));
        let read = |s: &mut State, b: BackPads| poll_with_pad_ids(s, b.held, b.held != 0, &[], b.ids);
        for (first, next, last, taken) in [
            (hid, hid, hid, true),
            (hid, replaced, replaced, false),
            (hid, replaced, hid, false),
            (hid, disconnected, disconnected, false),
            (overlap, host, host, true),
            (overlap, hid, hid, true),
            (host, both, script, false),
            (script, both, host, false),
            (script_on_idle_pad, both, host, false),
            (both, script, script, true),
            (host, host, back_sample(false, Some((2, true)), false, &[]), false),
            (both, hid, hid, false),
        ] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(read(&mut s, first));
            assert!(!s.menu.open);
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now() + Duration::from_secs(3600);
            assert!(read(&mut s, next));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!read(&mut s, last));
            assert_eq!(s.menu.swallow.is_some(), taken, "{first:?} -> {next:?} -> {last:?}");
        }
    }

    fn poll_back(s: &mut State, sources: u32) -> bool {
        let keys: &[u8] = if sources & BACK != 0 { &[0x1b] } else { &[] };
        poll(s, sources, sources != 0, keys)
    }

    #[test]
    fn back_handoff_without_a_neutral_poll_keeps_only_the_grace_period() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            assert!(!s.menu.open);
            assert!(poll_back(&mut s, second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_during_overlap_waits_only_for_continuous_closing_presses() {
        for (first, second) in [(BACK, PAD_BACK), (PAD_BACK, BACK), (PAD_BACK << 4, PAD_BACK << 1)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, first);
            assert!(!poll_back(&mut s, second));
            assert!(s.menu.swallow.is_none());

            // Both closed together. Once released, the first button cannot
            // take over again when the second is finally released.
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            assert!(poll_back(&mut s, first | second));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll_back(&mut s, second));
            assert!(!poll_back(&mut s, first | second));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, second);
            assert!(!poll_back(&mut s, first));
            assert!(s.menu.swallow.is_none());
        }
    }

    #[test]
    fn back_handoff_does_not_turn_edit_cancel_into_a_second_navigation_press() {
        let mut s = open_menu();
        // Redraw an in-memory settings row without loading live bindings.
        s.opts = crate::settings::options(&s.path, &s.file);
        s.opts.retain(|o| o.def.key == "reflection_quality");
        s.menu.page = UNTESTED_PAGE;
        s.menu.edit = Some(0);
        assert!(poll_back(&mut s, PAD_BACK));
        assert!(s.menu.open && s.menu.edit.is_none());
        let mut ids = [0; BACK_PADS];
        ids[0] = 7;
        assert!(poll_with_pad_ids(&mut s, PAD_BACK, true, &[], ids));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, PAD_BACK | BACK));
        assert!(poll_back(&mut s, BACK));
        assert!(s.menu.open);
        assert!(poll_back(&mut s, 0));
        assert!(poll_back(&mut s, BACK));
        assert!(!s.menu.open);
    }

    #[test]
    fn a_neutral_poll_releases_immediately_but_drift_and_unrelated_holds_are_bounded() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(!poll(&mut s, 0, false, &[]));
        assert!(!poll(&mut s, 0, true, b"W"));

        // A trigger or mild drift contributes only to "anything". Larger
        // left-stick drift also contributes a menu direction.
        for (held, keys) in [(0, &[][..]), (UP, &[][..]), (0, &b"W"[..]), (BACK, &[0x1b][..])] {
            let mut s = open_menu();
            assert!(poll(&mut s, TOGGLE | held, true, &[0x79]));
            assert!(poll(&mut s, held, true, keys));
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, held, true, keys));
            assert!(s.menu.swallow.is_none());
            assert!(!poll(&mut s, held, true, keys));
        }
    }

    #[test]
    fn reopening_cancels_the_previous_hold_and_a_new_back_press_is_not_the_old_one() {
        let mut s = open_menu();
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(poll(&mut s, 0, true, &[]));
        assert!(poll(&mut s, TOGGLE, true, &[0x79]));
        assert!(s.menu.open && s.menu.swallow.is_none());
        assert!(poll(&mut s, 0, false, &[]));
        s.menu.page = CONTROLS_PAGE;
        assert!(poll(&mut s, PAD_BACK, true, &[]));
        assert!(poll(&mut s, 0, true, &[]));
        s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
        assert!(!poll(&mut s, PAD_BACK, true, &[]));
    }

    #[test]
    fn escape_cancels_even_when_confirm_releases_in_the_same_poll() {
        for confirm in [0, CONFIRM] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM, true, &[0x0d]));
            assert!(poll(&mut s, confirm | BACK, true, &[0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert!(poll(&mut s, BACK, true, &[0x1b, b'K']));
            assert!(s.menu.open && s.menu.rebind.is_none());
        }
    }

    #[test]
    fn escape_beats_a_fresh_key_and_click_on_release_or_during_rebind() {
        use windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONDOWN;

        // The bindings store and mouse queue are process-wide. An empty file
        // loads built-in defaults. Block the atomic writer even on regression.
        const CHILD: &str = "LARP_TEST_REBIND_ESCAPE";
        let Some(root) = std::env::var_os(CHILD) else {
            let root = std::env::temp_dir().join(format!("larp-rebind-{}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            let path = root.join("bindings.ini");
            std::fs::File::create_new(&path).unwrap();
            let blocker = path.with_extension("ini.new");
            std::fs::create_dir(&blocker).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, &root)
                .env("LARP_MNK", "1")
                .env("LARP_MNK_BINDINGS", &path)
                .env("LARP_DATA_DIR", &path)
                .output();
            std::fs::remove_dir(blocker).unwrap();
            std::fs::remove_file(path).unwrap();
            std::fs::remove_dir(root).unwrap();
            let output = output.unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        };
        let root = std::path::PathBuf::from(root);
        let path = root.join("bindings.ini");
        assert_eq!(root.parent(), Some(std::env::temp_dir().as_path()));
        assert_eq!(std::env::var_os("LARP_MNK_BINDINGS").as_deref(), Some(path.as_os_str()));
        assert!(path.is_file() && path.with_extension("ini.new").is_dir());
        assert_eq!(mnk::bindings_path(), Some(path));

        for (capturing, click) in [(false, false), (true, false), (true, true)] {
            let mut s = open_menu();
            s.menu.page = CONTROLS_PAGE;
            s.menu.cursor[CONTROLS_PAGE] = control_rows(&s)
                .iter()
                .position(|r| matches!(r, ControlRow::Bind(0)))
                .unwrap();
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
            assert!(s.menu.rebind.as_ref().unwrap().wait_release);
            if capturing {
                assert!(poll(&mut s, 0, true, b"W"));
                assert!(!s.menu.rebind.as_ref().unwrap().wait_release);
            }
            if click {
                assert_eq!(mnk::window_message(std::ptr::null_mut(), WM_LBUTTONDOWN, 0, 0), Some(0));
            }
            // K precedes Escape so ordinary first-key selection would try to save.
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open && s.menu.rebind.is_none());
            // A save attempt, including a failed one, reports a different note.
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
            assert_eq!(mnk::take_rebind_mouse_vk(), None);
            assert!(poll(&mut s, BACK, true, &[b'W', b'K', 0x1b]));
            assert!(s.menu.open);

            // Start another edit without releasing W or K. Neither key nor
            // the cancelled click may complete it, even after both keys lift.
            assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W', b'K']));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, true, b"WK"));
            assert!(poll(&mut s, 0, false, &[]));
            let rb = s.menu.rebind.as_mut().unwrap();
            assert!(!rb.wait_release);
            assert_eq!(rb.next_key(b"K"), Some(b'K'));
            assert!(poll(&mut s, BACK, true, &[0x1b]));
            assert_eq!(s.menu.note.as_deref(), Some("Rebind cancelled."));
        }
    }

    #[test]
    fn rebind_ignores_preexisting_keys_and_f10_can_always_close() {
        let mut s = open_menu();
        s.menu.rebind = Some(Rebind { control_idx: 0, wait_release: true, ignored: Vec::new() });
        assert!(poll(&mut s, CONFIRM, true, &[0x0d, b'W']));
        assert!(poll(&mut s, 0, true, b"W"));
        let rb = s.menu.rebind.as_mut().unwrap();
        assert!(!rb.wait_release);
        assert_eq!(rb.next_key(b"W"), None);
        assert_eq!(rb.next_key(&[b'W', 0x10, b'K']), Some(b'K'));
        assert_eq!(rb.next_key(&[]), None);
        assert_eq!(rb.next_key(b"W"), Some(b'W'));
        // Escape cancels the rebind. A held Escape must not close the menu too.
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open && s.menu.rebind.is_none());
        assert!(poll(&mut s, BACK, true, &[0x1b]));
        assert!(s.menu.open);
        assert!(poll(&mut s, BACK | TOGGLE, true, &[0x1b, 0x79]));
        assert!(!s.menu.open);
        for wait_release in [false, true] {
            let mut s = open_menu();
            s.menu.rebind = Some(Rebind { control_idx: 0, wait_release, ignored: Vec::new() });
            assert!(poll(&mut s, CONFIRM | TOGGLE, true, &[0x0d, 0x79]));
            assert!(!s.menu.open && s.menu.rebind.is_none());
            s.menu.swallow.as_mut().unwrap().deadline = Instant::now();
            assert!(!poll(&mut s, TOGGLE, true, &[0x79]));
            assert_eq!(s.menu.swallow.as_ref().unwrap().sources, TOGGLE);
            assert!(!poll(&mut s, CONFIRM, true, &[0x0d]));
        }
    }

    #[test]
    fn native_stereo_rows_are_saved_and_shown_only_there() {
        use larp_gpu::vr;
        const CHILD: &str = "LARP_TEST_NATIVE_ROWS";
        let Some(root) = std::env::var_os(CHILD).map(std::path::PathBuf::from) else {
            let root = std::env::temp_dir().join(format!("larp-native-rows-{}", std::process::id()));
            std::fs::create_dir_all(root.join("larp")).unwrap();
            // Without the title's code the menu cannot choose Native Stereo, but a start keeps it.
            std::fs::write(root.join("larp/vr_settings.ini"), "stereo_mode = 10
").unwrap();
            let run = |kept: &str| {
                let out = std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, &root).env("LOCALAPPDATA", &root).env("LARP_VR", "1").env("LARP_TEST_KEPT", kept)
                    .output().unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
                (out.status.success() && stdout.contains("1 passed;"), stdout + &String::from_utf8_lossy(&out.stderr))
            };
            let (first, again) = (run(""), run("1"));
            std::fs::remove_dir_all(root).unwrap();
            assert!(first.0, "{}", first.1);
            assert!(again.0, "{}", again.1);
            return;
        };
        let rows = [(VrRow::HeadLead, "head_lead", 2), (VrRow::LateWarp, "late_warp", 1), (VrRow::ViewTilt, "view_tilt", 1)];
        assert!(vr::active());
        let mut s = open_menu();
        s.menu.page = VR_ADV_PAGE;
        if std::env::var("LARP_TEST_KEPT").unwrap() == "1" {
            // A new start finds what the last one saved.
            for (row, key, max) in rows {
                assert_eq!(vr_current_idx(&s, row), max, "{key}");
            }
            return;
        }
        for (row, key, max) in rows {
            assert_eq!((vr_current_idx(&s, row), vr_choices(&s, row).len()), (0, max + 1), "{key}");
            for i in 1..=max {
                vr_apply(&mut s, row, i);
                assert_eq!(vr_current_idx(&s, row), i);
                assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains(&format!("{key} = {i}\n")));
            }
            assert!(vr_rows_for(VR_ADV_PAGE).contains(&row), "{key}");
        }
        vr::set_stereo_mode(2);
        assert!(!vr_rows_for(VR_ADV_PAGE).iter().any(|r| rows.iter().any(|(row, ..)| r == row)));
    }

    #[test]
    fn aer_menu_activates_afw_and_restores_frame_gen() {
        use larp_gpu::vr;
        // Menu confirmation writes settings. Isolate the file and global state.
        const CHILD: &str = "LARP_TEST_AUTO_AFW";
        const RESTART: &str = "LARP_TEST_OSR_RESTART";
        if std::env::var_os(CHILD).is_none() {
            let root = std::env::temp_dir().join(format!("larp-afw-{}", std::process::id()));
            std::fs::create_dir(&root).unwrap();
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, &root)
                .env("LOCALAPPDATA", &root)
                .output().unwrap();
            std::fs::remove_dir_all(root).unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}", String::from_utf8_lossy(&output.stderr));
            return;
        }
        if let Ok(expected) = std::env::var("LARP_TEST_HAIR_RESTART") {
            assert!(vr::active());
            assert_eq!(vr::hair_sync(), expected == "1");
            return;
        }
        let root = std::path::PathBuf::from(std::env::var_os(CHILD).unwrap());
        assert_eq!(std::env::var_os("LOCALAPPDATA").unwrap(), root.as_os_str());
        if std::env::var_os(RESTART).is_some() {
            assert!(vr::active() && vr::osr_selected());
            assert_eq!(vr::stereo_mode(), 2);
            assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AfwNear | VrRow::AfwNearVeh)));
            vr::set_reconstruction_framework(0);
            assert!(!vr::osr_selected());
            assert!(vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AfwNear)));
            return;
        }
        crate::settings::load(root.join("settings.ini"));
        let mut guard = state();
        let s = guard.as_mut().unwrap();
        s.menu.page = VR_PAGE;
        if std::env::var_os("TEST_VIVR_SWITCH").is_some() {
            vr_apply(s, VrRow::FirstPerson, 1);
            for via in [VrRow::FirstPerson, VrRow::TrackedHands] {
                vr_apply(s, VrRow::FirstPerson, 2);
                assert_eq!(vr_current_idx(s,VrRow::FirstPerson),2);
                assert!(!crate::firstperson::on() && !vr::motion_controls());
                vr_apply(s, via, 1);
                assert!(crate::firstperson::on() && vr::larp_arms() && vr::motion_controls());
                assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains("skeletal_ik = 1"));
            }
            return;
        }
        vr::set_stereo_mode(3);
        vr::set_rt_per_eye(false);
        assert_eq!(vr_current_idx(s, VrRow::RtPerEye), 0);
        vr_apply(s, VrRow::RtPerEye, 1);
        assert_eq!(vr_current_idx(s, VrRow::RtPerEye), 1);
        assert!(vr_rows_for(VR_ADV_PAGE).iter().any(|r| matches!(r, VrRow::RtPerEye)));
        assert!(!vr_rows_for(VR_ADV_PAGE).iter().any(|r| matches!(r, VrRow::RtHistoryFix | VrRow::RtReflHistory)));
        vr_apply(s, VrRow::RtPerEye, 0);
        assert!(vr_rows_for(VR_ADV_PAGE).iter().any(|r| matches!(r, VrRow::RtHistoryFix)));
        assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains("rt_per_eye = 0\n"));
        vr_apply(s, VrRow::RtPerEye, 1);
        vr::set_ofxr_mode(1);
        assert!(vr_choices(s, VrRow::OfxrMode).iter().all(|v| !v.contains("AFW")));
        assert_eq!(vr_choices(s, VrRow::StereoMode)[2], "AER + Reconstruction");
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::ReconstructionFramework)));
        s.menu.cursor[VR_PAGE] = VR_ROWS.iter().position(|r| matches!(r, VrRow::StereoMode)).unwrap();
        for action in [CONFIRM, LEFT, CONFIRM] { act_on(s, action); }
        assert!(vr::stereo_aer());
        assert_eq!(vr::ofxr_mode(), 6);
        assert!(!vr::ofxr_allow_dlssfg());
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::OfxrMode)));
        let saved = std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
        assert!(saved.contains("stereo_mode = 2\n"));
        assert!(saved.contains("reconstruction_framework = 0\n"));
        assert!(saved.contains("ofxr_mode = 1\n"));
        let rows = vr_rows_for(VR_PAGE);
        assert!(rows.windows(2).any(|w| matches!(w, [VrRow::StereoMode, VrRow::ReconstructionFramework])));
        assert_eq!(vr_choices(s, VrRow::ReconstructionFramework), ["AFW", "OSR"]);
        assert_eq!(vr_when(VrRow::ReconstructionFramework).0, "now");
        assert_eq!(vr_when(VrRow::RtHistoryFix).0, "restart");
        for action in [DOWN, CONFIRM, RIGHT] { act_on(s, action); }
        assert!(!vr::osr_selected(), "reconstruction switches once the choice stands still");
        act_on(s, CONFIRM);
        assert_eq!(vr_current_idx(s, VrRow::ReconstructionFramework), 1);
        assert!(vr::osr_selected());
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AfwNear | VrRow::AfwNearVeh)));
        assert!(!vr_rows_for(VR_ADV_PAGE).iter().any(|r| matches!(r, VrRow::CameraPrediction | VrRow::HybridFill)));
        let saved = std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
        assert!(saved.contains("reconstruction_framework = 1\n"));
        assert!(saved.contains("stereo_mode = 2\n"));
        let restart = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(RESTART, "1")
            .env("LARP_VR", "1")
            .output().unwrap();
        let stdout = String::from_utf8_lossy(&restart.stdout);
        assert!(restart.status.success() && stdout.contains("1 passed;"),
            "{stdout}{}", String::from_utf8_lossy(&restart.stderr));
        act_on(s, UP);
        assert!(rows.iter().any(|r| matches!(r, VrRow::AimEye)));
        assert!(rows.iter().any(|r| matches!(r, VrRow::HandMarkers)));
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::FgHalfLock)));
        assert!(vr_rows_for(VR_PAGE).iter().any(|r| matches!(r,VrRow::TrackedHands)));
        for (i,deg) in [(0,-90),(16,-10),(36,90),(18,0)] {
            vr_apply(s,VrRow::WristPitch,i);
            assert_eq!(vr::wrist_pitch_deg(),deg);
            assert_eq!(vr_current_idx(s,VrRow::WristPitch),i);
            assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains(&format!("wrist_pitch_deg = {deg}\n")));
        }
        vr_apply(s,VrRow::FirstPerson,0);
        assert!(!crate::firstperson::on());
        vr_apply(s,VrRow::TrackedHands,1);
        assert!(crate::firstperson::on());
        assert!(std::fs::read_to_string(root.join("settings.ini")).unwrap().contains("first_person = on"));
        crate::firstperson::set(false);
        vr_apply(s,VrRow::FirstPerson,1);
        assert!(crate::firstperson::on());
        crate::firstperson::set(false);
        vr_apply(s,VrRow::TrackedHands,2);
        vr_apply(s,VrRow::TrackedHands,1);
        assert!(crate::firstperson::on() && vr::larp_arms());
        let child_root = root.join("switch");
        std::fs::create_dir_all(&child_root).unwrap();
        let switch = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, &child_root).env("LOCALAPPDATA", &child_root)
            .env("TEST_VIVR_SWITCH", "1").env("VIVR_PUENTE_LARPVR", "1")
            .env("LARP_VIVR_PREVIOUS_AIM", "1").output().unwrap();
        assert!(switch.status.success(), "{}", String::from_utf8_lossy(&switch.stderr));
        vr_apply(s,VrRow::TrackedHands,0);
        // Both eyes see the same spray and wind unless somebody chooses otherwise.
        assert_eq!(vr_current_idx(s,VrRow::SharedMotion),2);
        for i in [1,0,2] {
            vr_apply(s,VrRow::SharedMotion,i);
            assert_eq!(vr_current_idx(s,VrRow::SharedMotion),i);
            let saved=std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
            assert!(saved.contains(&format!("shared_motion = {i}\n")));
        }
        assert_eq!(vr_current_idx(s,VrRow::WaterDepth),1);
        for i in [0,1] {
            vr_apply(s,VrRow::WaterDepth,i);
            assert_eq!(vr_current_idx(s,VrRow::WaterDepth),i);
            let saved=std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
            assert!(saved.contains(&format!("water_depth = {i}\n")));
        }
        assert_eq!(vr_current_idx(s,VrRow::ExactFrames),1);
        for i in [2,0,1] {
            vr_apply(s,VrRow::ExactFrames,i);
            assert_eq!(vr_current_idx(s,VrRow::ExactFrames),i);
            let saved=std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
            assert!(saved.contains(&format!("exact_frames = {i}\n")));
        }
        for (row,key,max) in [
            (VrRow::HairSync,"hair_sync",1),
            (VrRow::AdaptiveLod,"adaptive_lod",2),
            (VrRow::AdaptiveCrowd,"adaptive_crowd",3),
            (VrRow::NativeDeferLists,"native_defer_lists",1),
            (VrRow::HudFollow,"hud_follow",2),
            (VrRow::PacingTrace,"pacing_trace",1),
            (VrRow::LateTick,"late_tick",1),
            (VrRow::CameraPrediction,"camera_prediction",1),
            (VrRow::HeadLead,"head_lead",2),
            (VrRow::LateWarp,"late_warp",1), (VrRow::LateHands,"late_hands",1), (VrRow::HandBackground,"hand_background",1), (VrRow::HandLead,"hand_lead",1),
            (VrRow::ViewTilt,"view_tilt",1),
            (VrRow::AfwNear,"afw_near",5),
            (VrRow::HybridFill,"hybrid_fill",1),
            (VrRow::TrackedHands,"skeletal_ik",2),
        ] {
            assert_eq!(vr_current_idx(s,row),0);
            assert_eq!(vr_choices(s,row).len(),max+1);
            for i in (0..=max).rev() {
                vr_apply(s,row,i);
                assert_eq!(vr_current_idx(s,row),i);
                let saved=std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
                assert!(saved.contains(&format!("{key} = {i}\n")));
                if key == "hair_sync" {
                    let restart = std::process::Command::new(std::env::current_exe().unwrap())
                        .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                        .env("LARP_TEST_HAIR_RESTART", i.to_string())
                        .env("LARP_VR", "1")
                        .output().unwrap();
                    let stdout = String::from_utf8_lossy(&restart.stdout);
                    assert!(restart.status.success() && stdout.contains("1 passed;"),
                        "{stdout}{}", String::from_utf8_lossy(&restart.stderr));
                }
                assert_eq!(vr::stereo_mode(),2);
            }
        }
        vr_apply(s, VrRow::HandMarkers, 1);
        vr_apply(s, VrRow::MenuScreen, 0);
        vr_apply(s, VrRow::HudScale, 0);
        vr_apply(s, VrRow::FgHalfLock, 1);
        assert!(vr::hand_markers());
        assert_eq!(vr::menu_screen_deg(), 30);
        assert!((vr::hud_scale() - 0.30).abs() < f32::EPSILON);
        assert_eq!(vr::fps_lock_mode(), 2);
        assert_eq!(vr::ofxr_mode(), 6);
        for action in [CONFIRM, RIGHT, CONFIRM] { act_on(s, action); }
        assert!(vr::stereo_synced());
        assert_eq!(vr::ofxr_mode(), 1);
        assert!(vr::ofxr_allow_dlssfg());
        assert!(vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::OfxrMode)));
        for mode in [6,7] {
            vr_apply(s,VrRow::StereoMode,mode);
            assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(
                r, VrRow::FgBackend | VrRow::OfaResolution
            )));
            if mode == 7 {
                assert_eq!(vr_choices(s, VrRow::FgHalfLock).len(), 2);
            }
            assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::ReconstructionFramework)));
            assert_eq!(vr_current_idx(s,VrRow::StereoMode),mode);
            assert!(vr::hybrid_selected() && vr::stereo_true() && vr::stereo_aer());
            assert_eq!(vr::afw_fg_selected(),mode==7);
            assert!(!vr::ofxr_allow_dlssfg());
            assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains(&format!("stereo_mode = {mode}\n")));
        }
        assert_eq!(vr_choices(s, VrRow::StereoMode)[5], "AER + Reconstruction + FrameGen");
        // A shared profile can have a selection from the separate runtime.
        set_launcher_nonlinear_flag(true);
        vr_apply(s, VrRow::StereoMode, 5);
        assert_eq!(vr_current_idx(s, VrRow::StereoMode), 5);
        assert_eq!(vr_choices(s, VrRow::StereoMode).len(), NONLINEAR_INDEX);
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r,
            VrRow::NonlinearOuter | VrRow::NonlinearGrid | VrRow::NonlinearGaze)));
        vr_apply(s, VrRow::StereoMode, NONLINEAR_INDEX);
        assert_eq!(vr_current_idx(s, VrRow::StereoMode), 5);
        assert_eq!(launcher_env_i32("nonlinear_renderer", 0), 1);
        assert!(vr::afw_fg_selected() && vr::stereo_aer() && vr::stereo_true());
        assert!(vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::ReconstructionFramework)));
        assert_eq!(vr_current_idx(s, VrRow::ReconstructionFramework), 1);
        vr_apply(s, VrRow::ReconstructionFramework, 0);
        assert_eq!(vr_current_idx(s, VrRow::StereoMode), 5);
        assert_eq!(vr_choices(s, VrRow::StereoMode).len(), NONLINEAR_INDEX);
        set_launcher_nonlinear_flag(false);
        assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains("reconstruction_framework = 0\n"));
        assert!(vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::FgHalfLock)));
        assert!(vr_rows_for(VR_ADV_PAGE).iter().any(|r| matches!(r, VrRow::HairSync)));
        let extras = [VrRow::HairSync, VrRow::AdaptiveLod, VrRow::PacingTrace, VrRow::HudFollow,
            VrRow::AfwNear,
    VrRow::AfwNearVeh, VrRow::HybridFill, VrRow::TrackedHands];
        for idx in [1, 0] {
            for option in extras {
                vr_apply(s, option, idx);
                assert!(vr::afw_fg_selected() && vr::stereo_aer());
                assert_eq!(vr::fps_lock_mode(), 2);
                assert!(!vr::ofxr_allow_dlssfg());
            }
        }
        assert!(!vr::ofxr_allow_dlssfg()); // Never run pre-reconstruction FG.
        assert_eq!(vr_current_idx(s, VrRow::StereoMode), 5);
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::OfxrMode)));
        assert!(std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap().contains("stereo_mode = 5\n"));
        assert_eq!(vr_choices(s, VrRow::FgBackend), ["OFA", "DLSS FrameGen"]);
        assert_eq!(vr_choices(s, VrRow::OfaResolution), ["25%", "50%"]);
        for (index, backend) in [(0, 1), (1, 0)] {
            vr_apply(s, VrRow::FgBackend, index);
            assert_eq!(vr_current_idx(s, VrRow::FgBackend), index);
            if backend != 0 {
                vr_apply(s, VrRow::FgHalfLock, 2);
            }
            let multiplier = vr_current_idx(s, VrRow::FgHalfLock) + 2;
            for framework in [1, 0] {
                vr_apply(s, VrRow::ReconstructionFramework, framework);
                assert_eq!(vr::osr_selected(), framework == 1);
                assert_eq!(vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AfwNear)), framework == 0);
                assert_eq!(vr_current_idx(s, VrRow::FgBackend), index);
                assert_eq!(vr_current_idx(s, VrRow::FgHalfLock), multiplier - 2);
                let saved = std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
                assert!(saved.contains("stereo_mode = 5\n"));
                assert!(saved.contains(&format!("reconstruction_framework = {framework}\n")));
                assert!(saved.contains(&format!("framegen_backend = {backend}\n")));
                assert!(saved.contains(&format!("framegen_multiplier = {multiplier}\n")));
            }
            let rows = vr_rows_for(VR_PAGE);
            assert!(rows.windows(2).any(|w| matches!(w, [VrRow::FgBackend, VrRow::FgHalfLock])));
            assert_eq!(rows.iter().any(|r| matches!(r, VrRow::OfaResolution)), backend == 1);
            assert_eq!(vr_choices(s, VrRow::FgHalfLock).len(), if backend == 0 { 2 } else { 3 });
            if backend == 0 {
                assert!(vr_current_idx(s, VrRow::FgHalfLock) < 2);
                continue;
            }
            for idx in 0..3 {
                vr_apply(s, VrRow::FgHalfLock, idx);
                assert_eq!(vr_current_idx(s, VrRow::FgHalfLock), idx);
            }
            for idx in 0..vr_choices(s, VrRow::OfaResolution).len() {
                vr_apply(s, VrRow::OfaResolution, idx);
                assert_eq!(vr_current_idx(s, VrRow::OfaResolution), idx);
                assert_eq!(vr::framegen::ofa_resolution(), [25, 50][idx]);
            }
            let saved = std::fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
            assert!(saved.contains(&format!("framegen_backend = {backend}\n")));
            assert!(saved.contains("framegen_multiplier = 4\n"));
            assert!(saved.contains("ofa_resolution = 50\n"));
        }
        vr_apply(s, VrRow::StereoMode, 2);
        assert!(!vr::afw_fg_selected() && vr::stereo_aer());
        assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(
            r, VrRow::FgBackend | VrRow::OfaResolution | VrRow::FgHalfLock
        )));
        vr_apply(s, VrRow::StereoMode, 3);
        assert_eq!(vr::ofxr_mode(), 1);
    }

    #[test]
    fn native_projection_is_separate_with_or_without_nonlinear() {
        for nonlinear in [false, true] {
            let original = stereo_choices(nonlinear, false);
            let dual = stereo_choices(nonlinear, true);
            let index = dual_pass_index(nonlinear);
            assert_eq!(original.len(), index);
            assert_eq!(&dual[..index], original.as_slice());
            assert_eq!(dual[index], "Native Stereo (Dual Pass)");
            if nonlinear {
                assert!(dual[NONLINEAR_INDEX].starts_with("Nonlinear"));
            }
            assert_eq!(dual[ALTERNATE_AER_INDEX], "Alternate AER (OFXR)");
        }
        assert_eq!(NATIVE_OUTPUTS, ["Native 1x", "Hybrid 2x", "Hybrid 3x", "Hybrid 4x", "DLSS FG 2x", "DLSS FG 3x", "DLSS FG 4x"]);
    }

    #[test]
    fn native_dlss_menu_roundtrip() {
        use larp_gpu::vr;
        use std::{env,fs,process};
        const CHILD:&str="LARP_TEST_NATIVE_DLSS_MENU";
        if env::var_os(CHILD).is_none() {
            let root=env::temp_dir().join(format!("larp-ng-menu-{}",process::id()));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("larp")).unwrap();
            fs::write(root.join("larp/vr_settings.ini"),"stereo_mode = 10\nnative_rate = 3\n").unwrap();
            for phase in ["legacy","reload"] {
                let out=process::Command::new(env::current_exe().unwrap())
                    .args(["--exact",std::thread::current().name().unwrap(),"--nocapture"])
                    .env(CHILD,phase).env("LOCALAPPDATA",&root).env("LARP_VR","1").output().unwrap();
                assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed;"),
                        "{phase} {:?} {:?}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr));
            }
            fs::remove_dir_all(&root).unwrap();
            return;
        }
        assert!(vr::active());
        let mut s=open_menu();
        s.menu.page=VR_PAGE;
        assert_eq!(vr::stereo_mode(),DUAL_PASS_MODE);
        if env::var(CHILD).unwrap()=="reload" {
            assert_eq!(vr_current_idx(&s,VrRow::NativeOutput),6);
            assert!(vr::native_dlss());
            return;
        }
        assert_eq!(vr_current_idx(&s,VrRow::NativeOutput),2);
        for (idx,rate) in [1,2,3,4,2,3,4].into_iter().enumerate() {
            vr_apply(&mut s,VrRow::NativeOutput,idx);
            assert_eq!(vr::native_rate(),rate);
            assert_eq!(vr::native_dlss(),idx>=4);
            assert_eq!(vr_current_idx(&s,VrRow::NativeOutput),idx);
            let hybrid=(1..=3).contains(&idx);
            assert_eq!(vr_rows_for(VR_ADV_PAGE).contains(&VrRow::ExactFrames),hybrid);
            // Only the search has a resolution.
            for exact in [0,1] {
                vr::set_exact_frames(exact);
                assert_eq!(vr_rows_for(VR_PAGE).contains(&VrRow::OfaResolution),hybrid && exact==0);
            }
        }
    }

    #[test]
    fn alternate_aer_menu_keeps_independent_output_and_resolution_across_restart() {
        use larp_gpu::vr;
        use std::{env, fs, process};
        const CHILD: &str = "LARP_TEST_ALTERNATE_AER_MENU";
        let Some(root) = env::var_os(CHILD) else {
            let root = env::temp_dir().join(format!("larp-alternate-aer-{}", process::id()));
            fs::create_dir(&root).unwrap();
            fs::create_dir(root.join("larp")).unwrap();
            fs::write(root.join("larp/vr_settings.ini"),
                "stereo_mode = 7\nofxr_mode = 2\nfps_lock = 2\nframegen_backend = 1\nframegen_multiplier = 3\n\
                 ofa_resolution = 50\n").unwrap();
            for phase in ["legacy", "reload"] {
                let output = process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, &root)
                    .env("LARP_TEST_ALTERNATE_PHASE", phase)
                    .env("LOCALAPPDATA", &root)
                    .env("LARP_VR", "1")
                    .output().unwrap();
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(output.status.success() && stdout.contains("1 passed;"),
                    "{phase}: {stdout}{}", String::from_utf8_lossy(&output.stderr));
            }
            fs::remove_dir_all(root).unwrap();
            return;
        };
        assert_eq!(env::var_os("LOCALAPPDATA").unwrap(), root);
        assert!(vr::active());
        let mut s = open_menu();
        s.menu.page = VR_PAGE;
        let legacy = env::var("LARP_TEST_ALTERNATE_PHASE").unwrap() == "legacy";
        if legacy {
            assert_eq!(vr_current_idx(&s, VrRow::StereoMode), 7);
            assert!(!vr::aer_motion_recovery());
            assert!(!vr::aer_cabin_sr());
            for mode in 0..=8 {
                vr::set_stereo_mode(mode);
                let cabin = vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AerCabinSr));
                assert_eq!(cabin, matches!(mode, 2 | 5), "mode {mode}");
                if mode == 5 {
                    vr_apply(&mut s, VrRow::AerCabinSr, 1);
                    assert_eq!(vr_current_idx(&s, VrRow::AerCabinSr), 1);
                }
                let visible = vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AerMotionRecovery));
                assert_eq!(visible, matches!(mode, 2 | 5 | 8), "mode {mode}");
            }
            vr::set_stereo_mode(7);
            assert!(!vr_rows_for(VR_PAGE).iter().any(|r| matches!(r, VrRow::AlternateOutput)));
            s.menu.cursor[VR_PAGE] = vr_rows_for(VR_PAGE).iter().position(|r| matches!(r, VrRow::StereoMode)).unwrap();
            for action in [CONFIRM, RIGHT, CONFIRM] {
                act_on_vr(&mut s, VR_PAGE, action);
            }
        }
        assert!(vr::alternate_selected());
        assert_eq!(vr_current_idx(&s, VrRow::StereoMode), 8);
        assert_eq!(vr_choices(&s, VrRow::StereoMode)[8], "Alternate AER (OFXR)");
        assert!(!vr_rows_for(VR_PAGE).contains(&VrRow::NativeOutput));
        assert_eq!(vr_choices(&s, VrRow::AlternateOutput), ["Hybrid 2x", "Hybrid 4x", "DLSS FG 2x", "DLSS FG 4x"]);
        let rows = vr_rows_for(VR_PAGE);
        assert!(rows.windows(3).any(|w| matches!(w, [VrRow::StereoMode, VrRow::AlternateOutput, VrRow::OfaResolution])));
        assert!(!rows.iter().any(|r| matches!(r, VrRow::ReconstructionFramework | VrRow::OfxrMode |
            VrRow::FgBackend | VrRow::FgHalfLock | VrRow::AfwNear | VrRow::AfwNearVeh | VrRow::HybridReflect)));
        assert!(vr_rows_for(VR_ADV_PAGE).iter().any(|r| matches!(r, VrRow::RtPerEye)));
        if legacy {
            assert_eq!(vr_current_idx(&s, VrRow::AlternateOutput), 0);
            assert_eq!(vr_current_idx(&s, VrRow::OfaResolution), 1);
            for (idx, output, hybrid) in [(3, 2, false), (0, 1, true), (2, 1, false), (1, 2, true)] {
                vr_apply(&mut s, VrRow::AlternateOutput, idx);
                assert_eq!(vr_current_idx(&s, VrRow::AlternateOutput), idx);
                assert_eq!(vr::framegen::alternate_output(), output);
                assert_eq!(vr::framegen::alternate_hybrid(), hybrid);
                assert_eq!(vr_rows_for(VR_PAGE).contains(&VrRow::OfaResolution), hybrid);
                assert_eq!(vr_current_idx(&s, VrRow::OfaResolution), 1);
            }
            vr_apply(&mut s, VrRow::OfaResolution, 0);
            for idx in [1, 0, 1] {
                vr_apply(&mut s, VrRow::AerMotionRecovery, idx);
                assert_eq!(vr_current_idx(&s, VrRow::AerMotionRecovery), idx);
            }
        }
        assert!(vr::aer_cabin_sr());
        assert!(vr::aer_motion_recovery());
        assert_eq!(vr_current_idx(&s, VrRow::AlternateOutput), 1);
        assert_eq!(vr_current_idx(&s, VrRow::OfaResolution), 0);
        let saved = fs::read_to_string(std::path::PathBuf::from(root).join("larp/vr_settings.ini")).unwrap();
        for entry in ["stereo_mode = 8", "alternate_output = 2", "alternate_hybrid = 1", "alternate_dlss = 0", "alternate_resolution = 25",
            "framegen_multiplier = 3", "ofa_resolution = 50", "ofxr_mode = 2", "aer_motion_recovery = 1", "aer_cabin_sr = 1"] {
            assert!(saved.lines().any(|line| line == entry), "missing {entry}");
        }
    }

    #[test]
    fn reflection_quality_waits_for_restart_in_both_directions() {
        use crate::settings::{BLOCK_SIZE, applying, load};
        use std::sync::atomic::Ordering;

        // load and applying touch process-wide settings shared with other tests.
        const CHILD: &str = "LARP_TEST_REFLECTION_RESTART";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(
                output.status.success() && stdout.contains("1 passed;"),
                "{stdout}{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let root = std::env::temp_dir().join(format!("larp-reflections-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("settings.ini");
        std::fs::write(&path, "[untested]\nreflection_quality = default\n").unwrap();
        let apply = |title: i32| {
            let mut block = [0u8; BLOCK_SIZE];
            block[0x4c4..0x4c8].copy_from_slice(&title.to_le_bytes());
            // SAFETY: this test owns a complete, writable settings block.
            unsafe { applying(block.as_mut_ptr()) };
            i32::from_le_bytes(block[0x4c4..0x4c8].try_into().unwrap())
        };
        load(path.clone());
        assert_eq!(apply(0), 0);
        for (actions, saved, title, current, next) in [
            (&[LEFT][..], "ultra", 0, 0, 3),
            (&[RIGHT, RIGHT][..], "low", 1, 3, 0),
            (&[LEFT][..], "default", 1, 0, 1),
        ] {
            {
                let mut guard = state();
                let s = guard.as_mut().unwrap();
                s.live = true;
                s.menu.page = UNTESTED_PAGE;
                let rows = on_page(s, UNTESTED_PAGE);
                let row = rows.iter()
                    .position(|&i| s.opts[i].def.key == "reflection_quality")
                    .unwrap();
                s.menu.cursor[UNTESTED_PAGE] = row;
                act_on(s, CONFIRM);
                for &action in actions {
                    act_on(s, action);
                }
                act_on(s, CONFIRM);
                let opt = &s.opts[rows[row]];
                assert_eq!(when_text(opt.when(s.live)).0, "restart");
                assert_ne!(opt.wanted, opt.running);
                assert_eq!(opt.queued, None);
                assert!(!QUEUED.load(Ordering::Acquire));
            }
            assert_eq!(apply(title), current);
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                format!("[untested]\nreflection_quality = {saved}\n")
            );
            load(path.clone());
            assert_eq!(apply(1), next);
        }

        let mut guard = state();
        let s = guard.as_mut().unwrap();
        s.live = true;
        for (key, when) in [("mirror_quality", When::Reset), ("particle_quality", When::Now)] {
            let i = s.opts.iter().position(|o| o.def.key == key).unwrap();
            assert_eq!(s.opts[i].when(s.live), when);
            change(s, i, Some(1));
            assert_eq!(s.opts[i].queued, Some(Some(1)));
            assert!(QUEUED.swap(false, Ordering::AcqRel));
        }
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn the_limiter_row_fits_and_follows_the_advisor() {
        let r = limiter_row();
        assert_eq!(r.band, Band::Plain);
        assert_eq!(r.spans[0].text, "Limiter:");
        assert!(1 + r.spans[0].text.len() < usize::from(LIMITER_AT));
        assert_eq!(r.spans[1].column, LIMITER_AT);
        // Every summary the advisor makes fits the menu's width.
        assert!(usize::from(LIMITER_AT) + advisor::SUMMARY_MOST <= usize::from(COLUMNS));
        assert!(r.spans[1].text.chars().count() <= advisor::SUMMARY_MOST);
        // Drawing records the advisor's generation, so the menu redraws
        // only when the summary moves.
        let mut s = open_menu();
        s.menu.limiter_seen = u64::MAX;
        show(&mut s);
        assert_ne!(s.menu.limiter_seen, u64::MAX);
        s.menu.page = CONTROLS_PAGE;
        s.menu.limiter_seen = u64::MAX;
        show(&mut s);
        assert_ne!(s.menu.limiter_seen, u64::MAX);
        overlay::hide();
    }

    #[test]
    fn upscaler_mode_default_fits_and_resets_without_baking_in_the_profile() {
        use crate::console::{self, Console};
        // The profile and frame-reset hooks are process-wide.
        const CHILD: &str = "LARP_TEST_F10_UPSCALER";
        if std::env::var_os(CHILD).is_none() {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                .env(CHILD, "1")
                .output().unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert!(output.status.success() && stdout.contains("1 passed;"), "{stdout}{}", String::from_utf8_lossy(&output.stderr));
            return;
        }
        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-upscaler-menu-{}.ini", std::process::id()));
        let contents = "[picture]\nupscaler = off\nupscaler_mode = performance\n";
        std::fs::write(&s.path, contents).unwrap();
        s.file = file::File::parse(contents);
        s.opts = crate::settings::options(&s.path, &s.file);
        let i = s.opts.iter().position(|o| o.def.target == Target::UpscalerScale).unwrap();
        s.opts[i].env = None;
        let def = s.opts[i].def;
        assert!(on_page(&s, PICTURE_PAGE).contains(&i));
        assert!(wrap(def.about, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS);
        assert!(def.label.len() < usize::from(VALUE_AT - LABEL_AT));
        for (profile, label) in [
            (Console::SeriesX, "default (performance)"),
            (Console::SeriesS, "default (quality)"),
            (Console::SeriesX, "default (performance)"),
        ] {
            console::set(profile);
            assert_eq!(s.opts[i].text(None), label);
            assert!(format!("< {label} >").len() < usize::from(WHEN_AT - VALUE_AT));
            assert_eq!(s.opts[i].text(s.opts[i].wanted), "performance");
        }
        console::set(Console::SeriesS);
        let mut request = 0_u8;
        larp_gpu::dlss::reset_hooked(&raw mut request as usize);
        larp_gpu::dlss::render_thread_hooked();
        assert_eq!(s.opts[i].when(s.live), When::Reset);
        let performance = s.opts[i].wanted;
        for choice in [None, performance, None] {
            change(&mut s, i, choice);
            assert_eq!(s.opts[i].running, choice);
            assert_eq!(s.opts[i].text(choice), if choice.is_some() { "performance" } else { "default (quality)" });
            let saved = std::fs::read_to_string(&s.path).unwrap();
            assert!(saved.contains("upscaler = off"));
            assert_eq!(crate::settings::options(&s.path, &file::File::parse(&saved))[i].running, choice);
        }
        std::fs::remove_file(s.path).unwrap();
    }

    #[test]
    fn hdr_fx_controls_persist_and_only_live_groups_change_this_run() {
        use crate::settings::{
            NOFILTER_HOOK_OTHER_CODE, NOFILTER_HOOK_PLACED, nofilter_mask, options_for_mode, ours_status,
            set_nofilter_hook,
        };
        use larp_game::settings::NOFILTER_ALL;

        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-visuals-menu-{}.ini", std::process::id()));
        let contents = "[picture]\n; keep\nrain_fix = off\n[other]\ncustom = keep\n";
        std::fs::write(&s.path, contents).unwrap();
        s.file = file::File::parse(contents);
        s.opts = options_for_mode(&s.path, &s.file, true);
        let index = |s: &State, key: &str| s.opts.iter().position(|o| o.def.key == key).unwrap();
        let startup = ["vignette", "depth_of_field", "aim_vignette", "dark_edges", "lens_flare", "screen_overlay", "weather_fix"];
        for key in startup {
            let i = index(&s, key);
            assert!(!hidden_in_vr(key) && on_page(&s, HDR_FX_PAGE).contains(&i));
            assert!(matches!(s.opts[i].when(true), When::Start(_)));
            let choice = Some(usize::from(key == "weather_fix"));
            change(&mut s, i, choice);
            assert_eq!(s.opts[i].running, None);
            assert_eq!(s.opts[i].wanted, choice);
        }
        let groups = ["nofilter_vignette", "nofilter_color", "nofilter_grain", "nofilter_lens"];
        let first = index(&s, groups[0]);
        set_nofilter_hook(NOFILTER_HOOK_OTHER_CODE);
        assert!(matches!(s.opts[first].when(true), When::Start(_)));
        assert!(ours_status(s.opts[first].def).contains("VISE"));
        set_nofilter_hook(NOFILTER_HOOK_PLACED);
        for key in groups {
            let i = index(&s, key);
            assert!(!hidden_in_vr(key) && on_page(&s, HDR_FX_PAGE).contains(&i));
            assert_eq!(s.opts[i].when(false), When::Now);
            change(&mut s, i, Some(1));
            assert_eq!(s.opts[i].running, Some(1));
        }
        assert_eq!(nofilter_mask(), NOFILTER_ALL);
        let saved = std::fs::read_to_string(&s.path).unwrap();
        assert!(saved.contains("; keep") && saved.contains("rain_fix = off") && saved.contains("custom = keep"));
        let reread = options_for_mode(&s.path, &file::File::parse(&saved), true);
        for key in startup.into_iter().chain(groups) {
            let i = index(&s, key);
            assert_eq!(reread[i].running, s.opts[i].wanted, "{key}");
        }
        for (i, key) in groups.into_iter().enumerate() {
            let idx = index(&s, key);
            change(&mut s, idx, None);
            assert_eq!(nofilter_mask(), NOFILTER_ALL & !((1 << (i + 1)) - 1));
        }
        set_nofilter_hook(crate::settings::NOFILTER_HOOK_NONE);
        std::fs::remove_file(s.path).unwrap();
    }

    #[test]
    fn rain_fix_changes_live_and_reset_restores_the_launcher_default() {
        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-rain-menu-{}.ini", std::process::id()));
        let contents = "[picture]\nrain_fix = default\n; keep\n";
        std::fs::write(&s.path, contents).unwrap();
        s.file = file::File::parse(contents);
        s.opts = crate::settings::options(&s.path, &s.file);
        let i = s.opts.iter().position(|o| o.def.target == Target::RainFix).unwrap();
        assert!(on_page(&s, HDR_FX_PAGE).contains(&i));
        assert_eq!(s.opts[i].when(false), When::Now);
        assert_eq!(s.opts[i].written(), None);
        for (pick, expected) in [(Some(1), Some(true)), (Some(0), Some(false)), (None, None)] {
            change(&mut s, i, pick);
            assert_eq!(crate::settings::rain_fix(), expected);
            let saved = std::fs::read_to_string(&s.path).unwrap();
            assert!(saved.contains("; keep"));
            let reread = crate::settings::options(&s.path, &file::File::parse(&saved));
            assert_eq!(reread[i].running, pick);
        }
        std::fs::remove_file(s.path).unwrap();
    }

    #[test]
    fn neural_rendering_round_trips_launcher_and_f10_choices() {
        use crate::settings::options;
        use larp_gpu::dlss::nr;

        let mut s = open_menu();
        s.path = std::env::temp_dir().join(format!("larp-nr-menu-{}.ini", std::process::id()));
        let launcher = "[picture]\nneural_rendering = off\nneural_rendering_scale = 75%\n; keep\n";
        std::fs::write(&s.path, launcher).unwrap();
        s.file = file::File::parse(launcher);
        s.opts = options(&s.path, &s.file);
        let find = |target| s.opts.iter().position(|o| o.def.target == target).unwrap();
        let on = find(Target::NeuralRendering);
        let scale = find(Target::NeuralRenderingScale);
        for index in [on, scale] {
            let opt = &s.opts[index];
            assert!(on_page(&s, PICTURE_PAGE).contains(&index));
            assert!(wrap(opt.def.about, (COLUMNS - 2) as usize).len() <= ABOUT_ROWS);
            assert!(opt.def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT));
            assert_eq!(opt.when(false), When::Now);
            crate::settings::ours(opt.def.target, opt.written());
        }
        assert!(!nr::asked());
        assert_eq!(nr::scale(), 0.75);
        change(&mut s, on, Some(1));
        change(&mut s, scale, Some(2));
        assert!(nr::asked());
        assert_eq!(nr::scale(), 0.5);
        assert!(nr::status().chars().count() <= usize::from(COLUMNS - 2));
        let saved = std::fs::read_to_string(&s.path).unwrap();
        assert!(saved.contains("; keep"));
        let reread = options(&s.path, &file::File::parse(&saved));
        assert_eq!(reread[on].written(), Some(1.0));
        assert_eq!(reread[scale].written(), Some(0.5));
        change(&mut s, on, None);
        change(&mut s, scale, None);
        assert!(!nr::asked());
        assert_eq!(nr::scale(), 1.0);
        std::fs::remove_file(s.path).unwrap();
    }

    /// The screen effects' help texts carry their warnings: each is shown whole in the
    /// panel's rows for it, and each label fits before the value's column.
    #[test]
    fn the_screen_effects_help_fits_the_panel() {
        for key in ["depth_of_field", "vignette", "aim_vignette", "dark_edges", "lens_flare", "screen_overlay", "heat_haze"] {
            let def = larp_game::settings::SETTINGS.iter().find(|s| s.key == key).expect(key);
            let about = wrap(def.about, (COLUMNS - 2) as usize);
            assert!(about.len() <= ABOUT_ROWS, "{key}: {about:?}");
            assert!(def.about.starts_with("Experimental"), "{key}");
            assert!(def.label.chars().count() < usize::from(VALUE_AT - LABEL_AT), "{key}");
        }
    }

    #[test]
    fn cutscene_view_menu_row_fits_and_roundtrips() {
        use larp_gpu::vr;
        use std::{env, fs, process};
        const CHILD: &str = "LARP_TEST_CUTSCENE_VIEW_MENU";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!("larp-cutscene-view-{}", process::id()));
            fs::create_dir(&root).unwrap();
            for phase in ["save", "reload"] {
                let out = process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, phase)
                    .env("LOCALAPPDATA", &root)
                    .env("LARP_VR", "1")
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(
                    out.status.success() && stdout.contains("1 passed;"),
                    "{phase}: {stdout}{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            fs::remove_dir_all(&root).unwrap();
            return;
        }
        assert!(vr::active());
        let mut s = open_menu();
        s.menu.page = VR_PAGE;
        let (label, about) = vr_row_meta(VrRow::CutsceneView);
        assert!(label.len() < usize::from(VALUE_AT - LABEL_AT));
        assert!(wrap(about, larp_gpu::overlay::menu_text_columns(COLUMNS - 2)).len() <= ABOUT_ROWS);
        for choice in vr_choices(&s, VrRow::CutsceneView) {
            assert!(format!("< {choice} >").len() < usize::from(WHEN_AT - VALUE_AT), "{choice}");
        }
        if env::var(CHILD).unwrap() == "reload" {
            assert_eq!((vr::cutscene_view(), vr_current_idx(&s, VrRow::CutsceneView)), (2, 2));
            return;
        }
        // True Size, the official launcher's Full VR.
        assert_eq!((vr::cutscene_view(), vr_current_idx(&s, VrRow::CutsceneView)), (1, 1));
        assert!(vr_rows_for(VR_PAGE).contains(&VrRow::CutsceneView));
        assert_eq!(vr_when(VrRow::CutsceneView).0, "now");
        for view in [0, 2] {
            vr_apply(&mut s, VrRow::CutsceneView, view);
            assert_eq!((vr::cutscene_view() as usize, vr_current_idx(&s, VrRow::CutsceneView)), (view, view));
            let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
            let saved = fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
            // The official launcher would turn a 2 into True Size.
            let lines: Vec<_> = saved.lines().filter(|l| l.starts_with("cutscene_")).collect();
            assert_eq!(lines, ["cutscene_view = 0".to_string(), format!("cutscene_flat = {}", u32::from(view == 2))]);
        }
    }

    #[test]
    fn scope_3d_menu_row_fits_and_roundtrips() {
        use larp_gpu::vr;
        use std::{env, fs, process};
        const CHILD: &str = "LARP_TEST_SCOPE_3D_MENU";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!("larp-scope-3d-{}", process::id()));
            fs::create_dir(&root).unwrap();
            for phase in ["save", "reload"] {
                let out = process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, phase)
                    .env("LOCALAPPDATA", &root)
                    .env("LARP_VR", "1")
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(
                    out.status.success() && stdout.contains("1 passed;"),
                    "{phase}: {stdout}{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            fs::remove_dir_all(&root).unwrap();
            return;
        }
        assert!(vr::active());
        let mut s = open_menu();
        s.menu.page = VR_PAGE;
        let (label, about) = vr_row_meta(VrRow::Scope3d);
        assert!(label.len() < usize::from(VALUE_AT - LABEL_AT));
        assert!(wrap(about, larp_gpu::overlay::menu_text_columns(COLUMNS - 2)).len() <= ABOUT_ROWS);
        for choice in vr_choices(&s, VrRow::Scope3d) {
            assert!(format!("< {choice} >").len() < usize::from(WHEN_AT - VALUE_AT), "{choice}");
        }
        if env::var(CHILD).unwrap() == "reload" {
            assert_eq!(vr::scope_3d_mode(), 1);
            assert_eq!(vr_current_idx(&s, VrRow::Scope3d), 1);
            return;
        }
        assert_eq!(vr::scope_3d_mode(), 0);
        assert_eq!(vr_current_idx(&s, VrRow::Scope3d), 0);
        assert!(vr_rows_for(VR_PAGE).contains(&VrRow::Scope3d));
        assert_eq!(vr_when(VrRow::Scope3d).0, "now");
        vr_apply(&mut s, VrRow::Scope3d, 2);
        assert_eq!(vr::scope_3d_mode(), 2);
        vr_apply(&mut s, VrRow::Scope3d, 1);
        assert_eq!(vr::scope_3d_mode(), 1);
        let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
        let saved = fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
        assert!(saved.lines().any(|l| l == "scope_3d = 1"), "{saved}");
    }

    #[test]
    fn scope_stab_menu_row_fits_and_roundtrips() {
        use larp_gpu::vr;
        use std::{env, fs, process};
        const CHILD: &str = "LARP_TEST_SCOPE_STAB_MENU";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!("larp-scope-stab-{}", process::id()));
            fs::create_dir(&root).unwrap();
            for phase in ["save", "reload"] {
                let out = process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, phase)
                    .env("LOCALAPPDATA", &root)
                    .env("LARP_VR", "1")
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(
                    out.status.success() && stdout.contains("1 passed;"),
                    "{phase}: {stdout}{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            fs::remove_dir_all(&root).unwrap();
            return;
        }
        assert!(vr::active());
        let mut s = open_menu();
        s.menu.page = VR_PAGE;
        let (label, about) = vr_row_meta(VrRow::ScopeStab);
        assert!(label.len() < usize::from(VALUE_AT - LABEL_AT));
        assert!(wrap(about, larp_gpu::overlay::menu_text_columns(COLUMNS - 2)).len() <= ABOUT_ROWS);
        for choice in vr_choices(&s, VrRow::ScopeStab) {
            assert!(format!("< {choice} >").len() < usize::from(WHEN_AT - VALUE_AT), "{choice}");
        }
        if env::var(CHILD).unwrap() == "reload" {
            assert_eq!(vr::scope_stab_mode(), 2);
            assert_eq!(vr_current_idx(&s, VrRow::ScopeStab), 2);
            return;
        }
        assert_eq!(vr::scope_stab_mode(), 0);
        assert_eq!(vr_current_idx(&s, VrRow::ScopeStab), 0);
        assert!(vr_rows_for(VR_PAGE).contains(&VrRow::ScopeStab));
        assert_eq!(vr_when(VrRow::ScopeStab).0, "now");
        vr_apply(&mut s, VrRow::ScopeStab, 3);
        assert_eq!(vr::scope_stab_mode(), 3);
        vr_apply(&mut s, VrRow::ScopeStab, 1);
        assert_eq!(vr::scope_stab_mode(), 1);
        vr_apply(&mut s, VrRow::ScopeStab, 2);
        assert_eq!(vr::scope_stab_mode(), 2);
        let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
        let saved = fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
        assert!(saved.lines().any(|l| l == "scope_stab = 2"), "{saved}");
    }

    #[test]
    fn scope_pitch_dof_and_detail_menu_rows_fit_and_roundtrip() {
        use larp_gpu::vr;
        use std::{env, fs, process};
        const CHILD: &str = "LARP_TEST_SCOPE_EXTRAS_MENU";
        if env::var_os(CHILD).is_none() {
            let root = env::temp_dir().join(format!("larp-scope-extras-{}", process::id()));
            fs::create_dir(&root).unwrap();
            for phase in ["save", "reload"] {
                let out = process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
                    .env(CHILD, phase)
                    .env("LOCALAPPDATA", &root)
                    .env("LARP_VR", "1")
                    .output()
                    .unwrap();
                let stdout = String::from_utf8_lossy(&out.stdout);
                assert!(
                    out.status.success() && stdout.contains("1 passed;"),
                    "{phase}: {stdout}{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
            fs::remove_dir_all(&root).unwrap();
            return;
        }
        assert!(vr::active());
        let mut s = open_menu();
        s.menu.page = VR_PAGE;
        for row in [VrRow::ScopePitch, VrRow::ScopeDof, VrRow::ScopeDetail] {
            let (label, about) = vr_row_meta(row);
            assert!(label.len() < usize::from(VALUE_AT - LABEL_AT), "{row:?}");
            assert!(wrap(about, larp_gpu::overlay::menu_text_columns(COLUMNS - 2)).len() <= ABOUT_ROWS, "{row:?}: {about}");
            for choice in vr_choices(&s, row) {
                assert!(format!("< {choice} >").len() < usize::from(WHEN_AT - VALUE_AT), "{row:?}: {choice}");
            }
            assert!(vr_rows_for(VR_PAGE).contains(&row), "{row:?}");
            assert_eq!(vr_when(row).0, "now", "{row:?}");
        }
        if env::var(CHILD).unwrap() == "reload" {
            assert!((vr::scope_pitch_deg() - (-2.5)).abs() < 0.05);
            assert_eq!(vr::scope_dof_mode(), 2);
            assert_eq!(vr::scope_detail_mode(), 2);
            return;
        }
        assert!((vr::scope_pitch_deg()).abs() < 0.05);
        assert_eq!(vr::scope_dof_mode(), 1);
        assert_eq!(vr::scope_detail_mode(), 1);
        // -2.5 deg is index 7 in VR_SCOPE_PITCH_STEPS (-6.0, -5.5, -5.0, -4.5, -4.0, -3.5, -3.0, -2.5)
        vr_apply(&mut s, VrRow::ScopePitch, 7);
        vr_apply(&mut s, VrRow::ScopeDof, 2);
        vr_apply(&mut s, VrRow::ScopeDetail, 2);
        let root = std::path::PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
        let saved = fs::read_to_string(root.join("larp/vr_settings.ini")).unwrap();
        assert!(saved.lines().any(|l| l == "scope_pitch_deg = -2.5"), "{saved}");
        assert!(saved.lines().any(|l| l == "scope_dof = 2"), "{saved}");
        assert!(saved.lines().any(|l| l == "scope_detail = 2"), "{saved}");
    }
}
