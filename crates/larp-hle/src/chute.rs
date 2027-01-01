//! The parachute by hand (LarpCity VR, `hand_chute`). Falling with one on the back, a hand that
//! closes and pulls opens it. Under it each closed hand has a steering line: pulled down it turns to
//! that side, and both together brake. All of it goes to the title as its own buttons: A opens, the
//! triggers are the two lines, and the left stick pulled back brakes. They still work by themselves.

use super::*;
use std::sync::atomic::{AtomicU32, Ordering::AcqRel};

/// The title's tasks of somebody whose feet carry nothing, who falls with a parachute on the back,
/// and who hangs from it.
const AFLOAT: u64 = 19;
const FALLS: u64 = 24;
const HANGS: u64 = 68;
/// How often the title is asked, and how long the answer is good for.
const ASKS: Duration = Duration::from_millis(150);
const KNOWN_MS: u64 = 600;
/// So far a closed hand pulls to open it (m), and so long the title gets the button.
const RIPS: f32 = 0.2;
const PRESSED: Duration = Duration::from_millis(300);
/// A line goes down so far before it pulls, and so far further until it is all the way down (m).
const SLACK: f32 = 0.04;
const LONG: f32 = 0.4;
/// Whoever hangs from it and has not moved by more than this (m) for so long is caught in a tree. The
/// title leaves them there until they cut themselves loose, for as long as its button takes that.
const STILL: f32 = 0.3;
const CAUGHT: Duration = Duration::from_millis(3000);
/// Not looked at for this long, the game stood still.
const PAUSED: Duration = Duration::from_millis(500);
const CUTS_MS: u64 = 400;
/// Every so much of a line is felt (m).
const NOTCH: f32 = 0.06;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u32)]
pub enum Air {
    #[default]
    No,
    Falls,
    Hangs,
}
static AIR: AtomicU32 = AtomicU32::new(0);
static AIR_AT: AtomicU64 = AtomicU64::new(0);
/// How often the player has hung from one.
static HUNG: AtomicU32 = AtomicU32::new(0);

/// How the player comes down, if at all.
pub fn air() -> Air {
    match AIR.load(Acquire) {
        _ if now_ms().saturating_sub(AIR_AT.load(Acquire)) > KNOWN_MS => Air::No,
        1 => Air::Falls,
        2 => Air::Hangs,
        _ => Air::No,
    }
}

/// Which way the player hangs from it, for the view to go along, and a number that is new each time.
pub fn heading() -> Option<(u32, f32)> {
    let player = (vr::hand_chute() == 1 && air() == Air::Hangs).then(|| PLAYER.load(Acquire)).filter(|&p| p >= 65536)?;
    let [x, y, ..] = read::<Matrix>(player + 0x40)?[1];
    (x.hypot(y) > 0.2).then(|| (HUNG.load(Acquire), y.atan2(x)))
}

/// On the title's own thread.
pub(super) fn tick(asked: &mut Option<Instant>, base: usize, player: usize, now: Instant) {
    let may = vr::hand_chute() != 0 && vr::one_job_per_hand() && !vr::in_vehicle() && !vr::in_cutscene();
    if may && asked.is_some_and(|at| now.saturating_duration_since(at) < ASKS) {
        return;
    }
    *asked = may.then_some(now);
    let does = |what| people::does(base, player, what);
    let air = match may && does(AFLOAT) {
        true if does(HANGS) => Air::Hangs,
        true if does(FALLS) => Air::Falls,
        _ => Air::No,
    };
    AIR_AT.store(now_ms(), Release);
    if AIR.swap(air as u32, AcqRel) != air as u32 {
        vr::log_msg(&format!("vr: parachute: {air:?}"));
        HUNG.fetch_add(u32::from(air == Air::Hangs), AcqRel);
    }
    canopy::tick(base, player, air == Air::Hangs);
    static REST: Mutex<Option<Rest>> = Mutex::new(None);
    let at = read::<[f32; 4]>(player + 0x70).map(world).filter(|_| air == Air::Hangs);
    if caught(&mut REST.lock().unwrap_or_else(|e| e.into_inner()), at, now) {
        vr::log_msg("vr: parachute: caught somewhere, cut loose");
        vr::press(vr::Presses::Y, CUTS_MS);
    }
}

