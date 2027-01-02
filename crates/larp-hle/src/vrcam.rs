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
#[derive(Clone, Copy)]
struct FpAnchor {
    anchor_yaw: f32,
    prev_gta_yaw: f32,
    recenter_gen: u32,
}
static FP_ANCHOR: Mutex<Option<FpAnchor>> = Mutex::new(None);

/// The view's yaw on foot in first person: exactly the head's, from where the player looked when it
/// began. `turns`: whether the view goes along with the title's camera now, from how far that has
/// turned and how far the view is from it. `start`: where it begins if no weapon was out before.
fn foot_yaw(gta_yaw: f32, hd: &larp_gpu::vr::HeadDriveState, turns: impl Fn(f32, f32) -> bool, start: Option<f32>) -> f32 {
    let mut guard = FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
    let now = match *guard {
        Some(mut prev) if prev.recenter_gen == hd.recenter_gen && wrap_pi(gta_yaw - prev.prev_gta_yaw).abs() < 1.2 => {
            let dg = wrap_pi(gta_yaw - prev.prev_gta_yaw);
            if turns(dg, wrap_pi(prev.anchor_yaw + hd.yaw - gta_yaw)) {
                prev.anchor_yaw = wrap_pi(prev.anchor_yaw + dg);
            }
            prev.prev_gta_yaw = gta_yaw;
            prev
        }
        _ => {
            let resume = LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()).take();
            FpAnchor { anchor_yaw: wrap_pi(resume.or(start).unwrap_or(gta_yaw) - hd.yaw), prev_gta_yaw: gta_yaw, recenter_gen: hd.recenter_gen }
        }
    };
    *guard = Some(now);
    wrap_pi(now.anchor_yaw + hd.yaw)
}
/// Under a parachute the view goes along as that turns, and begins the way it flies: otherwise one
/// hangs there backwards. `heading`: a number that is new for each, and its way; `was`: the last one.
/// In a menu there is none for a while, and after that it goes on from where it was. `turn`: what the right
/// stick adds. The title's own camera, `gta_yaw`, has no say in it: that goes round with the parachute by
/// itself, and looks no further than to its two sides.
fn carried_round(anchor: &mut Option<FpAnchor>, was: &mut Option<(u32, f32)>, heading: Option<(u32, f32)>, head: f32, turn: f32, gta_yaw: f32) {
    let (Some((n, now)), Some(a)) = (heading, anchor.as_mut()) else { return };
    a.anchor_yaw = match was.filter(|w| w.0 == n) {
        Some((_, last)) => wrap_pi(a.anchor_yaw + wrap_pi(now - last).clamp(-0.2, 0.2) + turn),
        None => wrap_pi(now - head),
    };
    a.prev_gta_yaw = gta_yaw;
    *was = heading;
}
#[test]
fn the_view_goes_round_with_the_parachute() {
    let (mut a, mut was) = (Some(FpAnchor { anchor_yaw: 2.0, prev_gta_yaw: 0.0, recenter_gen: 0 }), None);
    let mut at = |heading, head| {
        carried_round(&mut a, &mut was, heading, head, 0.0, 0.0);
        a.unwrap().anchor_yaw + head
    };
    assert!((at(None, 0.3) - 2.3).abs() < 1e-5);
    assert!((at(Some((1, -1.0)), 0.3) + 1.0).abs() < 1e-5, "it begins ahead");
    assert!((at(Some((1, -1.1)), 0.3) + 1.1).abs() < 1e-5 && (at(Some((1, -1.0)), 0.3) + 1.0).abs() < 1e-5);
    // Looking aside, into a menu and out of it.
    let aside = at(Some((1, -1.0)), 1.0);
    assert!((at(None, 1.0) - aside).abs() < 1e-5 && (at(Some((1, -1.0)), 1.0) - aside).abs() < 1e-5);
    assert!((at(None, 0.3) + 1.0).abs() < 1e-5, "on the ground it stays");
    assert!((at(Some((2, 0.5)), 0.3) - 0.5).abs() < 1e-5, "the next one begins ahead again");
    // The stick turns it besides, whatever the title's camera does meanwhile.
    carried_round(&mut a, &mut was, Some((2, 0.4)), 0.3, -0.05, 1.7);
    assert!(a.is_some_and(|a| (a.anchor_yaw + 0.3 - 0.35).abs() < 1e-5 && a.prev_gta_yaw == 1.7));
}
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
/// (0.0 = locked level horizon, 0.35 = gentle slope feel, 1.0 = full cabin pitch, default). The
/// settings `plane_lean` and `vehicle_lean` go before it.
fn veh_tilt() -> f32 {
    match if crate::vehicle::in_plane() { larp_gpu::vr::plane_lean() } else { larp_gpu::vr::vehicle_lean() } {
        0 => return 0.0,
        1 => return 0.5,
        2 => return 1.0,
        _ => {}
    }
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

/// Puts the camera at `at` in the world, looking along `axes` (right, ahead, up). Returns how far it
/// went, and the pose its picture has for the headset, `head_q` being that of the camera until now with
/// the head's `roll`.
fn through_scope(f: &mut [[f32; 4]; 4], roll: f32, head_q: [f32; 4], at: [f32; 3], axes: [[f32; 3]; 3]) -> ([f32; 3], [f32; 4]) {
    let mut head = *f;
    stereo_eye::apply(&mut head, roll, 0.0);
    let was = crate::arm_ik::place(f[3]);
    let moved: [f32; 3] = std::array::from_fn(|i| at[i] - was[i]);
    for i in 0..3 {
        f[3][i] += moved[i];
        for (row, axis) in f.iter_mut().zip(axes) {
            row[i] = axis[i];
        }
    }
    (moved, crate::arm_ik::turned_with(head_q, [head[0], head[1], head[2]].map(|r| [r[0], r[1], r[2]]), axes))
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

/// Where the title's camera stands on foot in first person.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Shot {
    /// At the player's eyes.
    Eyes,
    /// Elsewhere: the view goes where the title looks, and the arms are the title's.
    Away,
    /// Elsewhere with a narrow lens: shown flat.
    CloseUp,
}

/// Something in the hands is being looked through, or was a moment ago: the lens takes its time to
/// come back.
fn looks_through() -> bool {
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if larp_gpu::vr::ads_held() || crate::arm_ik::phone_out() {
        *last = Some(std::time::Instant::now());
    }
    last.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(600))
}

