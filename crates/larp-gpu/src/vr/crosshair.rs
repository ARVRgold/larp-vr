//! Where the crosshair is seen: on the line of the shot, as far away as what it meets. Both eyes
//! then see it there, and leaning does not take it off the target.
//!
//! The line is kept in the room and travels with the picture of the camera it was measured for. Seen
//! from the camera it would go with the head: a picture is shown a few refreshes later, and the
//! headset then looks elsewhere.
use super::comfort::{aim_dot, crosshair};
use super::openxr::XrQuaternionf;
use super::{HeadDriveState, marks, q_from_z_roll, q_mul, q_norm, q_rotate, wheel_pointer, world_scale, wrap_pi};
use std::sync::Mutex;
use std::time::{Duration, Instant};

type V = [f32; 3];

/// Without a measured distance, or where it is not known (m).
const USUAL: f32 = 15.0;
/// Nearer than this the eyes would have to squint (m).
const NEAREST: f32 = 0.4;
/// A distance is good for this long; the title's tick measures it anew each time.
const KEPT: Duration = Duration::from_millis(300);
/// How fast the crosshair moves to another distance (s).
const EASE: f32 = 0.07;
/// A line and an aim are good for this long without a new one.
const FRESH: Duration = Duration::from_millis(160);

/// Where the title's camera is in the room: the middle of the eyes, and the turn without the head's
/// tilt to the side, which the camera gets last.
static CAMERA: Mutex<Option<(V, XrQuaternionf)>> = Mutex::new(None);

/// Called once per camera of the title, with the head it is placed by, before anything is measured
/// in its axes.
pub fn camera_from(hd: &HeadDriveState) {
    let [x, y, z, w] = hd.head_q;
    let level = q_norm(q_mul(q_norm(XrQuaternionf { x, y, z, w }), q_from_z_roll(-hd.roll)));
    *CAMERA.lock().unwrap_or_else(|e| e.into_inner()) = hd.aim.eye(hd.local_epoch).or_else(marks::eyes).map(|at| (at, level));
}

/// Where that camera is in the room.
pub(super) fn camera_place() -> Option<V> {
    CAMERA.lock().unwrap_or_else(|e| e.into_inner()).map(|(at, _)| at)
}

/// The head's turn in the room that the title's camera was last placed by, without its tilt to the side.
pub fn camera_level() -> Option<[f32; 4]> {
    let (_, q) = (*CAMERA.lock().unwrap_or_else(|e| e.into_inner()))?;
    Some([q.x, q.y, q.z, q.w])
}

/// A direction in the axes (right, ahead, up) of a camera that `level` was kept of, in the room.
pub(super) fn in_room_of([x, y, z, w]: [f32; 4], way: V) -> Option<V> {
    Some(turned(XrQuaternionf { x, y, z, w }, way)).filter(|v| v.iter().all(|x| x.is_finite()))
}

/// From the camera's right, ahead and up.
fn turned(level: XrQuaternionf, v: V) -> V {
    q_rotate(level, [v[0], v[2], -v[1]])
}

/// A direction in the camera's axes (right, ahead, up), in the room.
pub(super) fn in_room(way: V) -> Option<V> {
    let (_, level) = (*CAMERA.lock().unwrap_or_else(|e| e.into_inner()))?;
    Some(turned(level, way)).filter(|v| v.iter().all(|x| x.is_finite()))
}

/// In the room: where the shot starts, and its direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line {
    from: V,
    way: V,
}
impl Line {
    /// From the camera's right, ahead and up, in the title's metres.
    fn new((from, way): (V, V)) -> Option<Self> {
        let (at, level) = (*CAMERA.lock().unwrap_or_else(|e| e.into_inner()))?;
        let far = turned(level, from.map(|x| x / world_scale().max(0.1)));
        let long = way.iter().map(|v| v * v).sum::<f32>().sqrt();
        (from.iter().chain(&way).all(|v| v.is_finite()) && from.iter().all(|v| v.abs() < 2.0) && long > 1e-3)
            .then(|| Self { from: std::array::from_fn(|i| at[i] + far[i]), way: turned(level, way.map(|x| x / long)) })
    }
    /// Along with the hand that aims.
    pub(super) fn with(self, late: &super::late_hands::Moves) -> Self {
        let (from, way) = late.aim((self.from, self.way));
        Self { from, way }
    }
    fn between(a: Self, b: Self, t: f32) -> Self {
        let mix = |a: V, b: V| std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
        Self { from: mix(a.from, b.from), way: mix(a.way, b.way) }
    }
}

