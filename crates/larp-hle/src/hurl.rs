//! Grenades and bottles fly the way the hand swings (LarpCity VR, `hand_throws`): hold the trigger,
//! swing, let go of the trigger. The title throws the very thing that was in the hand, about a
//! quarter of a second later and always to where the player looks. Until then it is only drawn on
//! its way; once the title lets go of it, it is put there and goes on by itself. Let go without a
//! swing it is thrown as the title does, which aims where the controller points (`vr::set_hand_aims`).
//! A drink and a knife the title does not throw at all: those leave the hand here, and hurt whom they
//! meet on their way.
use super::*;
use std::collections::VecDeque;

/// What the title has to throw: the fire bottle, the stick grenade, the frag grenade, an empty bottle,
/// and the basketball.
const THROWN: [u32; 5] = [0x517A_B3F0, 0x82AC_E2D4, 0xC24E_18BF, DRINK, 0x665A_20B5];
/// What the title holds a can or a bottle as, full or empty, and its knife: those are thrown here.
const DRINK: u32 = 0x7834_603F;
const KNIFE: u32 = 0x6B99_2EEE;
/// How fast they leave a hand that only points (m/s), and how far away at most that aims (m).
const POINTED: f32 = 22.0;
const AIMS: f32 = 35.0;
/// Thrown they are looked after for so long, or until they are slower than this (m/s).
const FLIES: Duration = Duration::from_secs(3);
const LIES: f32 = 2.0;
/// The trigger holds it from here on, and lets go of it here.
const PULLED: f32 = 0.5;
const LET_GO: f32 = 0.2;
/// The hand has to be this fast to throw (m/s), the thing flies so much faster, at most this fast.
pub(super) const SWING: f32 = 1.8;
const GAIN: f32 = 2.2;
const MOST: f32 = 26.0;
const GRAVITY: V = [0.0, 0.0, -9.81];
/// A finger is often off the trigger before the arm is at its fastest: that is waited for so long.
const LATE: Duration = Duration::from_millis(80);
/// The title lets go of it within this time, or it has thrown nothing.
const FREES: Duration = Duration::from_millis(1200);

/// Something on its way that the title still has in the hand.
#[derive(Clone, Copy, Debug)]
struct Flight {
    entity: usize,
    handle: u32,
    /// How it was drawn in the hand, how fast it left, and when.
    rows: Matrix,
    speed: V,
    since: Instant,
    /// Which of the title's weapons, if it is thrown here.
    own: Option<u32>,
}
impl Flight {
    /// Where it is and how fast.
    fn at(&self, now: Instant) -> (V, V) {
        let t = now.saturating_duration_since(self.since).as_secs_f32();
        let way = add(scale(self.speed, t), scale(GRAVITY, 0.5 * t * t));
        (add(world(self.rows[3]), way), add(self.speed, scale(GRAVITY, t)))
    }
}
static FLIGHT: Mutex<Option<Flight>> = Mutex::new(None);
/// What is in the hand to be thrown, 0 for nothing, and how it was drawn last.
static HELD: AtomicUsize = AtomicUsize::new(0);
static DRAWN: Mutex<Option<(usize, Matrix, Instant)>> = Mutex::new(None);

/// Where to draw `entity` once it was thrown.
pub(super) fn shown(entity: usize, mut rows: Matrix) -> Option<Matrix> {
    if HELD.load(Acquire) != entity {
        return None;
    }
    let flight = (*FLIGHT.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.entity == entity && f.own.is_none())?;
    let (at, _) = flight.at(Instant::now());
    rows[..3].copy_from_slice(&flight.rows[..3]);
    let sector = sub(world(rows[3]), xyz(rows[3]));
    rows[3][..3].copy_from_slice(&sub(at, sector));
    Some(rows)
}

/// Whether the right trigger throws what is in the hand without the title.
static OWN: AtomicBool = AtomicBool::new(false);
pub fn holds_trigger() -> bool {
    OWN.load(Acquire)
}

/// The way that hand points, in the world.
pub(super) fn pointed(hand: usize, view: Option<Matrix>) -> Option<V> {
    let axes = basis(view?)?;
    let p = vr::hand_points(hand)?;
    Some((0..3).fold([0.0; 3], |v, i| add(v, scale(axes[i], p[i]))))
}

