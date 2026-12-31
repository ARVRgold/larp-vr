//! Somebody limp held in a hand (LarpCity VR, `hand_people` 1): the part of the body the hand closed
//! on follows the palm, and the rest hangs from it or drags along the ground.
//!
//! The title's physics move the body. It makes somebody limp who came to rest in its own way
//! ([`GO_LIMP`]; it lets them come to rest again by itself), and one of its script commands pushes a
//! single part ([`PUSH`]; its place and arguments are from VIPER, GPL-3.0-or-later). After each of
//! the title's ticks the part gets the push that takes it to the palm: as much as brings its speed
//! to what the way there asks for, and what the weight has needed so far.
use super::*;

/// Entity, kind, the push (N s), where it acts from the entity's own point (both along the world's
/// axes), the part, and five switches.
const PUSH: (u64, usize) = (0xCCC0_F63B_0EA1_70A2, 0x03C0_5850);
const AT_ONCE: u64 = 1;
/// A person's limp body by their number; and what makes it the one that counts.
const LIMP_OF: ([u8; 8], usize) = ([0x89, 0xc8, 0x25, 0x00, 0x00, 0x3e, 0x00, 0x3d], 0x050F_21C0);
const GO_LIMP: ([u8; 8], usize) = ([0x56, 0x57, 0x48, 0x83, 0xec, 0x78, 0xc5, 0xf8], 0x01C5_4CA0);

/// How fast the way to the palm is made up for (1/s), but no more than this much of it at once, and
/// the most at the start and later (m/s).
///
/// The title moves bodies 18 to 25 times a second in a headset. A hand that wants more than these at
/// that rate makes a whole person bounce: they were chosen on a chain of weights at 18 and 28.
const SOON: f32 = 10.0;
const AT_MOST: f32 = 0.6;
const SLOW: f32 = 1.5;
const FAST: f32 = 7.0;
/// Over this long it gets from one to the other (s).
const EASES: f32 = 0.35;
/// What a part counts for (kg): a lifeless hand moves as if it weighed one. With 4 it jumped 10 cm
/// to and fro with every tick. And of the weight that hangs from it, along its pull and across.
const PART: f32 = 1.0;
const HANGS: f32 = 0.1;
const ACROSS: f32 = 0.05;
/// How soon the weight that hangs from it is learned (N for each m in a second, and for no more
/// than so many m), and the most a hand pulls with (N): enough for a whole person.
const LEARNS: f32 = 500.0;
const LEARNS_OF: f32 = 0.5;
const STRONG: f32 = 1300.0;
/// This far behind the palm (m) for this long, the hand has lost them.
const FAR: f32 = 1.1;
const LOST: Duration = Duration::from_millis(700);
/// A body that is thrown flies with this much of what a small thing would, at most that fast (m/s),
/// and below the last it only falls.
const THROWN: f32 = 0.6;
const MOST: f32 = 6.0;
const SWING: f32 = 1.8;

fn ready(base: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| {
        let ok = grab::there(base, &[PUSH]) && [LIMP_OF, GO_LIMP].iter().all(|(bytes, rva)| read::<[u8; 8]>(base + rva) == Some(*bytes));
        vr::log_msg(&format!("vr: limp: ready={ok}"));
        ok
    })
}

/// Makes sure the body is limp. True: only now; nothing: it cannot be.
fn go_limp(base: usize, entity: usize) -> Option<bool> {
    let id = read::<u32>(entity + 0x9c)?;
    // SAFETY: on the title's own thread, a live person, and the functions were checked.
    let of = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + LIMP_OF.1) }(id);
    let limp = |e: usize| Some(read::<usize>(of.checked_add(0x28)?)? == read::<usize>(e + 0x38)?);
    if of < 65536 || read::<usize>(of + 0x28)? < 65536 {
        return None;
    }
    if limp(entity)? {
        return Some(false);
    }
    // SAFETY: as above; the title calls it with this much time as well.
    let go = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, f32)>(base + GO_LIMP.1) };
    go(of, 0.0);
    limp(entity)?.then_some(true)
}