/// Where somebody hangs, since when, and when that was looked at last.
type Rest = (V, Instant, Instant);

/// Whether somebody who hangs at `at` has been in the same place for long. Starts anew then, and after
/// the game stood still.
fn caught(rest: &mut Option<Rest>, at: Option<V>, now: Instant) -> bool {
    let Some(at) = at else {
        *rest = None;
        return false;
    };
    let (from, since, looked) = rest.get_or_insert((at, now, now));
    if length(sub(at, *from)) > STILL || now.saturating_duration_since(*looked) > PAUSED {
        (*from, *since) = (at, now);
    }
    *looked = now;
    let caught = now.saturating_duration_since(*since) >= CAUGHT;
    if caught {
        *rest = None;
    }
    caught
}

/// What the hands do with it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lines {
    /// How far the left and the right line are pulled, without what both are.
    pub turns: [f32; 2],
    /// How far both are.
    pub brakes: f32,
    pub opens: bool,
}

struct Hands {
    was: Air,
    /// Where each closed: the place, and for a line the highest it was since.
    from: [Option<V>; 2],
    notch: [i32; 2],
    ripped: Option<Instant>,
}
impl Hands {
    const NONE: Self = Self { was: Air::No, from: [None; 2], notch: [0; 2], ripped: None };

    /// `closed` hands at these places in the room (y up). Also gives what each hand feels.
    fn step(&mut self, air: Air, closed: [bool; 2], at: [Option<V>; 2], now: Instant) -> (Lines, [Option<(f32, u64)>; 2]) {
        let mut lines = Lines::default();
        let mut felt = [None; 2];
        if air != self.was {
            *self = Self { was: air, ripped: self.ripped, ..Self::NONE };
        }
        let mut pulled = [0.0f32; 2];
        for k in 0..2 {
            let Some(p) = at[k].filter(|_| closed[k]) else {
                (self.from[k], self.notch[k]) = (None, 0);
                continue;
            };
            let from = self.from[k].get_or_insert(p);
            match air {
                Air::No => {}
                Air::Falls => {
                    if from[1] < 1e3 && length(sub(p, *from)) >= RIPS {
                        self.ripped = Some(now);
                        // Once for each time it closes.
                        from[1] = f32::INFINITY;
                        felt = [Some((0.9, 220)); 2];
                    }
                }
                Air::Hangs => {
                    from[1] = from[1].max(p[1]);
                    let down = from[1] - p[1] - SLACK;
                    pulled[k] = (down / LONG).clamp(0.0, 1.0);
                    let notch = (down.clamp(0.0, LONG) / NOTCH) as i32;
                    if std::mem::replace(&mut self.notch[k], notch) != notch {
                        felt[k] = Some((0.18, 25));
                    }
                }
            }
        }
        lines.brakes = pulled[0].min(pulled[1]);
        lines.turns = pulled.map(|p| p - lines.brakes);
        lines.opens = air == Air::Falls && self.ripped.is_some_and(|at| now.saturating_duration_since(at) < PRESSED);
        (lines, felt)
    }
}

static PULLED: Mutex<Lines> = Mutex::new(Lines { turns: [0.0; 2], brakes: 0.0, opens: false });
/// How far the lines are pulled now.
pub fn pulled() -> Lines {
    *PULLED.lock().unwrap_or_else(|e| e.into_inner())
}

