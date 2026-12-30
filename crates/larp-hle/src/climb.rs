//! Ladders climbed hand over hand: a hand that closes its grip holds on, and pulling it down climbs
//! as far as the hand went, pushing it up goes down. The title's own climb does it: it only gets
//! the left stick, until the character is there. The player's own stick wins.
//! After gta6-vr's vivr/src/climb.rs (GPL-3.0).

use super::*;
use std::sync::atomic::{AtomicBool, AtomicI32};

/// The title's task of somebody on a ladder.
const LADDER: u64 = 67;
/// A grip holds on from here, and lets go below the other.
const HOLD: f32 = 0.6;
const LET_GO: f32 = 0.4;
/// It starts with this much to go and stops with next to nothing (m): the title climbs by whole
/// steps, and a hand that only shakes takes none.
const START: f32 = 0.12;
const STOP: f32 = 0.01;
/// About one long pull.
const MOST: f32 = 0.6;
/// What a step went too far is taken off the next pulls the same way, up to this.
const OVER: f32 = 0.35;
/// A hand that jumps this far was lost and found again.
const JUMP: f32 = 0.25;
/// Without a move for this long the ladder ends here.
const STUCK: Duration = Duration::from_millis(1200);

pub(super) struct Climb {
    held: [bool; 2],
    /// How high each hand was in the room.
    hand: [Option<f32>; 2],
    /// The hand that holds: the last one closed.
    by: Option<usize>,
    /// How far up the character still has to go, and how far the last step went past that.
    owed: f32,
    over: f32,
    height: Option<f32>,
    /// Which way it is pushed now, and was last: 1 up, -1 down.
    push: f32,
    way: f32,
    moved: Option<Instant>,
}

impl Climb {
    pub(super) const NONE: Self = Self { held: [false; 2], hand: [None; 2], by: None, owed: 0.0, over: 0.0, height: None, push: 0.0, way: 0.0, moved: None };

    /// `hands`: how high each is and how far its grip is closed. `height` is the character's.
    /// Gives where to push the stick, and which hand has just closed.
    fn step(&mut self, now: Instant, hands: [Option<(f32, f32)>; 2], height: f32) -> (f32, [bool; 2]) {
        let mut closed = [false; 2];
        for (k, hand) in hands.iter().enumerate() {
            let Some((at, grip)) = *hand else {
                (self.held[k], self.hand[k]) = (false, None);
                continue;
            };
            let held = grip >= if self.held[k] { LET_GO } else { HOLD };
            if held && !self.held[k] {
                (self.by, self.hand[k], closed[k]) = (Some(k), None, true);
            }
            self.held[k] = held;
            if let Some(was) = self.hand[k].filter(|_| held && self.by == Some(k)) {
                let pulled = was - at;
                if pulled.abs() < JUMP {
                    let paid = if pulled * self.over > 0.0 { pulled.signum() * pulled.abs().min(self.over.abs()) } else { 0.0 };
                    self.over -= paid;
                    self.owed = (self.owed + pulled - paid).clamp(-MOST, MOST);
                }
            }
            self.hand[k] = Some(at);
        }
        if self.by.is_some_and(|k| !self.held[k]) {
            self.by = (0..2).find(|&k| self.held[k]);
        }
        if let Some(gone) = self.height.replace(height).map(|was| height - was).filter(|_| self.way != 0.0) {
            // Only the way it was pushed counts, also while the step ends by itself.
            let along = (gone * self.way).max(0.0);
            let paid = along.min((self.owed * self.way).max(0.0));
            self.owed -= paid * self.way;
            self.over = (self.over + (along - paid) * self.way).clamp(-OVER, OVER);
            if gone.abs() > 0.001 {
                self.moved = Some(now);
            }
        }
        if self.push != 0.0 && self.moved.is_none_or(|at| now.saturating_duration_since(at) > STUCK) {
            self.owed = 0.0;
        }
        let was = self.push;
        self.push = if self.owed * was > STOP {
            was
        } else if self.owed.abs() > START {
            self.owed.signum()
        } else {
            0.0
        };
        if self.push != 0.0 && self.push != was {
            if self.push != self.way {
                self.over = 0.0;
            }
            (self.way, self.moved) = (self.push, Some(now));
        }
        (self.push, closed)
    }
}

static ON: AtomicBool = AtomicBool::new(false);
static PUSH: AtomicI32 = AtomicI32::new(0);
static AT: AtomicU64 = AtomicU64::new(0);

