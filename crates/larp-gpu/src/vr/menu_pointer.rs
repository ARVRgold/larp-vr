//! The right controller as a laser pointer on the settings menu's flat screen.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::openxr::XrQuaternionf;
use super::{q_conj, q_norm, q_rotate};

/// Where it points on the menu's picture (0 to 1 from the top left) and that picture's size.
static AT: Mutex<Option<([f32; 2], (u32, u32), Instant)>> = Mutex::new(None);

pub fn menu_pointed() -> Option<([f32; 2], (u32, u32))> {
    let at = *AT.lock().unwrap_or_else(|e| e.into_inner());
    at.filter(|(_, _, when)| when.elapsed() < Duration::from_millis(100)).map(|(uv, size, _)| (uv, size))
}

pub(super) fn publish(at: Option<([f32; 2], (u32, u32))>) {
    *AT.lock().unwrap_or_else(|e| e.into_inner()) = at.map(|(uv, size)| (uv, size, Instant::now()));
}

/// The screen stands this far in front of the eyes for the pointer's sake: the picture itself has
/// no depth.
const SCREEN: f32 = 2.0;
/// The spot is drawn this far away, where its size is half a menu row's.
const SPOT: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Hit {
    pub uv: [f32; 2],
    /// The controller and the spot it points at, seen from the head.
    pub hand: [f32; 3],
    pub spot: [f32; 3],
}

/// `hand` from the middle of the eyes; `screen` the way the screen faces, `half` its half
/// width and height as tangents.
pub(super) fn hit(hand: [f32; 3], aim: XrQuaternionf, head: XrQuaternionf, screen: XrQuaternionf, half: [f32; 2]) -> Option<Hit> {
    let (screen, to_head) = (q_norm(screen), q_conj(q_norm(head)));
    let from = q_rotate(q_conj(screen), hand);
    let way = q_rotate(q_conj(screen), q_rotate(q_norm(aim), [0.0, 0.0, -1.0]));
    if way[2] > -0.05 || half.iter().any(|h| *h < 1e-3) {
        return None;
    }
    let t = (-SCREEN - from[2]) / way[2];
    let tangent = [0, 1].map(|i| (from[i] + t * way[i]) / SCREEN);
    let uv = [0.5 + 0.5 * tangent[0] / half[0], 0.5 - 0.5 * tangent[1] / half[1]];
    (t > 0.0 && uv.iter().all(|v| (0.0..=1.0).contains(v))).then(|| Hit {
        uv,
        hand: q_rotate(to_head, hand),
        spot: q_rotate(to_head, q_rotate(screen, [tangent[0] * SPOT, tangent[1] * SPOT, -SPOT])),
    })
}

#[test]
fn the_spot_is_where_the_controller_points_however_the_head_turns() {
    use super::q_mul;
    let turn = |degrees: f32| {
        let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
        XrQuaternionf { x: 0.0, y: s, z: 0.0, w: c }
    };
    let ahead = turn(0.0);
    // From the eyes themselves, straight ahead: the middle.
    let middle = hit([0.0; 3], ahead, ahead, ahead, [0.8, 0.6]).unwrap();
    assert!(middle.uv.iter().all(|v| (v - 0.5).abs() < 1e-5));
    // From a hand low on the right the same way: as far off the middle.
    let low = hit([0.2, -0.3, -0.4], ahead, ahead, ahead, [0.8, 0.6]).unwrap();
    assert!((low.uv[0] - 0.5625).abs() < 1e-5 && (low.uv[1] - 0.625).abs() < 1e-5);
    // The head turns, the screen and the controller stay: the same place on the screen.
    let turned = hit([0.2, -0.3, -0.4], ahead, turn(20.0), ahead, [0.8, 0.6]).unwrap();
    assert_eq!(turned.uv, low.uv);
    assert!((turned.spot[0] - low.spot[0]).abs() > 0.5);
    // Everything turned together: nothing changes but in the room.
    let all = hit(q_rotate(turn(70.0), [0.2, -0.3, -0.4]), q_mul(turn(70.0), ahead), turn(70.0), turn(70.0), [0.8, 0.6]).unwrap();
    assert!((0..2).all(|i| (all.uv[i] - low.uv[i]).abs() < 1e-4) && (0..3).all(|i| (all.spot[i] - low.spot[i]).abs() < 1e-4));
    // Past the edge, and away from the screen.
    assert!(hit([0.0; 3], turn(60.0), ahead, ahead, [0.8, 0.6]).is_none());
    assert!(hit([0.0; 3], turn(180.0), ahead, ahead, [0.8, 0.6]).is_none());
}
