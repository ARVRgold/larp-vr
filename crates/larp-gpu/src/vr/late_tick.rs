//! Low Input Delay: starts each game tick as late as the render thread allows.
//!
//! In Native Stereo the render thread needs both eyes' lists for one tick, several times what the
//! update thread needs to simulate it. The update thread therefore read the head, the hands and the
//! sticks, simulated, and then stood at the frame flip with a finished frame whose input aged until
//! the render thread took it. Here the same wait is made before the tick, so nothing is read early
//! and the render thread still finds its next frame ready when it ends a pair.
//!
//! How long a tick needs is not known in advance and changes with the scene, so it is steered by
//! what happened: a flip that came after the pair's end was late and moves the start earlier at once,
//! one that waited for the pair moves it later by a little.
use super::vr_log;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

static ON: AtomicU32 = AtomicU32::new(0);
pub fn late_tick() -> u32 {
    ON.load(Relaxed)
}
pub fn set_late_tick(n: u32) {
    ON.store(n.min(1), Relaxed)
}

/// Microseconds since the first event.
type Us = i64;

/// The start before anything was learnt: longer than a tick, so the first held ticks are on time.
const FIRST_LEAD: Us = 16_000;
/// A flip this long after the pair's end kept the render thread waiting.
const LATE: Us = 100;
/// The start moves earlier by the lateness up to this, so that one hitch does not undo the rest, and
/// later by [`EASE`] a tick: about one tick in thirty is a millisecond late.
const PULL: Us = 3_000;
const EASE: Us = 35;
/// A tick that was not held and still came on time shows how long a start is early enough: the
/// start moves back towards that by up to this a tick, to [`MARGIN`] past it. Without it a hitch
/// that moved the start before anything could be held would switch the wait off for good.
const REOPEN: Us = 250;
const MARGIN: Us = 1_000;
/// Pairs in a row before a tick is held, and how long one may take to begin.
const STEADY: u32 = 6;
const BEGINS: Us = 20_000;
/// No tick is held longer than this, whatever the pair does.
const HOLD_MAX: Us = 100_000;
/// Holds in a row that ended there before no tick is held any more: the pair waits for the tick.
const STUCK: u32 = 3;

/// The median of the newest few durations.
#[derive(Default)]
struct Recent {
    of: [Us; 9],
    count: usize,
}
impl Recent {
    fn push(&mut self, v: Us) {
        self.of[self.count % 9] = v;
        self.count += 1;
    }
    fn median(&self) -> Option<Us> {
        let n = self.count.min(9);
        let mut v = self.of;
        v[..n].sort_unstable();
        (n >= 3).then(|| v[n / 2])
    }
}

#[derive(Default)]
struct Report {
    ticks: u32,
    late: u32,
    held: Vec<Us>,
}

struct Pacer {
    /// A frame was handed over and its pair has not ended.
    owed: bool,
    /// When the pair being recorded began, and when its first eye was presented.
    pair: Option<Us>,
    second: Option<Us>,
    /// When the last pair ended, until the flip it let go is seen.
    ended: Option<Us>,
    /// Flips in a row that became a pair.
    streak: u32,
    /// When the tick being run started, None while the option is off: nothing is learnt then.
    tick: Option<Us>,
    /// It was held: only then does a flip on time say that it could start later.
    held: bool,
    /// Holds in a row that ended at [`HOLD_MAX`].
    stuck: u32,
    /// How long a pair takes, and its second eye alone.
    whole: Recent,
    tail: Recent,
    /// How long before a pair's end the next tick starts.
    lead: Us,
    report: Report,
}

impl Pacer {
    const fn new() -> Self {
        Self {
            owed: false,
            pair: None,
            second: None,
            ended: None,
            streak: 0,
            tick: None,
            held: false,
            stuck: 0,
            whole: Recent {
                of: [0; 9],
                count: 0,
            },
            tail: Recent {
                of: [0; 9],
                count: 0,
            },
            lead: FIRST_LEAD,
            report: Report {
                ticks: 0,
                late: 0,
                held: Vec::new(),
            },
        }
    }

