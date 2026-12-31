//! Holds back the trembling of the hand that aims (LarpCity VR, `weapon_damping`, `scope_damping`).
//! Smoothed by how fast the weapon turns (the One Euro filter of Casiez et al.): heavily while the
//! hand is nearly still, and hardly at all in a swing, which stays a fifth of a degree behind. It is
//! smoothed in the room, where the controllers are: the character and a vehicle can turn under them.
//! Where the hand is stays exact.
use super::*;

/// What passes of a hand that is still (Hz), and how much more for each degree per second.
const STILL: f32 = 1.6;
const PER_DEGREE: f32 = 0.8;
/// How fast the weapon turns is smoothed itself (Hz).
const SPEED: f32 = 4.0;
/// A scope enlarges the trembling: so much more is held back while one is looked through.
const SCOPED: f32 = 1.5;

/// The weapon's rotation in the room.
#[derive(Clone, Copy)]
struct Smooth {
    handle: u32,
    out: Q,
    raw: Q,
    /// Degrees per second, about each axis.
    speed: V,
    when: Instant,
}

fn share(dt: f32, hz: f32) -> f32 {
    1.0 / (1.0 + 1.0 / (std::f32::consts::TAU * hz * dt))
}

impl Smooth {
    /// `much`: 1 is the usual, 0 none.
    fn step(was: &mut Option<Self>, handle: u32, raw: Q, much: f32, now: Instant) -> Q {
        let last = was.filter(|s| s.handle == handle && now.saturating_duration_since(s.when) < Duration::from_millis(250));
        let Some(s) = last.filter(|_| much > 0.0) else {
            *was = Some(Self { handle, out: raw, raw, speed: [0.0; 3], when: now });
            return raw;
        };
        let dt = now.saturating_duration_since(s.when).as_secs_f32();
        // Both eyes' pictures of a pair ask for the same moment.
        if dt < 0.001 {
            return s.out;
        }
        let mut by = qnorm(qmul(raw, conj(s.raw)));
        if by[3] < 0.0 {
            by = by.map(|v| -v);
        }
        let axis = [by[0], by[1], by[2]];
        let sin = length(axis);
        let turned = if sin > 1e-7 { scale(axis, 2.0 * sin.atan2(by[3]).to_degrees() / sin / dt) } else { [0.0; 3] };
        let k = share(dt, SPEED);
        let speed = add(scale(s.speed, 1.0 - k), scale(turned, k));
        let out = qblend(s.out, raw, share(dt, (STILL + PER_DEGREE * length(speed)) / much));
        *was = Some(Self { handle, out, raw, speed, when: now });
        out
    }
}

/// The actor's axes in the room, as a turn. `cam`: the picture's camera, `level`: the head's turn in
/// the room, without its tilt to the side, that goes with it.
fn to_room(body: Matrix, cam: Matrix, level: Q) -> Option<Q> {
    let (axes, [right, ahead, up]) = basis(body).zip(basis(cam))?;
    let seen = |v: V| [dot(right, v), dot(up, v), -dot(ahead, v)];
    Some(qnorm(qmul(level, qfrom_columns(seen(axes[0]), seen(axes[1]), seen(axes[2])))))
}

