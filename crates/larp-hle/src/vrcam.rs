//! True in-engine 6DoF VR camera + decoupled aim-vs-head view hook for the title (build 1.0.2.1).
//!
//! Hooks `CViewportGame::PropagateFromCamFrame` (`RVA 0x04A2_47E0`), which has a single caller
//! (`0x00A81B24`) that copies the global published `camFrame` (`0x14A02CF40`) onto the stack,
//! propagates it into `CViewportGame`, and immediately `memcpy`s the resulting `grcViewport`
//! into `g_frame_viewports_q[VP_IDX_A]`.
//!
//! Because `rcx` points to the local stack copy of `camFrame` (rows `[0]=right, [1]=forward,
//! [2]=up, [3]=position`, world Z-up):
//! - Translating `camFrame[3]` gives true in-engine 6DoF head position without touching shadow
//!   cascades, minimaps, or cubemaps.
//! - Rotating `camFrame[0..3]` by `vr::view_decouple_yp()` decouples the drawn head view from
//!   the game's global `camFrame` (`0x14A02CF40`), which aiming, weapons, and the crosshair read —
//!   letting right-hand VR motion controls aim the gun without moving your head camera!

use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// RVA of `CViewportGame::PropagateFromCamFrame(camFrame* frame, camBaseCamera* cam, CViewportGame* vp)`.
const PROPAGATE_CAM_FRAME_RVA: usize = 0x04A2_47E0;
/// `41 56 56 57 53 48 83 EC 48` = `push r14; push rsi; push rdi; push rbx; sub rsp, 48h` (9 bytes, zero RIP-rel).
const PROPAGATE_CAM_FRAME_PROLOGUE: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x48];
/// RVA of the title's global published `camFrame` (`0x14A02CF40`, read by hair/cloth/groom & camera-to-viewport).
const GLOBAL_CAM_FRAME_RVA: usize = 0x0A02_CF40;

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIG: AtomicUsize = AtomicUsize::new(0);
static LOGGED_FIRST_6DOF: AtomicBool = AtomicBool::new(false);
static LOGGED_FIRST_AER: AtomicBool = AtomicBool::new(false);
static AIM_ANCHOR_BASIS: Mutex<Option<[[f32; 4]; 3]>> = Mutex::new(None);
static AIM_RECENTER_GEN: AtomicU32 = AtomicU32::new(0);
static AIM_PREV_GTA_YAW: Mutex<Option<f32>> = Mutex::new(None);
#[derive(Clone, Copy)]
struct FpAnchor {
    anchor_yaw: f32,
    anchor_pitch: f32,
    prev_gta_yaw: f32,
    prev_gta_pitch: f32,
    prev_drawn_yaw: f32,
    recenter_gen: u32,
    zoom_gen: u32,
}

fn update_fp_anchor(
    slot: &mut Option<FpAnchor>,
    gta_yaw: f32,
    gta_pitch: f32,
    hd: larp_gpu::vr::HeadDriveState,
    look_locked: bool,
    manual_aim: bool,
    zoomed_optic: bool,
    stick_pitch_unlocked: bool,
    resume_yaw: Option<f32>,
    tp_seed: Option<(f32, f32)>,
) -> (f32, f32) {
    let a = match *slot {
        Some(mut prev)
            if prev.recenter_gen == hd.recenter_gen
                && wrap_pi(gta_yaw - prev.prev_gta_yaw).abs() < 1.2 =>
        {
            if prev.zoom_gen != hd.zoom_gen {
                // Scope stabilization exited on this OpenXR tick: rebase anchor_yaw to the exact
                // direction the scope was just aiming so lowering the optic never snaps horizontally,
                // and reset anchor_pitch back to true gravity-level horizon.
                prev.anchor_yaw = wrap_pi(prev.prev_drawn_yaw - hd.yaw);
                prev.anchor_pitch = 0.0;
                prev.zoom_gen = hd.zoom_gen;
            } else {
                let dg = wrap_pi(gta_yaw - prev.prev_gta_yaw);
                let cur_drawn = wrap_pi(prev.anchor_yaw + hd.yaw);
                let cur_div = wrap_pi(cur_drawn - gta_yaw);
                // Advance anchor when the player uses right-stick/mouse, when the title
                // locks look input (outside zoomed optics, so brief sniper-raise `look_locked`
                // pulses cannot shift scope entry yaw), or when a forced body spin is actively
                // rotating `gta_yaw` away from our view past ~75 deg.
                let forced_spin_away = cur_div.abs() > 1.30 && (dg * cur_div) < -1e-4;
                if manual_aim || (look_locked && !zoomed_optic) || forced_spin_away {
                    prev.anchor_yaw = wrap_pi(prev.anchor_yaw + dg);
                }
                if stick_pitch_unlocked {
                    let dgp = gta_pitch - prev.prev_gta_pitch;
                    // Only accumulate deliberate right-stick / mouse elevation input—never bake
                    // the title's brief `look_locked` scope-raise camera pitch jump into `anchor_pitch`.
                    if manual_aim && dgp.abs() < 0.8 {
                        prev.anchor_pitch = (prev.anchor_pitch + dgp).clamp(-1.45, 1.45);
                    }
                } else if !zoomed_optic {
                    prev.anchor_pitch = 0.0;
                }
            }
            prev.prev_gta_yaw = gta_yaw;
            prev.prev_gta_pitch = gta_pitch;
            prev
        }
        _ => {
            let (anchor_yaw, anchor_pitch, drawn_yaw) = if let Some((seed_ay, seed_ap)) = tp_seed {
                (seed_ay, seed_ap.clamp(-1.45, 1.45), wrap_pi(seed_ay + hd.yaw))
            } else {
                let drawn_yaw = resume_yaw.unwrap_or(gta_yaw);
                (wrap_pi(drawn_yaw - hd.yaw), 0.0, drawn_yaw)
            };
            FpAnchor {
                anchor_yaw,
                anchor_pitch,
                prev_gta_yaw: gta_yaw,
                prev_gta_pitch: gta_pitch,
                prev_drawn_yaw: drawn_yaw,
                recenter_gen: hd.recenter_gen,
                zoom_gen: hd.zoom_gen,
            }
        }
    };
    let target_yaw = wrap_pi(a.anchor_yaw + hd.yaw);
    let target_pitch = (a.anchor_pitch + hd.pitch).clamp(-1.45, 1.45);
    *slot = Some(FpAnchor { prev_drawn_yaw: target_yaw, ..a });
    (target_yaw, target_pitch)
}
static FP_ANCHOR: Mutex<Option<FpAnchor>> = Mutex::new(None);
/// Last drawn Third-Person free-look `(drawn_yaw, drawn_pitch, hd_yaw, hd_pitch, at)` so entering
/// a sniper scope / binocular from Third Person opens seamlessly along your current view ray
/// instead of snapping back to the un-rotated third-person camera.
static LAST_TP_LOOK: Mutex<Option<(f32, f32, f32, f32, std::time::Instant)>> = Mutex::new(None);
/// Yaw and pitch of the view last drawn in first person, and when.
static LAST_VIEW: std::sync::Mutex<Option<(f32, f32, std::time::Instant)>> = std::sync::Mutex::new(None);

fn last_view() -> Option<(f32, f32)> {
    (*LAST_VIEW.lock().unwrap_or_else(|e| e.into_inner()))
        .filter(|(.., at)| at.elapsed() < std::time::Duration::from_millis(300))
        .map(|(yaw, pitch, _)| (yaw, pitch))
}

/// A camera's right, forward and up without roll; the fourth column of each row stays.
fn level_basis(f: &[[f32; 4]; 4], yaw: f32, pitch: f32) -> [[f32; 4]; 3] {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    [
        [sy, -cy, 0.0, f[0][3]],
        [cy * cp, sy * cp, sp, f[1][3]],
        [-cy * sp, -sy * sp, cp, f[2][3]],
    ]
}

