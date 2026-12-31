//! The phone under a finger of the other hand (`phone_touch`). The title has the phone on the D-pad
//! and knows no touch: what is chosen on it goes with a finger that strokes the screen, as on the
//! touchpad of a remote control, a tap on the glass selects, and one on the phone's own button below
//! the glass goes back.
use super::*;
use std::collections::VecDeque;
use std::sync::atomic::AtomicU32;

/// The finger points when it is this near: before the glass, and past the phone's edges (m).
const NEAR: f32 = 0.13;
const ASIDE: f32 = 0.03;
/// It has let go this far before the glass, and is not on it any more this far behind it (m).
const LEAVES: f32 = 0.010;
const THROUGH: f32 = 0.06;
/// How far it goes for each step of what is chosen: one row of a list, on the title's own size of the
/// phone, so that the choice stays under the finger. And how far a tap may slip (m).
const STEP: f32 = 0.0152;
const STILL: f32 = 0.012;
/// The button is below this much of the half of the phone.
const BUTTON: f32 = 0.74;
const TAP: Duration = Duration::from_millis(600);
/// The title misses some shorter presses, and takes two without a gap for one.
const PRESS: Duration = Duration::from_millis(150);
const GAP: Duration = Duration::from_millis(70);
/// A quick stroke does not run on for long after it.
const WAITING: usize = 3;

/// What the title gets: the D-pad, A and B.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const SELECT: u32 = 16;
pub const BACK: u32 = 32;

/// The phone's screen in the world, the way up it is read.
struct Glass {
    middle: V,
    right: V,
    up: V,
    out: V,
    half: [f32; 2],
    /// How far a finger goes for a step.
    step: f32,
}

impl Glass {
    /// `rows`: the phone as it is drawn, `larger` by that much; `bounds` of its model; `above`: up
    /// in the player's view.
    fn new(rows: &Matrix, larger: f32, bounds: &[f32; 7], above: V) -> Option<Self> {
        let axes = [unit(xyz(rows[0]))?, unit(xyz(rows[1]))?, unit(xyz(rows[2]))?];
        // The furthest corner, and after the radius the middle.
        let half: V = std::array::from_fn(|i| (bounds[i] - bounds[4 + i]) * larger);
        let off: V = std::array::from_fn(|i| bounds[4 + i] * larger);
        let out = scale(axes[SCREEN.0], SCREEN.1);
        let middle = (0..3).fold(world(rows[3]), |p, i| add(p, scale(axes[i], off[i])));
        // Its camera is held on its side.
        let (long, wide) = (3 - SCREEN.0 - WIDTH, WIDTH);
        let (k, sign) = [(long, 1.0f32), (long, -1.0), (wide, 1.0), (wide, -1.0)]
            .into_iter()
            .max_by(|a, b| (dot(axes[a.0], above) * a.1).total_cmp(&(dot(axes[b.0], above) * b.1)))?;
        let up = scale(axes[k], sign);
        Some(Self { middle: add(middle, scale(out, half[SCREEN.0])), right: cross(up, out), up, out, half: [half[long + wide - k], half[k]], step: STEP * larger })
    }

