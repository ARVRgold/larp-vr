//! LarpCity VR: the mirrors of the vehicle the player sits in, kept turned to the player's head.
//! The title turns the one in the middle once, when the player gets in: half way between the eyes
//! and straight back. The ones at the sides it never turns. A head that moves from there finds the
//! roof, the load bed or itself in them. Only what is drawn turns, as with the arms.
use super::*;

/// How much further out than straight back the mirrors at the sides look (radians): less of the
/// vehicle itself, more of the road beside it.
const OUT: f32 = 0.05;
/// The most a mirror at the side is turned (radians).
const MOST: f32 = 0.25;

/// The middle of the player's eyes in the space of the vehicle: where it is, and where the title
/// has it while the head is not moved.
#[derive(Clone, Copy, Debug)]
struct Eyes {
    vehicle: usize,
    now: V,
    was: V,
    when: Instant,
}
static EYES: Mutex<Option<Eyes>> = Mutex::new(None);
/// Its vehicle, or 0: every skeleton of the title is held against it.
static VEHICLE: AtomicUsize = AtomicUsize::new(0);

/// The bones of the mirrors in a skeleton.
#[derive(Clone, Default, Debug, PartialEq)]
struct Mirrors {
    /// The vehicle, its skeleton, the parents of the bones and how many there are.
    of: [usize; 4],
    /// What the one in the middle turns on, its glass, and all that turns with it.
    middle: Option<(usize, usize, Vec<usize>)>,
    sides: Vec<usize>,
}
static FOUND: Mutex<Option<Mirrors>> = Mutex::new(None);

/// The camera of the player in `vehicle` is at `eye`, a row of the title's, moved there by the head by `moved`.
pub(crate) fn look(vehicle: Option<usize>, eye: [f32; 4], moved: V) {
    let mut eyes = EYES.lock().unwrap_or_else(|e| e.into_inner());
    *eyes = vehicle.filter(|_| vr::car_mirrors() != 0).and_then(|vehicle| {
        let body = read::<Matrix>(vehicle.checked_add(0x40)?)?;
        let axes = basis(body)?;
        let inside = |v: V| axes.map(|a| dot(a, v));
        let was = inside(sub(sub(world(eye), moved), world(body[3])));
        let seen = Eyes { vehicle, now: add(was, inside(moved)), was, when: Instant::now() };
        (length(was) < 6.0).then(|| eyes.map_or(seen, |last| settle(last, seen)))
    });
    VEHICLE.store(eyes.map_or(0, |e| e.vehicle), Release);
}

/// Follows the eyes without their trembling. The seat keeps its place in the vehicle, however the
/// vehicle and the camera are a frame apart.
fn settle(last: Eyes, next: Eyes) -> Eyes {
    let passed = next.when.saturating_duration_since(last.when).as_secs_f32();
    if last.vehicle != next.vehicle || passed > 0.5 || length(sub(last.was, next.was)) > 1.5 {
        return next;
    }
    let near = |a: V, b: V, time: f32| add(a, scale(sub(b, a), 1.0 - (-passed / time).exp()));
    let was = near(last.was, next.was, 0.5);
    let moved = near(sub(last.now, last.was), sub(next.now, next.was), 0.1);
    Eyes { now: add(was, moved), was, ..next }
}

fn find(of: [usize; 4], names: &[String], parents: &[i16]) -> Mirrors {
    let named = |name: &str| names.iter().position(|n| n == name);
    let middle = named("mirror_mover").or_else(|| named("mirror")).map(|turns| {
        // A parent comes before its children.
        let mut with = vec![turns];
        for (i, &p) in parents.iter().enumerate().take(names.len()).skip(turns + 1) {
            if usize::try_from(p).is_ok_and(|p| with.contains(&p)) {
                with.push(i);
            }
        }
        (turns, named("mirror").filter(|m| with.contains(m)).unwrap_or(turns), with)
    });
    let inside = |i: usize| middle.as_ref().is_some_and(|m| m.2.contains(&i));
    let sides = (0..names.len()).filter(|&i| {
        let n = &names[i];
        n.starts_with("mirror") && n.contains("glass") && (n.contains("_l") || n.contains("_r")) && !inside(i)
    });
    Mirrors { of, sides: sides.collect(), middle: middle.clone() }
}

/// Where a mirror at `at` has to face for `eye` to see what is `out` to its side of straight back.
fn facing(at: V, eye: V, out: f32) -> Option<V> {
    let (sin, cos) = (out * at[0].signum()).sin_cos();
    unit(sub([sin, -cos, 0.0], unit(sub(at, eye))?))
}

