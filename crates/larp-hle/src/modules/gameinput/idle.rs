//! Keeps the title's idle camera away from a headset. After 45 seconds without a button the title
//! shows its scenery from outside, also when the player only looks around or reads the F10 menu.
use super::PadState;
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(20);
const TAP: Duration = Duration::from_millis(60);
/// Up on the right stick, past the title's dead zone. In VR only the headset turns the view up.
const PUSH: f32 = 0.5;

pub(super) struct Awake {
    since: Option<Instant>,
}

impl Awake {
    pub(super) const fn new() -> Self {
        Self { since: None }
    }

    /// Taps the stick when nothing else has been pressed for a while. `play`: the title is in play
    /// and seen through the headset.
    pub(super) fn step(&mut self, pad: &mut PadState, play: bool, now: Instant) {
        let still = *pad == PadState::default();
        let since = *self.since.get_or_insert(now);
        if !play || !still {
            self.since = Some(now);
            return;
        }
        let idle = now.saturating_duration_since(since);
        if idle >= EVERY + TAP {
            self.since = Some(now);
        } else if idle >= EVERY {
            pad.right_y = PUSH;
        }
    }
}

#[test]
fn a_tap_follows_only_a_long_rest() {
    let t0 = Instant::now();
    let mut awake = Awake::new();
    let mut at = |ms, buttons, play| {
        let mut pad = PadState { buttons, ..Default::default() };
        awake.step(&mut pad, play, t0 + Duration::from_millis(ms));
        pad.right_y
    };
    assert_eq!([at(0, 0, true), at(19_900, 0, true), at(20_010, 0, true), at(20_070, 0, true), at(20_080, 0, true)], [0.0, 0.0, PUSH, 0.0, 0.0]);
    // Counted from the last button, and not in the title's menus.
    assert_eq!([at(39_000, 1, true), at(41_000, 0, true), at(59_010, 0, true)], [0.0, 0.0, PUSH]);
    assert_eq!([at(59_030, 0, false), at(79_000, 0, true), at(79_040, 0, true)], [0.0, 0.0, PUSH]);
}
