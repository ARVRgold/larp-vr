//! Marks on what a free hand can take: small hands at its place in the world, which the shader
//! draws over the picture where it otherwise draws the hand markers. And one arrow at the weapon, to
//! what the left hand does next.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::openxr::XrQuaternionf;
use super::{pack_f16x2, q_rotate, wheel_pointer, world_scale};

/// More than there ever are: they go to the shader in its own buffer.
pub const MARKS: usize = 32;
type V = [f32; 3];
/// One: where it is, and whether a hand reaches it.
type Mark = (V, bool);

/// The head the last hand poses were taken with: the middle of the eyes and its turn without roll.
static HEAD: Mutex<Option<(V, XrQuaternionf)>> = Mutex::new(None);
pub(super) fn head(at: V, turn: XrQuaternionf) {
    *HEAD.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, turn));
}

pub(super) fn eyes() -> Option<V> {
    HEAD.lock().unwrap_or_else(|e| e.into_inner()).map(|(at, _)| at)
}

/// In the room, so that they stay where they are when the head moves, and which are in reach.
static SHOWN: Mutex<(Vec<Mark>, Option<Instant>)> = Mutex::new((Vec::new(), None));
/// The same as the shader reads them, for the picture that is drawn next.
static WORDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// Without news for this long they go.
const FRESH: Duration = Duration::from_millis(250);

/// The arrow's end and its tip, in the room as well.
static ARROW: Mutex<Option<([V; 2], Instant)>> = Mutex::new(None);

/// From the title's camera to the right, up and back (m): the arrow's end and its tip.
pub fn show_arrow(ends: Option<[V; 2]>) {
    let head = *HEAD.lock().unwrap_or_else(|e| e.into_inner());
    *ARROW.lock().unwrap_or_else(|e| e.into_inner()) = ends.zip(head).map(|(ends, (eyes, turn))| (ends.map(|v| {
        let v = q_rotate(turn, v.map(|x| x / world_scale().max(0.1)));
        std::array::from_fn(|i| eyes[i] + v[i])
    }), Instant::now()));
}

fn arrow() -> Option<[V; 2]> {
    ARROW.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, when)| when.elapsed() < FRESH).map(|(ends, _)| ends)
}

/// Whether there is one. The crosshair makes way for it.
pub(super) fn arrow_shown() -> bool {
    arrow().is_some()
}

/// Each: from the title's camera to the right, up and back (m), and whether it is in reach.
pub fn show_marks(marks: &[Mark]) {
    let head = *HEAD.lock().unwrap_or_else(|e| e.into_inner());
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown.0.clear();
    shown.1 = head.filter(|_| !marks.is_empty()).map(|(eyes, turn)| {
        shown.0.extend(marks.iter().take(MARKS).map(|&(v, near)| {
            let v = q_rotate(turn, v.map(|x| x / world_scale().max(0.1)));
            (std::array::from_fn(|i| eyes[i] + v[i]), near)
        }));
        Instant::now()
    });
}

/// Gets those seen from this head ready for the shader. Gives its numbers for the right and the left
/// hand marker: how many there are, and one that changes with where they are.
pub(super) fn packed(eyes: V, head: XrQuaternionf) -> Option<([u32; 3], [u32; 2])> {
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let marks = shown.1.is_some_and(|when| when.elapsed() < FRESH);
    let mut words = WORDS.lock().unwrap_or_else(|e| e.into_inner());
    words.clear();
    // Snapped as the hand markers are.
    let place = |at: V, step: f32| wheel_pointer::in_head(at, eyes, head).map(|x| (x / step).round() * step);
    if let Some(ends) = arrow().map(|ends| ends.map(|at| place(at, 0.001))).filter(|ends| ends.iter().all(|v| v[2] < -0.05)) {
        for (v, kind) in ends.into_iter().zip([2.0, 3.0]) {
            words.extend([pack_f16x2(v[0], v[1]), pack_f16x2(v[2], kind)]);
        }
    }
    for &(at, near) in shown.0.iter().filter(|_| marks).take(MARKS - words.len() / 2) {
        // Behind the head: not drawn.
        let v = place(at, 0.003);
        if v[2] < 0.0 {
            words.extend([pack_f16x2(v[0], v[1]), pack_f16x2(v[2], if near { 1.0 } else { 0.0 })]);
        }
    }
    let sum = words.iter().fold(0x811c_9dc5u32, |sum, w| (sum ^ w).wrapping_mul(0x0100_0193).rotate_left(5));
    (!words.is_empty()).then(|| ([words.len() as u32 / 2, sum, 0], [0, pack_f16x2(0.0, MODE)]))
}

/// What the shader's buffer gets, if `packed` said there are marks.
pub(super) fn words(hand_l: [u32; 2]) -> Vec<u32> {
    if hand_l[1] != pack_f16x2(0.0, MODE) {
        return Vec::new();
    }
    WORDS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Tells the shader that these are marks.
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
        let seen = |at, yaw| {
            let (r, l) = packed(at, turn(yaw)).unwrap();
            let words = words(l);
            assert_eq!(r[0] as usize * 2, words.len());
            (words.chunks(2).map(|w| (half(w[0]), half(w[1]))).collect::<Vec<_>>(), r[1])
        };
        assert!(packed([0.0; 3], turn(0.0)).is_none());
        head([0.1, 1.6, 0.0], turn(90.0));
        // One metre ahead of a head that looks to the left: to the left in the room. The other one is
        // behind the head.
        show_marks(&[([0.0, 0.0, 1.0], false), ([0.0, -0.5, -1.0], true)]);
        let (marks, sum) = seen([0.1, 1.6, 0.0], 90.0);
        let [([x, y], [z, near])] = marks[..] else { panic!("{marks:?}") };
        assert!(x.abs() < 0.01 && (y + 0.5).abs() < 0.01 && (z + world_scale().recip()).abs() < 0.01, "{x} {y} {z}");
        assert_eq!(near, 1.0);
        // Looking ahead it is at the left, and a step to the left is a step towards it.
        let (marks, other) = seen([-0.4, 1.6, 0.0], 45.0);
        let ([x, _], [z, _]) = marks[0];
        assert!((x + 0.3536).abs() < 0.01 && (z + 0.3536).abs() < 0.01 && sum != other, "{x} {z}");
        assert!(words([0, 0]).is_empty());
        show_marks(&[]);
        assert!(packed([0.0; 3], turn(0.0)).is_none());
        // An arrow has its end and its tip, and goes when nothing asks for it. Behind the head there is none.
        show_arrow(Some([[0.0, -0.2, -0.5], [0.0, -0.2, -0.4]]));
        let (ends, _) = seen([0.1, 1.6, 0.0], 90.0);
        let [(_, [far, 2.0]), (_, [near, 3.0])] = ends[..] else { panic!("{ends:?}") };
        assert!(arrow_shown() && (near - far - 0.1 / world_scale()).abs() < 0.003, "{far} {near}");
        assert!(packed([0.1, 1.6, 0.0], turn(-90.0)).is_none());
        show_arrow(None);
        assert!(!arrow_shown() && packed([0.0; 3], turn(0.0)).is_none());
    }
}
