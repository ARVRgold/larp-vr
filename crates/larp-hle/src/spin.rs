//! A pistol spun on the trigger finger. A flick of the wrist lets it loose: it then hangs from the
//! finger by its trigger guard and swings as its weight and the hand make it, until the grip closes
//! on it. Only what is drawn turns: the aim stays with the hand, and no shot is fired before the
//! pistol is back in it. The idea is dariulone/cyberpunk-vr-port's (MIT).

use super::*;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::atomic::AtomicBool;

/// How fast the wrist has to turn the barrel up or down (rad/s). Lifting a pistol from the hip is
/// as fast, but takes the hand along.
const FLICK: f32 = 8.5;
/// How far the hand may move meanwhile (m).
const STAYS: f32 = 0.12;
/// Where the pistol's weight is from the finger in its guard (+X muzzle, +Z up), and how far it is
/// spread about that (m).
const WEIGHT: [f32; 2] = [-0.018, 0.028];
const SPREAD: f32 = 0.070;
/// What the finger takes off: always (rad/s²), and of the speed (1/s).
const RUBS: f32 = 1.2;
const DRAGS: f32 = 0.25;
/// A flick is a little stronger than the hand that gave it, and nothing turns faster than this.
const LIVELY: f32 = 1.15;
const MOST: f32 = 32.0;
/// How fast a pistol that is caught comes home (rad/s).
const CAUGHT: f32 = 30.0;
/// Hanging still for this long it is taken back.
const TIRES: f32 = 4.0;
const GRAVITY: f32 = 9.81;

/// The right hand with a pistol in it, in the player's frame: ahead, up, right.
#[derive(Clone, Copy)]
pub(super) struct Hand {
    pub at: Target,
    /// Turns the pistol's axes (+X muzzle, +Y left, +Z up) into the hand's.
    pub holds: Q,
    /// Where the finger is, from the wrist in the hand's axes.
    pub finger: V,
}

/// How the hand moved since the last sample, and before.
#[derive(Default)]
struct Motion {
    /// When, the hand, and how fast it turned the barrel up.
    seen: VecDeque<(Instant, Target, f32)>,
    /// Where the finger was and how fast it went, smoothed.
    finger: Option<(V, V)>,
}

impl Motion {
    /// How fast the hand turns the barrel up now, and what pushes the finger beside the weight.
    fn step(&mut self, now: Instant, hand: &Hand) -> (f32, V) {
        let finger = add(hand.at.wrist, qrot(hand.at.rotation, hand.finger));
        let last = self.seen.back().map(|&(at, last, _)| (now.saturating_duration_since(at).as_secs_f32(), last));
        let (mut rate, mut pull) = (0.0, [0.0; 3]);
        match last.filter(|l| l.0 < 0.1) {
            Some((dt, last)) if dt > 0.0 => {
                let q = qnorm(qmul(conj(last.rotation), hand.at.rotation));
                let by = scale([q[0], q[1], q[2]], if q[3] < 0.0 { -2.0 } else { 2.0 } / dt);
                let right = qrot(hand.holds, [0.0, -1.0, 0.0]);
                let up = dot(by, right);
                // Beside another turn it is none of the wrist's flicks.
                let aside = length(sub(by, scale(right, up)));
                rate = up;
                if let Some((was, went)) = self.finger {
                    let goes = add(went, scale(sub(scale(sub(finger, was), 1.0 / dt), went), 0.5));
                    let push = scale(sub(goes, went), -1.0 / dt);
                    pull = scale(push, (25.0 / length(push).max(1e-3)).min(1.0));
                    self.finger = Some((finger, goes));
                }
                self.seen.push_back((now, hand.at, if up.abs() > 1.5 * aside { up } else { 0.0 }));
            }
            _ => {
                self.seen.clear();
                self.seen.push_back((now, hand.at, 0.0));
                self.finger = Some((finger, [0.0; 3]));
            }
        }
        if self.finger.is_none() {
            self.finger = Some((finger, [0.0; 3]));
        }
        while self.seen.front().is_some_and(|s| now.saturating_duration_since(s.0) > Duration::from_millis(350)) {
            self.seen.pop_front();
        }
        (rate, pull)
    }