/// `LARP_VR_SHOTS=0`: every camera counts as the player's eyes.
fn shot(frame: *const [[f32; 4]; 4], scope: bool) -> Shot {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static WAS: Mutex<Shot> = Mutex::new(Shot::Eyes);
    if !*ON.get_or_init(|| std::env::var("LARP_VR_SHOTS").as_deref() != Ok("0")) {
        return Shot::Eyes;
    }
    // SAFETY: the title's own camera, its lens at +0x50.
    let (at, lens) = unsafe { ((*frame)[3], (frame as *const u8).add(0x50).cast::<f32>().read_unaligned()) };
    let mut was = WAS.lock().unwrap_or_else(|e| e.into_inner());
    let now = crate::arm_ik::off_the_eyes(at).map_or(Shot::Eyes, |off| next_shot(*was, off, lens, scope));
    if now != *was {
        larp_gpu::vr::log_msg(&format!("vr: title's camera {:?} -> {now:?} off={:.2?} lens={lens:.1}", *was, crate::arm_ik::off_the_eyes(at)));
        *was = now;
    }
    now
}

/// `off`: how far from the player's eyes. `scope`: something in the hands is being looked through.
fn next_shot(was: Shot, off: f32, lens: f32, scope: bool) -> Shot {
    let close = was == Shot::CloseUp;
    if off > if close { 0.02 } else { 0.05 } && lens < if close { 34.0 } else { 30.0 } && (close || !scope) {
        Shot::CloseUp
    } else if off > if was == Shot::Eyes { 0.35 } else { 0.20 } {
        Shot::Away
    } else {
        Shot::Eyes
    }
}

#[test]
fn a_camera_elsewhere_is_told_from_the_eyes_and_a_scope() {
    use Shot::*;
    let run = |steps: &[(f32, f32, bool)]| {
        let mut was = Eyes;
        steps.iter().map(|&(off, lens, scope)| { was = next_shot(was, off, lens, scope); was }).collect::<Vec<_>>()
    };
    // The keypad: a look from behind, then over the shoulder up close, and back.
    assert_eq!(run(&[(0.0, 55.0, false), (1.4, 50.0, false), (0.12, 18.0, false), (0.04, 31.0, false), (0.0, 55.0, false)]), [Eyes, Away, CloseUp, CloseUp, Eyes]);
    // The player holds up a fish: the view is lent, which counts as looking through something.
    assert_eq!(run(&[(6000.0, 62.5, true), (2.05, 29.8, true), (2.04, 34.2, true), (0.0, 56.0, true)]), [Away, Away, Away, Eyes]);
    // Binoculars at the eyes, and a scope while lying down.
    assert_eq!(run(&[(0.0, 12.0, true), (0.3, 12.0, true)]), [Eyes, Eyes]);
    assert_eq!(run(&[(0.3, 55.0, false), (0.36, 55.0, false), (0.25, 55.0, false), (0.1, 55.0, false)]), [Eyes, Away, Away, Eyes]);
}

