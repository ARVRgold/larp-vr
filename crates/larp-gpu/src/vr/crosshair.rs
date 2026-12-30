//! Where the crosshair is seen: on the line of the shot, as far away as what it meets. Both eyes
//! then see it there, and leaning does not take it off the target.
use super::comfort::{aim_dot, crosshair};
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

/// Where the shot starts and its direction, from the view along its right, forward and up.
static LINE: Mutex<Option<(Instant, V, V)>> = Mutex::new(None);
pub fn set_aim_line(line: Option<(V, V)>) {
    *LINE.lock().unwrap_or_else(|e| e.into_inner()) = line.map(|(from, way)| (Instant::now(), from, way));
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

/// Where the end of a shot along `line` is seen (tangents to the right and up), and how far ahead
/// of the eyes (m). `aim` is the title's direction, for where no line is known.
fn seen(aim: (f32, f32), line: Option<(V, V)>, far: f32) -> (f32, f32, f32) {
    let at = line.filter(|(from, way)| from.iter().chain(way).all(|v| v.is_finite()) && from.iter().all(|v| v.abs() < 2.0)).and_then(|(from, way)| {
        let long = way.iter().map(|v| v * v).sum::<f32>().sqrt();
        let to: V = std::array::from_fn(|i| from[i] + way[i] / long.max(1e-6) * far);
        (long > 1e-3 && to[1] > 0.15).then(|| (to[0] / to[1], to[2] / to[1], to[1]))
    });
    at.unwrap_or((aim.0, aim.1, far))
}

pub(super) fn place(aim: (f32, f32)) -> (f32, f32, f32) {
    let line = (*LINE.lock().unwrap_or_else(|e| e.into_inner())).filter(|(at, ..)| at.elapsed() < Duration::from_millis(160));
    seen(aim, line.map(|(_, from, way)| (from, way)), distance())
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

    #[test]
    fn the_crosshair_is_where_the_shot_ends() {
        // No line: along the title's aim.
        assert_eq!(seen((0.1, -0.2), None, 7.0), (0.1, -0.2, 7.0));
        // A gun 30 cm to the right and 15 cm down, straight ahead: near things show it.
        let gun = Some(([0.3, 0.0, -0.15], [0.0, 2.0, 0.0]));
        let (x, y, depth) = seen((0.0, 0.0), gun, 15.0);
        assert!((x - 0.02).abs() < 1e-5 && (y + 0.01).abs() < 1e-5 && (depth - 15.0).abs() < 1e-5);
        let (x, ..) = seen((0.0, 0.0), gun, 1.0);
        assert!((x - 0.3).abs() < 1e-5);
        // Pointing back, or nonsense.
        assert_eq!(seen((0.1, 0.0), Some(([0.0; 3], [0.0, -1.0, 0.0])), 5.0).0, 0.1);
        assert_eq!(seen((0.1, 0.0), Some(([f32::NAN; 3], [0.0, 1.0, 0.0])), 5.0).0, 0.1);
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