/// Of the camera the title has just placed.
static LINE: Mutex<Option<(Instant, Line)>> = Mutex::new(None);
/// Where the shot starts and its direction, from the view along its right, ahead and up.
pub fn set_aim_line(line: Option<(V, V)>) {
    *LINE.lock().unwrap_or_else(|e| e.into_inner()) = line.and_then(Line::new).map(|line| (Instant::now(), line));
}
/// Without one, along the title's aim from its camera.
pub(super) fn line() -> Option<Line> {
    let known = LINE.lock().unwrap_or_else(|e| e.into_inner()).filter(|(at, _)| at.elapsed() < FRESH).map(|(_, line)| line);
    known.or_else(|| {
        let (from, _) = (*CAMERA.lock().unwrap_or_else(|e| e.into_inner()))?;
        Some(Line { from, way: title_aim_in_room()? })
    })
}

/// Where the title aims: in its camera's axes (right, ahead, up), and in the room.
static AIM: Mutex<Option<(V, Option<V>)>> = Mutex::new(None);
pub fn set_title_aim(way: Option<V>) {
    *AIM.lock().unwrap_or_else(|e| e.into_inner()) = way.filter(|v| v.iter().all(|x| x.is_finite())).map(|v| (v, in_room(v)));
}
pub fn title_aim() -> Option<V> {
    AIM.lock().unwrap_or_else(|e| e.into_inner()).map(|(way, _)| way)
}
pub(super) fn title_aim_in_room() -> Option<V> {
    AIM.lock().unwrap_or_else(|e| e.into_inner()).and_then(|(_, way)| way)
}

/// How far to turn from one direction in the room to another: to the left and up (radians). Hardly
/// anything to the side where they go straight up or down.
pub(super) fn turn(from: V, to: V) -> Option<[f32; 2]> {
    let of = |v: V| {
        let flat = v[0].hypot(v[2]);
        let long = flat.hypot(v[1]);
        (long > 1e-3 && long.is_finite()).then(|| ((-v[0]).atan2(-v[2]), v[1].atan2(flat), flat / long))
    };
    let ((yaw, pitch, flat), (yaw_to, pitch_to, flat_to)) = (of(from)?, of(to)?);
    let sure = (flat.min(flat_to) / 0.35).min(1.0);
    Some([wrap_pi(yaw_to - yaw) * sure * sure, pitch_to - pitch])
}

/// The lines of the pair of pictures that is shown and of the one before it.
#[derive(Default)]
pub(super) struct Track {
    now: Option<(u64, Option<Line>)>,
    before: Option<Line>,
}
impl Track {
    pub(super) fn pair(&mut self, serial: u64, line: Option<Line>) {
        if self.now.is_some_and(|(s, _)| s == serial) {
            return;
        }
        self.before = self.now.filter(|(s, _)| s.checked_add(1) == Some(serial)).and_then(|(_, line)| line);
        self.now = Some((serial, line));
    }
    /// `between`: how far an in-between picture is from the pair before to this one.
    pub(super) fn line(&self, between: Option<f32>) -> Option<Line> {
        let (_, now) = self.now?;
        match (between, self.before, now) {
            (Some(t), Some(a), Some(b)) => Some(Line::between(a, b, t)),
            _ => now,
        }
    }
}

/// One over the distance (1/m), eased.
#[derive(Clone, Copy)]
struct Distance {
    goal: f32,
    said: Instant,
    shown: f32,
    at: Instant,
}
static DISTANCE: Mutex<Option<Distance>> = Mutex::new(None);

