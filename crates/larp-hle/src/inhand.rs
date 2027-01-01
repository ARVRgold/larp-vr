//! Somebody limp in a hand as they are drawn (LarpCity VR, ini `body_in_hand`). The title's physics
//! take them to the palm a moment late, a few centimetres behind it in every picture, and now and
//! then past it. Here only what is drawn moves: the place the hand took is at the palm, and the rest
//! of them comes along less and less, the further from it.
use super::*;

/// This near the hand they move with it as they are, and this far away not at all (m).
const WITH: f32 = 0.12;
const PAST: f32 = 0.95;
/// The most they are moved (m): who is stuck somewhere stays there.
const MOST: f32 = 0.30;
/// How long it takes to begin and to end (s).
const EASES: f32 = 0.30;

#[derive(Clone, Copy, Debug)]
struct Pin {
    /// Where the title keeps their matrix.
    rows: usize,
    /// The bone the hand took, and where on it, in its own axes.
    bone: usize,
    on: V,
    since: Instant,
    /// When it was last said that the hand has them.
    held: Instant,
    /// When the hand let go, and how far they were moved then.
    ended: Option<Instant>,
    last: V,
}
static PINS: Mutex<[Option<Pin>; 2]> = Mutex::new([None; 2]);
/// Their matrices, or 0: every skeleton of the title is held against these.
static THEIRS: [AtomicUsize; 2] = [const { AtomicUsize::new(0) }; 2];

/// That hand took `entity` by this bone.
pub(super) fn took(k: usize, entity: usize, bone: usize, on: V, now: Instant) {
    let rows = entity + 0x40;
    PINS.lock().unwrap_or_else(|e| e.into_inner())[k] = Some(Pin { rows, bone, on, since: now, held: now, ended: None, last: [0.0; 3] });
    THEIRS[k].store(rows, Release);
}

/// Whether that hand still has them, said again with every tick.
pub(super) fn holds(k: usize, on: bool, now: Instant) {
    if THEIRS[k].load(Acquire) != 0
        && let Some(pin) = &mut PINS.lock().unwrap_or_else(|e| e.into_inner())[k]
    {
        if on {
            pin.held = now;
        } else {
            pin.ended.get_or_insert(now);
        }
    }
}

