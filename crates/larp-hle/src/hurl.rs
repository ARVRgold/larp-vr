//! Grenades and bottles fly the way the hand swings (LarpCity VR, `hand_throws`): hold the trigger,
//! swing, let go of the trigger. The title throws the very thing that was in the hand, about a
//! quarter of a second later and always to where the player looks. Until then it is only drawn on
//! its way; once the title lets go of it, it is put there and goes on by itself. Let go without a
//! swing it is thrown as the title does.
use super::*;
use std::collections::VecDeque;

/// What the title has to throw: the fire bottle, the stick grenade, the frag grenade, an empty bottle,
/// and the basketball.
const THROWN: [u32; 5] = [0x517A_B3F0, 0x82AC_E2D4, 0xC24E_18BF, 0x7834_603F, 0x665A_20B5];
/// The trigger holds it from here on, and lets go of it here.
const PULLED: f32 = 0.5;
const LET_GO: f32 = 0.2;
/// The hand has to be this fast to throw (m/s), the thing flies so much faster, at most this fast.
pub(super) const SWING: f32 = 1.3;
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
    let flight = (*FLIGHT.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.entity == entity)?;
    let (at, _) = flight.at(Instant::now());
    rows[..3].copy_from_slice(&flight.rows[..3]);
    let sector = sub(world(rows[3]), xyz(rows[3]));
    rows[3][..3].copy_from_slice(&sub(at, sector));
    Some(rows)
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
}
impl Throw {
    pub(super) const NONE: Self = Self { path: VecDeque::new(), pulled: None, let_go: None };

    /// After the title's tick, on its thread. `palm`: where the right one was, and when. Whether it
    /// has just let go of something.
    pub(super) fn tick(&mut self, base: usize, player: usize, palm: Option<(Instant, V)>, now: Instant) -> bool {
        let mut flight = FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = *flight {
            let there = read::<u32>(f.entity + 0x9c) == Some(f.handle);
            if there && !grab::hangs(base, f.entity) {
                let (at, speed) = f.at(now);
                let put = grab::fling(base, f.entity, at, speed);
                vr::log_msg(&format!("vr: throw: free after {} ms, {:.2} m on its way, put={put}", now.saturating_duration_since(f.since).as_millis(), length(sub(at, world(f.rows[3])))));
                *flight = None;
            } else if !there || now.saturating_duration_since(f.since) > FREES {
                vr::log_msg(&format!("vr: throw: the title kept it, there={there}"));
                *flight = None;
            }
        }
        let held = (*HOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|c| vr::hand_throws() != 0 && !vr::in_vehicle() && c.still(player));
        let held = held.filter(|c| gunplay::hash_of(c.handle).is_some_and(|h| THROWN.contains(&h)));
        if flight.is_none() {
            HELD.store(held.map_or(0, |c| c.entity), Release);
        }
        let Some(held) = held.filter(|_| flight.is_none()) else {
            *self = Self::NONE;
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
        let Some((_, rows, _)) = rows.filter(|_| length(speed) >= SWING) else {
            vr::log_msg(&format!("vr: throw: no swing ({:.1} m/s), as the title throws", length(speed)));
            return false;
        };
        let speed = flies(speed);
        vr::log_msg(&format!("vr: throw: {:.1} m/s {speed:.1?}", length(speed)));
        *flight = Some(Flight { entity: held.entity, handle: held.handle, rows, speed, since: now });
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
        let f = Flight { entity: 1, handle: 2, rows, speed: [0.0, 10.0, 5.0], since };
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
    fn a_faster_hand_throws_further_up_to_a_limit() {
        assert!((length(flies([0.0, 6.0, 0.0])) - 13.2).abs() < 1e-3);
        assert!((length(flies([0.0, 14.0, 0.0])) - MOST).abs() < 1e-3);
    }
}