/// The gun in the right hand, and with it the left one that `holds` it, without their trembling.
pub(super) fn step(targets: &mut [Option<Target>; 2], gun: Option<u32>, holds: bool, body: Matrix, cam: Matrix) {
    static KEPT: Mutex<Option<Smooth>> = Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let much = if scope::open() { SCOPED * vr::scope_damping() as f32 } else { vr::weapon_damping() as f32 } * 0.01;
    let room = vr::camera_level().and_then(|level| to_room(body, cam, level));
    let Some(((handle, right), room)) = gun.zip(targets[1]).zip(room) else {
        *kept = None;
        return;
    };
    let out = Smooth::step(&mut kept, handle, qnorm(qmul(room, right.rotation)), much, Instant::now());
    // How the hand and the weapon turn, for `_tools`: up and to the left in the room (degrees).
    #[cfg(feature = "lab")]
    if std::env::var_os("LARP_LAB_DAMPING").is_some() {
        let way = |q: Q| {
            let v = qrot(q, [0.0, 0.0, -1.0]);
            [v[1].asin(), (-v[0]).atan2(-v[2])].map(f32::to_degrees)
        };
        vr::log_msg(&format!("vr: lab damping much={much:.2} hand={:.3?} weapon={:.3?}", way(qnorm(qmul(room, right.rotation))), way(out)));
    }
    let rotation = qnorm(qmul(conj(room), out));
    let by = qnorm(qmul(rotation, conj(right.rotation)));
    targets[1] = Some(Target { rotation, ..right });
    if let Some(left) = targets[0].filter(|_| holds) {
        targets[0] = Some(Target {
            wrist: add(right.wrist, qrot(by, sub(left.wrist, right.wrist))),
            rotation: qnorm(qmul(by, left.rotation)),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn yaw(deg: f32) -> Q {
        turn_about([0.0, 0.0, 1.0], deg)
    }
    fn off(a: Q, b: Q) -> f32 {
        let d = qmul(a, conj(b));
        2.0 * length([d[0], d[1], d[2]]).atan2(d[3].abs()).to_degrees()
    }
    /// The hand `at` some degrees after each hundredth of a second: how far off the weapon is.
    fn run(much: f32, at: impl Fn(f32) -> f32) -> Vec<(f32, Q)> {
        let start = Instant::now();
        let mut kept = None;
        (0..200u64).map(|i| {
            let raw = yaw(at(i as f32 * 0.01));
            let out = Smooth::step(&mut kept, 7, raw, much, start + Duration::from_millis(i * 10));
            (off(out, raw), out)
        }).collect()
    }

    #[test]
    fn trembling_is_held_back_and_a_swing_is_not() {
        // A twentieth of a degree to both sides, nine times a second.
        let shake = |t: f32| 0.05 * (t * 9.0 * std::f32::consts::TAU).sin();
        let most = |much: f32| run(much, shake)[50..].iter().map(|(_, q)| off(*q, yaw(0.0))).fold(0.0, f32::max);
        let [none, half, usual, scoped] = [0.0, 0.5, 1.0, SCOPED].map(most);
        assert!((none - 0.05).abs() < 0.002 && half < none && usual < half && scoped < usual && usual < 0.03, "{none} {half} {usual} {scoped}");
        // Turning by 10, 60 and 300 degrees a second.
        for speed in [10.0, 60.0, 300.0] {
            let behind = run(1.0, |t| t * speed).last().unwrap().0;
            assert!((0.05..0.25).contains(&behind), "{speed}: {behind}");
        }
    }

    #[test]
    fn another_weapon_or_a_pause_starts_anew() {
        let t = Instant::now();
        let at = |ms: u64| t + Duration::from_millis(ms);
        let mut kept = None;
        assert!(off(Smooth::step(&mut kept, 1, yaw(0.0), 1.0, at(0)), yaw(0.0)) < 1e-3);
        let near = Smooth::step(&mut kept, 1, yaw(0.2), 1.0, at(10));
        assert!(off(near, yaw(0.2)) > 0.05);
        // The other eye's picture has the weapon at the same place.
        assert_eq!(Smooth::step(&mut kept, 1, yaw(0.21), 1.0, at(10)), near);
        assert!(off(Smooth::step(&mut kept, 2, yaw(0.4), 1.0, at(20)), yaw(0.4)) < 1e-3);
        assert!(off(Smooth::step(&mut kept, 2, yaw(0.8), 1.0, at(400)), yaw(0.8)) < 1e-3);
    }

    #[test]
    fn the_character_turning_under_the_hand_changes_nothing() {
        let matrix = |deg: f32| {
            let (s, c) = deg.to_radians().sin_cos();
            [[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
        };
        let level = [0.0, 0.0, 0.0, 1.0];
        // Turned by the stick: the actor and the camera together. The hand is still where it was.
        let hand = yaw(12.0);
        let a = qmul(to_room(matrix(0.0), matrix(0.0), level).unwrap(), hand);
        let b = qmul(to_room(matrix(75.0), matrix(75.0), level).unwrap(), hand);
        assert!(off(a, b) < 1e-3);
        // The actor alone: the same hand is another one to it.
        let c = qmul(to_room(matrix(30.0), matrix(0.0), level).unwrap(), yaw(-18.0));
        assert!(off(a, c) < 1e-2, "{}", off(a, c));
    }
}