/// For checking the player's body: `LARP_VR_OUTSIDE=<file>` moves the view from the eyes by what
/// the file says, "right ahead up" in metres and "yaw pitch" in degrees. The body stays where the
/// headset has it. Nothing without the variable or the file.
fn look_from_outside(f: &mut [[f32; 4]; 4]) {
    static FILE: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let Some(file) = FILE.get_or_init(|| std::env::var("LARP_VR_OUTSIDE").ok()) else { return };
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let v: Vec<f32> = text.split_whitespace().filter_map(|x| x.parse().ok()).filter(|x: &f32| x.is_finite()).collect();
    let &[right, ahead, up, yaw, pitch] = v.as_slice() else { return };
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let [r, a, u, ..] = *f;
    for i in 0..3 {
        f[3][i] += r[i] * right + a[i] * ahead + u[i] * up;
        let flat = cy * a[i] - sy * r[i];
        f[0][i] = cy * r[i] + sy * a[i];
        f[1][i] = cp * flat + sp * u[i];
        f[2][i] = cp * u[i] - sp * flat;
    }
}

/// Whether the player has just got into a vehicle, or a game was loaded in one. The seat also is
/// `None` while the title is not in play, so on foot counts after a moment.
struct Boards {
    foot: Option<std::time::Instant>,
    loaded: bool,
}

impl Boards {
    const NEW: Self = Self { foot: None, loaded: true };

    /// `eyes`: the view is the player's own. A loaded game shows its own camera first.
    fn step(&mut self, seated: bool, play: bool, eyes: bool, now: std::time::Instant) -> bool {
        if !play {
            return false;
        }
        let stood = |since| now.saturating_duration_since(since) > std::time::Duration::from_millis(700);
        if !seated {
            self.loaded &= !stood(*self.foot.get_or_insert(now));
            return false;
        }
        self.foot.take().is_some_and(stood) || (eyes && std::mem::take(&mut self.loaded))
    }
}

#[test]
fn the_view_is_centred_once_when_getting_in() {
    let t0 = std::time::Instant::now();
    let ms = |ms| t0 + std::time::Duration::from_millis(ms);
    let mut boards = Boards::NEW;
    let mut at = |t, seated, play| boards.step(seated, play, true, ms(t));
    assert_eq!([at(0, false, true), at(900, false, true), at(1000, true, true), at(1010, true, true)], [false, false, true, false]);
    // The pause menu in the car, and a frame in which the two do not agree.
    assert_eq!([at(2000, false, false), at(9000, false, true), at(9020, true, true)], [false, false, false]);
    // A game that was saved at the wheel.
    let mut boards = Boards::NEW;
    let mut at = |t, play, eyes| boards.step(t > 100, play, eyes, ms(t));
    assert_eq!([at(0, false, false), at(100, true, false), at(200, true, false), at(300, true, true), at(400, true, true)], [false, false, false, true, false]);
}

/// The turn left from the camera `f` to the way the vehicle's `rows` point, left and up, in radians.
fn to_ahead(f: &[[f32; 4]; 4], rows: &[[f32; 4]; 4]) -> Option<(f32, f32)> {
    let [r, a, u] = [norm3(f[0])?, norm3(f[1])?, norm3(f[2])?];
    let ahead = norm3(rows[1])?;
    let up = dot3(ahead, u).clamp(-1.0, 1.0).asin();
    Some(((-dot3(ahead, r)).atan2(dot3(ahead, a)), up)).filter(|t| t.0.is_finite() && t.1.is_finite())
}

/// Turns the title's camera, which keeps the direction it had on foot, to the front of a vehicle the
/// player has got into. The view is there at once, the title's camera follows.
#[derive(Default)]
struct Settle {
    since: Option<std::time::Instant>,
    calm: Option<std::time::Instant>,
}