pub fn set_aim_distance(far: f32) {
    if !far.is_finite() || far <= 0.0 {
        return;
    }
    let now = Instant::now();
    let goal = 1.0 / far.max(0.05);
    let mut kept = DISTANCE.lock().unwrap_or_else(|e| e.into_inner());
    match kept.as_mut().filter(|d| now.duration_since(d.said) < KEPT) {
        Some(d) => (d.goal, d.said) = (goal, now),
        None => *kept = Some(Distance { goal, said: now, shown: goal, at: now }),
    }
}

impl Distance {
    fn step(&mut self, now: Instant) -> f32 {
        let dt = now.saturating_duration_since(self.at).as_secs_f32();
        self.at = now;
        self.shown += (self.goal - self.shown) * (1.0 - (-dt / EASE).exp());
        1.0 / self.shown.max(1e-3)
    }
}

fn distance() -> f32 {
    let now = Instant::now();
    let mut kept = DISTANCE.lock().unwrap_or_else(|e| e.into_inner());
    kept.as_mut().filter(|d| now.duration_since(d.said) < KEPT).map_or(USUAL, |d| d.step(now))
}

/// Where the end of a shot `far` along `line` is seen from `eyes` with the axes of `head`: tangents
/// to the right and up, and how far ahead of the eyes (m).
fn seen(line: Line, far: f32, eyes: V, head: XrQuaternionf) -> Option<(f32, f32, f32)> {
    let [x, y, z] = wheel_pointer::in_head(std::array::from_fn(|i| line.from[i] + line.way[i] * far), eyes, head);
    (z < -0.15 && x.abs() < -3.0 * z && y.abs() < -3.0 * z).then(|| (x / -z, y / -z, -z))
}

pub(super) fn place(line: Option<Line>, eyes: V, head: XrQuaternionf) -> Option<(f32, f32, f32)> {
    seen(line?, distance() / world_scale().max(0.1), eyes, head)
}

/// For the shader: one over the depth, plus 4 for the large crosshair, negative for the dot alone.
pub(super) fn packed(depth: f32) -> f32 {
    let inv = 1.0 / depth.clamp(NEAREST, 500.0);
    match crosshair() {
        0 => -inv,
        2 => inv + 4.0,
        _ => inv,
    }
}

