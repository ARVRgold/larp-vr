//! LarpCity VR: the mirrors of the vehicle the player sits in, kept turned to the player's head.
//! The title turns the one in the middle once, when the player gets in: half way between the eyes
//! and straight back. The ones at the sides it never turns: their glasses stand nearly upright and
//! show the ground. A head that moves finds the roof, the load bed or itself in the mirrors. Only
//! what is drawn turns, as with the arms. A glass at the side fills its housing and would sink into
//! it, so it comes out a little. (Leaning only its normal works until the vehicle has moved: from
//! then on the title takes the normal from the surface.) The tracers of reflections
//! (`NATIVE_MIRROR` in larp-gpu) are told here where the mirrors are, and note how the glasses at
//! the sides stand, which only the glass itself says: its bone is not turned.
use super::*;

/// How much further out than straight back the mirrors at the sides look (radians), flat and
/// curved: the vehicle itself then fills about a quarter of them. The tracers curve the picture
/// around the same (`NATIVE_MIRROR`).
const OUT: [f32; 2] = [0.04, 0.09];
/// The most a mirror at the side is turned (radians).
const MOST: f32 = 0.35;
/// From the middle of a glass at the side to the edge that turns into its housing (m).
const REACH: f32 = 0.06;
/// So much smaller it stays inside the rim when it is turned.
const SMALLER: f32 = 0.95;
/// The middle of the glass in the middle, below its bone (m).
const BELOW: f32 = 0.022;
/// So many pictures in a row have to agree on how a glass stands, within this much (radians).
const AGREE: (usize, f32) = (8, 0.01);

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
/// Where the glasses of a vehicle are in its own space: in the middle, left and right.
type Places = [Option<V>; 3];
/// How the left and the right glass of a vehicle stand, in the space of their bones, as far as it
/// is known, and what the pictures said so far.
#[derive(Default)]
struct Glasses {
    of: [usize; 4],
    normals: [Option<V>; 2],
    seen: [Vec<V>; 2],
}
static GLASSES: Mutex<Option<Glasses>> = Mutex::new(None);
static PLACES: Mutex<(usize, Places)> = Mutex::new((0, [None; 3]));

/// The camera of the player in `vehicle` is at `eye`, a row of the title's, moved there by the head by `moved`.
pub(crate) fn look(vehicle: Option<usize>, eye: [f32; 4], moved: V) {
    let mut eyes = EYES.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = None;
    *eyes = vehicle.filter(|_| vr::car_mirrors() != 0).and_then(|vehicle| {
        let body = read::<Matrix>(vehicle.checked_add(0x40)?)?;
        let axes = basis(body)?;
        let inside = |v: V| axes.map(|a| dot(a, v));
        let was = inside(sub(sub(world(eye), moved), world(body[3])));
        let next = Eyes { vehicle, now: add(was, inside(moved)), was, when: Instant::now() };
        #[cfg(feature = "lab")]
        {
            static SAID: AtomicUsize = AtomicUsize::new(0);
            if SAID.fetch_add(1, Relaxed) % 20 == 0 {
                vr::log_msg(&format!("vr: lab seat: {was:.3?}"));
            }
        }
        let next = (length(was) < 6.0).then(|| eyes.map_or(next, |last| settle(last, next)))?;
        // From where the head really is now: the picture must not trail behind it.
        let head = add(next.was, inside(moved));
        let (of, places) = *PLACES.lock().unwrap_or_else(|e| e.into_inner());
        let places = if of == vehicle { places } else { [None; 3] };
        seen = Some((scale(axes[1], -1.0), places.map(|at| at.map(|at| outside(axes, sub(at, head))))));
        Some(next)
    });
    vr::set_mirrors(seen);
    VEHICLE.store(eyes.map_or(0, |e| e.vehicle), Release);
}

/// `v` of the vehicle in the world's directions.
fn outside(axes: [V; 3], v: V) -> V {
    std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * v[k]).sum())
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