    /// How fast the barrel was flicked, up or down, once the flick is over.
    fn flick(&mut self) -> Option<f32> {
        let &(now, hand, rate) = self.seen.back()?;
        let (k, peak) = self.seen.iter().map(|s| s.2).enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
        if peak.abs() < FLICK || rate.abs() > 0.45 * peak.abs() {
            return None;
        }
        let from = (0..k).rev().take_while(|&i| self.seen[i].2 * peak.signum() > 2.0).last().unwrap_or(k).saturating_sub(1);
        let quick = now.saturating_duration_since(self.seen[k].0) < Duration::from_millis(200);
        let still = length(sub(hand.wrist, self.seen[from].1.wrist)) < STAYS;
        // Once is enough.
        self.seen.iter_mut().for_each(|s| s.2 = 0.0);
        (quick && still).then_some(peak)
    }
}

/// A pistol loose on the finger.
#[derive(Clone, Copy, Debug)]
struct Loose {
    /// How far the barrel is turned up from where the hand holds it, and how fast it turns, both
    /// seen from the hand. Rad, rad/s.
    turned: f32,
    speed: f32,
    /// How far the hand is open.
    open: f32,
    /// It comes home, to this many whole turns.
    home: Option<f32>,
    still: f32,
}

impl Loose {
    fn new(flick: f32) -> Self {
        Self { turned: 0.0, speed: (flick * LIVELY).clamp(-MOST, MOST), open: 0.0, home: None, still: 0.0 }
    }

    fn catch(&mut self) {
        // On the way it goes, or the short way where it hardly does.
        let turns = self.turned / TAU;
        let to = if self.speed > 4.0 { turns.ceil() } else if self.speed < -4.0 { turns.floor() } else { turns.round() };
        self.home.get_or_insert(to * TAU);
    }

    /// `rate`: how fast the hand turns the same way; `force`: what pulls at the pistol, along its
    /// barrel and its up as the hand would hold it. Whether it is still loose.
    fn step(&mut self, dt: f32, rate: f32, was: f32, force: [f32; 2]) -> bool {
        if let Some(home) = self.home {
            let left = home - self.turned;
            self.turned += left.clamp(-CAUGHT * dt, CAUGHT * dt);
            self.open = self.open.min((home - self.turned).abs() / 1.2);
            return (home - self.turned).abs() > 1e-3;
        }
        self.open = (self.open + dt / 0.09).min(1.0);
        // The hand turns away from under it.
        self.speed -= rate - was;
        // Fine steps: near the top it is quick to choose a side.
        let n = (dt / 0.004).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            let (s, c) = self.turned.sin_cos();
            let [x, z] = [WEIGHT[0] * c - WEIGHT[1] * s, WEIGHT[0] * s + WEIGHT[1] * c];
            let pulls = (x * force[1] - z * force[0]) / (SPREAD * SPREAD + WEIGHT[0] * WEIGHT[0] + WEIGHT[1] * WEIGHT[1]);
            self.speed += (pulls - DRAGS * self.speed) * h;
            self.speed -= self.speed.clamp(-RUBS * h, RUBS * h);
            self.speed = self.speed.clamp(-MOST, MOST);
            self.turned += self.speed * h;
        }
        self.still = if self.speed.abs() < 1.5 { self.still + dt } else { 0.0 };
        if self.still > TIRES {
            self.catch();
        }
        true
    }

    fn opened(&self) -> f32 {
        let k = self.open.clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    }
}

#[derive(Default)]
struct State {
    motion: Motion,
    rate: f32,
    loose: Option<Loose>,
    handle: u32,
    /// The hands' sample last used: both eyes' pictures show the pistol at one place.
    sample: Option<Instant>,
}
static STATE: Mutex<Option<State>> = Mutex::new(None);
/// When it was last loose, for the grip and the trigger.
static LOOSE: AtomicU64 = AtomicU64::new(0);

/// How the pistol `handle` is turned in the hand now: the barrel up by this much, and how far the
/// hand is open round it.
pub(super) fn turned(handle: u32) -> Option<(f32, f32)> {
    let state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = state.as_ref().filter(|s| s.handle == handle)?;
    state.loose.map(|l| (l.turned, l.opened()))
}