/// The menu's one choice for both settings: off, a dot, a crosshair, a large one.
pub fn crosshair_choice() -> u32 {
    if aim_dot() == 0 { 0 } else { crosshair() + 1 }
}
pub fn set_crosshair_choice(n: u32) {
    super::comfort::set_aim_dot(u32::from(n > 0));
    if n > 0 {
        super::comfort::set_crosshair(n - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(yaw: f32, pitch: f32) -> XrQuaternionf {
        let ((sy, cy), (sp, cp)) = ((yaw.to_radians() * 0.5).sin_cos(), (pitch.to_radians() * 0.5).sin_cos());
        XrQuaternionf { x: cy * sp, y: sy * cp, z: -sy * sp, w: cy * cp }
    }
    const EYES: V = [0.2, 1.6, -0.3];

    #[test]
    fn the_crosshair_stays_on_the_target_when_the_head_turns() {
        let near = |a: Option<(f32, f32, f32)>, b: (f32, f32, f32)| {
            let a = a.unwrap();
            assert!((a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3 && (a.2 - b.2).abs() < 1e-3 * b.2, "{a:?} {b:?}");
        };
        // Tilted to the side as well: the camera's axes are without that.
        let hd = |yaw, pitch, roll: f32| {
            let q = q_mul(head(yaw, pitch), q_from_z_roll(roll));
            HeadDriveState {
                head_q: [q.x, q.y, q.z, q.w], yaw: 0.0, pitch: 0.0, roll, right_stick_active: false, recenter_gen: 0, local_epoch: 3,
                aim: super::super::HeadAim::new(1, q, 3).at(Some(EYES)),
                zoom_gen: 0, scope_stabilized: false, zoom_active: false,
            }
        };
        let scale = world_scale();
        camera_from(&hd(30.0, -10.0, 0.4));
        // A gun 30 cm to the right and 15 cm down, along the view: near things show it.
        let gun = Line::new(([0.3 * scale, 0.0, -0.15 * scale], [0.0, 2.0, 0.0])).unwrap();
        near(seen(gun, 15.0, EYES, head(30.0, -10.0)), (0.02, -0.01, 15.0));
        near(seen(gun, 1.0, EYES, head(30.0, -10.0)), (0.3, -0.15, 1.0));
        // The head looks elsewhere when the picture is shown: the target is there in its axes.
        let to = |yaw: f32| yaw.to_radians().tan();
        near(seen(gun, 1000.0, EYES, head(40.0, -10.0)), {
            let v = q_rotate(super::super::q_conj(head(40.0, -10.0)), q_rotate(head(30.0, -10.0), [0.0, 0.0, -1.0]));
            assert!((v[0] / -v[2] - to(10.0)).abs() < 0.01);
            (v[0] / -v[2], v[1] / -v[2], 1000.0 * -v[2])
        });
        // The same gun measured by the next camera, whose head has turned: nothing moves.
        camera_from(&hd(45.0, 5.0, -0.2));
        let level = head(45.0, 5.0);
        let from = q_rotate(super::super::q_conj(level), std::array::from_fn(|i| gun.from[i] - EYES[i]));
        let way = q_rotate(super::super::q_conj(level), gun.way);
        let again = Line::new(([from[0], -from[2], from[1]].map(|v| v * scale), [way[0], -way[2], way[1]])).unwrap();
        assert!((0..3).all(|i| (again.from[i] - gun.from[i]).abs() < 1e-3 && (again.way[i] - gun.way[i]).abs() < 1e-3));
        // Behind the head there is none, and none from nonsense.
        assert_eq!(seen(gun, 15.0, EYES, head(-150.0, 0.0)), None);
        assert!(Line::new(([f32::NAN; 3], [0.0, 1.0, 0.0])).is_none() && Line::new(([0.0; 3], [0.0; 3])).is_none());
    }

    #[test]
    fn the_title_is_turned_by_what_is_left_whatever_the_head_does() {
        let ahead = |yaw, pitch| q_rotate(head(yaw, pitch), [0.0, 0.0, -1.0]);
        let [left, up] = turn(ahead(170.0, 10.0), ahead(-170.0, -5.0)).unwrap().map(f32::to_degrees);
        assert!((left - 20.0).abs() < 0.01 && (up + 15.0).abs() < 0.01, "{left} {up}");
        // Straight down there is no side.
        assert!(turn(ahead(0.0, -89.9), ahead(120.0, -89.9)).unwrap()[0].abs() < 0.01);
        assert_eq!(turn([0.0; 3], ahead(0.0, 0.0)), None);
    }

    #[test]
    fn an_in_between_picture_has_the_line_between() {
        let line = |x| Some(Line { from: [x, 0.0, 0.0], way: [0.0, x, -1.0] });
        let mut t = Track::default();
        assert_eq!(t.line(None), None);
        t.pair(4, line(1.0));
        assert_eq!((t.line(None), t.line(Some(0.5))), (line(1.0), line(1.0)));
        t.pair(5, line(2.0));
        t.pair(5, None);
        assert_eq!((t.line(None), t.line(Some(0.5))), (line(2.0), line(1.5)));
        // Not over a gap, and not without a gun.
        t.pair(7, line(4.0));
        assert_eq!(t.line(Some(0.5)), line(4.0));
        t.pair(8, None);
        assert_eq!(t.line(Some(0.5)), None);
    }

    #[test]
    fn another_distance_is_reached_smoothly() {
        let t = Instant::now();
        let mut d = Distance { goal: 0.1, said: t, shown: 1.0, at: t };
        let first = d.step(t + Duration::from_millis(11));
        assert!((1.05..1.3).contains(&first), "{first}");
        let later = (2..60).fold(first, |_, i| d.step(t + Duration::from_millis(11 * i)));
        assert!((later - 10.0).abs() < 0.1, "{later}");
    }
}
