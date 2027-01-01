//! The handles of the parachute's steering lines as they are drawn (LarpCity VR, `hand_chute`). The
//! title's own character holds both, where the player's hands are not. Here a closed hand has its one
//! in the palm, with the line from it up to the canopy, and the other hangs down from there.
use super::*;

/// The canopy by its bones. Nothing else this high hangs this near to somebody (m).
const HANDLES: [&str; 4] = ["handle_l", "handle_r", "handle_l_top", "handle_r_top"];
const HIGH: f32 = 2.5;
const NEAR: f32 = 6.0;
/// How often it is looked for while it opens.
const TRIES: u32 = 40;
/// A handle nobody holds is this far below where its line comes through (m).
const HANGS: f32 = 0.47;
/// From its own point down to the middle of its loop (m).
const LOOP: f32 = 0.02;
/// How long it takes into the hand and out of it (s).
const TAKES: f32 = 0.12;

#[derive(Clone, Copy, Debug)]
struct Canopy {
    /// Where the title keeps its matrix.
    rows: usize,
    /// Its poses of the [`HANDLES`].
    poses: [usize; 4],
}
static CANOPY: Mutex<(Option<Canopy>, u32)> = Mutex::new((None, 0));
/// Its matrix, or 0: every skeleton of the title is held against it.
static ITS: AtomicUsize = AtomicUsize::new(0);
/// Whether each hand has its handle, and since when.
static HELD: Mutex<[Option<(bool, Instant)>; 2]> = Mutex::new([None; 2]);

/// On the title's own thread, a few times a second. `hangs`: the player hangs from it.
pub(super) fn tick(base: usize, player: usize, hangs: bool) {
    let mut canopy = CANOPY.lock().unwrap_or_else(|e| e.into_inner());
    if !hangs {
        ITS.store(0, Release);
        *canopy = (None, 0);
        *HELD.lock().unwrap_or_else(|e| e.into_inner()) = [None; 2];
        return;
    }
    if canopy.0.is_some() || canopy.1 >= TRIES {
        return;
    }
    canopy.1 += 1;
    let found = || {
        let (pool, own) = (grab::Pool::objects(base)?, read::<[f32; 4]>(player + 0x70).map(world)?);
        let mut near = Vec::new();
        pool.near(0..pool.slots, &[own], NEAR, &mut near);
        near.into_iter().find_map(|t| {
            let b = read::<usize>(t.at + 0x20).and_then(model_bounds)?;
            if 2.0 * (b[2] - b[6]) < HIGH {
                return None;
            }
            let poses = gunplay::Bones::of(t.at, &HANDLES)?.entries().try_into().ok()?;
            Some(Canopy { rows: t.at + 0x40, poses })
        })
    };
    canopy.0 = found();
    if let Some(c) = canopy.0 {
        vr::log_msg(&format!("vr: parachute: its handles are bones {:?}, looked {} times", c.poses, canopy.1));
        ITS.store(c.rows, Release);
    }
}

/// Which hands have their handle now.
pub(super) fn holds(held: [bool; 2], now: Instant) {
    if ITS.load(Acquire) != 0 {
        for (slot, held) in HELD.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().zip(held) {
            if slot.map_or(held, |s| s.0 != held) {
                *slot = Some((held, now));
            }
        }
    }
}

/// How much of the way to the palm a handle is.
fn share(held: Option<(bool, Instant)>, now: Instant) -> f32 {
    let Some((held, since)) = held else { return 0.0 };
    let t = (now.saturating_duration_since(since).as_secs_f32() / TAKES).min(1.0);
    if held { t } else { 1.0 - t }
}

/// A hand in the canopy's own axes: the palm, where its thumb points and where the palm faces.
#[derive(Clone, Copy, Debug)]
struct Palm {
    at: V,
    thumb: V,
    faces: V,
}

/// Where a handle is drawn whose line comes through at `top`.
fn handle((turn, top): (Q, V), palm: Option<Palm>, share: f32, hangs: f32, looped: f32) -> (Q, V) {
    let rest = (turn, sub(top, qrot(turn, [0.0, 0.0, hangs])));
    let held = || {
        let p = palm?;
        // The line goes straight up from the fist, and the loop lies along it.
        let up = unit(sub(top, p.at))?;
        let flat = |v: V| sub(v, scale(up, dot(v, up)));
        let along = flat(p.thumb);
        let x = unit(add(scale(along, length(along)), scale(flat(p.faces), 1.0 - length(along))))?;
        Some((qfrom_columns(x, cross(up, x), up), add(p.at, scale(up, looped))))
    };
    let Some((q, at)) = held().filter(|_| share > 0.0) else { return rest };
    let near: f32 = (0..4).map(|i| rest.0[i] * q[i]).sum::<f32>().signum();
    (qnorm(std::array::from_fn(|i| rest.0[i] * (1.0 - share) + q[i] * near * share)), add(scale(rest.1, 1.0 - share), scale(at, share)))
}