/// Something thrown here that is on its way.
struct Flying {
    entity: usize,
    handle: u32,
    weapon: u32,
    last: V,
    seen: Instant,
    since: Instant,
    speed: f32,
}

/// It was drawn there in the hand.
pub(super) fn drawn(entity: usize, rows: &Matrix) {
    if HELD.load(Acquire) == entity {
        *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((entity, *rows, Instant::now()));
    }
}

/// The right hand's way, since when its trigger holds what is in it, and since when no more.
pub(super) struct Throw {
    path: VecDeque<(Instant, V)>,
    pulled: Option<Instant>,
    let_go: Option<Instant>,
    flying: Option<Flying>,
}
impl Throw {
    pub(super) const NONE: Self = Self { path: VecDeque::new(), pulled: None, let_go: None, flying: None };

    fn flies(&mut self, entity: usize, handle: u32, weapon: u32, at: V, now: Instant) {
        self.flying = Some(Flying { entity, handle, weapon, last: at, seen: now, since: now, speed: 0.0 });
    }

    /// What was thrown here hurts whom it meets. `near`: who is round a place.
    pub(super) fn meets(&mut self, base: usize, player: usize, near: impl FnOnce(V) -> Vec<people::Body>, now: Instant) {
        let Some(f) = &mut self.flying else { return };
        let at = read::<[f32; 4]>(f.entity + 0x70).map(world).filter(|_| read::<u32>(f.entity + 0x9c) == Some(f.handle));
        let Some(at) = at.filter(|_| now.saturating_duration_since(f.since) < FLIES) else {
            self.flying = None;
            return;
        };
        let dt = now.saturating_duration_since(f.seen).as_secs_f32();
        if dt < 0.001 {
            return;
        }
        let (from, way) = (f.last, scale(sub(at, f.last), 1.0 / dt));
        let (was, speed) = (std::mem::replace(&mut f.speed, length(way)), length(way));
        (f.last, f.seen) = (at, now);
        if was > 6.0 && speed < 0.6 * was {
            vr::log_msg(&format!("vr: throw: {:08x} hit something at {was:.1} m/s, goes on at {speed:.1}", f.weapon));
        }
        if let Some(blow) = strike::thrown(base, player, f.weapon, [from, at], way, &near(at)) {
            grab::fling(base, f.entity, blow, scale(way, -0.08));
            self.flying = None;
        } else if now.saturating_duration_since(f.since) > Duration::from_millis(300) && speed < LIES {
            self.flying = None;
        }
    }

