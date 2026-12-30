//! Both grips together are a key of this mod (with X, Y or A). One always closes a moment before
//! the other: a grip reaches the title that much later, and not at all when the other follows.
use std::time::{Duration, Instant};

/// How far apart both grips close when they are meant as one, and how late one alone arrives.
const TOGETHER: Duration = Duration::from_millis(70);

#[derive(Clone, Copy)]
struct Grip {
    held: bool,
    down: Option<Instant>,
    up: Option<Instant>,
}

pub(super) struct Grips {
    grips: [Grip; 2],
    /// Closed together: neither is the title's until both are open.
    both: bool,
}

impl Grips {
    pub(super) const fn new() -> Self {
        Self { grips: [Grip { held: false, down: None, up: None }; 2], both: false }
    }

    /// Whether both are held as one key. `strict`: only if they closed together, where each has
    /// something to do that lasts.
    pub(super) fn both(&self, held: [bool; 2], strict: bool) -> bool {
        held == [true, true] && (!strict || self.both)
    }

    /// The left and the right grip for the title. `used`: a button that they are a key with is
    /// pressed.
    pub(super) fn step(&mut self, held: [bool; 2], used: bool, now: Instant) -> [bool; 2] {
        for (grip, held) in self.grips.iter_mut().zip(held) {
            if held && !grip.held {
                (grip.down, grip.up) = (Some(now), None);
            } else if !held && grip.held {
                grip.up = Some(now);
            }
            grip.held = held;
        }
        let [left, right] = self.grips;
        if held == [true, true] && !self.both {
            let apart = left.down.zip(right.down).map(|(l, r)| l.max(r) - l.min(r));
            self.both = used || apart.is_some_and(|apart| apart <= TOGETHER);
        }
        if self.both {
            if held == [false, false] {
                *self = Self::new();
            }
            return [false, false];
        }
        // A short press stays as long as it was, only later.
        self.grips.map(|g| {
            g.down.is_some_and(|down| now >= down + TOGETHER) && g.up.is_none_or(|up| now < up + TOGETHER)
        })
    }
}

#[test]
fn both_grips_together_are_not_the_titles() {
    let t0 = Instant::now();
    let mut grips = Grips::new();
    let mut at = |ms, left, right| grips.step([left, right], false, t0 + Duration::from_millis(ms));
    assert_eq!([at(0, true, false), at(50, true, true), at(400, true, true), at(420, false, true), at(700, false, true), at(710, false, false), at(790, false, false)], [[false; 2]; 7]);
    // One alone, for as long as it was closed.
    assert_eq!([at(1000, true, false), at(1070, true, false), at(1100, false, false), at(1169, false, false), at(1170, false, false)],
        [[false; 2], [true, false], [true, false], [true, false], [false; 2]]);
    // Shorter than the wait is still a press.
    assert_eq!([at(1500, false, true), at(1540, false, false), at(1570, false, false), at(1609, false, false), at(1610, false, false)],
        [[false; 2], [false; 2], [false, true], [false, true], [false; 2]]);
    // The weapon wheel is open and the other grip turns its page.
    assert_eq!([at(2000, true, false), at(2500, true, true), at(2570, true, true), at(2600, true, false), at(2670, true, false)],
        [[false; 2], [true, false], [true, true], [true, true], [true, false]]);
    // Closed one after the other, and used as a key before the second has arrived.
    let mut grips = Grips::new();
    let mut at = |ms, left, right, used| grips.step([left, right], used, t0 + Duration::from_millis(ms));
    assert_eq!([at(3000, false, false, false), at(3010, true, false, false), at(3110, true, true, false), at(3130, true, true, true), at(3300, true, true, false), at(3310, false, true, false), at(3400, false, false, false)],
        [[false; 2], [false; 2], [true, false], [false; 2], [false; 2], [false; 2], [false; 2]]);
}