/// The turn of the mirror in the middle, as the title makes it: around the upright, then nodding.
fn middle(at: V, eye: V) -> Option<Q> {
    if eye[1] > at[1] - 0.08 {
        return None;
    }
    let n = facing(at, eye, 0.0)?;
    let ((sy, cy), (sp, cp)) = ((0.5 * n[0].atan2(-n[1])).sin_cos(), (-0.5 * n[2].clamp(-1.0, 1.0).asin()).sin_cos());
    Some(qmul([0.0, 0.0, sy, cy], [sp, 0.0, 0.0, cp]))
}

/// The turn of a mirror at the side at `at` that is right for an eye at `was`, for one at `now`.
fn side(at: V, was: V, now: V) -> Option<Q> {
    let q = qbetween(facing(at, was, 0.0)?, facing(at, now, OUT)?)?;
    let angle = 2.0 * q[3].clamp(-1.0, 1.0).acos();
    Some(if angle > MOST { qblend([0.0, 0.0, 0.0, 1.0], q, MOST / angle) } else { q })
}

/// What changes in the poses of the vehicle: the place in `poses` and the new pose.
fn plan(mirrors: &Mirrors, eyes: &Eyes, poses: &[Bone], place: impl Fn(usize) -> Option<usize>) -> Vec<(usize, Bone)> {
    let mut out = Vec::new();
    let mut turned = |bone: usize, about: V, turn: Q| {
        if let Some((i, &pose)) = place(bone).and_then(|i| Some((i, poses.get(i)?))) {
            let mut next = pose;
            next[..4].copy_from_slice(&qnorm(qmul(turn, orientation(pose))));
            next[4..7].copy_from_slice(&add(about, qrot(turn, sub(position(pose), about))));
            if next.iter().take(7).all(|v| v.is_finite()) {
                out.push((i, next));
            }
        }
    };
    let pose = |bone: usize| place(bone).and_then(|i| poses.get(i)).copied();
    if let Some((turns, glass, with)) = &mirrors.middle
        && let Some((base, glass)) = pose(*turns).zip(pose(*glass))
        && let Some(q) = middle(position(glass), eyes.now)
    {
        let turn = qnorm(qmul(q, conj(orientation(base))));
        for &bone in with {
            turned(bone, position(base), turn);
        }
    }
    for &glass in &mirrors.sides {
        if let Some(at) = pose(glass).map(position)
            && let Some(turn) = side(at, eyes.was, eyes.now)
        {
            turned(glass, at, turn);
        }
    }
    out
}