/// Puts the handles where they belong for the palette that is built from skeleton `s`, if that is the canopy.
///
/// # Safety
/// As [`super::before`].
pub(super) unsafe fn before(s: usize) -> Option<Restore> {
    let its = ITS.load(Acquire);
    // SAFETY: the title's skeleton, alive for this callback.
    if its == 0 || unsafe { ((s + 8) as *const usize).read_unaligned() } != its {
        return None;
    }
    let canopy = CANOPY.lock().unwrap_or_else(|e| e.into_inner()).0.filter(|c| c.rows == its)?;
    // SAFETY: the same callback.
    let lease = unsafe { inhand::lease(s) }?;
    let rows = read::<Matrix>(its)?;
    let axes = basis(rows)?;
    let inside = |v: V| axes.map(|a| dot(a, v));
    let frame = (*ACTOR.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.when.elapsed() < Duration::from_millis(300));
    let (now, held) = (Instant::now(), *HELD.lock().unwrap_or_else(|e| e.into_inner()));
    #[cfg(feature = "lab")]
    let [hangs, looped] = lab::numbers("LARP_LAB_HANDLE", [HANGS, LOOP]);
    #[cfg(not(feature = "lab"))]
    let [hangs, looped] = [HANGS, LOOP];
    let mut changes = Vec::with_capacity(2);
    for (k, held) in held.into_iter().enumerate() {
        let (own, top) = (lease.pose(canopy.poses[k])?, lease.pose(canopy.poses[k + 2])?);
        let palm = frame.as_ref().and_then(|f| {
            let t = f.targets[k]?;
            let p = grab::Pose::new(f.body, t.wrist, t.rotation)?;
            let faces = if k == 0 { 1.0 } else { -1.0 };
            Some(Palm { at: inside(sub(p.palm(k), world(rows[3]))), thumb: inside(p.out([0.0, 1.0, 0.0])), faces: inside(p.out([0.0, 0.0, faces])) })
        });
        let (q, at) = handle((qnorm(orientation(top)), position(top)), palm, share(held, now), hangs, looped);
        let mut next = own;
        next[..4].copy_from_slice(&q);
        next[4..7].copy_from_slice(&at);
        if valid(next) {
            changes.push((canopy.poses[k], next));
        }
    }
    Some(lease.write(changes))
}

#[cfg(test)]
mod tests {
    use super::*;
    const TOP: (Q, V) = ([0.0, 0.0, 0.0, 1.0], [-0.38, -0.1, 0.63]);

    #[test]
    fn a_handle_hangs_down_until_a_hand_has_it() {
        let palm = Some(Palm { at: [-0.3, -0.4, 0.2], thumb: [0.0, 0.0, 1.0], faces: [1.0, 0.0, 0.0] });
        let (q, at) = handle(TOP, palm, 0.0, HANGS, LOOP);
        assert_eq!((q, at), handle(TOP, None, 1.0, HANGS, LOOP), "no hand to be seen");
        assert!(length(sub(at, [-0.38, -0.1, 0.16])) < 1e-3);
        // Its loop is in the palm then, and the line goes straight up from it.
        let (q, at) = handle(TOP, palm, 1.0, HANGS, LOOP);
        let up = unit(sub(TOP.1, [-0.3, -0.4, 0.2])).unwrap();
        assert!(length(sub(add(at, qrot(q, [0.0, 0.0, -LOOP])), [-0.3, -0.4, 0.2])) < 1e-4);
        assert!(length(sub(qrot(q, [0.0, 0.0, 1.0]), up)) < 1e-4);
    }

    #[test]
    fn the_loop_lies_in_the_fist_however_it_is_held() {
        // Across the line, and a thumb along it: never a jump between the two.
        let mut last: Option<V> = None;
        for d in 0..=90 {
            let (s, c) = (d as f32).to_radians().sin_cos();
            let palm = Palm { at: [-0.38, -0.1, 0.1], thumb: [0.0, s, c], faces: [0.0, c, -s] };
            let x = qrot(handle(TOP, Some(palm), 1.0, HANGS, LOOP).0, [1.0, 0.0, 0.0]);
            assert!(last.is_none_or(|l| length(sub(l, x)) < 0.1), "{d}");
            last = Some(x);
        }
        assert!(last.unwrap()[1] > 0.99, "along the fist");
    }

    #[test]
    fn it_goes_into_the_hand_and_out_again() {
        let t = Instant::now();
        let after = |s: f32| t + Duration::from_secs_f32(s);
        assert_eq!(share(None, t), 0.0);
        assert!((share(Some((true, t)), after(TAKES / 2.0)) - 0.5).abs() < 1e-3);
        assert_eq!(share(Some((true, t)), after(1.0)), 1.0);
        assert_eq!(share(Some((false, t)), after(1.0)), 0.0);
    }
}
