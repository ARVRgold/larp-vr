//! Gestures to people (`hand_gestures`): a wave greets who the player looks at, and a raised middle
//! finger taunts them. The title does both itself, for somebody it has in focus: that is the left
//! trigger, and then A or X. The middle finger is off the grip then and the index finger on the
//! trigger, just as they are on the real hand.
use super::*;
use std::sync::atomic::AtomicU32;

/// How near they are (m), and how far beside where the player looks: at once, and more for each
/// metre they are away.
const WITHIN: f32 = 9.0;
const BESIDE: [f32; 2] = [0.5, 0.25];
/// A raised hand: its middle no further below the eyes, and this far ahead of them (m); its fingers
/// point up at least this much.
const BELOW: f32 = 0.45;
const AHEAD: f32 = 0.12;
const UPRIGHT: f32 = 0.45;
/// A swing of a wave (m, at the fingertips), how many make one, and how long each may take.
const SWING: f32 = 0.06;
const SWINGS: u32 = 3;
const SLOWEST: Duration = Duration::from_millis(700);
const TIPS: f32 = 0.15;
/// The finger stands this long before it says something.
const STANDS: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Says {
    Hello,
    Finger,
}

/// A hand as the player has it: from the eyes to the right, up and back, level. `forward` is along
/// the fingers, `back` out of the back of the hand.
#[derive(Clone, Copy)]
struct Hand {
    at: V,
    forward: V,
    back: V,
    trigger: f32,
    squeeze: f32,
}

impl Hand {
    /// From the head's axes, which are pitched up by `pitch`.
    fn new(side: usize, g: &vr::GripSample, pitch: f32, trigger: f32, squeeze: f32) -> Self {
        let (s, c) = pitch.sin_cos();
        let level = |[x, y, z]: V| [x, y * c - z * s, y * s + z * c];
        let back = scale(cross(g.forward, g.up), if side == 0 { -1.0 } else { 1.0 });
        Self { at: level(g.offset), forward: level(g.forward), back: level(back), trigger, squeeze }
    }

    fn raised(&self) -> bool {
        self.at[1] > -BELOW && self.at[2] < -AHEAD && self.forward[1] > UPRIGHT
    }

    /// Where the fingertips are from side to side, of an open hand held up.
    fn waves(&self) -> Option<f32> {
        (self.raised() && self.trigger < 0.2 && self.squeeze < 0.25).then_some(self.at[0] + TIPS * self.forward[0])
    }

    /// Its back is to the others and the grip open: pulled now, the trigger is for the finger.
    fn poised(&self) -> bool {
        self.raised() && self.forward[1] > 0.6 && self.squeeze < 0.35 && self.back[2] < -0.4
    }

    fn finger(&self) -> bool {
        self.poised() && self.trigger > 0.5
    }
}

/// How often a hand went from side to side.
#[derive(Clone, Copy, Default)]
struct Wave {
    /// The furthest it was the way it goes now, and which way that is.
    furthest: Option<(f32, f32)>,
    swings: u32,
    last: Option<Instant>,
}

impl Wave {
    fn step(&mut self, tips: Option<f32>, now: Instant) -> bool {
        let Some(x) = tips else {
            *self = Self::default();
            return false;
        };
        if self.last.is_some_and(|at| now.saturating_duration_since(at) > SLOWEST) {
            (self.swings, self.last) = (0, None);
        }
        let (at, way) = self.furthest.get_or_insert((x, 1.0));
        if (x - *at) * *way >= 0.0 {
            *at = x;
        } else if (x - *at).abs() > SWING {
            (*at, *way) = (x, -*way);
            self.swings += 1;
            self.last = Some(now);
        }
        let waved = self.swings > SWINGS;
        if waved {
            *self = Self::default();
        }
        waved
    }
}

/// What the title is given for it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Nothing,
    /// The left trigger, until the title has somebody in focus.
    Looks(Says, Instant),
    Speaks(Says, Instant),
    /// The left trigger again, so that they can answer.
    Stays(Instant),
    Rests(Instant),
}