    /// The update thread hands over a finished frame.
    fn flipped(&mut self, now: Us) {
        if self.owed {
            // The last frame was not drawn as a pair: a menu, a loading screen, another mode.
            self.streak = 0;
        } else if let Some(ended) = self.ended.take()
            && let Some(tick) = self.tick
            && self.streak >= STEADY
        {
            let late = now - ended;
            self.report.ticks += 1;
            if late > LATE {
                self.report.late += 1;
                self.lead += late.min(PULL);
            } else if self.held {
                self.lead -= EASE;
            } else {
                let enough = ended - tick - MARGIN;
                self.lead = self.lead.min(enough.max(self.lead - REOPEN));
            }
            self.lead = self
                .lead
                .clamp(0, self.whole.median().unwrap_or(FIRST_LEAD));
        }
        (self.owed, self.pair, self.second, self.held) = (true, None, None, false);
        self.tick = None;
    }

    /// The tick asked for at `asked` starts at `now`.
    fn started(&mut self, asked: Us, now: Us) {
        self.held = now > asked;
        self.tick = Some(now);
        if self.held {
            self.report.held.push(now - asked);
            if now - asked >= HOLD_MAX {
                self.stuck += 1;
                self.streak = 0;
            } else if self.stuck < STUCK {
                self.stuck = 0;
            }
        }
    }

    fn pair_begins(&mut self, now: Us) {
        self.pair = self.owed.then_some(now);
    }

    fn first_eye_presented(&mut self, now: Us) {
        self.second = self.pair.map(|_| now);
    }

    fn pair_ends(&mut self, now: Us) {
        if let Some(began) = self.pair.take() {
            self.whole.push(now - began);
            if let Some(second) = self.second.take() {
                self.tail.push(now - second);
            }
            self.streak = self.streak.saturating_add(1);
            self.ended = Some(now);
        }
        self.owed = false;
    }

    /// When a tick that could have started at `asked` starts, `None` for now. An event may move it.
    fn start(&self, asked: Us, now: Us) -> Option<Us> {
        if !self.owed || self.streak < STEADY || self.stuck >= STUCK {
            return None;
        }
        let (whole, tail) = (self.whole.median()?, self.tail.median()?);
        let at = match (self.pair, self.second) {
            (None, _) => (asked + BEGINS).min(asked + HOLD_MAX),
            (Some(_), Some(second)) => second + tail - self.lead,
            // The second eye is still to come whole, however long the first one takes.
            (Some(began), None) if self.lead < tail => {
                (began + whole - self.lead).max(now + (tail - self.lead).max(500))
            }
            (Some(began), None) => began + whole - self.lead,
        };
        let at = at.min(asked + HOLD_MAX);
        (at > now).then_some(at)
    }

    fn line(&mut self) -> Option<String> {
        if self.report.ticks < 512 {
            return None;
        }
        let Report {
            ticks,
            late,
            mut held,
        } = std::mem::take(&mut self.report);
        held.sort_unstable();
        let ms = |v: Us| v as f64 / 1000.0;
        let at = |q: usize| held.get(held.len() * q / 100).copied().unwrap_or(0);
        Some(format!(
            "vr: low input delay: {} of {ticks} ticks held, p50 {:.1} ms p95 {:.1} ms; start {:.1} ms before the pair's end; late {:.1}%",
            held.len(),
            ms(at(50)),
            ms(at(95)),
            ms(self.lead),
            f64::from(late) * 100.0 / f64::from(ticks),
        ))
    }
}

static PACER: Mutex<Pacer> = Mutex::new(Pacer::new());
static CHANGED: Condvar = Condvar::new();

fn now() -> Us {
    static FIRST: OnceLock<Instant> = OnceLock::new();
    FIRST.get_or_init(Instant::now).elapsed().as_micros() as Us
}
fn pacer() -> MutexGuard<'static, Pacer> {
    PACER.lock().unwrap_or_else(|e| e.into_inner())
}
fn event(f: impl FnOnce(&mut Pacer, Us)) {
    f(&mut pacer(), now());
    CHANGED.notify_all();
}

/// The render thread: a stereo pair begins, its first eye is presented, both are.
pub(super) fn pair_begins() {
    event(Pacer::pair_begins);
}
pub(super) fn first_eye_presented() {
    event(Pacer::first_eye_presented);
}
pub(super) fn pair_ends() {
    event(Pacer::pair_ends);
}

/// The update thread hands a finished frame to the render thread.
pub fn frame_flipped() {
    if super::active() {
        pacer().flipped(now());
    }
}