/// How much of the way goes for what is this far from the hand.
fn share(far: f32) -> f32 {
    let t = ((PAST - far) / (PAST - WITH)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where `p` is drawn. Each pull: where a hand has them, and how far that moves.
fn moved(p: V, pulls: &[(V, V)]) -> V {
    let (sum, all) = pulls.iter().fold(([0.0; 3], 0.0f32), |(sum, all), &(at, way)| {
        let much = share(length(sub(p, at)));
        (add(sum, scale(way, much)), all + much)
    });
    add(p, scale(sum, 1.0 / all.max(1.0)))
}

/// How far a pin moves them now, given the way from it to the palm.
fn way(pin: &mut Pin, to_palm: Option<V>, now: Instant) -> Option<V> {
    if now.saturating_duration_since(pin.held) > Duration::from_millis(300) {
        pin.ended.get_or_insert(now);
    }
    let gone = |since: Instant| now.saturating_duration_since(since).as_secs_f32() / EASES;
    if let Some(ended) = pin.ended {
        let left = 1.0 - gone(ended);
        return (left > 0.0).then(|| scale(pin.last, left));
    }
    if let Some(w) = to_palm.filter(|w| w.iter().all(|v| v.is_finite())) {
        let far = length(w);
        pin.last = scale(w, gone(pin.since).min(1.0) * if far > MOST { MOST / far } else { 1.0 });
    }
    Some(pin.last)
}

/// Moves somebody for the palette that is built from skeleton `s`, if a hand has them.
///
/// # Safety
/// As [`super::before`].
pub(super) unsafe fn before(s: usize) -> Option<Restore> {
    let theirs = THEIRS.each_ref().map(|t| t.load(Acquire));
    if theirs == [0; 2] {
        return None;
    }
    // SAFETY: the title's skeleton, alive for this callback.
    let body = unsafe { ((s + 8) as *const usize).read_unaligned() };
    if body == 0 || !theirs.contains(&body) || vr::body_in_hand() == 0 {
        return None;
    }
    let rows = read::<Matrix>(body)?;
    let axes = basis(rows)?;
    let frame = (*ACTOR.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.when.elapsed() < Duration::from_millis(300));
    // SAFETY: the same callback.
    let lease = unsafe { lease(s) }?;
    let now = Instant::now();
    let mut pulls = Vec::with_capacity(2);
    for (k, slot) in PINS.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().enumerate() {
        let Some(pin) = slot.as_mut().filter(|p| p.rows == body) else { continue };
        let Some(bone) = lease.bone(pin.bone) else { continue };
        let at = add(position(bone), qrot(qnorm(orientation(bone)), pin.on));
        let palm = frame.as_ref().and_then(|f| grab::palm_of(f, k)).map(|p| axes.map(|a| dot(a, sub(p, world(rows[3])))));
        let to_palm = palm.map(|p| sub(p, at));
        #[cfg(feature = "lab")]
        if pin.ended.is_none() {
            lab::average(["drawn left", "drawn right"][k], to_palm.map_or(0.0, length));
        }
        match way(pin, to_palm, now) {
            Some(way) => pulls.push((at, way)),
            None => {
                *slot = None;
                THEIRS[k].store(0, Release);
            }
        }
    }
    if pulls.is_empty() {
        return None;
    }
    let to = |mut b: Bone| {
        let at = moved(position(b), &pulls);
        b[4..7].copy_from_slice(&at);
        b
    };
    let changes = (0..lease.all).filter_map(|i| Some((i, to(lease.pose(i)?)))).collect();
    Some(lease.write(changes))
}

/// The poses a palette is built from, which nobody else changes meanwhile.
pub(super) struct Lease {
    first: usize,
    all: usize,
    table: usize,
    bones: usize,
    guard: std::sync::MutexGuard<'static, ()>,
}

/// Those of skeleton `s`.
///
/// # Safety
/// As [`super::before`]. Gone before that callback is over.
pub(super) unsafe fn lease(s: usize) -> Option<Lease> {
    let buffer = read::<usize>(s)?;
    let count = |at: usize| read::<i32>(s.checked_add(at)?).and_then(|n| usize::try_from(n).ok()).filter(|n| (2..4096).contains(n));
    let (bones, all) = (count(0x1d0)?, count(0x1d8)?);
    let first = buffer.checked_add(0x30 + all * 48)?;
    let table = first.checked_add(all * 48)?;
    if buffer % 4 != 0 || !region(first, 48 * all, true) || !region(table, 2 * bones, false) {
        return None;
    }
    // Without it this one picture would show the title's own: another palette is done in no time.
    let slot = &BUSY[(buffer >> 6) % BUSY.len()];
    let began = Instant::now();
    let guard = loop {
        match slot.try_lock() {
            Ok(guard) => break guard,
            Err(_) if began.elapsed() > Duration::from_millis(1) => return None,
            Err(_) => std::hint::spin_loop(),
        }
    };
    Some(Lease { first, all, table, bones, guard })
}

impl Lease {
    pub(super) fn pose(&self, i: usize) -> Option<Bone> {
        // SAFETY: the title owns this array throughout the callback; its range was checked.
        (i < self.all).then(|| unsafe { ((self.first + i * 48) as *const Bone).read_unaligned() }).filter(|b| valid(*b))
    }
    /// The pose of that bone.
    fn bone(&self, bone: usize) -> Option<Bone> {
        // SAFETY: as above.
        let i = (bone < self.bones).then(|| unsafe { ((self.table + 2 * bone) as *const i16).read_unaligned() })?;
        self.pose(usize::try_from(i).ok()?)
    }
    /// Other ones until the palette is built.
    pub(super) fn write(self, changes: Vec<(usize, Bone)>) -> Restore {
        let mut saved = Restore { entries: Vec::with_capacity(changes.len()), shines: Vec::new(), _guard: self.guard };
        for (i, next) in changes.into_iter().filter(|c| c.0 < self.all) {
            let ptr = (self.first + i * 48) as *mut Bone;
            // SAFETY: inside the range that was checked, and written by nobody else while it is leased.
            unsafe {
                saved.entries.push((ptr, ptr.read_unaligned()));
                ptr.write_unaligned(next);
            }
        }
        saved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_hand_has_is_at_the_palm_and_the_feet_stay() {
        let pulls = [([0.0, 0.0, 1.0], [0.1, 0.0, 0.05])];
        assert!(length(sub(moved([0.0, 0.05, 1.05], &pulls), [0.1, 0.05, 1.1])) < 1e-6);
        assert_eq!(moved([0.0, 0.0, 0.0], &pulls), [0.0; 3]);
        // No joint is pulled apart by much on the way there.
        let along = |z: f32| moved([0.0, 0.0, z], &pulls)[0];
        for i in 0..20 {
            let z = i as f32 * 0.05;
            assert!((along(z + 0.05) - along(z)).abs() < 0.011, "{z}");
        }
    }

    #[test]
    fn two_hands_each_have_their_place() {
        let pulls = [([0.0, 0.0, 1.4], [0.1, 0.0, 0.0]), ([0.0, 0.0, 0.2], [-0.1, 0.0, 0.0])];
        assert!((moved([0.0, 0.0, 1.4], &pulls)[0] - 0.1).abs() < 1e-6 && (moved([0.0, 0.0, 0.2], &pulls)[0] + 0.1).abs() < 1e-6);
        let close = [([0.0; 3], [0.1, 0.0, 0.0]), ([0.0, 0.0, 0.05], [0.1, 0.0, 0.0])];
        assert!((moved([0.0; 3], &close)[0] - 0.1).abs() < 1e-6, "not twice as far");
    }

    #[test]
    fn it_begins_and_ends_softly_and_has_a_limit() {
        let t = Instant::now();
        let after = |s: f32| t + Duration::from_secs_f32(s);
        let mut pin = Pin { rows: 1, bone: 0, on: [0.0; 3], since: t, held: after(1.0), ended: None, last: [0.0; 3] };
        assert!(length(way(&mut pin, Some([0.2, 0.0, 0.0]), t).unwrap()) < 1e-6);
        assert!((way(&mut pin, Some([0.2, 0.0, 0.0]), after(1.0)).unwrap()[0] - 0.2).abs() < 1e-6);
        assert!((length(way(&mut pin, Some([0.0, 2.0, 0.0]), after(1.0)).unwrap()) - MOST).abs() < 1e-5);
        // A hand out of sight for a moment.
        assert!((length(way(&mut pin, None, after(1.1)).unwrap()) - MOST).abs() < 1e-5);
        pin.ended = Some(after(2.0));
        assert!((length(way(&mut pin, None, after(2.15)).unwrap()) - MOST / 2.0).abs() < 1e-3);
        assert!(way(&mut pin, None, after(2.4)).is_none());
    }
}