    /// After the title's tick, on its thread. `palm`: where the right one was, and when; `view`: the
    /// camera. Whether it has just let go of something.
    pub(super) fn tick(&mut self, base: usize, player: usize, palm: Option<(Instant, V)>, view: Option<Matrix>, now: Instant) -> bool {
        // Not held while the title is called: its hooks come back through `shown`.
        let on_its_way = || *FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        let put_away = || *FLIGHT.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if let Some(f) = on_its_way() {
            let there = read::<u32>(f.entity + 0x9c) == Some(f.handle);
            if there && !grab::hangs(base, f.entity) {
                let (at, speed) = f.at(now);
                let put = if let Some(weapon) = f.own {
                    self.flies(f.entity, f.handle, weapon, world(f.rows[3]), now);
                    grab::release(base, f.entity, f.speed)
                } else {
                    grab::fling(base, f.entity, at, speed)
                };
                vr::log_msg(&format!("vr: throw: free after {} ms, {:.2} m on its way, put={put}", now.saturating_duration_since(f.since).as_millis(), length(sub(at, world(f.rows[3])))));
                put_away();
            } else if !there || now.saturating_duration_since(f.since) > FREES {
                vr::log_msg(&format!("vr: throw: the title kept it, there={there}"));
                put_away();
            }
        }
        let busy = on_its_way().is_some();
        let held = (*HOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|c| vr::hand_throws() != 0 && !vr::in_vehicle() && c.still(player));
        let held = held.and_then(|c| gunplay::hash_of(c.handle).map(|h| (c, h))).filter(|(_, h)| THROWN.contains(h) || *h == KNIFE && vr::one_job_per_hand() && vr::hand_blades() != 0).filter(|(c, _)| grab::hangs(base, c.entity));
        let own = held.map(|h| h.1).filter(|h| matches!(*h, DRINK | KNIFE) && vr::one_job_per_hand());
        let held = held.map(|h| h.0);
        OWN.store(own.is_some(), Release);
        if !busy {
            HELD.store(held.map_or(0, |c| c.entity), Release);
        }
        let Some(held) = held.filter(|_| !busy) else {
            *self = Self { flying: self.flying.take(), ..Self::NONE };
            return false;
        };
        if let Some(p) = palm.filter(|p| self.path.back().is_none_or(|last| p.0 > last.0)) {
            self.path.push_back(p);
            while self.path.len() > 40 {
                self.path.pop_front();
            }
        }
        let pull = vr::playing_state().right_trigger;
        if pull > PULLED {
            self.pulled.get_or_insert(now);
        }
        if pull > LET_GO {
            self.let_go = None;
            return false;
        }
        if self.pulled.take().is_some() {
            self.let_go = Some(now);
        }
        let Some(since) = self.let_go else { return false };
        let speed = grab::rushed(grab::fastest(&self.path, now), vr::hand_rush(1));
        if !leaves(length(speed), latest(&self.path), now.saturating_duration_since(since)) {
            return false;
        }
        self.let_go = None;
        let rows = (*DRAWN.lock().unwrap_or_else(|e| e.into_inner())).filter(|d| d.0 == held.entity && d.2.elapsed() < Duration::from_millis(200));
        let swung = length(speed) >= SWING;
        let Some((_, rows, _)) = rows.filter(|_| swung || own.is_some()) else {
            vr::log_msg(&format!("vr: throw: no swing ({:.1} m/s), as the title throws", length(speed)));
            return false;
        };
        let speed = if swung {
            flies(speed)
        } else {
            // To where the crosshair is, whose line starts at the hand.
            let there = aim::point(AIMS).map(|there| lands(sub(there, world(rows[3])), POINTED, if own == Some(KNIFE) { FLAT } else { f32::MAX }));
            there.or_else(|| pointed(1, view).map(|way| aimed(way, POINTED))).unwrap_or([0.0; 3])
        };
        vr::log_msg(&format!("vr: throw: {:.1} m/s {speed:.1?} swung={swung} own={own:08x?}", length(speed)));
        if own == Some(DRINK) {
            let free = grab::release(base, held.entity, speed);
            vr::log_msg(&format!("vr: throw: the drink is free={free}"));
            self.flies(held.entity, held.handle, DRINK, world(rows[3]), now);
        } else {
            if own.is_some() && !testing::drop_weapon(base, player) {
                return false;
            }
            *FLIGHT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Flight { entity: held.entity, handle: held.handle, rows, speed, since: now, own });
        }
        outing::did(outing::Did::Throws);
        self.path.clear();
        *HOLD.lock().unwrap_or_else(|e| e.into_inner()) = None;
        true
    }
}

/// How fast the hand is right now.
pub(super) fn latest(path: &VecDeque<(Instant, V)>) -> f32 {
    let mut last = path.iter().rev();
    let (Some(b), Some(a)) = (last.next(), last.next()) else { return 0.0 };
    length(sub(b.1, a.1)) / b.0.saturating_duration_since(a.0).as_secs_f32().max(0.001)
}

/// Whether the hand gives it away now: it swung and slows down, or nothing more is to come.
pub(super) fn leaves(best: f32, latest: f32, waited: Duration) -> bool {
    waited >= LATE || best >= SWING && latest < 0.85 * best
}

/// How fast it leaves a hand that points that way, a little above it: it falls on its way. Straight up
/// or down it goes there.
pub(super) fn aimed(way: V, speed: f32) -> V {
    let Some(way) = unit(way) else { return [0.0; 3] };
    let level = way[0].hypot(way[1]);
    scale(unit(add(way, [0.0, 0.0, 0.11 * level])).unwrap_or(way), speed)
}

/// A knife leaves no steeper above the line to where it is to go: it is no grenade.
const FLAT: f32 = 0.3;

