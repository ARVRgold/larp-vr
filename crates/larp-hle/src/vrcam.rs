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
//! - Rotating `camFrame[0..3]` with the head alone (`vr::view_decoupled()`) decouples the drawn head view from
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
    anchor_pitch: f32,
    prev_gta_yaw: f32,
    prev_gta_pitch: f32,
    prev_drawn_yaw: f32,
    recenter_gen: u32,
    zoom_gen: u32,
}

/// What moves the view up and down besides the head.
#[derive(Clone, Copy, Default)]
struct StickPitch {
    /// The title's own zoomed view through a scope or binoculars is on.
    zoomed: bool,
    /// The stick and the mouse tilt that view too, and one of them does now.
    unlocked: bool,
    moves: bool,
}

/// Where the view looks in first person: exactly where the head does, from where the player looked
/// when it began. `turns`: whether it goes along with the title's camera now, from how far that has
/// turned and how far the view is from it. `start`: the yaw and pitch it begins with, under the
/// head's. Without one it begins where the title's camera looks, level.
fn update_fp_anchor(
    slot: &mut Option<FpAnchor>,
    (gta_yaw, gta_pitch): (f32, f32),
    hd: &larp_gpu::vr::HeadDriveState,
    turns: impl Fn(f32, f32) -> bool,
    stick: StickPitch,
    start: impl FnOnce() -> Option<(f32, f32)>,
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
                if turns(dg, wrap_pi(prev.anchor_yaw + hd.yaw - gta_yaw)) {
                    prev.anchor_yaw = wrap_pi(prev.anchor_yaw + dg);
                }
                if stick.unlocked {
                    let dgp = gta_pitch - prev.prev_gta_pitch;
                    // Only accumulate deliberate right-stick / mouse elevation input—never bake
                    // the title's brief `look_locked` scope-raise camera pitch jump into `anchor_pitch`.
                    if stick.moves && dgp.abs() < 0.8 {
                        prev.anchor_pitch = (prev.anchor_pitch + dgp).clamp(-1.45, 1.45);
                    }
                } else if !stick.zoomed {
                    prev.anchor_pitch = 0.0;
                }
            }
            prev.prev_gta_yaw = gta_yaw;
            prev.prev_gta_pitch = gta_pitch;
            prev
        }
        _ => {
            let (anchor_yaw, anchor_pitch) = start().unwrap_or((wrap_pi(gta_yaw - hd.yaw), 0.0));
            FpAnchor {
                anchor_yaw,
                anchor_pitch: anchor_pitch.clamp(-1.45, 1.45),
                prev_gta_yaw: gta_yaw,
                prev_gta_pitch: gta_pitch,
                prev_drawn_yaw: wrap_pi(anchor_yaw + hd.yaw),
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

/// The view held while the right hand aims out of a vehicle: the title's camera goes with the aim
/// then, and the view only with the head and the right stick.
#[derive(Clone, Copy)]
struct Held {
    basis: [[f32; 4]; 3],
    head: (f32, f32),
    gta_yaw: f32,
    recenter_gen: u32,
}
static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// `now`: the view to begin with.
fn held_view(slot: &mut Option<Held>, now: [[f32; 4]; 3], gta_yaw: f32, hd: &larp_gpu::vr::HeadDriveState) -> [[f32; 4]; 3] {
    let mut h = slot.filter(|h| h.recenter_gen == hd.recenter_gen)
        .unwrap_or(Held { basis: now, head: (hd.yaw, hd.pitch), gta_yaw, recenter_gen: hd.recenter_gen });
    let turned = wrap_pi(gta_yaw - h.gta_yaw);
    if hd.right_stick_active && turned.abs() < 1.2 {
        let (s, c) = turned.sin_cos();
        h.basis = h.basis.map(|row| rot_z(row, c, s));
    }
    h.gta_yaw = gta_yaw;
    *slot = Some(h);
    let [right, ahead, up] = h.basis;
    let (sp, cp) = (hd.pitch - h.head.1).clamp(-1.35, 1.35).sin_cos();
    let (sy, cy) = wrap_pi(hd.yaw - h.head.0).sin_cos();
    let mix = |a: [f32; 4], x: f32, b: [f32; 4], y: f32| [a[0] * x + b[0] * y, a[1] * x + b[1] * y, a[2] * x + b[2] * y, a[3]];
    [right, mix(ahead, cp, up, sp), mix(up, cp, ahead, -sp)].map(|row| rot_z(row, cy, sy))
}
#[test]
fn the_view_out_of_a_vehicle_stays_while_the_hand_aims() {
    let hd = |yaw, pitch, stick| larp_gpu::vr::HeadDriveState { yaw, pitch, right_stick_active: stick, ..larp_gpu::vr::head_drive_state() };
    let level = [[1.0, 0.0, 0.0, 7.0], [0.0, 1.0, 0.0, 8.0], [0.0, 0.0, 1.0, 9.0]];
    let way = |b: [[f32; 4]; 3]| (b[1][1].atan2(b[1][0]) - std::f32::consts::FRAC_PI_2, b[1][2].asin());
    let near = |(a, b): (f32, f32), (c, d): (f32, f32)| (a - c).abs() < 1e-5 && (b - d).abs() < 1e-5;
    let mut held = None;
    assert_eq!(held_view(&mut held, level, 1.0, &hd(0.3, 0.1, false)), level, "it begins where it was");
    // The aim goes to the side, the view does not. The head does move it.
    assert!(near(way(held_view(&mut held, level, 1.4, &hd(0.3, 0.1, false))), (0.0, 0.0)));
    let seen = held_view(&mut held, level, 1.5, &hd(0.5, 0.3, false));
    assert!(near(way(seen), (0.2, 0.2)) && seen.map(|r| r[3]) == [7.0, 8.0, 9.0], "{seen:?}");
    // The right stick turns both.
    assert!(near(way(held_view(&mut held, level, 1.6, &hd(0.3, 0.1, true))), (0.1, 0.0)));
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
    let (mut a, mut was) = (Some(FpAnchor { anchor_yaw: 2.0, anchor_pitch: 0.0, prev_gta_yaw: 0.0, prev_gta_pitch: 0.0, prev_drawn_yaw: 0.0, recenter_gen: 0, zoom_gen: 0 }), None);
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

/// The narrowest of the title's lenses (degrees) that is widened to the player's view.
/// - In a cutscene or a scene the player stands in (`life_size`): all of them, close-ups too.
/// - While larp-vr's own scopes are not at work (`title_sights`), iron sights and red dots too. Their
///   smooth zoom only stretches the picture when the head turns. A magnifying optic (`zoomed`) keeps its lens.
/// - Otherwise a lens below 30 degrees is one that is looked through.
fn least_widened(life_size: bool, title_sights: bool, zoomed: bool) -> f32 {
    if life_size || (title_sights && !zoomed) { 1.0 } else { 30.0 }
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
    // Keep `camera_hook_recently_live()` alive during live 3D cutscenes, VIVR, and radial
    // wheels (when `look_pull` pauses) so `stereo_on` stays true and cutscenes stay 3D stereo.
    let menu = crate::mouselook::vr_menu_screen_active();
    if !frame.is_null() && (vivr_live || radial || in_cutscene) && !photo_mode {
        larp_gpu::vr::set_menu_screen_open(menu);
        if !menu {
            larp_gpu::vr::mark_camera_hook_live();
        }
    }
    if !frame.is_null() && larp_gpu::vr::head_on_live() && !photo_mode {
        let f = unsafe { &mut *frame };
        let game_camera = *f;

        // 0. Set true native VR vertical FOV (`[camFrame + 0x50]`, default 95 deg) so gameplay,
        //    non-scope iron sights, AND Full VR 3D cutscenes render with exact 1:1 perspective,
        //    and disable the title's near-field camera DoF (`[camFrame + 0xA0]`) outside zoomed optics.
        let vr_fov = larp_gpu::vr::cam_fov_deg();
        // A close-up's narrow lens is no scope: life-size, the player stands where the camera does.
        let life_size = larp_gpu::vr::life_size_cutscene() || lent;
        let own_scopes = crate::arm_ik::scope::at_work();
        let fov_ptr = unsafe { (frame as *mut u8).add(0x50).cast::<f32>() };
        let cur_fov = unsafe { fov_ptr.read_unaligned() };
        let zoomed_optic = OPTIC_ZOOM
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .update(cur_fov, in_cutscene || lent || own_scopes);
        if !zoomed_optic {
            let dof_ptr = unsafe { (frame as *mut u8).add(0xA0).cast::<f32>() };
            unsafe { dof_ptr.write_unaligned(0.0) };
        }
        larp_gpu::vr::set_zoom_fov_deg(if zoomed_optic { cur_fov } else { 0.0 });
        let mut aim_zoom = false;
        if vr_fov >= 55.0 {
            #[cfg(feature = "lab")]
            crate::arm_ik::lab::lens(cur_fov);
            let least = least_widened(life_size, !own_scopes && !in_cutscene, zoomed_optic);
            aim_zoom = !cur_fov.is_finite() || cur_fov < least;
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
        // What the title's zoomed view adds to the head. Frame-1 atomic entry alignment: if
        // `ScopeStabilizer` on the OpenXR worker thread hasn't ticked yet since `set_zoom_fov_deg`
        // latched this zoom session, apply the bit-exact same latched eye-entry + pitch trim
        // immediately so Frame 1 and Frame 2+ match identically with zero 1-frame snap.
        let mut view_hd = hd;
        if zoomed_optic && !hd.zoom_active {
            let (eye_y, eye_p) = larp_gpu::vr::latched_scope_entry_offset();
            let pitch_off = larp_gpu::vr::scope_pitch_deg().to_radians();
            view_hd.yaw = wrap_pi(hd.yaw + eye_y);
            view_hd.pitch = (hd.pitch + eye_p + pitch_off).clamp(-1.45, 1.45);
        }
        let unlocked = larp_gpu::vr::scope_stick_pitch_unlocked();
        let stick_pitch = StickPitch {
            zoomed: zoomed_optic,
            unlocked,
            moves: unlocked && (hd.right_stick_active || crate::mouselook::mouse_recently_moved()),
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
                if let Some(mut basis) = tp_in_place_basis(f) {
                    if in_vehicle {
                        basis = held_view(&mut HELD.lock().unwrap_or_else(|e| e.into_inner()), basis, gta_yaw, &hd);
                    }
                    f[..3].copy_from_slice(&basis);
                }
            } else {
                // The same head as in the picture's tag, and the same way as without a weapon: the
                // view must not move by a hair when one is drawn.
                let gta_pitch = aim_fwd[2].clamp(-1.0, 1.0).asin();
                let seen = last_view().map(|(yaw, _)| yaw);
                let start = || {
                    let left = LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()).take();
                    left.or(seen).map(|yaw| (wrap_pi(yaw - view_hd.yaw), 0.0))
                };
                let (yaw, pitch) = update_fp_anchor(
                    &mut FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()),
                    (gta_yaw, gta_pitch),
                    &view_hd,
                    |_, _| hd.right_stick_active,
                    stick_pitch,
                    start,
                );
                let basis = level_basis(f, yaw, pitch);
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
            *HELD.lock().unwrap_or_else(|e| e.into_inner()) = None;
            larp_gpu::vr::set_title_aim(None);
            larp_gpu::vr::set_move_yaw_offset(0.0);

            if (is_third_person && !zoomed_optic) || in_vehicle {
                *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
                *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                larp_gpu::vr::set_cam_residual(settle.0, settle.1);
                // In Third-Person VR (when NOT aiming or scoped) OR First-Person inside a vehicle:
                // rotate the title's camera basis IN PLACE around its own vantage point `f[3]` by exact
                // 1:1 head `(yaw, pitch)`. In third-person cutscenes, use `third_person_look` (yaw around
                // the camera's own up axis, then pitch around its turned right axis) so tilted cutscene
                // shots sweep flat horizontally instead of curving in a cone on sideways head turns.
                let basis = if in_cutscene && !in_vehicle {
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
                // Another camera of the title turns the view along with it, and where one begins
                // or ends the player looks where the title does.
                let away = shot == Shot::Away;
                let look_locked = crate::arm_ik::title_looks() || away;
                let hangs = crate::arm_ik::chute::heading().filter(|_| !look_locked);
                let manual_aim = hd.right_stick_active || stick_pitch.moves;
                let (target_yaw, target_pitch) = {
                    static WAS_AWAY: AtomicBool = AtomicBool::new(false);
                    if WAS_AWAY.swap(away, Ordering::Relaxed) != away {
                        *FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    }
                    // It goes along when the player uses the right stick, when the title locks look
                    // input (e.g. melee grapple/counter/stagger; not while it raises a scope, which
                    // would shift the aim), or when a forced body spin is actively rotating `gta_yaw`
                    // away from our view past ~75 deg. Natural 1:1 head look (`hd.yaw`) is never clamped.
                    let turns = |turned: f32, off: f32| {
                        manual_aim || (look_locked && !zoomed_optic) || (off.abs() > 1.30 && turned * off < -1e-4)
                    };
                    if let Some(heading) = hangs {
                        static HUNG: Mutex<Option<(u32, f32)>> = Mutex::new(None);
                        let mut hung = HUNG.lock().unwrap_or_else(|e| e.into_inner());
                        let turn = crate::mouselook::view_turn(std::time::Instant::now());
                        carried_round(&mut FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner()), &mut hung, Some(heading), hd.yaw, turn, gta_yaw);
                    }
                    let start = || {
                        // Into a scope from third person: along the view just drawn.
                        let before = LAST_TP_LOOK.lock().unwrap_or_else(|e| e.into_inner()).take()
                            .filter(|(.., at)| is_third_person && zoomed_optic && at.elapsed() < std::time::Duration::from_millis(600));
                        match before {
                            Some((yaw, pitch, head_yaw, head_pitch, _)) => Some((wrap_pi(yaw - head_yaw), pitch - head_pitch)),
                            None => {
                                let left = LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()).take();
                                left.map(|yaw| (wrap_pi(yaw - view_hd.yaw), 0.0))
                            }
                        }
                    };
                    let mut anchor = FP_ANCHOR.lock().unwrap_or_else(|e| e.into_inner());
                    let view = update_fp_anchor(&mut anchor, (gta_yaw, gta_pitch), &view_hd, turns, stick_pitch, start);
                    // The view a weapon left behind has been taken over.
                    *LAST_DECOUPLED_YAW.lock().unwrap_or_else(|e| e.into_inner()) = None;
                    view
                };
                let basis = level_basis(f, target_yaw, target_pitch);
                f[..3].copy_from_slice(&basis);
                *LAST_VIEW.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((target_yaw, target_pitch, std::time::Instant::now()));
                if (manual_aim && hangs.is_none()) || look_locked {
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
        *LAST_TP_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        OPTIC_ZOOM.lock().unwrap_or_else(|e| e.into_inner()).reset();
        larp_gpu::vr::set_move_yaw_offset(0.0);
        larp_gpu::vr::set_cam_residual(0.0, 0.0);
        larp_gpu::vr::set_zoom_fov_deg(0.0);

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
        *LAST_TP_LOOK.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SYNCED_PASS0_STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        OPTIC_ZOOM.lock().unwrap_or_else(|e| e.into_inner()).reset();
        larp_gpu::vr::set_move_yaw_offset(0.0);
        larp_gpu::vr::set_cam_residual(0.0, 0.0);
        larp_gpu::vr::set_zoom_fov_deg(0.0);
    }
    if in_cutscene && !frame.is_null() && !(larp_gpu::vr::head_on_live() && !photo_mode) {
        open_shot(unsafe { (frame as *mut u8).add(0x50).cast::<f32>() });
    }

    let asym_eye = if !frame.is_null()
        && larp_gpu::vr::head_on_live()
        && (!in_cutscene || larp_gpu::vr::life_size_cutscene())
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
            // Only a shear written here is taken back: the title's own viewports stay as they are.
            static SHEARED: AtomicBool = AtomicBool::new(false);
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
                if !SHEARED.swap(true, Ordering::Relaxed) {
                    larp_gpu::vr::log_msg(&format!(
                        "vr: native parallel off-axis Asymmetric AER active (eye={e} shift=[{sx:+.4},{sy:+.4}] vp_off=+{:#x})",
                        gvp - vp_base
                    ));
                }
            } else if SHEARED.load(Ordering::Relaxed) && (cur_sx.abs() > 1e-5 || cur_sy.abs() > 1e-5) {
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

    #[test]
    fn narrow_lenses_are_widened_but_for_what_is_looked_through() {
        // larp-vr's own scopes at work, in play: as always, a lens below 30 degrees is a scope's.
        assert_eq!(least_widened(false, false, false), 30.0);
        // Without them the title's iron sights (23.5 degrees) are widened, its magnifying optics are not.
        assert_eq!(least_widened(false, true, false), 1.0);
        assert_eq!(least_widened(false, true, true), 30.0);
        // A cutscene's close-up at life size.
        assert_eq!(least_widened(true, false, false), 1.0);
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
            aim: larp_gpu::vr::HeadAim::NONE,
        };
        // `locked`: the title locks look input. `manual`: the right stick or the mouse aims.
        let step = |slot: &mut Option<FpAnchor>, gta, hd: larp_gpu::vr::HeadDriveState, locked: bool, manual: bool, zoomed: bool, unlocked: bool, seed| {
            let turns = |_: f32, _: f32| manual || (locked && !zoomed);
            update_fp_anchor(slot, gta, &hd, turns, StickPitch { zoomed, unlocked, moves: unlocked && manual }, || seed)
        };
        let mut slot = None;
        // Start zoomed at yaw=0.5, pitch=0.05 with stabilized head at (0.0, 0.05).
        let (y0, p0) = step(&mut slot, (0.5, 0.05), mk_hd(0.0, 0.05, false, 0), false, false, true, true, None);
        approx_eq(y0, 0.5);
        approx_eq(p0, 0.05);
        // Brief `look_locked` scope-raise camera yaw & pitch jump must NOT shift scope target!
        let (y_lk, p_lk) = step(&mut slot, (0.62, 0.20), mk_hd(0.0, 0.05, false, 0), true, false, true, true, None);
        approx_eq(y_lk, 0.5);
        approx_eq(p_lk, 0.05);
        // Right stick pitches up by +0.12 rad while zoomed: target_pitch follows smoothly.
        let (y1, p1) = step(&mut slot, (0.62, 0.32), mk_hd(0.02, 0.05, true, 0), false, true, true, true, None);
        approx_eq(y1, 0.52);
        approx_eq(p1, 0.17);
        // Exit zoom (`zoom_gen` bumps 0 -> 1) while physical head had turned +0.30 rad:
        // horizontal view must stay at 0.52 (zero snap!) and pitch returns to level head pitch 0.08.
        let (y2, p2) = step(&mut slot, (0.52, 0.17), mk_hd(0.30, 0.08, false, 1), false, false, false, false, None);
        approx_eq(y2, 0.52);
        approx_eq(p2, 0.08);

        // Third-Person -> Sniper Scope seed: player was looking at (tp_yaw=1.0, tp_pitch=-0.10)
        // with head at (hy=0.40, hp=0.05) -> seed=(0.60, -0.15). Scope opens on exact TP view ray
        // even when GTA's un-rotated TP camera `gta_yaw` is at 0.60, and keeps pitch in OIS mode!
        let mut tp_slot = None;
        let (ty0, tp0) = step(&mut tp_slot, (0.60, -0.15), mk_hd(0.40, 0.05, false, 0), false, false, true, false, Some((0.60, -0.15)));
        approx_eq(ty0, 1.0);
        approx_eq(tp0, -0.10);
        // Subsequent zoomed frame in OIS (`stick_pitch_unlocked = false`) preserves TP anchor_pitch.
        let (ty1, tp1) = step(&mut tp_slot, (0.65, -0.14), mk_hd(0.40, 0.05, false, 0), false, false, true, false, None);
        approx_eq(ty1, 1.0);
        approx_eq(tp1, -0.10);
    }
}