/// A glass at the side that is to look elsewhere than it stands, all in the vehicle's space.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shine {
    bone: usize,
    at: V,
    turn: Q,
    /// How far it comes out of its housing.
    lift: V,
}
impl Shine {
    /// For the glass `bone` at `at` that stands as `normal` says.
    fn new(bone: usize, at: V, eye: V, normal: V) -> Option<Shine> {
        let q = qbetween(normal, facing(at, eye, OUT[usize::from(vr::car_mirrors() == 2)])?)?;
        let angle = 2.0 * q[3].clamp(-1.0, 1.0).acos();
        let turn = if angle > MOST { qblend([0.0, 0.0, 0.0, 1.0], q, MOST / angle) } else { q };
        // Turned about its middle one edge would sink into the plate behind it by this much.
        let lift = scale(normal, REACH * length(cross(normal, qrot(turn, normal))));
        Some(Shine { bone, at, turn, lift })
    }

    /// Turns the glass's finished matrix (three rows). `rest` is the bone's place before the
    /// matrix; a piece made around its own bone has that at nothing.
    fn turn(&self, rows: &mut [[f32; 4]; 3], rest: V) -> bool {
        let here = |p: V| -> V { std::array::from_fn(|i| dot([rows[i][0], rows[i][1], rows[i][2]], p) + rows[i][3]) };
        if ![rest, [0.0; 3]].iter().any(|&p| length(sub(here(p), self.at)) < 0.002) {
            return false;
        }
        let columns: [V; 4] = std::array::from_fn(|k| {
            let v = [rows[0][k], rows[1][k], rows[2][k]];
            let v = if k == 3 { sub(v, self.at) } else { v };
            let v = scale(qrot(self.turn, v), SMALLER);
            if k == 3 { add(v, add(self.at, self.lift)) } else { v }
        });
        for (i, row) in rows.iter_mut().enumerate() {
            *row = std::array::from_fn(|k| columns[k][i]);
        }
        true
    }
}

/// Turns the glasses in the palette the title has just built for skeleton `s`: `all` matrices from
/// `first` on, `remap` and `count` say which bones are in it, after an empty one with `lead`.
///
/// # Safety
/// Right after the title's own builder, with its own arguments.
pub(super) unsafe fn after(shines: &[Shine], s: usize, (first, all): (usize, usize), remap: usize, count: usize, lead: bool) {
    let Some(rests) = read::<usize>(s + 0x18).and_then(|data| read::<usize>(data.checked_add(0x30)?)) else { return };
    let lead = usize::from(lead);
    if first % 16 != 0 || !(1..4096).contains(&all) || (remap != 0 && (remap % 2 != 0 || !region(remap, 2 * count, false))) {
        return;
    }
    // Which of the matrices are of `bone`: a list can name it for several pieces.
    let places = |bone: usize| -> Vec<usize> {
        if remap == 0 {
            return vec![bone];
        }
        // SAFETY: the title's own list, checked above.
        let list = unsafe { std::slice::from_raw_parts(remap as *const u16, count) };
        list.iter().enumerate().filter(|&(_, &b)| usize::from(b) == bone).map(|(i, _)| i).collect()
    };
    for (shine, i) in shines.iter().flat_map(|shine| places(shine.bone).into_iter().map(move |i| (shine, i + lead))) {
        if i >= all {
            continue;
        }
        let Some(rest) = read::<[f32; 16]>(rests + 64 * shine.bone).map(|m| rest_place(&m)) else { continue };
        let at = (first + 48 * i) as *mut [[f32; 4]; 3];
        // SAFETY: the title has just written this matrix, on this thread, and hands it on only later.
        unsafe {
            let mut rows = at.read();
            let done = shine.turn(&mut rows, rest);
            if done {
                at.write(rows);
            }
            #[cfg(feature = "lab")]
            {
                static SAID: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];
                if SAID[usize::from(done)].fetch_add(1, Relaxed) % 300 == 0 {
                    vr::log_msg(&format!("vr: lab turn {done} s={s:x} first={first:x} remap={} {count} {i} {rest:.3?} {shine:.3?} {rows:.3?}", remap != 0));
                }
            }
        }
    }
}