/// How fast something has to leave, this fast, to come by at `to` from there. What is too far for
/// that goes as far as it can, or as this much above the straight line lets it.
fn lands(to: V, speed: f32, above: f32) -> V {
    let (level, g) = (to[0].hypot(to[1]), -GRAVITY[2]);
    let Some(ahead) = unit([to[0], to[1], 0.0]).filter(|_| level > 0.05) else { return scale(unit(to).unwrap_or([0.0; 3]), speed) };
    let v2 = speed * speed;
    let left = v2 * v2 - g * (g * level * level + 2.0 * to[2] * v2);
    // The flatter one of the two ways there.
    let up = if left > 0.0 { (v2 - left.sqrt()) / (g * level) } else { v2 / (g * level) };
    scale(unit(add(ahead, [0.0, 0.0, up.min(to[2] / level + above)])).unwrap_or(ahead), speed)
}

/// How fast it leaves a hand that was this fast.
pub(super) fn flies(hand: V) -> V {
    let s = length(hand).max(0.001);
    scale(hand, (s * GAIN).min(MOST) / s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_on_from_the_hand_in_an_arc() {
        let rows = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [2.0, 3.0, 1.5, 0.0]];
        let since = Instant::now();
        let f = Flight { entity: 1, handle: 2, rows, speed: [0.0, 10.0, 5.0], since, own: None };
        let (at, speed) = f.at(since + Duration::from_millis(500));
        assert!(length(sub(at, [2.0, 8.0, 1.5 + 2.5 - 0.5 * 9.81 * 0.25])) < 1e-3, "{at:?}");
        assert!(length(sub(speed, [0.0, 10.0, 5.0 - 9.81 * 0.5])) < 1e-3, "{speed:?}");
    }

    #[test]
    fn a_finger_off_the_trigger_too_soon_still_throws() {
        let ms = Duration::from_millis;
        assert!(!leaves(0.1, 0.1, ms(0)), "the arm may only start now");
        assert!(!leaves(5.0, 5.0, ms(40)), "still at its fastest");
        assert!(leaves(5.0, 2.0, ms(0)) && leaves(0.1, 0.1, ms(80)));
        let since = Instant::now();
        let path: VecDeque<_> = (0..5).map(|i| (since + ms(20 * i), [0.0, 0.1 * i as f32, 0.0])).collect();
        assert!((latest(&path) - 5.0).abs() < 1e-3);
    }

    #[test]
    fn a_hand_that_points_throws_there() {
        let v = aimed([0.0, 2.0, 0.0], 15.0);
        assert!((length(v) - 15.0).abs() < 1e-3 && v[1] > 14.8 && (1.0..2.0).contains(&v[2]));
        // Six metres on it is where the hand pointed, more or less.
        let t = 6.0 / v[1];
        assert!((v[2] * t - 0.5 * 9.81 * t * t).abs() < 0.25);
        assert_eq!(aimed([0.0, 0.0, -1.0], 10.0), [0.0, 0.0, -10.0]);
    }

    #[test]
    fn what_is_thrown_at_the_crosshair_gets_there() {
        for to in [[0.0, 8.0, -1.2], [6.0, -9.0, 3.0], [-25.0, 10.0, 0.5], [0.0, 2.0, -1.4]] {
            let v = lands(to, 22.0, f32::MAX);
            assert!((length(v) - 22.0).abs() < 1e-3);
            let t = to[0].hypot(to[1]) / v[0].hypot(v[1]);
            let at = add(scale(v, t), scale(GRAVITY, 0.5 * t * t));
            assert!(length(sub(at, to)) < 0.02, "{to:?} {at:?}");
        }
        // Straight down, and further than it flies.
        assert_eq!(lands([0.0, 0.0, -1.0], 10.0, FLAT), [0.0, 0.0, -10.0]);
        assert!(lands([0.0, 60.0, 0.0], 22.0, f32::MAX)[2] > lands([0.0, 60.0, 0.0], 22.0, FLAT)[2]);
        // A blade gets to what is 20 m away.
        assert_eq!(lands([0.0, 20.0, -1.0], 22.0, FLAT), lands([0.0, 20.0, -1.0], 22.0, f32::MAX));
    }

    #[test]
    fn a_faster_hand_throws_further_up_to_a_limit() {
        assert!((length(flies([0.0, 6.0, 0.0])) - 13.2).abs() < 1e-3);
        assert!((length(flies([0.0, 14.0, 0.0])) - MOST).abs() < 1e-3);
    }
}
