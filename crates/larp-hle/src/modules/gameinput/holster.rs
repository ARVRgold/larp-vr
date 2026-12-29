//! The right grip at the hip or behind the shoulder draws the weapon or puts it away: the title's
//! own short press of LB.
use std::time::{Duration, Instant};

/// The title misses some shorter ones.
const PRESS: Duration = Duration::from_millis(200);

pub(super) struct Holster {
    /// The grip was closed there: it is not the title's RB until it opens.
    taken: bool,
    held: bool,
    until: Option<Instant>,
}

impl Holster {
    pub(super) const fn new() -> Self {
        Self { taken: false, held: false, until: None }
    }

    /// The right grip for the title, and whether LB is pressed for it. `there`: the hand is at a
    /// holster and nothing else wants the grip.
    pub(super) fn step(&mut self, grip: bool, there: bool, now: Instant) -> (bool, bool) {
        if grip && !self.held && there {
            (self.taken, self.until) = (true, Some(now + PRESS));
        }
        self.taken &= grip;
        self.held = grip;
        (grip && !self.taken, self.until.is_some_and(|until| now < until))
    }
}

#[test]
fn a_grip_closed_at_the_holster_is_one_short_press() {
    let t0 = Instant::now();
    let mut holster = Holster::new();
    let mut at = |ms, grip, there| holster.step(grip, there, t0 + Duration::from_millis(ms));
    assert_eq!([at(0, false, true), at(10, true, true), at(200, true, false), at(220, true, true)], [(false, false), (false, true), (false, true), (false, false)]);
    assert_eq!([at(230, false, true), at(240, true, true), at(250, false, false), at(450, false, false)], [(false, false), (false, true), (false, true), (false, false)]);
    // Closed elsewhere and brought there: the title's.
    assert_eq!([at(500, true, false), at(600, true, true)], [(true, false), (true, false)]);
}