/// `normal` of the world in the space of a vehicle that has `back` behind it and `up` above it.
fn stands(normal: V, back: V, up: V) -> Option<V> {
    let ahead = scale(back, -1.0);
    let right = unit(cross(ahead, up))?;
    unit([dot(right, normal), dot(ahead, normal), dot(cross(right, ahead), normal)])
}

/// Takes `next` to what the pictures said and gives what they agree on.
fn agreed(seen: &mut Vec<V>, next: V) -> Option<V> {
    if seen.first().is_some_and(|&first| length(sub(first, next)) > AGREE.1) {
        seen.clear();
    }
    seen.push(next);
    (seen.len() >= AGREE.0).then(|| unit(seen.iter().fold([0.0; 3], |a, &b| add(a, b)))).flatten()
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

/// What changes in the poses of the vehicle: the place in `poses` and the new pose.
fn plan(mirrors: &Mirrors, eyes: &Eyes, poses: &[Bone], place: impl Fn(usize) -> Option<usize> + Copy) -> Vec<(usize, Bone)> {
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
    #[cfg(feature = "lab")]
    {
        static SAID: AtomicUsize = AtomicUsize::new(0);
        if SAID.fetch_add(1, Relaxed) % 400 == 0 {
            let told = |b: usize| pose(b).map(|p| (position(p), orientation(p)));
            vr::log_msg(&format!(
                "vr: lab mirrors: eyes={:.3?} was={:.3?} middle={:.3?} sides={:.3?}",
                eyes.now, eyes.was, mirrors.middle.as_ref().map(|m| (told(m.0), told(m.1))),
                mirrors.sides.iter().map(|&s| told(s)).collect::<Vec<_>>()
            ));
        }
    }
    if let Some((turns, glass, with)) = &mirrors.middle
        && let Some((base, glass)) = pose(*turns).zip(pose(*glass))
        && let Some(q) = middle(sub(position(glass), [0.0, 0.0, BELOW]), eyes.now)
    {
        let turn = qnorm(qmul(q, conj(orientation(base))));
        for &bone in with {
            turned(bone, position(base), turn);
        }
    }
    out
}

/// The bones of the left and the right glass, and their poses.
fn glasses(mirrors: &Mirrors, poses: &[Bone], place: impl Fn(usize) -> Option<usize>) -> [Option<(usize, Bone)>; 2] {
    [false, true].map(|right| {
        let mut all = mirrors.sides.iter().filter_map(|&b| Some((b, *poses.get(place(b)?)?)));
        all.find(|(_, p)| p.iter().take(7).all(|v| v.is_finite()) && (p[4] > 0.0) == right)
    })
}

/// How the glasses at the sides stand, with what the tracers noted of them since the last call.
fn learn(mirrors: &Mirrors, sides: [Option<(usize, Bone)>; 2], up: V) -> [Option<V>; 2] {
    let mut all = GLASSES.lock().unwrap_or_else(|e| e.into_inner());
    let known = all.take().filter(|g| g.of == mirrors.of).unwrap_or_else(|| Glasses { of: mirrors.of, ..Default::default() });
    let known = all.insert(known);
    if known.normals.iter().zip(&sides).all(|(n, side)| n.is_some() || side.is_none()) {
        return known.normals;
    }
    for (i, (noted, side)) in vr::mirror_normals().into_iter().zip(sides).enumerate() {
        if known.normals[i].is_none()
            && let Some(((normal, back), (_, p))) = noted.zip(side)
            && let Some(normal) = stands(normal, back, up)
        {
            known.normals[i] = agreed(&mut known.seen[i], qrot(conj(orientation(p)), normal));
            if let Some(n) = known.normals[i] {
                vr::log_msg(&format!("vr: mirror {} stands {n:.3?}", ["left", "right"][i]));
            }
        }
    }
    known.normals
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
    let (changes, shines) = {
        // SAFETY: the title owns these arrays throughout the callback; counts and ranges are checked.
        let (poses, table) = unsafe {
            (std::slice::from_raw_parts(first as *const Bone, m), std::slice::from_raw_parts(table as *const i16, n))
        };
        let place = |bone: usize| usize::try_from(*table.get(bone)?).ok();
        let sides = glasses(&mirrors, poses, place);
        let middle = mirrors.middle.as_ref().and_then(|m| poses.get(place(m.1)?)).map(|&p| sub(position(p), [0.0, 0.0, BELOW]));
        let places = [middle, sides[0].map(|g| position(g.1)), sides[1].map(|g| position(g.1))];
        *PLACES.lock().unwrap_or_else(|e| e.into_inner()) = (vehicle, places);
        let up = read::<Matrix>(vehicle + 0x40).and_then(basis).map_or([0.0, 0.0, 1.0], |a| a[2]);
        let shines = sides.into_iter().zip(learn(&mirrors, sides, up)).filter_map(|(glass, normal)| {
            let (bone, p) = glass?;
            Shine::new(bone, position(p), eyes.now, qrot(orientation(p), normal?))
        });
        (plan(&mirrors, &eyes, poses, place), shines.collect())
    };
    let mut saved = Restore { entries: Vec::with_capacity(changes.len()), shines, _guard: guard };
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
        assert_eq!(changes.iter().map(|c| c.0).collect::<Vec<_>>(), [4, 5]);
        assert!(length(sub(position(changes[0].1), position(poses[4]))) < 1e-6);
        assert!(length(sub(position(changes[1].1), position(poses[4]))) < 0.03);
        assert!(plan(&mirrors, &eyes, &poses, |_| None).is_empty());
    }

    #[test]
    fn a_glass_comes_out_of_its_housing_and_looks_straight_back() {
        let (at, eye, stands) = ([0.9, 0.35, 0.57], [-0.36, -0.1, 0.75], unit([-0.29, -0.957, 0.0]).unwrap());
        let shine = Shine::new(3, at, eye, stands).unwrap();
        // The vehicle's bones are not turned: the matrix only moves them from their rest place.
        let rest = [0.9, 0.35, 0.5];
        let mut rows = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.07]];
        assert!(shine.turn(&mut rows, rest));
        let put = |v: V, w: f32| -> V { std::array::from_fn(|i| rows[i][0] * v[0] + rows[i][1] * v[1] + rows[i][2] * v[2] + rows[i][3] * w) };
        // No edge sinks more than a few millimetres into the housing, and none comes out of it further than its depth.
        for (right, up) in [(0.0, 0.055), (0.0, -0.055), (0.08, 0.0), (-0.08, 0.0)] {
            let corner = add(rest, add(scale([0.957, -0.29, 0.0], right), [0.0, 0.0, up]));
            let out = dot(sub(put(corner, 1.0), at), stands);
            assert!((-0.005..0.045).contains(&out), "{right} {up}: {out}");
        }
        // It shows straight back, a little outwards.
        let n = unit(put(stands, 0.0)).unwrap();
        let to = unit(sub(at, eye)).unwrap();
        let back = sub(to, scale(n, 2.0 * dot(to, n)));
        let out = OUT[usize::from(vr::car_mirrors() == 2)];
        assert!(back[1] < -0.99 && (back[0] - out).abs() < 0.005 && back[2].abs() < 0.005, "{back:?}");
        // Another bone's matrix is left alone.
        assert!(!shine.turn(&mut rows, [0.0, 0.1, 0.0]));
        // A glass made around its own bone.
        assert!(shine.turn(&mut [[1.0, 0.0, 0.0, 0.9], [0.0, 1.0, 0.0, 0.35], [0.0, 0.0, 1.0, 0.57]], rest));
    }

    #[test]
    fn a_glass_is_learned_from_pictures_that_agree() {
        // A vehicle that goes along the world's x: its left is the world's y.
        let normal = stands([-0.8, 0.6, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
        assert!(length(sub(normal, [-0.6, -0.8, 0.0])) < 1e-6, "{normal:?}");
        let mut seen = Vec::new();
        assert!((1..AGREE.0).all(|_| agreed(&mut seen, normal).is_none()));
        assert!(agreed(&mut seen, [0.0, -1.0, 0.0]).is_none() && seen.len() == 1);
        let mut seen = vec![normal; AGREE.0 - 1];
        assert!(length(sub(agreed(&mut seen, normal).unwrap(), normal)) < 1e-6);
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