impl Settle {
    /// `eyes`: the view is the player's own. While it is not, it waits.
    fn turn(&mut self, left: Option<(f32, f32)>, eyes: bool, takes_over: bool, now: std::time::Instant) -> Option<(f32, f32)> {
        let since = self.since?;
        if !eyes {
            *self = Self { since: Some(now), calm: None };
            return None;
        }
        let near = left.is_some_and(|(y, p)| y.abs() < 0.02 && p.abs() < 0.05);
        let calm = near.then(|| *self.calm.get_or_insert(now));
        self.calm = calm;
        let done = calm.is_some_and(|t| now.saturating_duration_since(t).as_millis() > 1000);
        if takes_over || done || now.saturating_duration_since(since).as_secs() >= 6 {
            *self = Self::default();
            return None;
        }
        left
    }
}

#[test]
fn the_view_turns_to_the_front_of_the_vehicle() {
    let turned = |deg: f32| {
        let (s, c) = deg.to_radians().sin_cos();
        [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4]]
    };
    // Left is counter-clockwise from above, as a head's yaw is.
    let (left, up) = to_ahead(&turned(-60.0), &turned(0.0)).unwrap();
    assert!((left.to_degrees() - 60.0).abs() < 0.01 && up.abs() < 1e-5);
    let seen = vehicle_basis(&turned(-60.0), left, up, 1.0).unwrap();
    assert!((seen[1][1] - 1.0).abs() < 1e-4, "{seen:?}");

    let t0 = std::time::Instant::now();
    let at = |ms| t0 + std::time::Duration::from_millis(ms);
    let mut s = Settle { since: Some(t0), calm: None };
    assert_eq!(s.turn(Some((1.0, 0.0)), true, false, at(10)), Some((1.0, 0.0)));
    assert_eq!(s.turn(Some((0.01, 0.0)), true, false, at(500)), Some((0.01, 0.0)));
    // The title turned its camera once more while the player sat down.
    assert_eq!(s.turn(Some((0.4, 0.0)), true, false, at(900)), Some((0.4, 0.0)));
    assert!(s.turn(Some((0.01, 0.0)), true, false, at(1000)).is_some());
    assert_eq!(s.turn(Some((0.01, 0.0)), true, false, at(2100)), None);
    assert_eq!(s.turn(Some((1.0, 0.0)), true, false, at(2200)), None, "only once");
    let mut s = Settle { since: Some(t0), calm: None };
    assert_eq!(s.turn(Some((1.0, 0.0)), true, true, at(10)), None, "the right stick or a weapon");
    let mut s = Settle { since: Some(t0), calm: None };
    assert_eq!(s.turn(Some((1.0, 0.0)), true, false, at(6100)), None, "a camera that will not turn");
    // A loaded game shows its own camera once more.
    let mut s = Settle { since: Some(t0), calm: None };
    assert_eq!([(false, 10), (false, 7000), (true, 7100)].map(|(eyes, t)| s.turn(Some((1.0, 0.0)), eyes, false, at(t))), [None, None, Some((1.0, 0.0))]);
}