    /// To the right and up from its middle, and before the glass.
    fn seen(&self, p: V) -> V {
        let d = sub(p, self.middle);
        [dot(d, self.right), dot(d, self.up), dot(d, self.out)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Finger {
    Away,
    Before,
    /// Where it was put down or made its last step, since when, and whether it made one.
    On([f32; 2], Instant, bool),
}

impl Finger {
    /// Only from the front does it touch the glass. What the title gets for it.
    fn step(&mut self, [x, y, before]: V, half: [f32; 2], step: f32, now: Instant) -> Option<u32> {
        let past = (x.abs() - half[0]).max(y.abs() - half[1]);
        let (next, key) = match *self {
            _ if past > ASIDE || !(-THROUGH..NEAR).contains(&before) => (Self::Away, None),
            Self::Away if before > 0.0 => (Self::Before, None),
            Self::Before if before <= 0.0 => (if past <= 0.0 { Self::On([x, y], now, false) } else { Self::Away }, None),
            Self::On(from, since, moved) => {
                let d = [x - from[0], y - from[1]];
                let far = d[0].abs().max(d[1].abs());
                if before > LEAVES {
                    let tap = !moved && far < STILL && now.saturating_duration_since(since) < TAP;
                    // Upright only: the camera is held on its side, with the button to the right.
                    let button = half[1] > half[0] && from[1] < -BUTTON * half[1];
                    (Self::Before, tap.then_some(if button { BACK } else { SELECT }))
                } else if far < step {
                    (*self, None)
                } else if d[0].abs() > d[1].abs() {
                    (Self::On([from[0] + step * d[0].signum(), y], since, true), Some(if d[0] > 0.0 { RIGHT } else { LEFT }))
                } else {
                    (Self::On([x, from[1] + step * d[1].signum()], since, true), Some(if d[1] > 0.0 { UP } else { DOWN }))
                }
            }
            same => (same, None),
        };
        *self = next;
        key
    }
}

/// The presses one after another.
struct Presses {
    waiting: VecDeque<u32>,
    now: Option<(u32, Instant)>,
}

impl Presses {
    fn step(&mut self, now: Instant) -> u32 {
        if self.now.is_none_or(|(_, at)| now.saturating_duration_since(at) >= PRESS + GAP) {
            self.now = self.waiting.pop_front().map(|key| (key, now));
        }
        self.now.filter(|(_, at)| now.saturating_duration_since(*at) < PRESS).map_or(0, |(key, _)| key)
    }
}

struct Store {
    finger: Finger,
    presses: Presses,
}
static STORE: Mutex<Store> = Mutex::new(Store { finger: Finger::Away, presses: Presses { waiting: VecDeque::new(), now: None } });
/// When a finger was last near the phone, and of which hand: 1 left, 2 right.
static NEAR_AT: AtomicU64 = AtomicU64::new(0);
static NEAR_SIDE: AtomicU32 = AtomicU32::new(0);

/// That hand's finger is at the phone: it points, and its grip is only the fist behind it.
pub fn points(side: usize) -> bool {
    let at = NEAR_AT.load(Acquire);
    at != 0 && now_ms().saturating_sub(at) < 200 && NEAR_SIDE.load(Acquire) == side as u32 + 1
}

/// What the finger presses now.
pub fn keys() -> u32 {
    STORE.lock().unwrap_or_else(|e| e.into_inner()).presses.step(Instant::now())
}

/// The phone was drawn as `rows`; `tip` is where the index finger of the hand `side` ends when it points.
pub(super) fn over(entity: usize, rows: &Matrix, larger: f32, view: &Matrix, side: usize, tip: Option<V>) {
    let free = vr::phone_touch() != 0 && !vr::menu_open() && !vr::radial_wheel_open() && !grab::holds(side) && !people::holds(side)
        && !(side == 1 && if vr::in_vehicle() { weapon_out_in_vehicle() } else { vr::current_weapon() != 0 });
    let glass = || Glass::new(rows, larger, &read::<usize>(entity + 0x20).filter(|&p| p >= 65536).and_then(model_bounds)?, xyz(view[2]));
    let at = tip.filter(|_| free).and_then(|tip| glass().map(|g| (g.seen(tip), g.half, g.step)));
    if cfg!(feature = "lab") {
        static TOLD: AtomicU64 = AtomicU64::new(0);
        if now_ms().saturating_sub(TOLD.load(Relaxed)) > 250 {
            TOLD.store(now_ms(), Relaxed);
            vr::log_msg(&format!("vr: lab phone: free={free} side={side} tip={tip:.3?} glass={:.3?}", glass().map(|g| (tip.map(|t| g.seen(t)), g.half, g.middle, g.out))));
        }
    }
    let mut store = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let was = store.finger;
    let Some((seen, half, step)) = at else {
        store.finger = Finger::Away;
        return;
    };
    let key = store.finger.step(seen, half, step, Instant::now());
    if store.finger != Finger::Away {
        NEAR_SIDE.store(side as u32 + 1, Release);
        NEAR_AT.store(now_ms(), Release);
    }
    let touched = !matches!(was, Finger::On(..)) && matches!(store.finger, Finger::On(..));
    if touched || key.is_some_and(|k| k < SELECT) {
        vr::pulse(side, if touched { 0.4 } else { 0.25 }, 25);
    }
    if let Some(key) = key {
        if store.presses.waiting.len() < WAITING {
            store.presses.waiting.push_back(key);
        }
        static TOLD: AtomicUsize = AtomicUsize::new(0);
        if TOLD.fetch_add(1, Relaxed) < 60 {
            vr::log_msg(&format!("vr: phone touched: key={key} at={seen:.3?} of {half:.3?}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF: [f32; 2] = [0.045, 0.09];

    fn run(way: &[(u64, V)]) -> Vec<u32> {
        let (t, mut f) = (Instant::now(), Finger::Away);
        way.iter().filter_map(|&(ms, at)| f.step(at, HALF, 0.018, t + Duration::from_millis(ms))).collect()
    }

    #[test]
    fn a_tap_on_the_glass_selects() {
        assert_eq!(run(&[(0, [0.0, 0.0, 0.05]), (50, [0.0, 0.0, -0.004]), (150, [0.004, 0.003, -0.01]), (200, [0.004, 0.0, 0.02])]), [SELECT]);
        // The button below the glass, and a stroke that began there.
        assert_eq!(run(&[(0, [0.0, -0.075, 0.05]), (50, [0.0, -0.075, -0.004]), (150, [0.0, -0.072, 0.02])]), [BACK]);
        assert_eq!(run(&[(0, [0.0, -0.075, 0.05]), (50, [0.0, -0.075, -0.004]), (150, [0.0, -0.055, -0.004]), (200, [0.0, -0.055, 0.02])]), [UP]);
        // One that rests on it, one past its edge, one from behind, and one that only comes near.
        assert!(run(&[(0, [0.0, 0.0, 0.05]), (50, [0.0, 0.0, -0.004]), (900, [0.0, 0.0, 0.02])]).is_empty());
        assert!(run(&[(0, [0.06, 0.0, 0.05]), (50, [0.06, 0.0, -0.004]), (100, [0.06, 0.0, 0.02])]).is_empty());
        assert!(run(&[(0, [0.0, 0.0, -0.09]), (50, [0.0, 0.0, -0.01]), (100, [0.0, 0.0, 0.02])]).is_empty());
        assert!(run(&[(0, [0.0, 0.0, 0.05]), (50, [0.0, 0.0, 0.006]), (100, [0.0, 0.0, 0.05])]).is_empty());
        // It trembles on the glass: still one tap.
        assert_eq!(run(&[(0, [0.0, 0.0, 0.05]), (50, [0.0, 0.0, -0.001]), (80, [0.0, 0.0, 0.005]), (110, [0.0, 0.0, -0.001]), (160, [0.0, 0.0, 0.02])]), [SELECT]);
    }

    #[test]
    fn a_stroke_moves_a_step_at_a_time_and_selects_nothing() {
        let mut way = vec![(0, [-0.03, 0.0, 0.05])];
        way.extend((0..=10u8).map(|k| (50 + 20 * u64::from(k), [-0.03 + 0.005 * f32::from(k), 0.002, -0.004])));
        way.push((300, [0.02, 0.0, 0.03]));
        assert_eq!(run(&way), [RIGHT, RIGHT]);
        assert_eq!(run(&[(0, [0.0, 0.05, 0.05]), (50, [0.0, 0.05, -0.004]), (90, [0.003, 0.03, -0.004]), (120, [0.0, 0.03, 0.03])]), [DOWN]);
    }

    #[test]
    fn the_presses_come_one_after_another() {
        let t = Instant::now();
        let mut p = Presses { waiting: VecDeque::from([RIGHT, RIGHT]), now: None };
        let seen: Vec<u32> = (0..60u64).map(|k| p.step(t + Duration::from_millis(k * 10))).collect();
        assert!(seen[..15].iter().all(|k| *k == RIGHT) && seen[15..22].iter().all(|k| *k == 0) && seen[22..37].iter().all(|k| *k == RIGHT) && seen[37..].iter().all(|k| *k == 0));
    }

    #[test]
    fn the_screen_is_read_the_way_up_it_is_held() {
        // Upright before a player who looks north: the screen (its own -Y) to the south.
        let row = |v: V, w: f32| [v[0], v[1], v[2], w];
        let bounds = [0.04, 0.004, 0.09, 0.09, 0.0, 0.0, 0.01];
        let up = [0.0, 0.0, 1.0];
        let upright: Matrix = [row([1.0, 0.0, 0.0], 0.0), row([0.0, 1.0, 0.0], 0.0), row(up, 0.0), [5.0, 2.0, 1.0, 0.0]];
        let g = Glass::new(&upright, 1.25, &bounds, up).unwrap();
        let near = |a: V, b: V| length(sub(a, b)) < 1e-4;
        assert!(near(g.seen([5.02, 1.985, 1.0625]), [0.02, 0.05, 0.010]) && (g.half[0] - 0.05).abs() < 1e-5 && (g.half[1] - 0.10).abs() < 1e-5);
        // On its side, its top to the left.
        let side: Matrix = [row(up, 0.0), row([0.0, 1.0, 0.0], 0.0), row([-1.0, 0.0, 0.0], 0.0), [5.0, 2.0, 1.0, 0.0]];
        let g = Glass::new(&side, 1.0, &bounds, up).unwrap();
        assert!(near(g.seen([5.04, 1.986, 1.02]), [0.05, 0.02, 0.010]) && g.half[0] > g.half[1]);
    }
}