impl Part {
    const FOCUS: [Duration; 2] = [Duration::from_millis(350), Duration::from_millis(1500)];
    /// The title misses some shorter presses.
    const PRESS: Duration = Duration::from_millis(220);
    const ANSWER: Duration = Duration::from_millis(700);
    const AGAIN: Duration = Duration::from_millis(1200);

    /// `says`: a gesture that somebody can see. `focus`: the title looks at somebody.
    fn step(self, says: Option<Says>, focus: bool, now: Instant) -> Self {
        let past = |at: Instant| now.saturating_duration_since(at);
        match self {
            Self::Nothing => says.map_or(self, |s| Self::Looks(s, now)),
            Self::Looks(s, at) if focus && past(at) >= Self::FOCUS[0] => Self::Speaks(s, now),
            Self::Looks(_, at) if past(at) >= Self::FOCUS[1] => Self::Rests(now),
            Self::Speaks(_, at) if past(at) >= Self::PRESS => Self::Stays(now),
            Self::Stays(at) if past(at) >= Self::ANSWER => Self::Rests(now),
            Self::Rests(at) if past(at) >= Self::AGAIN => Self::Nothing,
            _ => self,
        }
    }

    fn keys(self) -> u32 {
        match self {
            Self::Nothing | Self::Rests(_) => 0,
            Self::Looks(..) | Self::Stays(_) => TRIGGER,
            Self::Speaks(Says::Hello, _) => TRIGGER | HELLO,
            Self::Speaks(Says::Finger, _) => TRIGGER | TAUNT,
        }
    }
}

/// For the pad: the left trigger, A and X.
pub const TRIGGER: u32 = 1;
pub const HELLO: u32 = 2;
pub const TAUNT: u32 = 4;

struct Store {
    waves: [Wave; 2],
    finger: [Option<Instant>; 2],
    part: Part,
    names: people::Names,
}
static STORE: LazyLock<Mutex<Store>> = LazyLock::new(|| Mutex::new(Store { waves: [Wave::default(); 2], finger: [None; 2], part: Part::Nothing, names: people::Names::default() }));
static KEYS: AtomicU32 = AtomicU32::new(0);
static SHOWN: AtomicU32 = AtomicU32::new(0);
/// The hands whose trigger the title does not get.
static TAKEN: AtomicU32 = AtomicU32::new(0);
static TICKED: AtomicU64 = AtomicU64::new(0);
static FOCUSES: AtomicU64 = AtomicU64::new(0);

fn fresh(at: &AtomicU64, ms: u64) -> bool {
    let at = at.load(Acquire);
    at != 0 && now_ms().saturating_sub(at) < ms
}

/// What a gesture presses now: [`TRIGGER`], [`HELLO`], [`TAUNT`].
pub fn keys() -> u32 {
    if fresh(&TICKED, 300) { KEYS.load(Acquire) } else { 0 }
}

/// That hand (0 left, 1 right) shows the middle finger.
pub fn finger(side: usize) -> bool {
    fresh(&TICKED, 300) && SHOWN.load(Acquire) & 1 << side != 0
}

/// Its trigger is for that. The title would take hold of who stands there at the first of a pull, so
/// it is known before.
pub fn takes_trigger(side: usize) -> bool {
    fresh(&TICKED, 300) && TAKEN.load(Acquire) & 1 << side != 0
}

/// The pad: with empty hands on foot the left trigger is the title's focus on somebody.
pub fn sent(left_trigger: f32) {
    if left_trigger > 0.3 && !vr::in_vehicle() && vr::current_weapon() == 0 && !fish::held_by(0) {
        FOCUSES.store(now_ms(), Release);
    }
}

/// The title keeps its look on somebody because the player asked for it: that takes neither the arms
/// nor the view from them.
pub fn focuses() -> bool {
    fresh(&FOCUSES, 400)
}

/// Whether somebody at `to`, seen from the eyes, is about where they look.
fn seen([x, y, z]: V, ahead: V) -> bool {
    let along = x * ahead[0] + y * ahead[1];
    let beside = (x * ahead[1] - y * ahead[0]).abs();
    (0.4..WITHIN).contains(&along) && beside < BESIDE[0] + BESIDE[1] * along && (-2.6..1.2).contains(&z)
}