/// The drawn view's yaw on the last motion-aim frame. When LT is released the first-person anchor
/// resumes from it, so the world stays where it was in the headset instead of snapping to the
/// game camera the gun had turned (each snap left the view a few degrees off the HMD).
static LAST_DECOUPLED_YAW: Mutex<Option<f32>> = Mutex::new(None);
/// Latched `(HeadDriveState, six_dof_offset, vehicle_aim)` from Pass 0 (Left eye) of Synced Sequential Stereo,
/// reused verbatim on Pass 1 (Right eye, `dt = 0`) so BOTH eyes render from the exact same head
/// orientation & 6DoF position (matching `atw_render_q = stamped_l` with 0.00 deg error!).
static SYNCED_PASS0_STATE: Mutex<Option<(larp_gpu::vr::HeadDriveState, [f32; 3], bool)>> = Mutex::new(None);
/// Last `(written_pos, applied_delta)` written to `GLOBAL_CAM_FRAME_RVA` so we never accumulate drift.
static LAST_GLOBAL_SHIFT: Mutex<Option<([f32; 3], [f32; 3])>> = Mutex::new(None);
/// Timestamp of the last VR melee swing so the camera stays tightly tethered to the head
/// through the punch lunge/follow-through animation.
static LAST_MELEE_SWING: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// `LARP_VR_VEH_TILT=0..1`: fraction of vehicle pitch inherited by the VR cockpit camera
/// (0.0 = locked level horizon, 0.35 = gentle slope feel, 1.0 = full cabin pitch, default).
fn veh_tilt() -> f32 {
    static TILT: OnceLock<f32> = OnceLock::new();
    *TILT.get_or_init(|| {
        std::env::var("LARP_VR_VEH_TILT")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .map_or(1.0, |v| v.clamp(0.0, 1.0))
    })
}

type PropagateCamFrameFn = unsafe extern "C" fn(*mut [[f32; 4]; 4], *mut u8, *mut u8);

#[inline]
fn wrap_pi(mut a: f32) -> f32 {
    while a > std::f32::consts::PI {
        a -= std::f32::consts::TAU;
    }
    while a < -std::f32::consts::PI {
        a += std::f32::consts::TAU;
    }
    a
}

#[inline]
fn rot_z(v: [f32; 4], cos_y: f32, sin_y: f32) -> [f32; 4] {
    [
        v[0] * cos_y - v[1] * sin_y,
        v[0] * sin_y + v[1] * cos_y,
        v[2],
        v[3],
    ]
}