/// On the title's own thread. Gives which hand has just taken hold.
pub(super) fn tick(climb: &mut Climb, base: usize, player: usize, now: Instant) -> [bool; 2] {
    let on = vr::hand_climb() != 0 && vr::one_job_per_hand() && !vr::in_vehicle() && people::does(base, player, LADDER);
    if on != ON.swap(on, Relaxed) {
        vr::log_msg(&format!("vr: ladder: {}", if on { "on it" } else { "off it" }));
    }
    let height = read::<[f32; 4]>(player + 0x70).map(|at| world(at)[2]).filter(|h| on && h.is_finite());
    let Some(height) = height else {
        *climb = Climb::NONE;
        PUSH.store(0, Relaxed);
        return [false; 2];
    };
    let cs = vr::controller_state();
    let hands = [(cs.left_pos_valid, cs.left_pos.y, cs.squeeze[0]), (cs.right_pos_valid, cs.right_pos.y, cs.squeeze[1])];
    let (push, closed) = climb.step(now, hands.map(|(seen, at, grip)| (cs.active && seen && at.is_finite()).then_some((at, grip))), height);
    AT.store(now_ms(), Relaxed);
    if PUSH.swap(push as i32, Relaxed) != push as i32 && push != 0.0 {
        vr::log_msg(&format!("vr: ladder: pushed {} for {:.2} m", if push > 0.0 { "up" } else { "down" }, climb.owed));
    }
    closed
}

/// On a ladder, where the grips hold on to it and nothing else: how the left stick is pushed.
pub fn pushes() -> Option<f32> {
    let live = ON.load(Relaxed) && now_ms().saturating_sub(AT.load(Relaxed)) < 200;
    live.then(|| PUSH.load(Relaxed) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: Duration = Duration::from_millis(11);

    struct Run {
        climb: Climb,
        now: Instant,
        height: f32,
        hand: f32,
    }
    impl Run {
        fn new() -> Self {
            Self { climb: Climb::NONE, now: Instant::now(), height: 60.0, hand: 1.3 }
        }
        /// Moves the right hand by `by` while the character climbs with 1.5 m/s when pushed.
        fn pull(&mut self, by: f32, grip: f32) -> f32 {
            for i in 0..160 {
                if i < 40 {
                    self.hand += by / 40.0;
                }
                self.now += DT;
                let (push, _) = self.climb.step(self.now, [Some((self.hand, 0.0)), Some((self.hand, grip))], self.height);
                self.height += push * 1.5 * 0.011;
            }
            self.height - 60.0
        }
    }

    #[test]
    fn it_climbs_as_far_as_the_hand_pulls_and_back_down() {
        let mut r = Run::new();
        assert!((r.pull(-0.4, 1.0) - 0.4).abs() < START + 0.02);
        // Open, up to the next rung, and again.
        assert!((r.pull(0.4, 0.0) - 0.4).abs() < START + 0.02);
        assert!((r.pull(-0.4, 1.0) - 0.8).abs() < START + 0.02);
        assert!((r.pull(0.4, 1.0) - 0.4).abs() < START + 0.04);
    }

    #[test]
    fn a_hand_that_is_open_or_only_shakes_does_not_climb() {
        let mut r = Run::new();
        assert_eq!(r.pull(-0.4, 0.2), 0.0);
        assert_eq!(r.pull(-0.08, 1.0), 0.0);
    }

    #[test]
    fn a_step_too_far_comes_off_the_next_pulls() {
        // The title ends the step it began: half a metre for any pull.
        let (mut c, mut now, mut height, mut left, mut hand) = (Climb::NONE, Instant::now(), 60.0f32, 0.0f32, 1.5f32);
        for i in 0..1200 {
            if i % 200 < 30 {
                hand -= 0.2 / 30.0;
            }
            now += DT;
            let (push, _) = c.step(now, [None, Some((hand, 1.0))], height);
            if left <= 0.0 && push > 0.0 {
                left = 0.5;
            }
            if left > 0.0 {
                height += 0.0125;
                left -= 0.0125;
            }
        }
        assert!((height - 61.2).abs() < 0.36, "{height}");
    }

    #[test]
    fn it_gives_up_where_the_ladder_ends() {
        let (mut c, mut now, mut hand, mut last) = (Climb::NONE, Instant::now(), 0.5, 0.0);
        for i in 0..300 {
            if i < 30 {
                hand -= 0.01;
            }
            now += DT;
            last = c.step(now, [None, Some((hand, 1.0))], 60.0).0;
        }
        assert_eq!(last, 0.0);
        assert_eq!(c.step(now + DT, [None, Some((hand - 0.2, 1.0))], 60.0).0, 1.0);
    }
}