/// `closed`: the grips. Nothing while the player neither falls with a parachute nor hangs from it:
/// then the grips are for something else.
pub fn hands(closed: [bool; 2], now: Instant) -> Option<Lines> {
    static HANDS: Mutex<Hands> = Mutex::new(Hands::NONE);
    let air = air();
    let mut hands = HANDS.lock().unwrap_or_else(|e| e.into_inner());
    if air == Air::No {
        *hands = Hands::NONE;
        *PULLED.lock().unwrap_or_else(|e| e.into_inner()) = Lines::default();
        canopy::holds([false; 2], now);
        return None;
    }
    let cs = vr::playing_state();
    let at = [(cs.left_pos_valid, cs.left_pos), (cs.right_pos_valid, cs.right_pos)]
        .map(|(seen, p)| Some([p.x, p.y, p.z]).filter(|p| cs.active && seen && p.iter().all(|x| x.is_finite())));
    let (lines, felt) = hands.step(air, closed, at, now);
    canopy::holds(std::array::from_fn(|k| air == Air::Hangs && hands.from[k].is_some()), now);
    for (k, (strength, ms)) in felt.into_iter().enumerate().filter_map(|(k, f)| Some((k, f?))) {
        vr::pulse(k, strength, ms);
    }
    *PULLED.lock().unwrap_or_else(|e| e.into_inner()) = lines;
    Some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: V = [-0.2, 1.3, -0.3];
    const R: V = [0.2, 1.3, -0.3];

    fn down(p: V, by: f32) -> Option<V> {
        Some([p[0], p[1] - by, p[2]])
    }

    #[test]
    fn whoever_hangs_in_a_tree_is_cut_loose() {
        let (t, mut rest) = (Instant::now(), None);
        let mut at = |ms, z: Option<f32>| caught(&mut rest, z.map(|z| [5.0, 5.0, z]), t + Duration::from_millis(ms));
        // Slowly down, and then swinging a little in one place.
        assert!((0..40).all(|i| !at(i * 150, Some(90.0 - i as f32))));
        assert!((0..20).all(|i| !at(6000 + i * 150, Some(50.0 + (i % 2) as f32 * 0.1))));
        assert!(at(9150, Some(50.0)) && !at(9300, Some(50.0)) && !at(20000, None) && !at(30000, Some(50.0)));
    }

    #[test]
    fn a_closed_hand_that_pulls_opens_it_once() {
        let (mut h, t) = (Hands::NONE, Instant::now());
        let ms = |n| t + Duration::from_millis(n);
        assert!(!h.step(Air::Falls, [false; 2], [Some(L), Some(R)], ms(0)).0.opens);
        assert!(!h.step(Air::Falls, [false; 2], [Some(L), down(R, 0.5)], ms(20)).0.opens, "an open hand pulls nothing");
        assert!(!h.step(Air::Falls, [false, true], [Some(L), Some(R)], ms(40)).0.opens);
        assert!(!h.step(Air::Falls, [false, true], [Some(L), down(R, 0.1)], ms(60)).0.opens);
        let (lines, felt) = h.step(Air::Falls, [false, true], [Some(L), down(R, 0.25)], ms(80));
        assert!(lines.opens && felt[1].is_some());
        assert!(h.step(Air::Falls, [false, true], [Some(L), down(R, 0.6)], ms(200)).0.opens);
        assert!(!h.step(Air::Falls, [false, true], [Some(L), down(R, 0.9)], ms(500)).0.opens, "pressed for a moment only");
        // The hand that opened it holds no line before it goes up.
        assert_eq!(h.step(Air::Hangs, [false, true], [Some(L), down(R, 0.6)], ms(520)).0, Lines::default());
    }

    #[test]
    fn a_line_pulled_down_turns_and_both_brake() {
        let (mut h, t) = (Hands::NONE, Instant::now());
        let mut at = |l: f32, r: f32| h.step(Air::Hangs, [true; 2], [down(L, l), down(R, r)], t).0;
        assert_eq!(at(0.0, 0.0), Lines::default());
        assert_eq!(at(0.0, SLACK), Lines::default());
        let turn = at(0.0, SLACK + LONG / 2.0);
        assert!(turn.turns[0] == 0.0 && (turn.turns[1] - 0.5).abs() < 1e-3 && turn.brakes == 0.0, "{turn:?}");
        let both = at(1.0, 1.0);
        assert!(both.turns == [0.0; 2] && both.brakes == 1.0);
        let more = at(SLACK + LONG / 2.0, 1.0);
        assert!((more.brakes - 0.5).abs() < 1e-3 && (more.turns[1] - 0.5).abs() < 1e-3, "{more:?}");
        // Higher than where it closed: the line goes with it.
        at(-0.3, 0.0);
        assert!((at(-0.3 + SLACK + LONG, 0.0).turns[0] - 1.0).abs() < 1e-3);
        // Let go, both lines go up.
        assert_eq!(h.step(Air::Hangs, [false; 2], [Some(L), Some(R)], t).0, Lines::default());
    }
}