#[inline]
fn norm3(v: [f32; 4]) -> Option<[f32; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-5 && len.is_finite() {
        Some([v[0] / len, v[1] / len, v[2] / len])
    } else {
        None
    }
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Computes the VR camera basis inside a vehicle/aircraft, inheriting BOTH
/// pitch and roll scaled by `tilt_scale` (`LARP_VR_VEH_TILT`, default `1.0`).
/// Applies OpenXR head `(yaw, pitch)` in the cockpit's local frame so looking
/// left/right/up/down stays aligned with the banked cabin and never suffers
/// gimbal lock during steep climbs, dives, or inverted flight.
fn vehicle_basis(f: &[[f32; 4]; 4], hd_yaw: f32, hd_pitch: f32, tilt_scale: f32) -> Option<[[f32; 4]; 3]> {
    let r_g = norm3(f[0])?;
    let f_g = norm3(f[1])?;
    let u_g = norm3(f[2])?;
    let scale = tilt_scale.clamp(0.0, 1.0);

    let (r0, f0, u0) = if scale >= 0.999 {
        (r_g, f_g, u_g)
    } else {
        let hlen = (f_g[0] * f_g[0] + f_g[1] * f_g[1]).sqrt();
        if hlen <= 1e-4 {
            (r_g, f_g, u_g)
        } else {
            let hfwd = [f_g[0] / hlen, f_g[1] / hlen, 0.0];
            let hright = [hfwd[1], -hfwd[0], 0.0];
            let hup = [0.0, 0.0, 1.0];
            if scale <= 0.001 {
                (hright, hfwd, hup)
            } else {
                let game_pitch = f_g[2].clamp(-1.0, 1.0).asin();
                let (sp0, cp0) = game_pitch.sin_cos();
                let u_lvl = [
                    hup[0] * cp0 - hfwd[0] * sp0,
                    hup[1] * cp0 - hfwd[1] * sp0,
                    hup[2] * cp0 - hfwd[2] * sp0,
                ];
                let game_roll = dot3(u_g, hright).atan2(dot3(u_g, u_lvl));
                let pitch = (game_pitch * scale).clamp(-1.45, 1.45);
                let roll = game_roll * scale;
                let (sp, cp) = pitch.sin_cos();
                let (sr, cr) = roll.sin_cos();
                let f_p = [
                    hfwd[0] * cp + hup[0] * sp,
                    hfwd[1] * cp + hup[1] * sp,
                    hfwd[2] * cp + hup[2] * sp,
                ];
                let u_p = [
                    hup[0] * cp - hfwd[0] * sp,
                    hup[1] * cp - hfwd[1] * sp,
                    hup[2] * cp - hfwd[2] * sp,
                ];
                let r_s = [
                    hright[0] * cr - u_p[0] * sr,
                    hright[1] * cr - u_p[1] * sr,
                    hright[2] * cr - u_p[2] * sr,
                ];
                let u_s = [
                    u_p[0] * cr + hright[0] * sr,
                    u_p[1] * cr + hright[1] * sr,
                    u_p[2] * cr + hright[2] * sr,
                ];
                (r_s, f_p, u_s)
            }
        }
    };

    // Apply OpenXR head yaw around cabin up `u0`, then head pitch around yawed cabin right `r1`.
    let (sy, cy) = hd_yaw.sin_cos();
    let r1 = [
        r0[0] * cy + f0[0] * sy,
        r0[1] * cy + f0[1] * sy,
        r0[2] * cy + f0[2] * sy,
    ];
    let f1 = [
        f0[0] * cy - r0[0] * sy,
        f0[1] * cy - r0[1] * sy,
        f0[2] * cy - r0[2] * sy,
    ];
    let (sp, cp) = hd_pitch.clamp(-1.45, 1.45).sin_cos();
    let f2 = [
        f1[0] * cp + u0[0] * sp,
        f1[1] * cp + u0[1] * sp,
        f1[2] * cp + u0[2] * sp,
    ];
    let u2 = [
        u0[0] * cp - f1[0] * sp,
        u0[1] * cp - f1[1] * sp,
        u0[2] * cp - f1[2] * sp,
    ];
    Some([
        [r1[0], r1[1], r1[2], f[0][3]],
        [f2[0], f2[1], f2[2], f[1][3]],
        [u2[0], u2[1], u2[2], f[2][3]],
    ])
}

fn pitched_yaw() -> bool {
    static PITCHED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PITCHED.get_or_init(|| std::env::var("LARP_PITCHED_YAW").as_deref() == Ok("1"))
}

/// On foot, the stick pitches the base camera. Turn around that camera's
/// up axis, then nod around the turned right axis. Rotating around world Z
/// instead makes the centre of the scene trace an arc when looking sideways.
/// The headset roll is applied after the centre camera and 6DoF displacement.
fn third_person_look(f: &[[f32; 4]; 4], yaw: f32, pitch: f32) -> Option<[[f32; 4]; 3]> {
    let [fx, fy, fz, _] = f[1];
    let horizontal = fx.hypot(fy);
    if horizontal <= 1e-4 || !horizontal.is_finite() || !fz.is_finite() {
        return None;
    }
    let length = horizontal.hypot(fz);
    let right = [fy / horizontal, -fx / horizontal, 0.0];
    let forward = [fx / length, fy / length, fz / length];
    let up = [
        right[1] * forward[2],
        -right[0] * forward[2],
        horizontal / length,
    ];
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let mut basis = [f[0], f[1], f[2]];
    for i in 0..3 {
        let turned = forward[i] * cy - right[i] * sy;
        basis[0][i] = right[i] * cy + forward[i] * sy;
        basis[1][i] = turned * cp + up[i] * sp;
        basis[2][i] = up[i] * cp - turned * sp;
    }
    Some(basis)
}

#[cfg(test)]
mod third_person_tests {
    use super::*;

    fn camera(yaw: f32, pitch: f32) -> [[f32; 4]; 4] {
        let (s, c) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        [
            [c, s, 0., 11.],
            [-s * cp, c * cp, sp, 12.],
            [s * sp, -c * sp, cp, 13.],
            [3., 5., 8., 21.],
        ]
    }

    fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
        a[0]*b[0] + a[1]*b[1] + a[2]*b[2]
    }

    #[test]
    fn third_person_stick_pitch_keeps_horizontal_head_sweep_on_one_scanline() {
        for heading in [-2.7, 0., 1.8] {
            for tilt in [-65f32, -35., 0., 35., 65.] {
                let game = camera(heading, tilt.to_radians());
                for angle in (-80..=80).step_by(5) {
                    let yaw = (angle as f32).to_radians();
                    let [right, forward, up] = third_person_look(&game, yaw, 0.).unwrap();
                    // Track the point originally straight ahead in the rotated view.
                    let z = dot(game[1], forward);
                    assert!((dot(game[1], up) / z).abs() < 1e-5);
                    assert!((dot(game[1], right) / z - yaw.tan()).abs() < 1e-5);
                    assert!((dot(up, game[2]) - 1.).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn third_person_yaw_then_nod_is_rigid_and_keeps_title_lanes() {
        let game = camera(0.7, 0.8);
        for yaw in [-1.57, -0.5, 0., 0.6, 1.57] {
            for pitch in [-0.9f32, 0., 0.9] {
                let basis = third_person_look(&game, yaw, pitch).unwrap();
                for i in 0..3 {
                    assert_eq!(basis[i][3], game[i][3]);
                    assert!((dot(basis[i], basis[i]) - 1.).abs() < 1e-5);
                    assert!(dot(basis[i], basis[(i+1)%3]).abs() < 1e-5);
                }
                assert!((dot(basis[1], game[2]) - pitch.sin()).abs() < 1e-5);
                assert!((dot(basis[2], game[2]) - pitch.cos()).abs() < 1e-5);
                assert!(dot(basis[0], game[2]).abs() < 1e-5);
            }
        }
        assert!(third_person_look(&[[0.;4];4], 0., 0.).is_none());
    }
}

mod stereo_eye;

/// Distinguishes true magnifying optics (sniper scopes & binoculars) from non-scope iron sights /
/// red dots (`LT + R3`), so non-scope rifles stay at full 1:1 VR FOV (zero edge stretching when
/// panning your head) while still getting `Aiming Eye` alignment and smooth ADS 6DoF centering.
///
/// Measured signatures in GTA VI 1.0.2.1:
/// - Binoculars: instant cut `54 deg -> 25 deg` (29 deg drop in one frame), then zoom `25..8 deg`.
/// - Sniper scopes: instant cut `54 deg -> 14.5 deg` or `5 deg`, then zoom `5..18 deg`.
/// - Non-scope rifles (`LT + R3`): smooth ramp `54 -> 40 -> 37 -> 34 -> 30 -> 23.5 deg` (~2-4 deg/frame).
#[derive(Default)]
struct OpticZoomTracker {
    active: bool,
    prev_fov: Option<f32>,
}

impl OpticZoomTracker {
    fn reset(&mut self) {
        self.active = false;
        self.prev_fov = None;
    }

    fn update(&mut self, cur_fov: f32, in_cutscene: bool) -> bool {
        if in_cutscene || !cur_fov.is_finite() || cur_fov < 1.0 {
            self.reset();
            return false;
        }
        if cur_fov >= 30.0 {
            self.active = false;
            self.prev_fov = Some(cur_fov);
            return false;
        }
        if !self.active {
            let instant_cut = self.prev_fov.is_some_and(|p| p - cur_fov >= 12.0);
            if cur_fov < 20.0 || instant_cut {
                self.active = true;
            }
        }
        self.prev_fov = Some(cur_fov);
        self.active
    }
}

static OPTIC_ZOOM: Mutex<OpticZoomTracker> = Mutex::new(OpticZoomTracker {
    active: false,
    prev_fov: None,
});

/// Computes the vertical FOV (degrees) to write into `camFrame + 0x50` during VR rendering.
/// - Gameplay: overrides normal cameras AND non-scope iron sights / red dots (`!zoomed_optic`) to
///   `vr_fov`, leaving true magnifying optics (`zoomed_optic == true`) untouched.
/// - Cutscenes in Full VR mode: overrides all valid cutscene lenses (`>= 5 deg`, including close-ups)
///   to `vr_fov`. Cutscenes in Screen mode return `None`.
fn target_vr_fov(
    cur_fov: f32,
    vr_fov: f32,
    in_cutscene: bool,
    cutscene_full_vr: bool,
    zoomed_optic: bool,
) -> Option<f32> {
    if !cur_fov.is_finite() || vr_fov < 55.0 {
        return None;
    }
    if in_cutscene {
        (cutscene_full_vr && cur_fov >= 5.0).then_some(vr_fov)
    } else if !zoomed_optic && cur_fov >= 1.0 {
        Some(vr_fov)
    } else {
        None
    }
}

unsafe extern "C" fn propagate_cam_frame_hook(
    frame: *mut [[f32; 4]; 4],
    cam: *mut u8,
    vp: *mut u8,
) {
    let orig_addr = ORIG.load(Ordering::Acquire);
    let orig: PropagateCamFrameFn = unsafe { std::mem::transmute(orig_addr) };

    let vivr_live = larp_gpu::vr::vivr::camera_live();
    let in_cutscene = crate::vehicle::cinematic_for_view(vivr_live);
    larp_gpu::vr::set_in_cutscene(in_cutscene);
    let cutscene_full = larp_gpu::vr::cutscene_full_vr();
    let radial = crate::mouselook::radial_wheel_active();
    let photo_mode = crate::mouselook::photo_mode_active();
    larp_gpu::vr::set_radial_wheel_open(radial);
    larp_gpu::vr::set_photo_mode_open(photo_mode);
    // Keep `camera_hook_recently_live()` alive during live 3D cutscenes, VIVR, and radial
    // wheels (when `look_pull` pauses) so `stereo_on` stays true and cutscenes stay 3D stereo.
    let menu = crate::mouselook::vr_menu_screen_active();
    if !frame.is_null() && (vivr_live || radial || in_cutscene) && !photo_mode {
        larp_gpu::vr::set_menu_screen_open(menu);
        if !menu {
            larp_gpu::vr::mark_camera_hook_live();
        }
    }
    if !frame.is_null() && larp_gpu::vr::head_on_live() && (!in_cutscene || cutscene_full) && !photo_mode {
        let f = unsafe { &mut *frame };
        let game_camera = *f;

        // 0. Set true native VR vertical FOV (`[camFrame + 0x50]`, default 95 deg) so gameplay,
        //    non-scope iron sights, AND Full VR 3D cutscenes render with exact 1:1 perspective,
        //    and disable the title's near-field camera DoF (`[camFrame + 0xA0]`) outside zoomed optics.
        let vr_fov = larp_gpu::vr::cam_fov_deg();
        let fov_ptr = unsafe { (frame as *mut u8).add(0x50).cast::<f32>() };
        let cur_fov = unsafe { fov_ptr.read_unaligned() };
        let zoomed_optic = OPTIC_ZOOM
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .update(cur_fov, in_cutscene);
        if !zoomed_optic {
            let dof_ptr = unsafe { (frame as *mut u8).add(0xA0).cast::<f32>() };
            unsafe { dof_ptr.write_unaligned(0.0) };
        }
        larp_gpu::vr::set_zoom_fov_deg(if zoomed_optic { cur_fov } else { 0.0 });
        let aim_zoom = !in_cutscene && vr_fov >= 55.0 && (!cur_fov.is_finite() || zoomed_optic);
        if let Some(new_fov) = target_vr_fov(cur_fov, vr_fov, in_cutscene, cutscene_full, zoomed_optic) {
            unsafe { fov_ptr.write_unaligned(new_fov) };
        }

        // 1. Closed-loop decoupled head-vs-gun-aim view lock:
        //    While aiming/firing with motion controls (`view_decouple_state`), latch the entry basis
        //    and drive the drawn camera ONLY from head `(dyaw, dpitch)` so gun aim never moves the head.
        //    (During normal play, `mousehook` drives the title's camera natively so motion vectors, TAA,
        //    RTGI, and DLSS-FG stay 100% consistent!)
        let is_third_person = !crate::firstperson::on();
        let seat = crate::vehicle::seat();
        let in_vehicle = seat != crate::vehicle::Seat::None;
        larp_gpu::vr::set_third_person_active(is_third_person);
        larp_gpu::vr::set_in_vehicle(in_vehicle);
        larp_gpu::vr::vehicle_hud::seat(seat as u64);
        let vehicle_aim = in_vehicle && larp_gpu::vr::vehicle_hud::active();
        let (hd, six_dof_off, vehicle_aim) = if larp_gpu::vr::stereo_synced() && larp_gpu::vr::synced_freeze_active() {
            // Pass 1 (Right eye, `dt = 0`): reuse Pass 0's exact head orientation & 6DoF offset
            // so Left and Right eyes share the identical pose `Q_0` (zero Right-eye ATW judder!).
            let latched = *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner());
            latched.unwrap_or_else(|| (larp_gpu::vr::head_drive_state(), larp_gpu::vr::six_dof_offset(), vehicle_aim))
        } else {
            let cur_hd = larp_gpu::vr::head_drive_state();
            let cur_off = larp_gpu::vr::six_dof_offset();
            if larp_gpu::vr::stereo_synced() {
                *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some((cur_hd, cur_off, vehicle_aim));
            }
            (cur_hd, cur_off, vehicle_aim)
        };
        // A held trigger can re-enter decoupled aim in the same display tick.
        // Rebase at the same camera generation as the Synced left/right pair.
        if larp_gpu::vr::level_recenter() && AIM_RECENTER_GEN.swap(hd.recenter_gen, Ordering::Relaxed) != hd.recenter_gen {
            *AIM_ANCHOR_BASIS.lock().unwrap_or_else(|e| e.into_inner()) = None;
            *AIM_PREV_GTA_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
            // `LAST_DECOUPLED_YAW` stays: with a weapon out the title's camera looks along its
            // barrel, and the new centre is where the player looks.
        }
        let tp_in_place_basis = |f: &[[f32; 4]; 4]| -> Option<[[f32; 4]; 3]> {
            if in_vehicle {
                return vehicle_basis(f, hd.yaw, hd.pitch, veh_tilt());
            }
            let fx = f[1][0];
            let fy = f[1][1];
            let hlen = (fx * fx + fy * fy).sqrt();
            if hlen <= 1e-4 {
                return None;
            }
            let hfwd = [fx / hlen, fy / hlen, 0.0, f[1][3]];
            let hright = [hfwd[1], -hfwd[0], 0.0, f[0][3]];
            let hup = [0.0, 0.0, 1.0, f[2][3]];
            let game_pitch = f[1][2].clamp(-1.0, 1.0).asin();
            let pitch = (game_pitch + hd.pitch).clamp(-1.45, 1.45);
            let (sp, cp) = pitch.sin_cos();
            let fwd1 = [
                hfwd[0] * cp + hup[0] * sp,
                hfwd[1] * cp + hup[1] * sp,
                hfwd[2] * cp + hup[2] * sp,
                f[1][3],
            ];
            let up1 = [
                hup[0] * cp - hfwd[0] * sp,
                hup[1] * cp - hfwd[1] * sp,
                hup[2] * cp - hfwd[2] * sp,
                f[2][3],
            ];
            let (sy, cy) = hd.yaw.sin_cos();
            Some([
                rot_z(hright, cy, sy),
                rot_z(fwd1, cy, sy),
                rot_z(up1, cy, sy),
            ])
        };
        let mut base_forward = None;
        if let Some((dyaw, dpitch)) = larp_gpu::vr::view_decouple_state() {
            *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
            larp_gpu::vr::set_cam_residual(0.0, 0.0);
            // Capture the title's real weapon-aim forward vector BEFORE locking `f[0..3]` to the
            // decoupled head view, so our 3D VR aiming reticle tracks the exact bullet ray!
            let aim_fwd = f[1];
            let gta_yaw = aim_fwd[1].atan2(aim_fwd[0]);
            let anchor = {
                let mut g = AIM_ANCHOR_BASIS.lock().unwrap_or_else(|e| e.into_inner());
                let mut py = AIM_PREV_GTA_YAW.lock().unwrap_or_else(|e| e.into_inner());
                let basis = g.get_or_insert_with(|| {
                    *py = Some(gta_yaw);
                    if is_third_person {
                        tp_in_place_basis(f).unwrap_or([f[0], f[1], f[2]])
                    } else if let Some((yaw, pitch)) = last_view() {
                        level_basis(f, yaw, pitch)
                    } else {
                        [f[0], f[1], f[2]]
                    }
                });
                if let Some(prev) = *py {
                    let dy = wrap_pi(gta_yaw - prev);
                    if hd.right_stick_active && dy.abs() < 1.2 && dy.abs() > 1e-5 {
                        let (s, c) = dy.sin_cos();
                        basis[0] = rot_z(basis[0], c, s);
                        basis[1] = rot_z(basis[1], c, s);
                        basis[2] = rot_z(basis[2], c, s);
                    }
                }
                *py = Some(gta_yaw);
                *basis
            };
            let right = anchor[0];
            let fwd = anchor[1];
            let up = anchor[2];
            let (sp, cp) = dpitch.sin_cos();
            let fwd1 = [
                fwd[0] * cp + up[0] * sp,
                fwd[1] * cp + up[1] * sp,
                fwd[2] * cp + up[2] * sp,
                fwd[3],
            ];
            let up1 = [
                up[0] * cp - fwd[0] * sp,
                up[1] * cp - fwd[1] * sp,
                up[2] * cp - fwd[2] * sp,
                up[3],
            ];
            let (sy, cy) = dyaw.sin_cos();
            f[0] = rot_z(right, cy, sy);
            f[1] = rot_z(fwd1, cy, sy);
            f[2] = rot_z(up1, cy, sy);
            let head_yaw = f[1][1].atan2(f[1][0]);
            if !is_third_person {
                *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = Some(head_yaw);
                *LAST_VIEW.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((head_yaw, f[1][2].clamp(-1.0, 1.0).asin(), std::time::Instant::now()));
            }
            // Keep left-stick locomotion aligned with the player's HEAD rather than gun aim.
            larp_gpu::vr::set_move_yaw_offset(wrap_pi(head_yaw - gta_yaw));

            // Project the title's real aim ray into the head view's `(right, up, fwd)` tangent space.
            let dot3 = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let ax = dot3(aim_fwd, f[0]);
            let ay = dot3(aim_fwd, f[2]);
            let az = dot3(aim_fwd, f[1]);
            if az > 0.15 {
                let tx = (ax / az).clamp(-2.0, 2.0);
                let ty = (ay / az).clamp(-2.0, 2.0);
                larp_gpu::vr::set_aim_reticle(Some((tx, ty)));
            } else {
                larp_gpu::vr::set_aim_reticle(None);
            }
        } else {
            let mut g = AIM_ANCHOR_BASIS.lock().unwrap_or_else(|e| e.into_inner());
            if g.is_some() {
                *g = None;
            }
            *AIM_PREV_GTA_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
            larp_gpu::vr::set_aim_reticle(None);
            larp_gpu::vr::set_move_yaw_offset(0.0);

            if (is_third_person && !zoomed_optic) || in_vehicle || in_cutscene {
                *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                larp_gpu::vr::set_cam_residual(0.0, 0.0);
                // In Third-Person VR (when NOT aiming or scoped), First-Person inside a vehicle, OR 3D Cutscenes:
                // rotate the title's camera basis IN PLACE around its own vantage point `f[3]` by exact
                // 1:1 head `(yaw, pitch)`. In cutscenes, use `third_person_look` (yaw around the
                // camera's own up axis, then pitch around its turned right axis) so tilted cutscene
                // shots sweep flat horizontally instead of curving in a cone on sideways head turns.
                let basis = if in_cutscene {
                    base_forward = Some(f[1]);
                    third_person_look(f, hd.yaw, hd.pitch).or_else(|| tp_in_place_basis(f))
                } else if vehicle_aim {
                    // Head deltas already drive the game's look axis in this mode.
                    // A second rotation here would separate the view and aim again.
                    None
                } else if in_vehicle {
                    tp_in_place_basis(f)
                } else if larp_gpu::vr::third_person_aiming() {
                    None
                } else if pitched_yaw() {
                    base_forward = Some(f[1]);
                    third_person_look(f, hd.yaw, hd.pitch)
                } else {
                    tp_in_place_basis(f)
                };
                if let Some(basis) = basis {
                    f[..3].copy_from_slice(&basis);
                    if is_third_person && !in_vehicle {
                        let drawn_yaw = f[1][1].atan2(f[1][0]);
                        let drawn_pitch = f[1][2].clamp(-1.0, 1.0).asin();
                        *LAST_TP_LOOK.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some((drawn_yaw, drawn_pitch, hd.yaw, hd.pitch, std::time::Instant::now()));
                    }
                }
            } else {
                // First-Person VR (and zoomed sniper scopes / binoculars entered from Third Person):
                // lock `camFrame[0..3]` directly to exact 1:1 OpenXR head orientation (`anchor_yaw + hd.yaw`,
                // `anchor_pitch + hd.pitch`) for zero-lag native-VR turning & scope stabilization.
                let gta_yaw = f[1][1].atan2(f[1][0]);
                let gta_pitch = f[1][2].clamp(-1.0, 1.0).asin();
                let look_locked = crate::mouselook::look_locked();
                let stick_pitch_unlocked = larp_gpu::vr::scope_stick_pitch_unlocked();
                let manual_aim = hd.right_stick_active
                    || (stick_pitch_unlocked && crate::mouselook::mouse_recently_moved());
                // Frame-1 atomic entry alignment: if `ScopeStabilizer` on the OpenXR worker thread
                // hasn't ticked yet since `set_zoom_fov_deg` latched this zoom session, apply the
                // bit-exact same latched eye-entry + pitch trim immediately so Frame 1 and Frame 2+
                // match identically with zero 1-frame snap.
                let mut eff_hd = hd;
                if zoomed_optic && !hd.zoom_active {
                    let (eye_y, eye_p) = larp_gpu::vr::latched_scope_entry_offset();
                    let pitch_off = larp_gpu::vr::scope_pitch_deg().to_radians();
                    eff_hd.yaw = wrap_pi(hd.yaw + eye_y);
                    eff_hd.pitch = (hd.pitch + eye_p + pitch_off).clamp(-1.45, 1.45);
                }
                let (target_yaw, target_pitch) = {
                    let mut guard = FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
                    let (resume, tp_seed) = if guard.is_none() {
                        let tp = if is_third_person && zoomed_optic {
                            LAST_TP_LOOK
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .take()
                                .filter(|(.., at)| at.elapsed() < std::time::Duration::from_millis(600))
                                .map(|(dy, dp, hy, hp, _)| (wrap_pi(dy - hy), (dp - hp).clamp(-1.45, 1.45)))
                        } else {
                            None
                        };
                        let res = if tp.is_none() {
                            LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()).take()
                        } else {
                            None
                        };
                        (res, tp)
                    } else {
                        (None, None)
                    };
                    update_fp_anchor(
                        &mut guard,
                        gta_yaw,
                        gta_pitch,
                        eff_hd,
                        look_locked,
                        manual_aim,
                        zoomed_optic,
                        stick_pitch_unlocked,
                        resume,
                        tp_seed,
                    )
                };
                let basis = level_basis(f, target_yaw, target_pitch);
                f[..3].copy_from_slice(&basis);
                *LAST_VIEW.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((target_yaw, target_pitch, std::time::Instant::now()));
                if manual_aim || look_locked {
                    larp_gpu::vr::set_cam_residual(0.0, 0.0);
                } else {
                    larp_gpu::vr::set_cam_residual(
                        wrap_pi(target_yaw - gta_yaw),
                        target_pitch - gta_pitch,
                    );
                }
            }
        }

        larp_gpu::vr::observe_camera(*f, hd, base_forward);

        // 2. True in-engine 6DoF head position offset along the camera basis:
        //    camFrame rows: [0]=right (+X), [1]=forward (-Z), [2]=up (+Y), [3]=position.
        let mut total_delta = [0.0f32; 3];
        if larp_gpu::vr::six_dof() {
            let [mut dx, mut dy, mut dz] = six_dof_off;
            if !is_third_person && !in_vehicle && !in_cutscene {
                let swung_now = larp_gpu::vr::swing_melee_active();
                let recently_swung = {
                    let mut lm = LAST_MELEE_SWING.lock().unwrap_or_else(|e| e.into_inner());
                    if swung_now {
                        *lm = Some(std::time::Instant::now());
                        true
                    } else {
                        lm.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(1500))
                    }
                };
                // LarpCity VR: only with fists made, and never against crouching.
                let fists = larp_gpu::vr::unarmed_fist_levels().iter().all(|&l| l > 0.3);
                if fists || recently_swung {
                    // Keep the camera tightly tethered to the player's eye socket during boxing/melee
                    // lunges and never allow leaning backward into the neck/head mesh.
                    dx = dx.clamp(-0.08, 0.08);
                    dy = dy.min(0.06);
                    dz = dz.clamp(-0.08, 0.02);
                }
            }
            if dx != 0.0 || dy != 0.0 || dz != 0.0 {
                let (right, fwd, up) = if !is_third_person && !in_vehicle {
                    // Use level horizontal axes on foot so leaning forward while looking down
                    // does not push the camera downward into the player's own chest/shoulders.
                    let fx = f[1][0];
                    let fy = f[1][1];
                    let fl = (fx * fx + fy * fy).sqrt();
                    if fl > 1e-4 {
                        let hf = [fx / fl, fy / fl, 0.0, 0.0];
                        let hr = [hf[1], -hf[0], 0.0, 0.0];
                        (hr, hf, [0.0, 0.0, 1.0, 0.0])
                    } else {
                        (f[0], f[1], f[2])
                    }
                } else {
                    (f[0], f[1], f[2])
                };
                for i in 0..3 {
                    let d = right[i] * dx + up[i] * dy - fwd[i] * dz;
                    f[3][i] += d;
                    total_delta[i] += d;
                }
                if !LOGGED_FIRST_6DOF.swap(true, Ordering::Relaxed) {
                    larp_gpu::vr::log_msg(&format!(
                        "vr: 6DoF PropagateFromCamFrame active (off=[{dx:.3},{dy:.3},{dz:.3}], pos=[{:.1},{:.1},{:.1}])",
                        f[3][0], f[3][1], f[3][2]
                    ));
                }
            }
        }

        // Use the center camera, before any per-eye shift.
        if !larp_gpu::vr::synced_freeze_active() {
            crate::arm_ik::camera(*f, total_delta);
        }

        // 3. True Geometric Stereo (AER / Synced Sequential) eye shift + bit-exact OpenXR pose
        //    tag stamped into `camFrame.near` bits `1..6` (64-slot ring) for ALL VR modes (Depth 3D,
        //    Mono, AER, Synced) so `dlssfg` binds the exact rendered `head_q` directly to each frame!
        let pose_tag = larp_gpu::vr::stamp_cam_render_pose_q(hd.head_q, hd.local_epoch);
        let eye_center = f[3];
        let shifted = larp_gpu::vr::aer_next_eye_shift();
        let eye_bit = if let Some((eye, eye_shift_m)) = shifted {
            // Keep 6DoF and the controller anchor in their original basis.
            // Roll the actual camera before separating the eyes, so the stereo
            // baseline is horizontal in render space at any head tilt.
            let eye_delta = stereo_eye::apply(f, hd.roll, eye_shift_m);
            for i in 0..3 {
                total_delta[i] += eye_delta[i];
            }
            if !LOGGED_FIRST_AER.swap(true, Ordering::Relaxed) {
                larp_gpu::vr::log_msg(&format!(
                    "vr: True Stereo (AER) active in PropagateFromCamFrame (eye={eye}, shift={:.1} mm)",
                    eye_shift_m * 1000.0
                ));
            }
            eye & 1u32
        } else {
            0u32
        };
        if shifted.is_some() && larp_gpu::vr::native_stereo() {
            let fov=unsafe{(frame as *const u8).add(0x50).cast::<f32>().read_unaligned()};
            larp_gpu::vr::dual_camera(*f,fov,pose_tag,hd.local_epoch);
        }
        let near_ptr = unsafe { (frame as *mut u8).add(0x54).cast::<f32>() };
        let near_val = unsafe { near_ptr.read_unaligned() };
        if near_val.is_finite() && near_val > 0.0 {
            let tagged = f32::from_bits((near_val.to_bits() & !0x7Fu32) | ((pose_tag & 0x3Fu32) << 1) | eye_bit);
            if shifted.is_some() {
                larp_gpu::xr::record_camera(tagged, hd.recenter_gen);
            }
            unsafe { near_ptr.write_unaligned(tagged) };
        }

        // 4. Keep the title's global published `camFrame` (`0x14A02CF40`) position in sync with our
        //    6DoF + AER eye offset so NPC & player hair/groom (which read the published frame)
        //    render at the exact same eye position as the world (fixes VIVR's hair-offset bug!).
        let base = BASE.load(Ordering::Relaxed);
        if base != 0 && (total_delta[0] != 0.0 || total_delta[1] != 0.0 || total_delta[2] != 0.0) {
            let gpos_ptr = (base + GLOBAL_CAM_FRAME_RVA + 0x30) as *mut [f32; 3];
            let mut gpos = unsafe { gpos_ptr.read_unaligned() };
            let mut last = LAST_GLOBAL_SHIFT.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((prev_written, prev_delta)) = *last {
                // If the title did not overwrite the published frame since last call, remove our previous delta first.
                let err = (gpos[0] - prev_written[0]).abs()
                    + (gpos[1] - prev_written[1]).abs()
                    + (gpos[2] - prev_written[2]).abs();
                if err < 1e-3 {
                    for i in 0..3 {
                        gpos[i] -= prev_delta[i];
                    }
                }
            }
            for i in 0..3 {
                gpos[i] += total_delta[i];
            }
            unsafe { gpos_ptr.write_unaligned(gpos) };
            *last = Some((gpos, total_delta));
        }
        larp_gpu::vr::aim_hud::camera(
            pose_tag, eye_bit, shifted.is_some() && !aim_zoom, is_third_person,
            game_camera, eye_center, *f, hd,
        );
    } else if !frame.is_null() && larp_gpu::vr::stereo_on_live() && !photo_mode {
        // 3D Screen modes (`display_mode != 0`): keep the title's camera orientation & position
        // untouched, and apply only the stereo eye offset + pose/eye tag so the floating screen
        // stays true stereoscopic 3D.
        let mut g = FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some() {
            *g = None;
        }
        *AIM_ANCHOR_BASIS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *AIM_PREV_GTA_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *LAST_TP_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        OPTIC_ZOOM.lock().unwrap_or_else(|e| e.into_inner()).reset();
        larp_gpu::vr::set_move_yaw_offset(0.0);
        larp_gpu::vr::set_cam_residual(0.0, 0.0);
        larp_gpu::vr::set_zoom_fov_deg(0.0);

        let f = unsafe { &mut *frame };
        let hd = larp_gpu::vr::head_drive_state();
        let pose_tag = larp_gpu::vr::stamp_cam_render_pose_q(hd.head_q, hd.local_epoch);
        let shifted = larp_gpu::vr::aer_next_eye_shift();
        let eye_bit = if let Some((eye, eye_shift_m)) = shifted {
            let _ = stereo_eye::apply(f, 0.0, eye_shift_m);
            eye & 1u32
        } else {
            0u32
        };
        if shifted.is_some() && larp_gpu::vr::native_stereo() {
            let fov = unsafe { (frame as *const u8).add(0x50).cast::<f32>().read_unaligned() };
            larp_gpu::vr::dual_camera(*f, fov, pose_tag, hd.local_epoch);
        }
        let near_ptr = unsafe { (frame as *mut u8).add(0x54).cast::<f32>() };
        let near_val = unsafe { near_ptr.read_unaligned() };
        if near_val.is_finite() && near_val > 0.0 {
            let tagged = f32::from_bits((near_val.to_bits() & !0x7Fu32) | ((pose_tag & 0x3Fu32) << 1) | eye_bit);
            if shifted.is_some() {
                larp_gpu::xr::record_camera(tagged, hd.recenter_gen);
            }
            unsafe { near_ptr.write_unaligned(tagged) };
        }
    } else {
        let mut g = FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_some() {
            *g = None;
        }
        *AIM_ANCHOR_BASIS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *AIM_PREV_GTA_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *LAST_TP_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        OPTIC_ZOOM.lock().unwrap_or_else(|e| e.into_inner()).reset();
        larp_gpu::vr::set_move_yaw_offset(0.0);
        larp_gpu::vr::set_cam_residual(0.0, 0.0);
        larp_gpu::vr::set_zoom_fov_deg(0.0);
    }

    let asym_eye = if !frame.is_null()
        && larp_gpu::vr::head_on_live()
        && (!in_cutscene || cutscene_full)
        && !photo_mode
    {
        // Track whether this frame is an AER eye so we can apply native `grcViewport` off-axis
        // shear (`+0x6F8/+0x6FC`) right after `orig(frame, cam, vp)` without rotating the camera.
        let near_bits = unsafe { (frame as *const u8).add(0x54).cast::<f32>().read_unaligned().to_bits() };
        Some((near_bits & 1) as usize)
    } else {
        None
    };

    unsafe { orig(frame, cam, vp) };

    // Native Parallel Off-Axis Asymmetric AER: write `(shift_x, shift_y)` directly into
    // `CViewportGame`'s embedded `grcViewport` (`+0x6F8/+0x6FC`) and call `RegeneratePerspective`
    // (`0x04FA_2370`) so all engine lighting/shadow/RT/Hi-Z CB builders use exact parallel
    // off-axis rays with 0-deg camera cant (`z_L == z_R` everywhere).
    let base = BASE.load(Ordering::Relaxed);
    if base != 0 && !vp.is_null() {
        const RVA_REGEN_PERSPECTIVE: usize = 0x04FA_2370;
        const RVA_VP_REBUILD_DERIVED: usize = 0x0543_2220;
        let vp_base = vp as usize;
        // Locate embedded `grcViewport` inside `CViewportGame` (`+0x10` or `+0x0`).
        let grc_vp = [vp_base + 0x10, vp_base].into_iter().find(|&cand| unsafe {
            let vfov = *((cand + 0x6D8) as *const f32);
            let aspect = *((cand + 0x6DC) as *const f32);
            vfov.is_finite() && (20.0..=140.0).contains(&vfov) && aspect.is_finite() && (0.4..=3.5).contains(&aspect)
        });
        if let Some(gvp) = grc_vp {
            // In Alternate AER, each frame's `prevProj` (`+0x700/+0x704`) must match the ACTUAL
            // previous rendered frame's shear (`LAST_SHEAR`, i.e. the other eye `e^1`), so the
            // engine's velocity buffer (`game_mv`) and `stereo_mvec`'s `m_aux` (`curr -> last_any`)
            // cancel to 0.000 px on static geometry with zero ghostly double-image flickering!
            static LAST_SHEAR: std::sync::Mutex<(f32, f32)> = std::sync::Mutex::new((0.0, 0.0));
            let want = asym_eye.and_then(|e| {
                let vfov = unsafe { *((gvp + 0x6D8) as *const f32) };
                let aspect = unsafe { *((gvp + 0x6DC) as *const f32) };
                let (sx, sy) = larp_gpu::vr::asym_aer_shear(e, aspect, vfov);
                (sx.abs() > 1e-5 || sy.abs() > 1e-5).then_some((e, sx, sy))
            });
            let cur_sx = unsafe { *((gvp + 0x6F8) as *const f32) };
            let cur_sy = unsafe { *((gvp + 0x6FC) as *const f32) };
            let regen: unsafe extern "system" fn(usize) -> u8 =
                unsafe { std::mem::transmute(base + RVA_REGEN_PERSPECTIVE) };
            let rebuild_derived: unsafe extern "system" fn(usize) =
                unsafe { std::mem::transmute(base + RVA_VP_REBUILD_DERIVED) };
            if let Some((e, sx, sy)) = want {
                let mut prev = LAST_SHEAR.lock().unwrap_or_else(|e| e.into_inner());
                let (psx, psy) = *prev;
                *prev = (sx, sy);
                drop(prev);
                unsafe {
                    ((gvp + 0x6F8) as *mut f32).write_unaligned(sx);
                    ((gvp + 0x6FC) as *mut f32).write_unaligned(sy);
                    ((gvp + 0x700) as *mut f32).write_unaligned(psx);
                    ((gvp + 0x704) as *mut f32).write_unaligned(psy);
                    let _ = regen(gvp);
                    rebuild_derived(gvp);
                }
                static LOGGED_SHEAR: AtomicBool = AtomicBool::new(false);
                if !LOGGED_SHEAR.swap(true, Ordering::Relaxed) {
                    larp_gpu::vr::log_msg(&format!(
                        "vr: native parallel off-axis Asymmetric AER active (eye={e} shift=[{sx:+.4},{sy:+.4}] vp_off=+{:#x})",
                        gvp - vp_base
                    ));
                }
            } else if cur_sx.abs() > 1e-5 || cur_sy.abs() > 1e-5 {
                *LAST_SHEAR.lock().unwrap_or_else(|e| e.into_inner()) = (0.0, 0.0);
                unsafe {
                    ((gvp + 0x6F8) as *mut f32).write_unaligned(0.0);
                    ((gvp + 0x6FC) as *mut f32).write_unaligned(0.0);
                    ((gvp + 0x700) as *mut f32).write_unaligned(0.0);
                    ((gvp + 0x704) as *mut f32).write_unaligned(0.0);
                    let _ = regen(gvp);
                    rebuild_derived(gvp);
                }
            }
        }
    }
}

/// Installs the `CViewportGame::PropagateFromCamFrame` hook when `LARP_VR=1`.
///
/// # Safety
/// `base` must be the mapped title image base before any title threads start.
pub unsafe fn install(base: usize) {
    if !larp_gpu::vr::active() {
        return;
    }
    BASE.store(base, Ordering::Relaxed);
    let target = base + PROPAGATE_CAM_FRAME_RVA;
    match unsafe {
        larp_loader::detour(
            target,
            &PROPAGATE_CAM_FRAME_PROLOGUE,
            &[],
            propagate_cam_frame_hook as *const () as usize,
            &ORIG,
        )
    } {
        Ok(()) => {
            larp_gpu::vr::log_msg(&format!(
                "vr: 6DoF PropagateFromCamFrame hook installed at {target:#x}"
            ));
            tracing::info!(
                target = format_args!("{target:#x}"),
                "vr: 6DoF PropagateFromCamFrame hook installed"
            );
        }
        Err(e) => {
            larp_gpu::vr::log_msg(&format!(
                "vr: 6DoF PropagateFromCamFrame hook skipped ({e})"
            ));
            tracing::warn!(error = %e, "vr: 6DoF PropagateFromCamFrame hook skipped");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn banked_frame(pitch_deg: f32, roll_deg: f32) -> [[f32; 4]; 4] {
        // Level base facing +X: right=(0,-1,0), fwd=(1,0,0), up=(0,0,1).
        let (sp, cp) = pitch_deg.to_radians().sin_cos();
        let (sr, cr) = roll_deg.to_radians().sin_cos();
        let r0 = [0.0, -1.0, 0.0];
        let f_p = [cp, 0.0, sp];
        let u_p = [-sp, 0.0, cp];
        let r = [r0[0] * cr - u_p[0] * sr, r0[1] * cr - u_p[1] * sr, r0[2] * cr - u_p[2] * sr];
        let u = [u_p[0] * cr + r0[0] * sr, u_p[1] * cr + r0[1] * sr, u_p[2] * cr + r0[2] * sr];
        [
            [r[0], r[1], r[2], 0.0],
            [f_p[0], f_p[1], f_p[2], 0.0],
            [u[0], u[1], u[2], 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]
    }

    fn approx_eq(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "expected {b}, got {a}");
    }

    #[test]
    fn vehicle_basis_inherits_aircraft_pitch_and_roll() {
        let f = banked_frame(20.0, 35.0);
        let b = vehicle_basis(&f, 0.0, 0.0, 1.0).unwrap();
        for row in 0..3 {
            for col in 0..3 {
                approx_eq(b[row][col], f[row][col]);
            }
        }
    }

    #[test]
    fn vehicle_basis_scales_pitch_and_roll_together() {
        let f = banked_frame(20.0, 40.0);
        let half = banked_frame(10.0, 20.0);
        let b = vehicle_basis(&f, 0.0, 0.0, 0.5).unwrap();
        for row in 0..3 {
            for col in 0..3 {
                approx_eq(b[row][col], half[row][col]);
            }
        }
        let flat = vehicle_basis(&f, 0.0, 0.0, 0.0).unwrap();
        approx_eq(flat[2][2], 1.0);
        approx_eq(flat[1][2], 0.0);
    }

    #[test]
    fn vehicle_basis_turns_head_in_banked_cabin_frame() {
        let f = banked_frame(0.0, 45.0);
        let b = vehicle_basis(&f, std::f32::consts::FRAC_PI_2, 0.0, 1.0).unwrap();
        // Turning head +90 deg left looks along -right of the banked cabin, keeping cabin up identical.
        for col in 0..3 {
            approx_eq(b[1][col], -f[0][col]);
            approx_eq(b[2][col], f[2][col]);
        }
    }

    #[test]
    fn target_vr_fov_matches_gameplay_full_vr_and_screen_cutscenes() {
        // Gameplay: overrides normal + non-scope iron sights, skips zoomed optics.
        assert_eq!(target_vr_fov(55.0, 95.0, false, true, false), Some(95.0));
        assert_eq!(target_vr_fov(20.0, 95.0, false, true, true), None);
        assert_eq!(target_vr_fov(55.0, 0.0, false, true, false), None);
        // Full VR cutscenes: overrides even tight close-up lenses (< 30 deg) to gameplay VR FOV.
        assert_eq!(target_vr_fov(25.0, 95.0, true, true, false), Some(95.0));
        assert_eq!(target_vr_fov(50.0, 95.0, true, true, false), Some(95.0));
        assert_eq!(target_vr_fov(50.0, 0.0, true, true, false), None);
        // Screen cutscenes: leaves native flat floating cutscene FOV untouched.
        assert_eq!(target_vr_fov(50.0, 95.0, true, false, false), None);
        assert_eq!(target_vr_fov(25.0, 95.0, true, false, false), None);
    }

    #[test]
    fn optic_zoom_tracker_separates_scopes_and_binoculars_from_non_scope_iron_sights() {
        let mut t = OpticZoomTracker::default();
        // Normal play -> LT shoulder aim -> R3 non-scope iron sights / red dot (smooth ramp to 23.5 deg):
        // must stay `false` so non-scope rifles keep 95 deg 1:1 VR FOV with zero edge stretching.
        for fov in [54.0, 51.5, 48.9, 44.5, 41.0, 37.6, 34.7, 32.1, 29.0, 26.1, 23.5, 23.5] {
            assert!(!t.update(fov, false), "non-scope ramp at {fov} deg must not trigger zoom");
        }
        for fov in [27.0, 33.0, 42.0, 54.0] {
            assert!(!t.update(fov, false));
        }

        // Binoculars: instant cut 54 -> 25 deg, then smooth zoom down to 8 deg, then exit.
        assert!(t.update(25.0, false));
        assert!(t.update(25.0, false)); // idempotent across Synced Pass 1
        assert!(t.update(18.0, false));
        assert!(t.update(8.0, false));
        assert!(t.update(24.0, false));
        assert!(!t.update(54.0, false));

        // Sniper scope: instant cut 54 -> 14.5 deg and quick re-entry straight at 5.0 deg.
        assert!(t.update(14.5, false));
        assert!(t.update(17.8, false));
        assert!(!t.update(54.0, false));
        t.reset();
        assert!(t.update(5.0, false));
        assert!(t.update(17.8, false));
        // Cutscenes always clear optic zoom.
        assert!(!t.update(14.5, true));
    }

    #[test]
    fn target_vr_fov_preserves_zoomed_optics_and_overrides_non_scope_iron_sights() {
        // Gameplay (not a zoomed optic): overrides normal play AND non-scope iron sights (23.5 deg) to 95 deg.
        assert_eq!(target_vr_fov(55.0, 95.0, false, true, false), Some(95.0));
        assert_eq!(target_vr_fov(23.5, 95.0, false, true, false), Some(95.0));
        assert_eq!(target_vr_fov(55.0, 0.0, false, true, false), None);
        // Gameplay (true zoomed optic: binoculars / sniper scope): keeps native optical FOV untouched.
        assert_eq!(target_vr_fov(25.0, 95.0, false, true, true), None);
        assert_eq!(target_vr_fov(14.5, 95.0, false, true, true), None);
        // Cutscenes in Full VR override all valid lenses (>= 5 deg); Screen mode returns None.
        assert_eq!(target_vr_fov(50.0, 95.0, true, true, false), Some(95.0));
        assert_eq!(target_vr_fov(25.0, 95.0, true, true, false), Some(95.0));
        assert_eq!(target_vr_fov(50.0, 95.0, true, false, false), None);
    }

    #[test]
    fn fp_anchor_rebases_cleanly_on_zoom_exit_and_tracks_zoomed_stick_pitch() {
        let mk_hd = |yaw, pitch, rs, zoom_gen| larp_gpu::vr::HeadDriveState {
            head_q: [0.0, 0.0, 0.0, 1.0],
            yaw,
            pitch,
            roll: 0.0,
            right_stick_active: rs,
            recenter_gen: 1,
            local_epoch: 0,
            zoom_gen,
            scope_stabilized: zoom_gen == 0,
            zoom_active: zoom_gen == 0,
        };
        let mut slot = None;
        // Start zoomed at yaw=0.5, pitch=0.05 with stabilized head at (0.0, 0.05).
        let (y0, p0) = update_fp_anchor(&mut slot, 0.5, 0.05, mk_hd(0.0, 0.05, false, 0), false, false, true, true, None, None);
        approx_eq(y0, 0.5);
        approx_eq(p0, 0.05);
        // Brief `look_locked` scope-raise camera yaw & pitch jump must NOT shift scope target!
        let (y_lk, p_lk) = update_fp_anchor(&mut slot, 0.62, 0.20, mk_hd(0.0, 0.05, false, 0), true, false, true, true, None, None);
        approx_eq(y_lk, 0.5);
        approx_eq(p_lk, 0.05);
        // Right stick pitches up by +0.12 rad while zoomed: target_pitch follows smoothly.
        let (y1, p1) = update_fp_anchor(&mut slot, 0.62, 0.32, mk_hd(0.02, 0.05, true, 0), false, true, true, true, None, None);
        approx_eq(y1, 0.52);
        approx_eq(p1, 0.17);
        // Exit zoom (`zoom_gen` bumps 0 -> 1) while physical head had turned +0.30 rad:
        // horizontal view must stay at 0.52 (zero snap!) and pitch returns to level head pitch 0.08.
        let (y2, p2) = update_fp_anchor(&mut slot, 0.52, 0.17, mk_hd(0.30, 0.08, false, 1), false, false, false, false, None, None);
        approx_eq(y2, 0.52);
        approx_eq(p2, 0.08);

        // Third-Person -> Sniper Scope seed: player was looking at (tp_yaw=1.0, tp_pitch=-0.10)
        // with head at (hy=0.40, hp=0.05) -> seed=(0.60, -0.15). Scope opens on exact TP view ray
        // even when GTA's un-rotated TP camera `gta_yaw` is at 0.60, and keeps pitch in OIS mode!
        let mut tp_slot = None;
        let (ty0, tp0) = update_fp_anchor(
            &mut tp_slot,
            0.60,
            -0.15,
            mk_hd(0.40, 0.05, false, 0),
            false,
            false,
            true,
            false,
            None,
            Some((0.60, -0.15)),
        );
        approx_eq(ty0, 1.0);
        approx_eq(tp0, -0.10);
        // Subsequent zoomed frame in OIS (`stick_pitch_unlocked = false`) preserves TP anchor_pitch.
        let (ty1, tp1) = update_fp_anchor(
            &mut tp_slot,
            0.65,
            -0.14,
            mk_hd(0.40, 0.05, false, 0),
            false,
            false,
            true,
            false,
            None,
            None,
        );
        approx_eq(ty1, 1.0);
        approx_eq(tp1, -0.10);
    }
}