fn somebody(base: usize, frame: &Frame, names: &mut people::Names) -> bool {
    let eye = world(frame.view[3]);
    let Some(ahead) = unit([frame.view[1][0], frame.view[1][1], 0.0]) else { return false };
    let Some(pool) = grab::Pool::at(base + people::PEOPLE) else { return false };
    let mut near = Vec::new();
    pool.near(0..pool.slots, &[eye], WITHIN + 2.0, &mut near);
    near.iter().any(|t| {
        t.at != frame.player
            && read::<[f32; 4]>(t.at + 0x70).is_some_and(|at| seen(sub(world(at), eye), ahead))
            && !people::is_out(base, t.at)
            && names.person(t.at)
    })
}

/// After the title's own tick, on its thread.
pub fn tick() {
    let base = BASE.load(Acquire);
    let on = base != 0 && vr::hand_gestures() != 0 && !vr::in_vehicle() && !vr::in_cutscene() && !vr::menu_open() && !vr::radial_wheel_open()
        && vr::current_weapon() == 0 && !fish::held_by(0) && !phone_out() && !people::carries() && climb::pushes().is_none() && swim::pushes().is_none();
    let Ok(mut store) = STORE.try_lock() else { return };
    let s = &mut *store;
    let now = Instant::now();
    let cs = vr::playing_state();
    let hands = vr::grip_samples().filter(|_| on && cs.active);
    let pitch = vr::head_drive_state().pitch;
    let hands: [Option<Hand>; 2] = std::array::from_fn(|k| {
        let g = hands?[k].filter(|_| !grab::holds(k) && !people::holds(k))?;
        Some(Hand::new(k, &g, pitch, [cs.left_trigger, cs.right_trigger][k], cs.squeeze[k]))
    });
    // Two fists before the face are a guard.
    let shown = hands.map(|h| h.is_some_and(|h| h.finger()));
    let shown = if shown == [true; 2] { [false; 2] } else { shown };
    let mut says = None;
    for k in 0..2 {
        if s.waves[k].step(hands[k].and_then(|h| h.waves()), now) {
            says = Some(Says::Hello);
        }
        let since = shown[k].then(|| *s.finger[k].get_or_insert(now));
        s.finger[k] = since;
        if since.is_some_and(|at| now.saturating_duration_since(at) >= STANDS) {
            says = Some(Says::Finger);
        }
    }
    if s.part == Part::Nothing && says.is_some() {
        let frame = (*ACTOR.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.when.elapsed() < Duration::from_millis(300));
        says = says.filter(|_| frame.is_some_and(|f| somebody(base, &f, &mut s.names)));
        if let Some(says) = says {
            static SAID: AtomicUsize = AtomicUsize::new(0);
            if SAID.fetch_add(1, Relaxed) < 60 {
                vr::log_msg(&format!("vr: gesture: {says:?}"));
            }
        }
    }
    let was = s.part;
    s.part = if on { s.part.step(says, crate::mouselook::look_locked(), now) } else { Part::Nothing };
    if matches!((was, s.part), (Part::Looks(..), Part::Speaks(..))) {
        shown.iter().position(|&f| f).map_or_else(|| (0..2).for_each(|k| vr::pulse(k, 0.3, 40)), |k| vr::pulse(k, 0.5, 60));
    }
    KEYS.store(s.part.keys(), Release);
    SHOWN.store(u32::from(shown[0]) | u32::from(shown[1]) << 1, Release);
    let had = TAKEN.load(Acquire);
    let taken = |k: usize| hands[k].is_some_and(|h| if had & 1 << k != 0 { h.poised() || h.trigger > 0.1 } else { h.poised() && h.trigger < 0.1 });
    TAKEN.store(u32::from(taken(0)) | u32::from(taken(1)) << 1, Release);
    TICKED.store(now_ms(), Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::FRAC_1_SQRT_2 as H;

    fn hand(side: usize, at: V, forward: V, up: V, trigger: f32, squeeze: f32) -> Hand {
        Hand::new(side, &vr::GripSample { offset: at, forward, up }, 0.0, trigger, squeeze)
    }

    #[test]
    fn a_raised_hand_with_its_back_to_them_and_the_trigger_pulled_is_the_finger() {
        // Fingers up; the thumb of a hand whose back is to the others points away from the body.
        let (up, at) = ([0.0, 1.0, 0.0], [0.1, -0.15, -0.4]);
        for (side, thumb) in [(1, [1.0, 0.0, 0.0]), (0, [-1.0, 0.0, 0.0])] {
            assert!(hand(side, at, up, thumb, 1.0, 0.0).finger(), "{side}");
            // The palm to them, the grip closed, and the trigger let go.
            assert!(!hand(side, at, up, scale(thumb, -1.0), 1.0, 0.0).finger());
            assert!(!hand(side, at, up, thumb, 1.0, 0.9).finger() && !hand(side, at, up, thumb, 0.0, 0.0).finger());
            // Down at the hip, and pointing ahead as with a gun.
            assert!(!hand(side, [0.2, -0.7, -0.3], up, thumb, 1.0, 0.0).finger());
            assert!(!hand(side, at, [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], 1.0, 0.0).finger());
        }
        // The head looks down: the hand is still upright.
        let g = vr::GripSample { offset: [0.1, 0.1, -0.4], forward: [0.0, H, H], up: [1.0, 0.0, 0.0] };
        assert!(Hand::new(1, &g, -std::f32::consts::FRAC_PI_4, 1.0, 0.0).finger());
    }

    #[test]
    fn a_wave_goes_from_side_to_side_a_few_times() {
        let t = Instant::now();
        let run = |width: f32, period: f32, secs: f32| {
            let mut w = Wave::default();
            (0..(secs * 60.0) as u32).any(|i| {
                let s = i as f32 / 60.0;
                w.step(Some(0.2 + 0.5 * width * (s / period * std::f32::consts::TAU).sin()), t + Duration::from_secs_f32(s))
            })
        };
        assert!(run(0.16, 0.6, 1.6) && run(0.10, 0.4, 1.2));
        // A hand that trembles, one that is only raised, and one that wanders about.
        assert!(!run(0.04, 0.3, 5.0) && !run(0.3, 4.0, 1.5) && !run(0.4, 3.0, 9.0));
        // One that closes or sinks in between starts again.
        let mut w = Wave::default();
        assert!(!(0..200u32).any(|i| w.step((i % 20 != 0).then_some(if i / 10 % 2 == 0 { 0.0 } else { 0.2 }), t + Duration::from_millis(u64::from(i) * 16))));
    }

    #[test]
    fn the_title_looks_at_them_first_and_then_it_is_said_once() {
        let t = Instant::now();
        let run = |focus: u64| {
            let mut part = Part::Nothing;
            (0..300u64).map(|i| {
                let ms = i * 10;
                part = part.step((ms < 100).then_some(Says::Hello), ms >= focus && ms < 2000, t + Duration::from_millis(ms));
                part.keys()
            }).collect::<Vec<_>>()
        };
        let keys = run(250);
        assert_eq!(keys[0], TRIGGER);
        let hello = keys.iter().filter(|k| **k == TRIGGER | HELLO).count();
        assert!((20..=24).contains(&hello), "{hello}");
        let first = keys.iter().position(|k| k & HELLO != 0).unwrap();
        assert!((34..=37).contains(&first) && keys[first + hello + 40] == TRIGGER && *keys.last().unwrap() == 0);
        // Nobody comes into focus: A would be a jump.
        assert!(run(5000).iter().all(|k| k & HELLO == 0));
    }

    #[test]
    fn only_who_the_player_looks_at_is_greeted() {
        let north = [0.0, 1.0, 0.0];
        assert!(seen([0.3, 2.0, -0.6], north) && seen([1.8, 6.0, -0.6], north));
        assert!(!seen([2.0, 2.0, -0.6], north) && !seen([0.0, -2.0, -0.6], north) && !seen([0.0, 12.0, -0.6], north) && !seen([0.0, 3.0, 4.0], north));
    }
}
