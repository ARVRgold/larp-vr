//! Marks on what a free hand can take: dots at their place in the world, which the shader draws
//! over the picture where it otherwise draws the hand markers.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::openxr::XrQuaternionf;
use super::{pack_f16x2, q_rotate, wheel_pointer, world_scale};

/// As many as the shader's numbers for the hand markers have room for.
pub const MARKS: usize = 3;
type V = [f32; 3];

/// The head the last hand poses were taken with: the middle of the eyes and its turn without roll.
static HEAD: Mutex<Option<(V, XrQuaternionf)>> = Mutex::new(None);
pub(super) fn head(at: V, turn: XrQuaternionf) {
    *HEAD.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, turn));
}

/// In the room, so that they stay where they are when the head moves, and which are in reach.
#[derive(Clone, Copy)]
struct Shown {
    at: [Option<V>; MARKS],
    near: u32,
    when: Instant,
}
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// Without news for this long they go.
const FRESH: Duration = Duration::from_millis(250);

/// `at`: from the title's camera to the right, up and back (m). `near`: a bit for each in reach.
pub fn show_marks(at: [Option<V>; MARKS], near: u32) {
    let head = *HEAD.lock().unwrap_or_else(|e| e.into_inner());
    let shown = head.filter(|_| at.iter().any(Option::is_some)).map(|(eyes, turn)| Shown {
        at: at.map(|v| v.map(|v| {
            let v = q_rotate(turn, v.map(|x| x / world_scale().max(0.1)));
            std::array::from_fn(|i| eyes[i] + v[i])
        })),
        near,
        when: Instant::now(),
    });
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = shown;
}

/// The shader's numbers for the right and the left hand marker, seen from this head.
pub(super) fn packed(eyes: V, head: XrQuaternionf) -> Option<([u32; 3], [u32; 2])> {
    let shown = (*SHOWN.lock().unwrap_or_else(|e| e.into_inner())).filter(|s| s.when.elapsed() < FRESH)?;
    // Behind the head: not drawn. Snapped as the hand markers are.
    let [a, b, c] = shown.at.map(|v| v.map_or([0.0, 0.0, 1.0], |v| wheel_pointer::in_head(v, eyes, head).map(|x| (x / 0.003).round() * 0.003)));
    [a, b, c].iter().any(|v| v[2] < 0.0).then(|| (
        [pack_f16x2(a[0], a[1]), pack_f16x2(a[2], b[0]), pack_f16x2(b[1], b[2])],
        [pack_f16x2(c[0], c[1]), pack_f16x2(c[2], MODE + (shown.near & 7) as f32)],
    ))
}

/// Tells the shader that these are marks, from here on with the bits of those in reach added.
const MODE: f32 = 8.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_stays_in_the_room_when_the_head_turns() {
        let turn = |yaw: f32| XrQuaternionf { x: 0.0, y: (yaw.to_radians() * 0.5).sin(), z: 0.0, w: (yaw.to_radians() * 0.5).cos() };
        let half = |v: u32| [v & 0xffff, v >> 16].map(|h| {
            let (s, e, m) = (h >> 15, h >> 10 & 31, h & 1023);
            let v = if e == 0 { m as f32 * 2f32.powi(-24) } else { (1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15) };
            if s == 1 { -v } else { v }
        });
        assert!(packed([0.0; 3], turn(0.0)).is_none());
        head([0.1, 1.6, 0.0], turn(90.0));
        // One metre ahead of a head that looks to the left: to the left in the room.
        show_marks([Some([0.0, -0.5, -1.0]), None, None], 1);
        let (r, l) = packed([0.1, 1.6, 0.0], turn(90.0)).unwrap();
        let ([x, y], [z, _]) = (half(r[0]), half(r[1]));
        assert!(x.abs() < 0.01 && (y + 0.5).abs() < 0.01 && (z + world_scale().recip()).abs() < 0.01, "{x} {y} {z}");
        assert_eq!(half(l[1])[1], MODE + 1.0);
        // Looking ahead it is at the left, and a step to the left is a step towards it.
        let (r, _) = packed([-0.4, 1.6, 0.0], turn(45.0)).unwrap();
        let ([x, _], [z, _]) = (half(r[0]), half(r[1]));
        assert!((x + 0.3536).abs() < 0.01 && (z + 0.3536).abs() < 0.01, "{x} {z}");
        show_marks([None; MARKS], 0);
        assert!(packed([0.0; 3], turn(0.0)).is_none());
    }
}