unsafe extern "C" fn propagate_cam_frame_hook(
    frame: *mut [[f32; 4]; 4],
    cam: *mut u8,
    vp: *mut u8,
) {
    let orig_addr = ORIG.load(Ordering::Acquire);
    let orig: PropagateCamFrameFn = unsafe { std::mem::transmute(orig_addr) };

    let vivr_live = larp_gpu::vr::vivr::camera_live();
    let radial = crate::mouselook::radial_wheel_active();
    let photo_mode = crate::mouselook::photo_mode_active();
    let cinematic = crate::vehicle::cinematic_for_view(vivr_live);
    let walks = !vivr_live && !cinematic && !photo_mode && !radial && !frame.is_null() && crate::firstperson::on()
        && larp_gpu::vr::display_mode() == 0 && crate::vehicle::seat() == crate::vehicle::Seat::None;
    // A scene the view is lent to is filmed through a narrow lens too, a few steps away. The player
    // stands there instead and sees it as large as life.
    let lent = crate::firstperson::lent();
    let shot = if walks { shot(frame, looks_through() || lent) } else { Shot::Eyes };
    // The title steps back for a moment for one of the player's moves: nobody is to see that.
    let unseen = shot != Shot::Eyes && crate::firstperson::steps_back();
    let shot = if unseen { Shot::Eyes } else { shot };
    let in_cutscene = cinematic || shot == Shot::CloseUp;
    larp_gpu::vr::set_close_up(shot == Shot::CloseUp);
    larp_gpu::vr::set_in_cutscene(in_cutscene);
    larp_gpu::vr::set_radial_wheel_open(radial);
    larp_gpu::vr::set_photo_mode_open(photo_mode);
    // The scripted VIVR director can bypass look_pull entirely.
    if vivr_live && !frame.is_null() {
        let menu = crate::mouselook::vr_menu_screen_active();
        larp_gpu::vr::set_menu_screen_open(menu);
        if !menu && !in_cutscene && !photo_mode {
            larp_gpu::vr::mark_camera_hook_live();
        }
    } else if radial && !in_cutscene && !photo_mode {
        // Safety net in case `look_pull` pauses while a radial wheel is open.
        larp_gpu::vr::mark_camera_hook_live();
    }
    if !frame.is_null() && larp_gpu::vr::head_on_live() && !photo_mode {
        let f = unsafe { &mut *frame };
        let game_camera = *f;

        // 0. Disable the title's near-field camera Depth of Field (`[camFrame + 0xA0]`) AND set
        //    true native VR vertical FOV (`[camFrame + 0x50]`, default 92 deg) so the title renders
        //    full distortion-free VR proportions natively!
        let dof_ptr = unsafe { (frame as *mut u8).add(0xA0).cast::<f32>() };
        unsafe { dof_ptr.write_unaligned(0.0) };
        let vr_fov = larp_gpu::vr::cam_fov_deg();
        let mut aim_zoom = false;
        if vr_fov >= 55.0 {
            let fov_ptr = unsafe { (frame as *mut u8).add(0x50).cast::<f32>() };
            let cur_fov = unsafe { fov_ptr.read_unaligned() };
            #[cfg(feature = "lab")]
            crate::arm_ik::lab::lens(cur_fov);
            // A close-up's narrow lens is no scope: life-size, the player stands where the camera does.
            let least = if larp_gpu::vr::life_size_cutscene() || lent { 1.0 } else { 30.0 };
            aim_zoom = !cur_fov.is_finite() || cur_fov < least;
            // Override normal gameplay cameras (skip sniper/zoom scopes < 30 deg), allowing both widening and reduction.
            if cur_fov.is_finite() && cur_fov >= least {
                unsafe { fov_ptr.write_unaligned(vr_fov) };
            }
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
        static BOARDS: Mutex<Boards> = Mutex::new(Boards::NEW);
        static SETTLE: Mutex<Settle> = Mutex::new(Settle { since: None, calm: None });
        let play = crate::modules::gameinput::in_play();
        let now = std::time::Instant::now();
        if BOARDS.lock().unwrap_or_else(|e| e.into_inner()).step(in_vehicle, play, !is_third_person && !in_cutscene, now) && larp_gpu::vr::vehicle_forward() != 0 {
            larp_gpu::vr::log_msg("vr: in a vehicle: the way the player looks is its ahead");
            larp_gpu::vr::recenter();
            *SETTLE.lock().unwrap_or_else(|e| e.into_inner()) = Settle { since: Some(now), calm: None };
        }
        larp_gpu::vr::vehicle_hud::seat(seat as u64);
        let vehicle_aim = in_vehicle && larp_gpu::vr::vehicle_hud::active();
        let (mut hd, six_dof_off, vehicle_aim) = if larp_gpu::vr::stereo_synced() && larp_gpu::vr::synced_freeze_active() {
            // Pass 1 (Right eye, `dt = 0`): reuse Pass 0's exact head orientation & 6DoF offset
            // so Left and Right eyes share the identical pose `Q_0` (zero Right-eye ATW judder!).
            let latched = *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner());
            latched.unwrap_or_else(|| (larp_gpu::vr::head_drive_state(), larp_gpu::vr::six_dof_offset(), vehicle_aim))
        } else {
            let mut cur_hd = larp_gpu::vr::head_drive_state();
            let (cur_off, eye) = larp_gpu::vr::six_dof_sample();
            cur_hd.aim = cur_hd.aim.at(eye);
            if larp_gpu::vr::stereo_synced() {
                *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some((cur_hd, cur_off, vehicle_aim));
            }
            (cur_hd, cur_off, vehicle_aim)
        };
        larp_gpu::vr::camera_from(&hd);
        let settle = {
            let mut s = SETTLE.lock().unwrap_or_else(|e| e.into_inner());
            if !in_vehicle {
                *s = Settle::default();
            }
            let left = s.since.and_then(|_| crate::vehicle::vehicle()).and_then(|v| crate::arm_ik::read::<[[f32; 4]; 4]>(v + 0x40)).and_then(|rows| to_ahead(f, &rows));
            let takes_over = hd.right_stick_active || vehicle_aim;
            let was = s.since.is_some();
            let turn = s.turn(left, !is_third_person && !in_cutscene, takes_over, now);
            if was && turn.is_none() && s.since.is_none() {
                larp_gpu::vr::log_msg(&format!("vr: in a vehicle: the title's camera is {:.1?} from its ahead, the player turned it: {takes_over}", left.map(|t| [t.0.to_degrees(), t.1.to_degrees()])));
            }
            turn.unwrap_or_default()
        };
        let tp_in_place_basis = |f: &[[f32; 4]; 4]| -> Option<[[f32; 4]; 3]> {
            if in_vehicle {
                return vehicle_basis(f, hd.yaw + settle.0, hd.pitch + settle.1, veh_tilt());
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
        if larp_gpu::vr::view_decoupled() {
            larp_gpu::vr::set_cam_residual(0.0, 0.0);
            // Capture the title's real weapon-aim forward vector BEFORE locking `f[0..3]` to the
            // decoupled head view, so our 3D VR aiming reticle tracks the exact bullet ray!
            let aim_fwd = f[1];
            let gta_yaw = aim_fwd[1].atan2(aim_fwd[0]);
            if is_third_person || in_vehicle {
                *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
                if let Some(basis) = tp_in_place_basis(f) {
                    f[..3].copy_from_slice(&basis);
                }
            } else {
                // The same head as in the picture's tag, and the same way as without a weapon: the
                // view must not move by a hair when one is drawn.
                let yaw = foot_yaw(gta_yaw, &hd, |_, _| hd.right_stick_active, last_view().map(|(yaw, _)| yaw));
                let basis = level_basis(f, yaw, hd.pitch.clamp(-1.45, 1.45));
                f[..3].copy_from_slice(&basis);
            }
            let head_yaw = f[1][1].atan2(f[1][0]);
            if !is_third_person {
                *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = Some(head_yaw);
                *LAST_VIEW.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((head_yaw, f[1][2].clamp(-1.0, 1.0).asin(), std::time::Instant::now()));
            }
            // Keep left-stick locomotion aligned with the player's HEAD rather than gun aim.
            larp_gpu::vr::set_move_yaw_offset(wrap_pi(head_yaw - gta_yaw));

            // The title's real aim, seen from the head's view.
            let dot3 = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let ax = dot3(aim_fwd, f[0]);
            let ay = dot3(aim_fwd, f[2]);
            let az = dot3(aim_fwd, f[1]);
            larp_gpu::vr::set_title_aim(Some([ax, az, ay]));
        } else {
            larp_gpu::vr::set_title_aim(None);
            larp_gpu::vr::set_move_yaw_offset(0.0);

            if is_third_person || in_vehicle {
                *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                larp_gpu::vr::set_cam_residual(settle.0, settle.1);
                // In Third-Person VR (when NOT aiming) OR First-Person inside a vehicle:
                // rotate the title's camera basis IN PLACE around its own vantage point `f[3]` by exact
                // 1:1 head `(yaw, pitch)`. In vehicles, the title's native cockpit camera turns with the
                // car, so rotating relative to `f[0..3]` turns your view automatically with the
                // car while still allowing full 1:1 VR head look around the cabin (and without
                // `mousehook` fighting the vehicle's heading).
                // While aiming in third-person (`third_person_aiming()`), keep `f[0..3]` aligned
                // with the title's real aim camera so the aiming reticle and bullet trajectory match 100%!
                let basis = if vehicle_aim {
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
                }
            } else {
                // First-Person VR: lock `camFrame[0..3]` directly to exact 1:1 OpenXR head
                // orientation (`anchor_yaw + hd.yaw`, `hd.pitch`) for true zero-lag native-VR
                // head turning (no game camera damping or `HEAD_GAIN` mismatch!). Right-stick
                // turns advance `anchor_yaw` seamlessly, while `mousehook` receives the closed-loop
                // residual so the player's body & walking direction smoothly match where you look.
                let gta_yaw = f[1][1].atan2(f[1][0]);
                let gta_pitch = f[1][2].clamp(-1.0, 1.0).asin();
                // Another camera of the title turns the view along with it, and where one begins
                // or ends the player looks where the title does.
                let away = shot == Shot::Away;
                let look_locked = crate::arm_ik::title_looks() || away;
                let hangs = crate::arm_ik::chute::heading().filter(|_| !look_locked);
                let target_yaw = {
                    static WAS_AWAY: AtomicBool = AtomicBool::new(false);
                    if WAS_AWAY.swap(away, Ordering::Relaxed) != away {
                        *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                    // It goes along when the player uses the right stick, when the title locks look
                    // input (e.g. melee grapple/counter/stagger), or when a forced body spin is
                    // actively rotating `gta_yaw` away from our view past ~75 deg. Natural 1:1 head
                    // look (`hd.yaw`) is never clamped.
                    let turns = |turned: f32, off: f32| hd.right_stick_active || look_locked || (off.abs() > 1.30 && turned * off < -1e-4);
                    if let Some(heading) = hangs {
                        static HUNG: Mutex<Option<(u32, f32)>> = Mutex::new(None);
                        let mut hung = HUNG.lock().unwrap_or_else(|e| e.into_inner());
                        let turn = crate::mouselook::view_turn(std::time::Instant::now());
                        carried_round(&mut FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()), &mut hung, Some(heading), hd.yaw, turn, gta_yaw);
                    }
                    let yaw = foot_yaw(gta_yaw, &hd, turns, None);
                    // The view a weapon left behind has been taken over.
                    *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    yaw
                };
                let target_pitch = hd.pitch.clamp(-1.45, 1.45);
                let basis = level_basis(f, target_yaw, target_pitch);
                f[..3].copy_from_slice(&basis);
                *LAST_VIEW.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((target_yaw, target_pitch, std::time::Instant::now()));
                if (hd.right_stick_active && hangs.is_none()) || look_locked {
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
            if !is_third_person && !in_vehicle {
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
                // Fists that hit for themselves start no lunge, and a head that leans out of the way may.
                if (fists || recently_swung) && !crate::arm_ik::strike::on() {
                    // Keep the camera tightly tethered to the player's eye socket during boxing/melee
                    // lunges and never allow leaning backward into the neck/head mesh.
                    // This camera leaves the head, so Late Head Warp must not bring it back.
                    hd.aim = hd.aim.at(None);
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

        let vehicle = crate::vehicle::vehicle().filter(|_| in_vehicle && !is_third_person && !in_cutscene);
        crate::arm_ik::mirrors::look(vehicle, f[3], total_delta);
        crate::arm_ik::lean::look(vehicle, total_delta);
        // Use the center camera, before any per-eye shift.
        if !larp_gpu::vr::synced_freeze_active() && shot != Shot::Away {
            crate::arm_ik::camera(*f, total_delta);
        }
        look_from_outside(f);
        // Through a rifle's scope the camera goes to its muzzle and looks along it, for both eyes.
        let scope = crate::arm_ik::scope::view().filter(|s| !is_third_person && (!in_vehicle || s.glasses) && !in_cutscene && shot == Shot::Eyes);
        // The title's own view through binoculars stays as it is, in a round window as well.
        let glasses = crate::arm_ik::scope::binoculars(aim_zoom && scope.is_none() && walks && !is_third_person && !in_vehicle && !in_cutscene && shot == Shot::Eyes);
        let glasses = glasses.and_then(|lens| {
            let axes = [norm3(f[0])?, norm3(f[1])?, norm3(f[2])?];
            Some((through_scope(f, hd.roll, hd.head_q, crate::arm_ik::place(f[3]), axes).1, hd.aim.through(lens)))
        });
        let scope = scope.map(|s| {
            let (moved, q) = through_scope(f, hd.roll, hd.head_q, s.at, s.axes);
            for i in 0..3 {
                total_delta[i] += moved[i];
            }
            // SAFETY: the same camera's lens as above.
            unsafe { (frame as *mut u8).add(0x50).cast::<f32>().write_unaligned(s.fov) };
            aim_zoom = true;
            (q, hd.aim.through(s.lens))
        }).or(glasses);

        // 3. True Geometric Stereo (AER / Synced Sequential) eye shift + bit-exact OpenXR pose
        //    tag stamped into `camFrame.near` bits `1..6` (64-slot ring) for ALL VR modes (Depth 3D,
        //    Mono, AER, Synced) so `dlssfg` binds the exact rendered `head_q` directly to each frame!
        // A scope's picture is a window straight ahead, not the view.
        let tilt = if aim_zoom { 0.0 } else { larp_gpu::vr::view_tilt_rad() };
        let (drawn_q, aim) = scope.unwrap_or((hd.head_q, hd.aim.tilted(tilt)));
        let pose_tag = larp_gpu::vr::stamp_cam_render_pose_q(drawn_q, hd.local_epoch, aim.unseen(unseen));
        let eye_center = f[3];
        let shifted = larp_gpu::vr::aer_next_eye_shift();
        let eye_bit = if let Some((eye, eye_shift_m)) = shifted {
            // Keep 6DoF and the controller anchor in their original basis.
            // Roll the actual camera before separating the eyes, so the stereo
            // baseline is horizontal in render space at any head tilt.
            let eye_delta = if scope.is_some() { [0.0; 3] } else { stereo_eye::apply(f, hd.roll, eye_shift_m) };
            stereo_eye::cant_yaw(f, larp_gpu::vr::asym_aer_cant_rad(eye as usize));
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
        // After the roll, so that both eyes stay level with each other.
        stereo_eye::pitch_down(f, tilt);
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
        *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        larp_gpu::vr::set_move_yaw_offset(0.0);
        larp_gpu::vr::set_cam_residual(0.0, 0.0);

        let f = unsafe { &mut *frame };
        let hd = larp_gpu::vr::head_drive_state();
        // This camera does not follow the head.
        let pose_tag = larp_gpu::vr::stamp_cam_render_pose_q(hd.head_q, hd.local_epoch, larp_gpu::vr::HeadAim::NONE);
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
        *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        larp_gpu::vr::set_move_yaw_offset(0.0);
        larp_gpu::vr::set_cam_residual(0.0, 0.0);
    }
    if in_cutscene && !frame.is_null() && !(larp_gpu::vr::head_on_live() && !photo_mode) {
        open_shot(unsafe { (frame as *mut u8).add(0x50).cast::<f32>() });
    }

    unsafe { orig(frame, cam, vp) };
}

/// Draws a flat cutscene with the sides its shot has on a wide screen, see `vr::open_matte`.
fn open_shot(fov: *mut f32) {
    /// What was written last: a frame that comes again already has it.
    static WROTE: AtomicU32 = AtomicU32::new(0);
    let shot = unsafe { fov.read_unaligned() };
    if shot.to_bits() == WROTE.load(Ordering::Relaxed) {
        return;
    }
    let open = larp_gpu::vr::open_matte_fov(shot, larp_gpu::vr::scene_aspect());
    if open != shot {
        WROTE.store(open.to_bits(), Ordering::Relaxed);
        unsafe { fov.write_unaligned(open) };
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

    #[test]
    fn a_scope_s_picture_has_the_rifle_s_pose_however_the_head_is_tilted() {
        let level = [[1.0, 0.0, 0.0, 7.0], [0.0, 1.0, 0.0, 8.0], [0.0, 0.0, 1.0, 9.0], [3.0, 5.0, 1.7, 0.0]];
        // Ten degrees to the right of where the head looks.
        let (s, c) = 10f32.to_radians().sin_cos();
        let axes = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
        let half = 5f32.to_radians().sin_cos();
        for tilt in [0.0f32, 25.0, -40.0] {
            let roll = tilt.to_radians();
            let (rs, rc) = (roll * 0.5).sin_cos();
            let mut f = level;
            let (moved, q) = through_scope(&mut f, roll, [0.0, 0.0, rs, rc], [3.2, 5.9, 1.6], axes);
            for (a, b) in moved.into_iter().zip([0.2, 0.9, -0.1]) {
                approx_eq(a, b);
            }
            // The camera is the rifle's, with the tags of its rows, and to the right is a turn about up.
            for i in 0..3 {
                assert_eq!([f[i][0], f[i][1], f[i][2]], axes[i]);
                assert_eq!(f[i][3], level[i][3]);
                approx_eq(f[3][i], [3.2, 5.9, 1.6][i]);
            }
            for (a, b) in q.into_iter().zip([0.0, -half.0, 0.0, half.1]) {
                approx_eq(a, b);
            }
        }
    }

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
}

