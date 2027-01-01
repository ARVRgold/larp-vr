//! Who is walked into staggers (LarpCity VR, `people_stagger`): somebody who meets the player
//! faster than at a stroll is pushed away, as much as both were fast, and the hands feel it. The
//! title only stops the two there. Whether they catch themselves or fall is the title's.
use super::*;

const AGAIN: Duration = Duration::from_millis(33);
/// How near (m) they are kept in mind, and how near two bodies touch: between both own points, over
/// the ground. One on the next floor is no neighbour.
const AROUND: f32 = 3.0;
const TOUCH: f32 = 0.72;
const FLOOR: f32 = 0.9;
/// How fast they came together (m/s): from the first on it is a bump, from the second a hard one.
/// Before they touch the title slows both, so the fastest this long before counts, over at least
/// the second of them.
const LEAST: f32 = 1.5;
const HARD: f32 = 5.0;
const BEFORE: Duration = Duration::from_millis(400);
const OVER: Duration = Duration::from_millis(90);
/// The push of both (N s), and how much of it goes up.
const PUSHES: [f32; 2] = [45.0, 170.0];
const UP: f32 = 0.12;
/// It acts at the chest: this high over their own point, which is at the hips (m).
const CHEST: f32 = 0.35;
/// The same one is left alone for this long, and forgotten when out of reach for this long.
const RESTS: Duration = Duration::from_millis(1500);
const GONE: Duration = Duration::from_millis(500);
/// Nobody moves further than this between two looks (m): one of them was put there.
const LEAPS: f32 = 1.0;

/// Somebody near: how far they were, and when they were last pushed.
struct Near {
    who: grab::Thing,
    gaps: Vec<(Instant, f32)>,
    pushed: Option<Instant>,
}
impl Near {
    /// `gap`: how far they are now. Gives how fast they came, once they touch.
    fn step(&mut self, gap: f32, now: Instant) -> Option<f32> {
        if self.gaps.last().is_some_and(|l| (l.1 - gap).abs() > LEAPS) {
            self.gaps.clear();
        }
        self.gaps.retain(|g| now.saturating_duration_since(g.0) <= BEFORE);
        self.gaps.push((now, gap));
        if gap > TOUCH || self.pushed.is_some_and(|at| now.saturating_duration_since(at) < RESTS) {
            return None;
        }
        let speeds = self.gaps.iter().enumerate().filter_map(|(i, a)| {
            let b = self.gaps[i..].iter().find(|b| b.0.saturating_duration_since(a.0) >= OVER)?;
            Some((a.1 - b.1) / b.0.saturating_duration_since(a.0).as_secs_f32())
        });
        let speed = speeds.fold(0.0, f32::max);
        (speed >= LEAST).then(|| {
            self.pushed = Some(now);
            speed
        })
    }
}

/// How hard it was, 0 to 1.
fn hard(speed: f32) -> f32 {
    ((speed - LEAST) / (HARD - LEAST)).clamp(0.0, 1.0)
}

struct Bumps {
    looked: Option<Instant>,
    near: Vec<Near>,
    names: Option<people::Names>,
}
static BUMPS: Mutex<Bumps> = Mutex::new(Bumps { looked: None, near: Vec::new(), names: None });

