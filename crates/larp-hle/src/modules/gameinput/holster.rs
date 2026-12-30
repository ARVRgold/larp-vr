//! The right grip at a place on the body draws a weapon or puts it away: with [`arsenal::ask`], else
//! with the title's own short press of LB.
//!
//! [`arsenal::ask`]: crate::arm_ik::arsenal::ask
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

    /// The right grip for the title, and whether LB is pressed for it. `there`: the place the hand
    /// is at, if nothing else wants the grip. `seen_to`: whether that place needs no LB.
    pub(super) fn step(&mut self, grip: bool, there: Option<usize>, now: Instant, seen_to: impl FnOnce(usize) -> bool) -> (bool, bool) {
        if let Some(place) = there.filter(|_| grip && !self.held) {
            (self.taken, self.until) = (true, (!seen_to(place)).then(|| now + PRESS));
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
    let mut at = |ms, grip, there: bool| holster.step(grip, there.then_some(0), t0 + Duration::from_millis(ms), |_| false);
    assert_eq!([at(0, false, true), at(10, true, true), at(200, true, false), at(220, true, true)], [(false, false), (false, true), (false, true), (false, false)]);
    assert_eq!([at(230, false, true), at(240, true, true), at(250, false, false), at(450, false, false)], [(false, false), (false, true), (false, true), (false, false)]);
    // Closed elsewhere and brought there: the title's.
    assert_eq!([at(500, true, false), at(600, true, true)], [(true, false), (true, false)]);
    // Seen to without LB: the grip is still not the title's.
    assert_eq!(at(610, false, true), (false, false));
    assert_eq!(holster.step(true, Some(2), t0 + Duration::from_millis(620), |place| place == 2), (false, false));
}
