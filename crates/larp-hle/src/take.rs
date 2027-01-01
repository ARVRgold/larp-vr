//! What the title offers a button for, taken with the grip (LarpCity VR, ini `hand_take`): money that
//! lies there, things on a shelf and whatever else says "hold Y". With a free hand next to a thing
//! the prompt shows that hand's grip in the place of Y, and closing it holds the button. Out of a
//! list ("A: a chocolate bar, B: back") the grip takes what is chosen. Y and A do so as ever.
use super::*;
use vr::Presses;

/// A palm this far from a thing's box, from one that lies about to be picked up, and from the
/// largest that counts as one (m): a room is a thing too.
pub(super) const NEXT_TO: f32 = 0.22;
pub(super) const LIES: f32 = 0.45;
pub(super) const LARGE: f32 = 2.5;
/// The title's buttons as [`larp_game::prompts`] numbers them.
const Y: u8 = 4;
const B: u8 = 5;
const A: u8 = 6;
/// The title's button is held for as long as the grip, at least and at most so long.
const LEAST: Duration = Duration::from_millis(250);
const MOST: Duration = Duration::from_millis(1800);
const CHOOSES_MS: u64 = 120;
/// Each tick of the title says again that it is held.
const KEEP_MS: u64 = 160;
/// So long after the grip took something a list is what it opened, until it is gone for this long.
const LISTED: Duration = Duration::from_secs(20);
const GONE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Takes {
    hand: usize,
    since: Instant,
}

#[derive(Debug)]
pub(super) struct Take {
    takes: Option<Takes>,
    /// Which hand's grip last held Y, and when.
    asked: Option<(usize, Instant)>,
    /// When the list it opened was last there.
    listed: Option<Instant>,
    /// Which hand's grip the prompt shows.
    pub reaches: [bool; 2],
}

/// What one moment asks for.
#[derive(Debug, Default, PartialEq)]
struct Given {
    shows: Option<(usize, u8)>,
    y: bool,
    a: bool,
    felt: Option<usize>,
}

impl Take {
    pub(super) const NONE: Self = Self { takes: None, asked: None, listed: None, reaches: [false; 2] };

    /// `near`: how far each free hand is from something it could take. `pressed`, `closed`: the grips.
    /// `shown`: whether there are prompts with Y, B and A.
    fn step(&mut self, near: [Option<f32>; 2], pressed: [bool; 2], closed: [bool; 2], [y, b, a]: [bool; 3], now: Instant) -> Given {
        let mut given = Given::default();
        // The title turns the player for a list and hides the hands: where they are does not matter then.
        let opened = self.asked.filter(|o| !y && a && b && now.saturating_duration_since(o.1) < LISTED).map(|o| o.0);
        if opened.is_some() {
            self.listed = Some(now);
        } else if self.listed.is_some_and(|at| now.saturating_duration_since(at) > GONE) {
            (self.listed, self.asked) = (None, None);
        }
        let button = if y { Some(Y) } else { opened.map(|_| A) };
        // The nearer one, if both are.
        let nearer = || (0..2).filter(|&k| near[k].is_some()).min_by(|&a, &b| near[a].unwrap_or(9.0).total_cmp(&near[b].unwrap_or(9.0)));
        let hand = opened.or_else(nearer);
        given.shows = hand.zip(button);
        self.reaches = std::array::from_fn(|k| given.shows.is_some_and(|s| s.0 == k));
        if let Some((k, button)) = given.shows.filter(|s| pressed[s.0]) {
            given.felt = Some(k);
            if button == A {
                given.a = true;
            } else {
                self.takes = Some(Takes { hand: k, since: now });
                (self.asked, self.listed) = (Some((k, now)), None);
            }
        }
        if let Some(t) = self.takes {
            let held = now.saturating_duration_since(t.since);
            if held < LEAST || (closed[t.hand] && y && held < MOST) {
                given.y = true;
                given.shows = Some((t.hand, Y));
            } else {
                self.takes = None;
            }
        }
        given
    }

    /// After the title's tick, as [`Take::step`].
    pub(super) fn tick(&mut self, near: [Option<f32>; 2], pressed: [bool; 2], closed: [bool; 2], now: Instant) {
        let on = vr::hand_take() != 0;
        let was = self.reaches;
        let given = self.step(if on { near } else { [None; 2] }, pressed, closed, [Y, B, A].map(larp_game::prompts::shown), now);
        larp_game::prompts::within_reach(given.shows);
        if given.y {
            vr::press(Presses::Y, KEEP_MS);
        }
        if given.a {
            vr::press(Presses::Blocks, CHOOSES_MS);
        }
        if let Some(k) = given.felt {
            vr::log_msg(&format!("vr: take: hand {k} takes what the prompt says, near={near:.2?} list={}", given.a));
            vr::pulse(k, 0.7, 60);
        }
        for k in (0..2).filter(|&k| self.reaches[k] && !was[k]) {
            vr::pulse(k, 0.35, 50);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grip_next_to_a_thing_holds_the_prompts_button() {
        let (mut s, t0) = (Take::NONE, Instant::now());
        let at = |ms| t0 + Duration::from_millis(ms);
        let (none, left, both) = ([None; 2], [Some(0.1), None], [Some(0.2), Some(0.1)]);
        let (no, l, r) = ([false; 2], [true, false], [false, true]);
        let (nothing, y, list) = ([false; 3], [true, false, false], [false, true, true]);
        // No prompt, or no hand near: nothing is different.
        assert_eq!(s.step(left, l, l, nothing, at(0)), Given::default());
        assert_eq!(s.step(none, l, l, y, at(1)), Given::default());
        // The prompt shows the grip of the hand that is nearer, and only that one takes.
        assert_eq!(s.step(both, l, l, y, at(2)), Given { shows: Some((1, Y)), ..Given::default() });
        assert!(s.reaches == [false, true]);
        let o = s.step(both, r, r, y, at(3));
        assert!(o.y && o.felt == Some(1) && !o.a);
        // Held for as long as the grip, though the hand moves, but not for ever.
        assert!(s.step(none, no, r, y, at(900)).y);
        assert!(!s.step(none, no, r, y, at(1900)).y && !s.step(none, no, r, y, at(1910)).y);
        // A short squeeze is long enough, and it ends with the prompt.
        assert!(s.step(left, l, l, y, at(3000)).y);
        assert!(s.step(none, no, no, nothing, at(3100)).y);
        assert!(!s.step(none, no, l, nothing, at(3400)).y);
        // It opened a list: the next squeeze chooses.
        assert_eq!(s.step(none, no, no, list, at(3500)), Given { shows: Some((0, A)), ..Given::default() });
        assert!(!s.step(none, r, r, list, at(3550)).a, "the other hand");
        let o = s.step(none, l, l, list, at(3600));
        assert!(o.a && !o.y && o.felt == Some(0));
        // Such prompts at another time are about something else.
        assert_eq!(Take::NONE.step(left, l, l, list, at(3700)), Given::default());
        // Once it is gone, other prompts with A and B are no list of this hand's.
        assert_eq!(s.step(left, no, no, nothing, at(4200)), Given::default());
        assert_eq!(s.step(left, l, l, list, at(4300)), Given::default());
    }
}