/// After the title's own tick, on its thread.
pub fn tick() {
    let base = BASE.load(Acquire);
    let now = Instant::now();
    let Ok(mut bumps) = BUMPS.try_lock() else { return };
    if base == 0 || bumps.looked.is_some_and(|at| now.saturating_duration_since(at) < AGAIN) {
        return;
    }
    bumps.looked = Some(now);
    let on = vr::people_stagger() != 0 && !vr::in_vehicle() && !vr::in_cutscene() && !vr::menu_open() && !people::carries();
    let player = read::<usize>(base + PLAYER_SLOT).filter(|&p| on && p >= 65536 && grab::settled(base));
    let Some((player, pool)) = player.zip(grab::Pool::at(base + people::PEOPLE)) else {
        bumps.near.clear();
        return;
    };
    let Some(me) = read::<[f32; 4]>(player + 0x70).map(world) else { return };
    let mut found = Vec::new();
    pool.near(0..pool.slots, &[me], AROUND, &mut found);
    let Bumps { near, names, .. } = &mut *bumps;
    near.retain(|n| n.gaps.last().is_some_and(|l| now.saturating_duration_since(l.0) < GONE) && pool.alive(n.who));
    let names = names.get_or_insert_default();
    for t in found.into_iter().filter(|t| t.at != player) {
        let Some(at) = read::<[f32; 4]>(t.at + 0x70).map(world) else { continue };
        let to = sub(at, me);
        if to[2].abs() > FLOOR || people::is_out(base, t.at) || !names.person(t.at) {
            continue;
        }
        let i = near.iter().position(|n| n.who == t).unwrap_or_else(|| {
            near.push(Near { who: t, gaps: Vec::new(), pushed: None });
            near.len() - 1
        });
        let gap = to[0].hypot(to[1]);
        let Some(speed) = near[i].step(gap, now) else { continue };
        // Who is held is close all the time, and is asked about last: it is the title that answers.
        let Some(way) = unit([to[0], to[1], 0.0]).filter(|_| !people::held(base, player)) else { continue };
        let much = PUSHES[0] + (PUSHES[1] - PUSHES[0]) * hard(speed);
        #[cfg(feature = "lab")]
        let much = much * lab::numbers("LARP_LAB_BUMP", [1.0])[0];
        let pushed = limp::shove(base, t.at, add(at, [0.0, 0.0, CHEST]), scale([way[0], way[1], UP], much));
        for k in 0..2 {
            vr::pulse(k, 0.25 + 0.5 * hard(speed), 60);
        }
        vr::log_msg(&format!("vr: bump: {speed:.1} m/s at {gap:.2} m, {much:.0} N s, pushed={pushed}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both come together at `speed` until they touch at `stops`, then stand there.
    fn meets(near: &mut Near, t: Instant, speed: f32, stops: f32) -> Vec<f32> {
        (0..60).filter_map(|i| {
            let ms = 33 * i;
            near.step((2.5 - speed * ms as f32 / 1000.0).max(stops), t + Duration::from_millis(ms))
        }).collect()
    }
    fn somebody() -> Near {
        Near { who: grab::Thing::NONE, gaps: Vec::new(), pushed: None }
    }

    #[test]
    fn a_run_into_somebody_pushes_once_and_harder_than_a_walk() {
        let t = Instant::now();
        let [walk, run] = [2.0, 5.5].map(|speed| meets(&mut somebody(), t, speed, 0.6));
        assert!(walk.len() == 1 && run.len() == 1, "{walk:?} {run:?}");
        assert!((walk[0] - 2.0).abs() < 0.1 && hard(walk[0]) < 0.2 && hard(run[0]) == 1.0);
    }

    #[test]
    fn a_stroll_and_somebody_who_is_only_passed_are_left_alone() {
        let t = Instant::now();
        assert!(meets(&mut somebody(), t, 1.2, 0.6).is_empty());
        assert!(meets(&mut somebody(), t, 4.0, 0.9).is_empty());
        // Put next to somebody: nobody came.
        let mut near = somebody();
        assert!(near.step(2.9, t).is_none() && near.step(0.5, t + Duration::from_millis(33)).is_none() && near.step(0.5, t + Duration::from_millis(200)).is_none());
    }

    #[test]
    fn the_same_one_is_pushed_again_later() {
        let (t, mut near) = (Instant::now(), somebody());
        assert_eq!(meets(&mut near, t, 3.0, 0.6).len(), 1);
        assert_eq!(meets(&mut near, t + Duration::from_secs(4), 3.0, 0.6).len(), 1);
    }
}