fn is_loose() -> bool {
    let at = LOOSE.load(Relaxed);
    at != 0 && now_ms().saturating_sub(at) < 120
}

/// The right grip and trigger for everything else: what catches a pistol does nothing more. The
/// grip only once it is let go, or it would put the pistol away.
pub fn spent(grip: bool, trigger: f32) -> (bool, f32) {
    static CATCHES: AtomicBool = AtomicBool::new(false);
    let loose = is_loose();
    let held = grip && (loose || CATCHES.load(Relaxed));
    CATCHES.store(held, Relaxed);
    (grip && !held, if loose { 0.0 } else { trigger })
}

/// Once per camera. `hand` is the right one with a pistol in it that nothing else holds.
pub(super) fn step(handle: u32, hand: Option<Hand>, catches: bool) {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let state = state.get_or_insert_default();
    let Some(hand) = hand.filter(|_| vr::pistol_spin() != 0) else {
        *state = State::default();
        return;
    };
    if state.handle != handle {
        *state = State { handle, ..State::default() };
    }
    let Some((now, _)) = vr::grip_sample_frame().filter(|(at, _)| state.sample != Some(*at)) else { return };
    let dt = state.sample.replace(now).map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32()).min(0.05);
    let was = state.rate;
    let (rate, pull) = state.motion.step(now, &hand);
    state.rate = rate;
    if state.loose.is_none() {
        let Some(flick) = state.motion.flick().filter(|_| !catches) else { return };
        vr::log_msg(&format!("vr: pistol loose on the finger, flicked with {flick:.1} rad/s"));
        state.loose = Some(Loose::new(flick));
        vr::pulse(1, 0.35, 25);
    }
    let Some(loose) = &mut state.loose else { return };
    LOOSE.store(now_ms(), Relaxed);
    if catches {
        loose.catch();
    }
    let axis = |v: V| qrot(hand.at.rotation, qrot(hand.holds, v));
    let force = add(pull, [0.0, 0.0, -GRAVITY]);
    let force = [dot(force, axis([1.0, 0.0, 0.0])), dot(force, axis([0.0, 0.0, 1.0]))];
    let half = |l: &Loose| (l.turned / (TAU * 0.5)).floor() as i32;
    let side = half(loose);
    if !loose.step(dt, rate, was, force) {
        vr::log_msg("vr: pistol back in the hand");
        state.loose = None;
        vr::pulse(1, 0.6, 40);
    } else if half(loose) != side && loose.speed.abs() > 5.0 {
        vr::pulse(1, 0.15, 12);
    }
}

