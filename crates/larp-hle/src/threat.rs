//! A gun pointed at somebody threatens them (LarpCity VR, `gun_threat`): the title has the player
//! aim for as long as the barrel is on a person, without the left trigger. What they do about it is
//! the title's.
use super::*;

/// How near they are (m), how long the barrel is on them first, and how long it may be off.
const WITHIN: f32 = 16.0;
const SETTLES: Duration = Duration::from_millis(250);
const STAYS: Duration = Duration::from_millis(700);
const AGAIN: Duration = Duration::from_millis(50);
/// A body beside the barrel's line (m), and more for each metre it is away.
const BESIDE: f32 = 0.35;
const WIDER: f32 = 0.025;
/// From their own point, which is at the hips: down to the knees and up over the head (m).
const BODY: [f32; 2] = [-0.55, 0.85];
/// In a vehicle those who sit there too are nearer than this (m).
const ABOARD: f32 = 2.6;
/// They stand this far before what stops a shot, at the most (m).
const BEHIND: f32 = 0.8;

struct Aim {
    looked: Option<Instant>,
    since: Option<Instant>,
    last: Option<Instant>,
    on: bool,
    names: Option<people::Names>,
}
impl Aim {
    /// `there`: the barrel is on somebody now.
    fn step(&mut self, there: bool, now: Instant) -> bool {
        if there {
            self.last = Some(now);
            self.since.get_or_insert(now);
        }
        if self.last.is_none_or(|at| now.saturating_duration_since(at) > STAYS) {
            (self.since, self.on) = (None, false);
        }
        self.on |= there && self.since.is_some_and(|at| now.saturating_duration_since(at) >= SETTLES);
        self.on
    }
}

static AIM: Mutex<Aim> = Mutex::new(Aim { looked: None, since: None, last: None, on: false, names: None });
static ON: AtomicU64 = AtomicU64::new(0);

/// Whether the gun in the hand is pointed at somebody.
pub fn on() -> bool {
    let at = ON.load(Acquire);
    at != 0 && now_ms().saturating_sub(at) < 300
}

/// How far along the line from `from` they are, if it goes through them.
fn met(from: V, way: V, at: V) -> Option<f32> {
    let to = sub(at, from);
    let flat = way[0] * way[0] + way[1] * way[1];
    if flat < 0.05 {
        return None;
    }
    let t = (to[0] * way[0] + to[1] * way[1]) / flat;
    let p = sub(scale(way, t), to);
    (t > 0.0 && p[0].hypot(p[1]) <= BESIDE + WIDER * t && (BODY[0]..=BODY[1]).contains(&p[2])).then_some(t)
}

/// After the title's own tick, on its thread.
pub fn tick() {
    let base = BASE.load(Acquire);
    let now = Instant::now();
    let Ok(mut aim) = AIM.try_lock() else { return };
    if base == 0 || aim.looked.is_some_and(|at| now.saturating_duration_since(at) < AGAIN) {
        return;
    }
    aim.looked = Some(now);
    let mut names = aim.names.take().unwrap_or_default();
    let mut there = || {
        let (from, way) = gunplay::barrel_line().filter(|_| vr::gun_threat() != 0 && !vr::in_cutscene() && !vr::menu_open())?;
        let player = read::<usize>(base + PLAYER_SLOT).filter(|&p| p >= 65536 && grab::settled(base))?;
        let me = world(read::<[f32; 4]>(player + 0x70)?);
        let least = if vr::in_vehicle() { ABOARD } else { 0.0 };
        let mut near = Vec::new();
        let pool = grab::Pool::at(base + people::PEOPLE)?;
        pool.near(0..pool.slots, &[me], WITHIN, &mut near);
        let far = aim::far();
        near.iter().filter(|t| t.at != player && !people::is_out(base, t.at)).filter_map(|t| {
            let at = world(read::<[f32; 4]>(t.at + 0x70)?);
            met(from, way, at).filter(|&d| length(sub(at, me)) > least && far.is_none_or(|far| d < far + BEHIND) && names.person(t.at))
        }).min_by(f32::total_cmp)
    };
    let there = there();
    aim.names = Some(names);
    let was = aim.on;
    let is = aim.step(there.is_some(), now);
    ON.store(if is { now_ms() } else { 0 }, Release);
    static SAID: AtomicUsize = AtomicUsize::new(0);
    if is != was && SAID.fetch_add(1, Relaxed) < 60 {
        vr::log_msg(&format!("vr: threat: on={is} far={there:.1?}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_barrel_is_on_who_stands_before_it() {
        let (hand, ahead) = ([0.0, 0.0, 1.3], [0.0, 1.0, 0.0]);
        assert_eq!(met(hand, ahead, [0.1, 5.0, 1.0]), Some(5.0));
        // Beside it, behind it, and past their head.
        assert!(met(hand, ahead, [0.9, 5.0, 1.0]).is_none() && met(hand, ahead, [0.0, -5.0, 1.0]).is_none());
        assert!(met(hand, unit([0.0, 1.0, 0.4]).unwrap(), [0.0, 5.0, 1.0]).is_none());
        // Hanging down it points at the ground before them.
        assert!(met([0.0, 0.0, 0.9], unit([0.0, 0.5, -1.0]).unwrap(), [0.0, 5.0, 1.0]).is_none());
    }

    #[test]
    fn a_sweep_threatens_nobody_and_a_shaking_hand_goes_on() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut aim = Aim { looked: None, since: None, last: None, on: false, names: None };
        assert!(!aim.step(true, at(0)) && !aim.step(true, at(150)) && !aim.step(false, at(300)) && !aim.step(false, at(900)));
        assert!(!aim.step(true, at(1000)) && aim.step(true, at(1300)));
        assert!(aim.step(false, at(1400)) && aim.step(true, at(1700)) && aim.step(false, at(2300)) && !aim.step(false, at(2500)));
    }
}