/// The parts the physics have of somebody, each with its axes and its place in the world.
fn parts(entity: usize) -> Option<(V, Vec<([V; 3], V)>)> {
    let shape = read::<usize>(read::<usize>(read::<usize>(entity + 0x38)?.checked_add(8)?)?.checked_add(0x20)?)?;
    let (kind, count) = (read::<u8>(shape.checked_add(0x10)?)?, read::<u16>(shape + 0x9a)?);
    if kind != 6 || !(1..=64).contains(&count) {
        return None;
    }
    let table = read::<usize>(shape + 0x78)?;
    let rows = read::<Matrix>(entity + 0x40)?;
    let (axes, at) = ([xyz(rows[0]), xyz(rows[1]), xyz(rows[2])], world(rows[3]));
    let out = |v: V| -> V { std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * v[k]).sum()) };
    let parts = (0..usize::from(count)).map(|i| {
        let m = read::<Matrix>(table.checked_add(i * 64)?)?;
        Some(([out(xyz(m[0])), out(xyz(m[1])), out(xyz(m[2]))], add(at, out(xyz(m[3])))))
    });
    Some((at, parts.collect::<Option<Vec<_>>>()?))
}

/// One hand's hold of a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hold {
    since: Instant,
    /// The part, and where on it (along its axes) the hand has it.
    part: usize,
    on: V,
    /// Where that was, and when.
    was: Option<(Instant, V)>,
    /// What the weight takes (N).
    load: V,
    near: Instant,
}

/// The push (N s) for this moment, and the load learned so far. `way`: from the part to the palm;
/// `speed`: the part's; `hand`: the hand's; `held`: for how long (s).
fn push(way: V, speed: V, hand: V, load: V, held: f32, dt: f32) -> (V, V) {
    let cap = |v: V, most: f32| if length(v) > most { scale(v, most / length(v)) } else { v };
    #[cfg(feature = "lab")]
    let [soon, learns, learns_of, part] = lab::numbers("LARP_LAB_LIMP", [SOON, LEARNS, LEARNS_OF, PART]);
    #[cfg(not(feature = "lab"))]
    let [soon, learns, learns_of, part] = [SOON, LEARNS, LEARNS_OF, PART];
    let most = SLOW + (FAST - SLOW) * (held / EASES).min(1.0);
    let wants = cap(add(scale(way, soon.min(AT_MOST / dt)), hand), most);
    let load = cap(add(load, scale(cap(way, learns_of), learns * dt)), STRONG);
    let kg = length(load) / 9.81;
    let more = sub(wants, speed);
    let along = unit(load).map_or([0.0; 3], |u| scale(u, dot(more, u)));
    let force = add(scale(along, part + HANGS * kg), scale(sub(more, along), part + ACROSS * kg));
    (scale(cap(add(load, scale(force, 1.0 / dt)), STRONG), dt), load)
}

impl Hold {
    /// Takes hold of the part nearest to `at`, a point on the body.
    pub(super) fn new(base: usize, entity: usize, at: V, now: Instant) -> Option<Self> {
        if !ready(base) {
            return None;
        }
        go_limp(base, entity)?;
        let (_, parts) = parts(entity)?;
        let far = |p: V| length(sub(p, at));
        let (part, (axes, place)) = parts.iter().enumerate().min_by(|a, b| far(a.1.1).total_cmp(&far(b.1.1)))?;
        let off = sub(at, *place);
        let off = scale(off, (0.12 / length(off).max(0.001)).min(1.0));
        vr::log_msg(&format!("vr: limp: part {part} of {}, {:.2} m from there", parts.len(), far(*place)));
        Some(Self { since: now, part, on: axes.map(|a| dot(a, off)), was: None, load: [0.0; 3], near: now })
    }

    /// After the title's tick. Gives how far behind the palm it is, or why it is lost.
    pub(super) fn step(&mut self, base: usize, entity: usize, palm: V, hand: V, now: Instant) -> Result<f32, &'static str> {
        // The title may have them get up from the ground or lie down in its own way for a moment.
        let Some(only_now) = go_limp(base, entity) else {
            self.was = None;
            return if now.saturating_duration_since(self.near) > LOST { Err("not limp") } else { Ok(FAR) };
        };
        if only_now {
            self.was = None;
        }
        let (own, parts) = parts(entity).ok_or("no parts")?;
        let (axes, place) = *parts.get(self.part).ok_or("other parts")?;
        let at = add(place, std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * self.on[k]).sum()));
        let way = sub(palm, at);
        let Some((when, was)) = self.was.replace((now, at)) else { return Ok(length(way)) };
        let dt = now.saturating_duration_since(when).as_secs_f32();
        if dt < 0.002 {
            self.was = Some((when, was));
            return Ok(length(way));
        }
        let dt = dt.min(0.05);
        let (give, load) = push(way, scale(sub(at, was), 1.0 / dt), hand, self.load, now.saturating_duration_since(self.since).as_secs_f32(), dt);
        self.load = load;
        let far = length(way);
        if far < FAR {
            self.near = now;
        }
        if !far.is_finite() || now.saturating_duration_since(self.near) > LOST {
            return Err("too far away");
        }
        let args = grab::Args::default().entity(grab::handle(base, entity)).slot(AT_ONCE).vector(give).vector(sub(at, own));
        let args = args.slot(self.part as u64).yes(false).yes(false).yes(false).yes(false).yes(false);
        // SAFETY: the command's own arguments, on the title's thread with a live person.
        unsafe { grab::run(base, PUSH, args, 0) };
        Ok(far)
    }
}