/// `rows` of the weapon turned about the finger in its trigger guard, at `pivot` on the weapon
/// (+X muzzle, +Y left, +Z up).
pub(super) fn turn(rows: Matrix, pivot: V, angle: f32, open: f32) -> Matrix {
    let Some(left) = unit(xyz(rows[1])) else { return rows };
    // Up is ahead turned about the weapon's right.
    let q = turn_about(scale(left, -1.0), (angle % TAU).to_degrees());
    let arm = (0..3).fold([0.0; 3], |s, i| add(s, scale(xyz(rows[i]), pivot[i])));
    let mut out = rows;
    for row in &mut out[..3] {
        let axis = qrot(q, xyz(*row));
        row[..3].copy_from_slice(&axis);
    }
    // Out of the palm by a little, where the thumb is not in its way.
    let by = add(sub(arm, qrot(q, arm)), scale(left, 0.018 * open));
    for i in 0..3 {
        out[3][i] += by[i];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: V = [0.0, 0.0, 1.0];
    /// The pistol straight in the hand: its up is the hand's, its left against the hand's right.
    fn straight() -> Q {
        qfrom_columns([1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0])
    }

    /// A hand that turns the barrel by `deg` within `ms` and moves by `along`, then rests.
    fn flicked(deg: f32, ms: u64, along: V, about: V) -> Option<f32> {
        let mut motion = Motion::default();
        let t0 = Instant::now();
        (0..60).find_map(|i| {
            let t = i * 14;
            let u = ((t as f32 - 200.0) / ms as f32).clamp(0.0, 1.0);
            let u = u * u * (3.0 - 2.0 * u);
            let at = Target { wrist: scale(along, u), rotation: turn_about(about, deg * u) };
            motion.step(t0 + Duration::from_millis(t), &Hand { at, holds: straight(), finger: [0.12, 0.05, 0.0] });
            motion.flick()
        })
    }

    #[test]
    fn a_flick_of_the_wrist_is_told_from_a_pistol_lifted_and_a_look_round() {
        let up = flicked(65.0, 150, [0.02, 0.05, 0.0], RIGHT).unwrap();
        assert!(up > FLICK, "{up}");
        assert!(flicked(-65.0, 150, [0.02, -0.05, 0.0], RIGHT).unwrap() < -FLICK);
        // From the hip to the eye; slowly; to the side.
        assert!(flicked(90.0, 220, [0.25, 0.45, 0.0], RIGHT).is_none());
        assert!(flicked(65.0, 400, [0.0; 3], RIGHT).is_none());
        assert!(flicked(80.0, 150, [0.0; 3], [0.0, 1.0, 0.0]).is_none());
    }

    /// Loose on a still hand for `secs`, the barrel level.
    fn hang(flick: f32, secs: f32) -> (Loose, f32) {
        let mut l = Loose::new(flick);
        let mut most = 0.0f32;
        for _ in 0..(secs / 0.018) as usize {
            l.step(0.018, 0.0, 0.0, [0.0, -GRAVITY]);
            most = most.max(l.turned.abs());
            assert!(l.speed.abs() <= MOST && l.turned.is_finite());
        }
        (l, most / TAU)
    }

    #[test]
    fn a_harder_flick_turns_it_more_often_and_then_it_hangs_by_its_weight() {
        let [light, medium, hard] = [9.0, 13.0, 18.0].map(|f| hang(f, 8.0).1);
        assert!((1.0..3.0).contains(&light), "{light}");
        assert!(medium > light + 0.8 && hard > medium + 0.8 && hard < 12.0, "{light} {medium} {hard}");
        assert!(hang(-13.0, 8.0).0.turned < 0.0);
        // Its weight under the finger.
        let mut l = Loose::new(9.0);
        for _ in 0..2000 {
            l.still = 0.0;
            l.step(0.018, 0.0, 0.0, [0.0, -GRAVITY]);
        }
        let (s, c) = l.turned.sin_cos();
        assert!(WEIGHT[0] * s + WEIGHT[1] * c < -0.030 && l.speed.abs() < 0.3, "{l:?}");
    }

    #[test]
    fn it_comes_home_when_it_is_caught_and_when_it_has_hung_for_long() {
        for (flick, after) in [(13.0, 0.2), (-13.0, 0.3), (9.0, 6.0)] {
            let mut l = hang(flick, after).0;
            l.catch();
            let mut t = 0.0;
            while l.step(0.018, 0.0, 0.0, [0.0, -GRAVITY]) {
                t += 0.018;
                assert!(t < 0.25, "{t}");
            }
            assert!((l.turned / TAU - (l.turned / TAU).round()).abs() < 1e-3 && l.opened() < 0.01, "{l:?}");
        }
        let mut l = Loose::new(9.0);
        assert!((0..2000).any(|_| !l.step(0.018, 0.0, 0.0, [0.0, -GRAVITY])));
    }

    #[test]
    fn it_turns_about_the_finger_with_the_barrel_up_first() {
        // The barrel along +X, its left +Y, up +Z, drawn a tenth larger.
        let rows = [[1.1, 0.0, 0.0, 0.0], [0.0, 1.1, 0.0, 0.0], [0.0, 0.0, 1.1, 0.0], [5.0, 6.0, 7.0, 0.0]];
        let pivot = [0.03, 0.0, 0.01];
        let at = |m: &Matrix, p: V| (0..3).fold(xyz(m[3]), |s, i| add(s, scale(xyz(m[i]), p[i])));
        let out = turn(rows, pivot, 0.5, 0.0);
        assert!(length(sub(at(&out, pivot), at(&rows, pivot))) < 1e-5);
        assert!(out[0][2] > 0.4 && out[0][0] > 0.8, "{out:?}");
        let whole = turn(rows, pivot, TAU, 0.0);
        assert!(whole.iter().flatten().zip(rows.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-4));
    }
}
