//! The left controller's menu button opens the title's pause menu, and closes it again: the title
//! leaves it with B alone, one page at a time.
use std::time::{Duration, Instant};

/// One press of B, and from one to the next.
const PRESS: Duration = Duration::from_millis(120);
const NEXT: Duration = Duration::from_millis(380);
/// Nothing lies deeper.
const MOST: Duration = Duration::from_millis(2400);

pub(super) struct Pause {
    held: bool,
    /// This press closes the menu and does not open it.
    taken: bool,
    since: Option<Instant>,
}

impl Pause {
    pub(super) const fn new() -> Self {
        Self { held: false, taken: false, since: None }
    }

    /// What the title gets for the menu `button`, and whether B is pressed for it. `open`: the
    /// pause menu is.
    pub(super) fn step(&mut self, button: bool, open: bool, now: Instant) -> (bool, bool) {
        if button && !self.held && open {
            (self.taken, self.since) = (true, Some(now));
        }
        self.held = button;
        self.taken &= button;
        let long = self.since.map(|at| now.saturating_duration_since(at));
        if !open || long.is_some_and(|t| t >= MOST) {
            self.since = None;
        }
        let b = self.since.is_some() && long.is_some_and(|t| t.as_millis() % NEXT.as_millis() < PRESS.as_millis());
        (button && !self.taken, b)
    }
}

#[test]
fn the_menu_button_opens_and_closes() {
    let (t0, mut pause) = (Instant::now(), Pause::new());
    let mut at = |ms, button, open| pause.step(button, open, t0 + Duration::from_millis(ms));
    // Opens, and is still held when the menu is there.
    assert_eq!([at(0, true, false), at(100, true, true), at(200, false, true)], [(true, false), (true, false), (false, false)]);
    // Closes, out of a page below as well.
    assert_eq!([at(1000, true, true), at(1100, true, true), at(1200, false, true)], [(false, true), (false, true), (false, false)]);
    assert_eq!([at(1390, false, true), at(1450, false, false), at(1500, false, false)], [(false, true), (false, false), (false, false)]);
    assert_eq!(at(1700, true, false), (true, false));
    // A menu that B does not close is left alone after a while.
    assert_eq!([at(1800, false, true), at(3000, true, true), at(5500, false, true), at(5800, false, true)], [(false, false), (false, true), (false, false), (false, false)]);
}