/// A push (N s) for somebody at a place on them. What they do about it is the title's: they find
/// their feet again, or fall.
pub(super) fn shove(base: usize, entity: usize, at: V, give: V) -> bool {
    if !ready(base) || go_limp(base, entity).is_none() {
        return false;
    }
    let Some((own, parts)) = parts(entity) else { return false };
    let far = |p: V| length(sub(p, at));
    let Some((part, _)) = parts.iter().enumerate().min_by(|a, b| far(a.1.1).total_cmp(&far(b.1.1))) else { return false };
    let args = grab::Args::default().entity(grab::handle(base, entity)).slot(AT_ONCE).vector(give).vector(sub(at, own));
    let args = args.slot(part as u64).yes(false).yes(false).yes(false).yes(false).yes(false);
    // SAFETY: the command's own arguments, on the title's thread with a live person.
    unsafe { grab::run(base, PUSH, args, 0) };
    true
}

/// How somebody let go of flies on.
pub(super) fn thrown(hand: V) -> Option<V> {
    let s = length(hand);
    (s.is_finite() && s >= SWING).then(|| scale(hand, (s * THROWN).min(MOST) / s))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A weight that lies on the ground, on the push alone: it comes to the palm, stays there and
    /// does not swing.
    fn hangs(kg: f32, dt: f32) -> (f32, f32) {
        let (mut at, mut v, mut load) = (0.0f32, 0.0f32, [0.0; 3]);
        let (mut worst, mut last) = (0.0f32, 0.0f32);
        for i in 0..(9.0 / dt) as usize {
            let (give, l) = push([0.0, 0.0, 0.7 - at], [0.0, 0.0, v], [0.0; 3], load, i as f32 * dt, dt);
            load = l;
            // The speed the next step sees is this one's: one step late.
            let was = at;
            v += give[2] / kg - 9.81 * dt;
            at = (at + v * dt).max(0.0);
            v = (at - was) / dt;
            worst = worst.max(at - 0.7);
            last = at;
        }
        (worst, last)
    }

    #[test]
    fn a_weight_comes_to_the_palm_and_hangs_there() {
        for dt in [1.0 / 60.0, 1.0 / 28.0, 1.0 / 18.0] {
            for kg in [4.0, 20.0, 60.0, 80.0] {
                let (over, at) = hangs(kg, dt);
                assert!(over < 0.3 && (at - 0.7).abs() < 0.1, "{kg} kg, {dt} s: {over} over, at {at}");
            }
        }
    }

    /// The end of a loose arm weighs little across its pull, whatever hangs from it.
    #[test]
    fn a_light_part_does_not_jump_to_and_fro() {
        for (dt, load) in [(1.0 / 28.0, 0.0), (1.0 / 18.0, 0.0), (1.0 / 18.0, 700.0)] {
            let (kg, mut at, mut v) = (if load > 0.0 { 3.0 } else { 0.7 }, 0.1f32, 0.0f32);
            for i in 0..60 {
                let (give, _) = push([-at, 0.0, 0.0], [v, 0.0, 0.0], [0.0; 3], [0.0, 0.0, load], 1.0, dt);
                v += give[0] / kg;
                at += v * dt;
                assert!(at.abs() < 0.11, "{dt} s, {load} N: at {at} after {i}");
            }
            assert!(at.abs() < 0.01, "{dt} s, {load} N: still at {at}");
        }
    }

    #[test]
    fn a_push_has_a_limit_and_a_throw_too() {
        let (give, load) = push([5.0, 0.0, 0.0], [0.0; 3], [0.0; 3], [0.0; 3], 1.0, 0.02);
        assert!(length(give) <= STRONG * 0.02 + 0.01 && length(load) <= STRONG);
        assert_eq!(thrown([0.5, 0.0, 0.2]), None);
        assert!(length(thrown([20.0, 0.0, 0.0]).unwrap()) <= MOST + 0.01);
    }
}
