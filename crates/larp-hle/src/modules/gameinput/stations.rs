//! The stations of a radio (LarpCity VR). The title shows them in a row for as long as left on the
//! direction pad is held. Once a hand has turned to a radio they stay without that, until B or a step
//! away. The laser chooses among them: its trigger on one of the row brings it to the middle, and on
//! the one in the middle turns the radio on or off.
use larp_gpu::vr::Station;
use std::time::{Duration, Instant};

/// Each push of the stick is one station on. A press, and a pause after it.
const PUSH: Duration = Duration::from_millis(130);
/// The title shows the row within this, or there is none.
const SHOWN_WITHIN: Duration = Duration::from_millis(1200);
/// Nothing chosen for so long: it is closed.
const LEFT_ALONE: Duration = Duration::from_secs(25);

#[derive(Clone, Copy, Default)]
pub(super) struct Input {
    /// A hand turned to a radio just now.
    pub opens: bool,
    /// The title shows the row, and the player holds left on the direction pad.
    pub shown: bool,
    pub held: bool,
    pub closes: bool,
    /// Something else that is done with it: the right stick or a grip.
    pub used: bool,
    pub trigger: bool,
    pub pointed: Option<Station>,
}

/// What the title is given.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Given {
    /// Left on the direction pad.
    pub left: bool,
    /// The right stick to the right.
    pub stick: Option<f32>,
    pub a: bool,
    pub y: bool,
    pub takes_trigger: bool,
}

pub(super) struct Stations {
    /// Since when it is kept open, whether the title has shown it since, and when it was last used.
    open: Option<(Instant, bool, Instant)>,
    /// So many to the right to go, and since when the stick is pushed or let go.
    steps: i32,
    since: Option<Instant>,
    pressed: Option<(Station, Instant)>,
    was: bool,
}

impl Stations {
    pub(super) const NONE: Self = Self { open: None, steps: 0, since: None, pressed: None, was: false };

    pub(super) fn step(&mut self, i: Input, now: Instant) -> Given {
        let over = |since: Instant, long: Duration| now.saturating_duration_since(since) > long;
        if i.opens {
            self.open = Some((now, false, now));
        }
        let pulls = !std::mem::replace(&mut self.was, i.trigger) && i.trigger;
        if let Some((since, seen, used)) = &mut self.open {
            *seen |= i.shown;
            if i.used || pulls {
                *used = now;
            }
            if i.closes || over(*used, LEFT_ALONE) || !i.shown && (*seen || over(*since, SHOWN_WITHIN)) {
                self.open = None;
            }
        }
        let mut given = Given { left: self.open.is_some(), ..Given::default() };
        if !i.shown || !(given.left || i.held) {
            (self.steps, self.since, self.pressed) = (0, None, None);
            return given;
        }
        if pulls && let Some(at) = i.pointed {
            self.pressed = Some((at, now));
            if let Station::Row(k) = at {
                (self.steps, self.since) = (k, None);
            }
        }
        // A trigger that began on the row is for it until it is let go.
        given.takes_trigger = i.trigger && self.pressed.is_some();
        if let Some((at, since)) = self.pressed {
            (given.a, given.y) = (at == Station::Row(0) && !over(since, PUSH), at == Station::Volume && !over(since, PUSH));
            if !i.trigger && over(since, PUSH) {
                self.pressed = None;
            }
        }
        if self.steps != 0 {
            let since = *self.since.get_or_insert(now);
            if over(since, PUSH * 2) {
                self.steps -= self.steps.signum();
                self.since = Some(now);
            }
            given.stick = Some(if self.steps != 0 && (!over(since, PUSH) || over(since, PUSH * 2)) { self.steps.signum() as f32 } else { 0.0 });
        }
        given
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Stations, i: Input, t0: Instant, ms: std::ops::Range<u64>) -> Vec<Given> {
        ms.step_by(10).map(|ms| s.step(i, t0 + Duration::from_millis(ms))).collect()
    }
    /// How often the stick is pushed anew, each way.
    fn pushes(all: &[Given]) -> (usize, usize) {
        let at = |g: &Given| g.stick.unwrap_or(0.0);
        let count = |way: f32| (0..all.len()).filter(|&k| at(&all[k]) == way && (k == 0 || at(&all[k - 1]) != way)).count();
        (count(-1.0), count(1.0))
    }

    #[test]
    fn a_hand_on_the_radio_keeps_the_stations_open() {
        let (mut s, t0) = (Stations::NONE, Instant::now());
        let at = |ms| t0 + Duration::from_millis(ms);
        let (none, shown) = (Input::default(), Input { shown: true, ..Input::default() });
        assert_eq!(s.step(none, at(0)), Given::default());
        assert!(s.step(Input { opens: true, ..none }, at(10)).left);
        // The title takes a moment to show them, and then they stay without a hand.
        assert!(s.step(none, at(600)).left && s.step(shown, at(700)).left && s.step(shown, at(20_000)).left);
        assert!(!s.step(Input { closes: true, ..shown }, at(20_100)).left && !s.step(shown, at(20_200)).left);
        // Not for a radio that has none, not for ever, and not once the title has closed it.
        s.step(Input { opens: true, ..none }, at(30_000));
        assert!(!s.step(none, at(31_300)).left);
        s.step(Input { opens: true, ..none }, at(40_000));
        assert!(s.step(Input { used: true, ..shown }, at(60_000)).left && s.step(shown, at(80_000)).left && !s.step(shown, at(85_100)).left);
        s.step(Input { opens: true, ..none }, at(90_000));
        assert!(s.step(shown, at(90_100)).left && !s.step(none, at(90_200)).left);
    }

    #[test]
    fn the_trigger_brings_the_station_that_the_laser_is_on() {
        let (mut s, t0) = (Stations::NONE, Instant::now());
        let on = |k, trigger| Input { shown: true, held: true, trigger, pointed: Some(Station::Row(k)), ..Input::default() };
        assert_eq!(pushes(&run(&mut s, on(2, false), t0, 0..500)), (0, 0));
        let all = run(&mut s, on(2, true), t0, 500..2000);
        assert!(pushes(&all) == (0, 2) && all[0].takes_trigger && !all.iter().any(|g| g.a || g.y || g.left));
        // While it goes there the laser is on another one: that does not count.
        assert_eq!(pushes(&run(&mut s, on(0, true), t0, 2000..3000)), (0, 0));
        run(&mut s, on(-1, false), t0, 3000..3500);
        assert_eq!(pushes(&run(&mut s, on(-1, true), t0, 3500..4500)), (1, 0));
        run(&mut s, on(0, false), t0, 4500..5000);
        let all = run(&mut s, on(0, true), t0, 5000..5500);
        assert!(all[0].a && !all[20].a && pushes(&all) == (0, 0));
        run(&mut s, on(0, false), t0, 5500..6000);
        let volume = Input { pointed: Some(Station::Volume), ..on(0, true) };
        assert!(s.step(volume, t0 + Duration::from_millis(6000)).y);
        // Held since before the laser came there, it is the title's.
        let mut s = Stations::NONE;
        run(&mut s, Input { pointed: None, ..on(0, true) }, t0, 0..200);
        assert!(run(&mut s, on(1, true), t0, 200..600).iter().all(|g| *g == Given::default()));
        // Beside the row the trigger is the title's, as it is without one.
        let mut s = Stations::NONE;
        assert_eq!(s.step(Input { pointed: None, ..on(0, true) }, t0), Given::default());
        assert_eq!(s.step(Input { shown: false, ..on(1, true) }, t0), Given::default());
    }
}
