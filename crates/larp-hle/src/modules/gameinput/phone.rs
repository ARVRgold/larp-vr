//! The phone on VR controllers: a tap of B takes it out, two open the map, and while the phone is
//! out the right stick is the D-pad.
use super::{B, DOWN, LEFT, RIGHT, UP, VIEW};
use std::time::{Duration, Instant};

/// A longer press is the title's own B.
const TAP: Duration = Duration::from_millis(300);
/// A second tap within this opens the map: Touch controllers have no View button.
const TWICE: Duration = Duration::from_millis(250);
/// How long the title sees a button for a tap. It misses some shorter ones.
const PRESS: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, PartialEq)]
enum Held {
    No,
    /// Since then, for a tap.
    Tap(Instant),
    /// The second tap, done with.
    Twice,
    /// It went down for something else, or for long.
    Title,
}

pub(super) struct PhoneKeys {
    held: Held,
    /// When a tap ended that may be the first of two.
    tapped: Option<Instant>,
    press: Option<(u32, Instant)>,
    /// The D-pad's direction the stick is held in.
    direction: u32,
}

impl PhoneKeys {
    pub(super) const fn new() -> Self {
        Self { held: Held::No, tapped: None, press: None, direction: 0 }
    }

    /// The buttons for B held down or not. `free`: nothing else wants B now.
    pub(super) fn button(&mut self, b: bool, free: bool, now: Instant) -> u32 {
        if self.tapped.is_some_and(|at| now.saturating_duration_since(at) >= TWICE) {
            self.tapped = None;
            self.press = Some((UP, now + PRESS));
        }
        self.held = match (b, self.held) {
            (true, Held::No) if self.tapped.take().is_some() => {
                self.press = Some((VIEW, now + PRESS));
                Held::Twice
            }
            (true, Held::No) if free => Held::Tap(now),
            (true, Held::No) => Held::Title,
            (true, Held::Tap(since)) if now.saturating_duration_since(since) >= TAP => Held::Title,
            (true, held) => held,
            (false, held) => {
                if matches!(held, Held::Tap(_)) {
                    self.tapped = Some(now);
                }
                Held::No
            }
        };
        let press = self.press.filter(|&(_, until)| now < until).map_or(0, |(button, _)| button);
        (if self.held == Held::Title { B } else { 0 }) | press
    }

    /// The D-pad's button for the right stick.
    pub(super) fn stick(&mut self, x: f32, y: f32) -> u32 {
        let (across, far) = (x.abs() > y.abs(), x.abs().max(y.abs()));
        // Kept until the stick is nearly back, so that one push is one step.
        if far < 0.35 {
            self.direction = 0;
        } else if far > 0.6 {
            self.direction = match (across, x > 0.0, y > 0.0) {
                (true, true, _) => RIGHT,
                (true, false, _) => LEFT,
                (false, _, true) => UP,
                (false, _, false) => DOWN,
            };
        }
        self.direction
    }
}

#[test]
fn one_tap_of_b_is_the_phone_two_are_the_map_and_a_long_press_stays_b() {
    let t0 = Instant::now();
    let mut keys = PhoneKeys::new();
    let mut at = |ms, b, free| keys.button(b, free, t0 + Duration::from_millis(ms));
    assert_eq!([at(0, true, true), at(200, true, true), at(210, false, true), at(450, false, true)], [0; 4]);
    assert_eq!([at(470, false, true), at(660, false, true), at(680, false, true)], [UP, UP, 0]);
    assert_eq!([at(1000, true, true), at(1290, true, true), at(1310, true, true), at(2000, true, true), at(2010, false, true)], [0, 0, B, B, 0]);
    // B puts the phone away: it stays B until it is let go, though it is free by then.
    assert_eq!([at(3000, true, false), at(3100, true, true), at(3110, false, true), at(3500, false, true)], [B, B, 0, 0]);
    // Twice: the map and no phone. The second press may last.
    assert_eq!([at(4000, true, true), at(4100, false, true), at(4200, true, true), at(4390, true, true), at(4410, true, true)], [0, 0, VIEW, VIEW, 0]);
    assert_eq!([at(5000, true, false), at(5010, false, true), at(5400, false, true)], [0; 3]);
}

#[test]
fn one_push_of_the_stick_is_one_step() {
    let mut keys = PhoneKeys::new();
    assert_eq!(keys.stick(0.5, 0.0), 0);
    assert_eq!(keys.stick(0.7, 0.2), RIGHT);
    assert_eq!(keys.stick(0.5, 0.52), RIGHT);
    assert_eq!(keys.stick(0.2, 0.3), 0);
    assert_eq!([keys.stick(0.1, 0.9), keys.stick(0.0, 0.0), keys.stick(0.0, -0.9), keys.stick(-0.8, 0.0)], [UP, 0, DOWN, LEFT]);
}