/// Turns the mirrors for the palette that is built from skeleton `s`, if that is the player's vehicle.
///
/// # Safety
/// As [`super::before`].
pub(super) unsafe fn before(s: usize) -> Option<Restore> {
    let vehicle = VEHICLE.load(Acquire);
    // SAFETY: the title's skeleton, alive for this callback.
    if vehicle == 0 || unsafe { ((s + 8) as *const usize).read_unaligned() } != vehicle + 0x40 {
        return None;
    }
    let eyes = (*EYES.lock().unwrap_or_else(|e| e.into_inner()))?;
    if eyes.vehicle != vehicle || eyes.when.elapsed() > Duration::from_millis(300) {
        return None;
    }
    let (buffer, data) = (read::<usize>(s)?, read::<usize>(s.checked_add(0x18)?)?);
    let count = |at: usize| read::<i32>(s.checked_add(at)?).and_then(|n| usize::try_from(n).ok()).filter(|n| (2..4096).contains(n));
    let (n, m) = (count(0x1d0)?, count(0x1d8)?);
    let first = buffer.checked_add(0x30 + m * 48)?;
    let table = first.checked_add(m * 48)?;
    if buffer % 4 != 0 || !region(first, 48 * m, true) || !region(table, 2 * n, false) {
        return None;
    }
    let mirrors = {
        let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
        let parents = read::<usize>(data.checked_add(0x40)?)?;
        let of = [vehicle, data, parents, n];
        if found.as_ref().is_none_or(|f| f.of != of) {
            if parents % 2 != 0 || !region(parents, 2 * n, false) {
                return None;
            }
            // SAFETY: the title's own array, alive for this callback, its place and size checked.
            let parents = unsafe { std::slice::from_raw_parts(parents as *const i16, n) };
            let mirrors = find(of, &gunplay::read_skeleton(data, parents)?.0, parents);
            vr::log_msg(&format!(
                "vr: mirrors of the vehicle: middle={:?} sides={:?} eyes={:.2?}",
                mirrors.middle.as_ref().map(|m| (m.0, m.1, m.2.len())), mirrors.sides, eyes.now
            ));
            *found = Some(mirrors);
        }
        found.clone()?
    };
    if mirrors.middle.is_none() && mirrors.sides.is_empty() {
        return None;
    }
    let guard = BUSY[(buffer >> 6) % BUSY.len()].try_lock().ok()?;
    let changes = {
        // SAFETY: the title owns these arrays throughout the callback; counts and ranges are checked.
        let (poses, table) = unsafe {
            (std::slice::from_raw_parts(first as *const Bone, m), std::slice::from_raw_parts(table as *const i16, n))
        };
        plan(&mirrors, &eyes, poses, |bone| usize::try_from(*table.get(bone)?).ok())
    };
    let mut saved = Restore { entries: Vec::with_capacity(changes.len()), _guard: guard };
    for (i, next) in changes {
        let at = (first + i * 48) as *mut Bone;
        // SAFETY: a checked place in the title's poses, put back when the palette is built.
        unsafe {
            saved.entries.push((at, at.read_unaligned()));
            at.write_unaligned(next);
        }
    }
    Some(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(q: Q, at: V) -> Bone {
        [q[0], q[1], q[2], q[3], at[0], at[1], at[2], 0.0, 1.0, 1.0, 1.0, 0.0]
    }
    fn seen(at: V, eye: V, normal: V) -> V {
        let d = unit(sub(at, eye)).unwrap();
        sub(d, scale(normal, 2.0 * dot(d, normal)))
    }

    #[test]
    fn the_middle_mirror_turns_as_the_title_turns_it() {
        // Read from the title: the mirror's place, the eyes when it was turned, and its turn.
        let q = middle([-0.001, 0.190, 0.874], [-0.351, -0.1355, 0.770]).unwrap();
        for (have, want) in q.iter().zip([0.058, -0.012, -0.203, 0.977]) {
            assert!((have - want).abs() < 0.003, "{q:?}");
        }
        assert!(middle([0.0, 0.2, 0.9], [0.0, 0.3, 0.8]).is_none());
    }

    #[test]
    fn a_side_mirror_shows_the_same_wherever_the_head_is() {
        let (at, was) = ([-0.91, 0.35, 0.57], [-0.35, -0.14, 0.68]);
        let glass = facing(at, was, 0.0).unwrap();
        for now in [was, [-0.25, -0.14, 0.68], [-0.35, -0.24, 0.60], [-0.42, -0.05, 0.78]] {
            let back = seen(at, now, qrot(side(at, was, now).unwrap(), glass));
            assert!(back[1] < -0.99 && back[0] < -0.03 && back[0] > -0.07 && back[2].abs() < 0.01, "{back:?}");
        }
        let far = side(at, was, [0.6, 0.3, 0.2]).unwrap();
        assert!(2.0 * far[3].acos() < MOST + 0.02);
    }

    #[test]
    fn the_glass_hangs_on_what_turns() {
        let names: Vec<String> = ["chassis", "mirror_l", "mirrorglass_l", "mirror_r_glass", "mirror_mover", "mirror", "seat"].map(String::from).into();
        let mirrors = find([7; 4], &names, &[-1, 0, 1, 0, 0, 4, 0]);
        assert_eq!(mirrors, Mirrors { of: [7; 4], middle: Some((4, 5, vec![4, 5])), sides: vec![2, 3] });
        let still = [0.0, 0.0, 0.0, 1.0];
        let mut poses = vec![bone(still, [0.0; 3]); 7];
        poses[2] = bone(still, [-0.9, 0.35, 0.57]);
        poses[3] = bone(still, [0.9, 0.35, 0.57]);
        poses[4] = bone(still, [0.0, 0.2, 0.9]);
        poses[5] = bone(still, [0.0, 0.18, 0.88]);
        let eyes = Eyes { vehicle: 1, now: [-0.35, -0.14, 0.7], was: [-0.35, -0.14, 0.7], when: Instant::now() };
        let changes = plan(&mirrors, &eyes, &poses, Some);
        assert_eq!(changes.iter().map(|c| c.0).collect::<Vec<_>>(), [4, 5, 2, 3]);
        assert!(length(sub(position(changes[0].1), position(poses[4]))) < 1e-6);
        assert!(length(sub(position(changes[1].1), position(poses[4]))) < 0.03);
        assert!(plan(&mirrors, &eyes, &poses, |_| None).is_empty());
    }

    #[test]
    fn the_eyes_are_followed_but_not_their_trembling() {
        let t = Instant::now();
        let at = |ms: u64, was: V, now: V| Eyes { vehicle: 1, now, was, when: t + Duration::from_millis(ms) };
        let first = at(0, [0.0; 3], [0.0; 3]);
        let shaken = settle(first, at(20, [0.0, 0.6, 0.0], [0.0, 0.6, 0.0]));
        assert!(shaken.now[1] < 0.03);
        let mut eyes = first;
        for i in 1..40 {
            eyes = settle(eyes, at(20 * i, [0.0; 3], [0.1, 0.0, 0.0]));
        }
        assert!((eyes.now[0] - 0.1).abs() < 0.002);
        assert!(settle(first, at(900, [0.0; 3], [0.1, 0.0, 0.0])).now[0] == 0.1);
    }
}