/// The update thread is about to run a game tick: waits until it is time to.
pub fn before_tick() {
    if late_tick() == 0 || !super::active() || !super::native_stereo() {
        return;
    }
    let mut p = pacer();
    let asked = now();
    let mut t = asked;
    while let Some(at) = p.start(asked, t) {
        let left = Duration::from_micros((at - t) as u64);
        // A timed wait on a condition ends up to a scheduler tick late. The last stretch is slept.
        const COARSE: Duration = Duration::from_millis(2);
        if left > COARSE {
            p = CHANGED
                .wait_timeout(p, left - COARSE)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        } else {
            drop(p);
            std::thread::sleep(left);
            p = pacer();
        }
        t = now();
    }
    let stuck = p.stuck;
    p.started(asked, t);
    let line = if stuck < STUCK && p.stuck == STUCK {
        Some("vr: low input delay: off until the next start, the picture was waiting for the tick".to_owned())
    } else {
        p.line()
    };
    drop(p);
    if let Some(line) = line {
        vr_log(&line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two threads as the title runs them: the update thread needs `work` for a tick and hands
    /// the frame over once the pair before has ended; the render thread needs `first` + `second`.
    struct Sim {
        p: Pacer,
        tick: Us,
        ended: Us,
        hold: bool,
    }
    struct Step {
        /// From the start of a tick to its flip, and how long the render thread stood without a frame.
        age: Us,
        idle: Us,
    }
    impl Sim {
        fn new(hold: bool) -> Self {
            Self {
                p: Pacer::new(),
                tick: 0,
                ended: 0,
                hold,
            }
        }
        fn step(&mut self, work: Us, first: Us, second: Us) -> Step {
            let flip = (self.tick + work).max(self.ended);
            let (age, idle) = (flip - self.tick, flip - self.ended);
            self.p.flipped(flip);
            // The next tick could start when the lists are built, which is when the pair begins.
            let begins = flip + 4_000;
            let asked = begins;
            let (present, end) = (begins + first, begins + first + second);
            let mut t = asked;
            let mut events = [(begins, 0), (present, 1), (end, 2)].into_iter().peekable();
            let mut wake = None;
            loop {
                while let Some(&(at, what)) = events.peek() {
                    if at > t {
                        break;
                    }
                    match what {
                        0 => self.p.pair_begins(at),
                        1 => self.p.first_eye_presented(at),
                        _ => self.p.pair_ends(at),
                    }
                    events.next();
                }
                if wake.is_none() {
                    match self.p.start(asked, t).filter(|_| self.hold) {
                        None => {
                            // Off, the title starts its tick without asking.
                            if self.hold {
                                self.p.started(asked, t);
                            }
                            wake = Some(t);
                        }
                        Some(at) => {
                            t = events.peek().map_or(at, |e| e.0.min(at));
                            continue;
                        }
                    }
                }
                match events.peek() {
                    Some(e) => t = e.0,
                    None => break,
                }
            }
            (self.tick, self.ended) = (wake.unwrap(), end);
            Step { age, idle }
        }
    }

    fn settled(
        work: impl Fn(u32) -> Us,
        first: impl Fn(u32) -> Us,
        second: Us,
        hold: bool,
    ) -> (f64, f64) {
        let mut s = Sim::new(hold);
        let (mut age, mut idle) = (0, 0);
        for i in 0..2_000 {
            let r = s.step(work(i), first(i), second);
            if i >= 1_000 {
                (age, idle) = (age + r.age, idle + r.idle);
            }
        }
        (age as f64 / 1e6, idle as f64 / 1e6)
    }
    /// A repeatable spread of -1..1.
    fn noise(i: u32) -> f64 {
        f64::from(i.wrapping_mul(2_654_435_761) >> 16) / 32_767.5 - 1.0
    }

    #[test]
    fn a_steady_scene_loses_the_wait_and_no_speed() {
        let run = |hold| settled(|_| 10_500, |_| 24_000, 14_000, hold);
        let (stock, _) = run(false);
        let (held, idle) = run(true);
        assert!(stock > 37.0, "{stock}");
        assert!(held < 11.5, "{held}");
        assert!(idle < 0.1, "{idle}");
    }

    #[test]
    fn an_uneven_scene_costs_under_one_percent() {
        let run = |hold| {
            settled(
                |i| 10_500 + (noise(i) * 1_000.0) as Us,
                |i| 24_000 + (noise(i ^ 77) * 3_000.0) as Us,
                14_000,
                hold,
            )
        };
        let (stock, _) = run(false);
        let (held, idle) = run(true);
        assert!(stock - held > 22.0, "{stock} {held}");
        assert!(idle < 0.42, "{idle}");
    }

    #[test]
    fn a_tick_longer_than_the_second_eye_starts_during_the_first() {
        let (held, idle) = settled(|_| 20_000, |_| 24_000, 14_000, true);
        assert!(held < 21.5, "{held}");
        assert!(idle < 0.1, "{idle}");
    }

    #[test]
    fn a_tick_longer_than_the_pair_is_never_held_back() {
        let (stock, before) = settled(|_| 50_000, |_| 24_000, 14_000, false);
        let (held, idle) = settled(|_| 50_000, |_| 24_000, 14_000, true);
        assert!((held - stock).abs() < 0.2, "{held} {stock}");
        assert!(idle - before < 0.4, "{idle} {before}");
    }

    #[test]
    fn a_heavier_scene_is_followed_within_a_few_ticks() {
        let mut s = Sim::new(true);
        for _ in 0..1_000 {
            s.step(8_000, 24_000, 14_000);
        }
        let late = (0..40)
            .map(|_| s.step(13_000, 24_000, 14_000).idle)
            .filter(|&i| i > 300)
            .count();
        assert!(late <= 6, "{late}");
    }

    #[test]
    fn a_long_hitch_does_not_switch_the_wait_off() {
        let mut s = Sim::new(true);
        for i in 0..1_200 {
            // Two seconds of ticks longer than a pair in between, as while a new area loads.
            let work = if (400..450).contains(&i) { 60_000 } else { 10_500 };
            s.step(work, 24_000, 14_000);
        }
        let age = s.step(10_500, 24_000, 14_000).age;
        assert!(age < 12_500, "{age}");
    }

    #[test]
    fn ticks_while_off_teach_nothing() {
        let mut s = Sim::new(false);
        for _ in 0..1_000 {
            s.step(10_000, 24_000, 14_000);
        }
        assert_eq!(s.p.lead, FIRST_LEAD);
    }

    #[test]
    fn ticks_are_not_held_outside_stereo_pairs() {
        let mut p = Pacer::new();
        for i in 0..20 {
            p.flipped(i * 10_000);
            assert_eq!(p.start(i * 10_000, i * 10_000), None);
        }
    }

    #[test]
    fn a_mono_frame_lets_go_and_pairs_take_hold_again() {
        let mut s = Sim::new(true);
        for _ in 0..40 {
            s.step(10_000, 24_000, 14_000);
        }
        s.p.flipped(s.ended + 10);
        // The frame has no pair. Its tick waits no longer than a pair may take to begin.
        let t = s.ended + 20;
        assert_eq!(s.p.start(t, t), Some(t + BEGINS));
        assert_eq!(s.p.start(t, t + BEGINS), None);
        s.p.flipped(t + BEGINS);
        assert_eq!(s.p.start(t + BEGINS, t + BEGINS), None);
    }

    #[test]
    fn a_stuck_pair_never_holds_a_tick_past_the_limit() {
        let mut s = Sim::new(true);
        for _ in 0..1_000 {
            s.step(10_000, 24_000, 14_000);
        }
        let t = s.ended + 10;
        s.p.flipped(t);
        s.p.pair_begins(t);
        assert!(s.p.start(t, t + HOLD_MAX - 1).is_some());
        assert_eq!(s.p.start(t, t + HOLD_MAX), None);
    }

    #[test]
    fn a_pair_that_waits_for_the_tick_ends_the_holds() {
        let mut s = Sim::new(true);
        let mut holds = 0;
        for _ in 0..200 {
            s.step(10_000, 24_000, 14_000);
            let t = s.ended + 10;
            s.p.flipped(t);
            s.p.pair_begins(t);
            if s.p.start(t, t).is_some() {
                holds += 1;
                s.p.started(t, t + HOLD_MAX);
            } else {
                s.p.started(t, t);
            }
            s.p.first_eye_presented(t + HOLD_MAX);
            s.p.pair_ends(t + HOLD_MAX + 14_000);
            (s.tick, s.ended) = (t + HOLD_MAX, t + HOLD_MAX + 14_000);
        }
        assert_eq!((holds, s.p.stuck), (STUCK, STUCK));
    }
}
