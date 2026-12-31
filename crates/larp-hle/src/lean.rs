//! Leaning steers a motorcycle (LarpCity VR, `bike_lean`): the head to the side counts like the
//! stick, besides it and the hands. Straight is where the head was when the player got on, and
//! that slowly follows how they sit.
use super::*;

/// This far to the side is still upright, and this far is all of it (m).
const STILL: f32 = 0.05;
const FULL: f32 = 0.24;
/// The title takes no notice of a stick that is pushed less.
const TITLE_DEAD: f32 = 0.21;
/// How soon straight follows somebody who sits upright, and who leans (s).
const SETTLES: f32 = 6.0;
const DRIFTS: f32 = 40.0;
/// Nobody leans this far (m) from one image to the next: the view was recentred.
const JUMP: f32 = 0.12;
const FRESH: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug)]
struct Seat {
    vehicle: usize,
    straight: f32,
    last: f32,
    when: Instant,
}
impl Seat {
    /// `aside`: how far to the right the head is. Gives how far the player leans.
    fn step(&mut self, aside: f32, now: Instant) -> f32 {
        let passed = now.saturating_duration_since(self.when).as_secs_f32().min(0.1);
        if (aside - self.last).abs() > JUMP {
            self.straight += aside - self.last;
        }
        (self.last, self.when) = (aside, now);
        let lean = aside - self.straight;
        let soon = if lean.abs() < STILL { SETTLES } else { DRIFTS };
        self.straight += lean * (1.0 - (-passed / soon).exp());
        aside - self.straight
    }
}

static SEAT: Mutex<Option<Seat>> = Mutex::new(None);
static LEANS: Mutex<Option<(f32, Instant)>> = Mutex::new(None);

/// How much that steers, -1 to 1.
fn steers(lean: f32) -> f32 {
    let part = ((lean.abs() - STILL) / (FULL - STILL)).clamp(0.0, 1.0);
    if part == 0.0 { 0.0 } else { (TITLE_DEAD + (1.0 - TITLE_DEAD) * part).copysign(lean) }
}

/// To the right of a vehicle, level: it leans by itself.
fn right_of(ahead: V) -> Option<V> {
    unit([ahead[1], -ahead[0], 0.0])
}

/// Once per camera. The head moved it by `moved` in the player's `vehicle`.
pub(crate) fn look(vehicle: Option<usize>, moved: V) {
    let mut seat = SEAT.lock().unwrap_or_else(|e| e.into_inner());
    let on = vehicle.filter(|_| vr::bike_lean() != 0 && crate::vehicle::on_two_wheels());
    let aside = on.and_then(|v| Some((v, dot(right_of(xyz(read::<Matrix>(v.checked_add(0x40)?)?[1]))?, moved))));
    let lean = aside.filter(|a| a.1.is_finite()).map(|(vehicle, aside)| {
        let now = Instant::now();
        let fresh = Seat { vehicle, straight: aside, last: aside, when: now };
        let kept = seat.filter(|s| s.vehicle == vehicle && now.saturating_duration_since(s.when) < Duration::from_secs(2));
        (seat.insert(kept.unwrap_or(fresh)).step(aside, now), now)
    });
    if lean.is_none() {
        *seat = None;
    }
    let was = std::mem::replace(&mut *LEANS.lock().unwrap_or_else(|e| e.into_inner()), lean);
    let far = |l: Option<(f32, Instant)>| l.is_some_and(|l| steers(l.0) != 0.0);
    static SAID: AtomicUsize = AtomicUsize::new(0);
    if far(lean) != far(was) && SAID.fetch_add(1, Relaxed) < 40 {
        vr::log_msg(&format!("vr: lean: {:.2?} m", lean.map(|l| l.0)));
    }
}

/// What the player's lean adds to the title's left stick.
pub fn steer() -> f32 {
    let lean = *LEANS.lock().unwrap_or_else(|e| e.into_inner());
    lean.filter(|l| l.1.elapsed() < FRESH).map_or(0.0, |l| steers(l.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rides(places: &[(f32, f32)]) -> Vec<f32> {
        let t = Instant::now();
        let mut seat = Seat { vehicle: 1, straight: places[0].1, last: places[0].1, when: t };
        let (mut at, mut ms, mut leans) = (places[0].1, 0u64, Vec::new());
        for &(seconds, to) in places {
            let n = (seconds * 50.0) as u64;
            let from = at;
            for i in 1..=n {
                // It takes a third of a second to get there.
                at = from + (to - from) * (i as f32 / 16.0).min(1.0);
                ms += 20;
                leans.push(seat.step(at, t + Duration::from_millis(ms)));
            }
        }
        leans
    }

    #[test]
    fn the_head_to_the_side_steers_there_and_upright_goes_straight() {
        let leans = rides(&[(1.0, 0.03), (2.0, 0.23), (1.0, 0.03), (2.0, -0.20)]);
        assert_eq!(steers(leans[40]), 0.0);
        assert!(steers(leans[140]) > 0.7, "{}", leans[140]);
        assert!(steers(leans[195]).abs() < 0.3 && steers(*leans.last().unwrap()) < -0.7);
    }

    #[test]
    fn who_sits_differently_goes_straight_after_a_while_and_a_new_centre_does_not_steer() {
        // They moved by less than a lean and stay there.
        assert!(rides(&[(1.0, 0.0), (20.0, 0.045), (1.0, 0.07)]).last().unwrap().abs() < STILL);
        let t = Instant::now();
        let mut seat = Seat { vehicle: 1, straight: 0.0, last: 0.0, when: t };
        assert!(seat.step(0.3, t + Duration::from_millis(20)).abs() < 0.01);
    }

    #[test]
    fn right_is_level_and_to_the_right_of_ahead() {
        let r = right_of([0.0, 0.9, 0.3]).unwrap();
        assert!((r[0] - 1.0).abs() < 1e-6 && r[1].abs() < 1e-6 && r[2] == 0.0);
        assert!(right_of([0.0, 0.0, 1.0]).is_none());
    }
}
