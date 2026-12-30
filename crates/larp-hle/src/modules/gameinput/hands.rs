//! One job per hand (`larp_gpu::vr::one_job_per_hand`). The right hand holds the weapon: its grip is
//! LB, the click of its stick crouches and, held, takes cover. The left hand is the D-pad while its
//! grip is held, steers, and holds the phone, whose keys are then its own X and Y. At the wheel the
//! right grip shoots and X, held, is the weapon wheel.
use super::{A, B, DOWN, LEFT, LEFT_SHOULDER, LEFT_STICK, RIGHT, RIGHT_SHOULDER, RIGHT_STICK, UP, VIEW, X, Y};
use std::time::{Duration, Instant};

/// The title misses some shorter presses.
const PRESS: Duration = Duration::from_millis(200);
/// The left grip held this long without its stick is the title's button (`Hands::shift`).
const ALONE: Duration = Duration::from_millis(400);
/// Up is let go after this: held a little longer (250 ms) it is not the phone but its assistant,
/// a black screen. Something else may want it held: it is, after `UP_HELD`.
const UP_TAP: Duration = Duration::from_millis(170);
const UP_HELD: Duration = Duration::from_millis(900);
/// The right stick held in this long takes cover instead of crouching.
const COVER: Duration = Duration::from_millis(400);
/// A second press of B within this opens the map.
const TWICE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Foot,
    /// At the wheel of a car or a boat, or on a motorcycle.
    Wheel,
    /// Another seat.
    Seat,
    /// An aircraft, which the title turns with LB and RB: all buttons are the pad's.
    Air,
    /// The title's menus and the map.
    Menu,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub place: Place,
    /// The phone is out and has the title's keys.
    pub phone: bool,
    /// The weapon wheel is open.
    pub wheel: bool,
    /// B drops a magazine now.
    pub magazine: bool,
    /// The left hand steers while its grip is held.
    pub steers: bool,
    /// Left and right, without the presses that belong to a key of both.
    pub grips: [bool; 2],
    pub stick: [f32; 2],
    pub left_click: bool,
    pub right_click: bool,
    /// A, B, X, Y.
    pub keys: [bool; 4],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Given {
    pub buttons: u32,
    pub crouch: bool,
    pub cover: bool,
    /// The left stick is the D-pad now.
    pub stick_taken: bool,
}

/// Held for as long as asked, and never shorter than [`PRESS`].
#[derive(Clone, Copy)]
struct Press(Option<Instant>);

impl Press {
    fn step(&mut self, down: bool, now: Instant) -> bool {
        if down {
            self.0 = Some(self.0.map_or(now + PRESS, |until| until.max(now)));
        }
        let on = down || self.0.is_some_and(|until| now < until);
        if !on {
            self.0 = None;
        }
        on
    }

    fn tap(&mut self, now: Instant) {
        self.0 = Some(now + PRESS);
    }
}

/// The left grip closed.
#[derive(Clone, Copy)]
struct Shift {
    since: Instant,
    /// The stick was pushed when the grip closed: it walks on until it is let go.
    walks: bool,
    /// The stick has been the D-pad.
    used: bool,
}

#[derive(Clone, Copy)]
struct Click {
    since: Instant,
    /// It means something else: both sticks, the D-pad, the phone.
    other: bool,
}

pub(super) struct Hands {
    lb: Press,
    rb: Press,
    crouch: Press,
    cover: Press,
    map: Press,
    lights: Press,
    camera: Press,
    shift: Option<Shift>,
    direction: u32,
    /// When the stick was pushed that way.
    pushed: Option<Instant>,
    click: Option<Click>,
    /// B went down, and whether that press is the title's as it is.
    b: Option<(Instant, bool)>,
    /// When a press of B began that may be the first of two.
    first: Option<Instant>,
    /// When X went down at the wheel.
    x: Option<Instant>,
}

impl Hands {
    pub(super) const fn new() -> Self {
        const FREE: Press = Press(None);
        Self { lb: FREE, rb: FREE, crouch: FREE, cover: FREE, map: FREE, lights: FREE, camera: FREE, shift: None, direction: 0, pushed: None, click: None, b: None, first: None, x: None }
    }

    pub(super) fn step(&mut self, i: &Held, now: Instant) -> Given {
        let mut out = Given::default();
        let [a, b, mut x, y] = i.keys;
        let mut chooses = false;
        if i.place == Place::Wheel && !i.phone {
            [x, chooses] = self.x_at_the_wheel(x, now);
        } else {
            self.x = None;
        }
        for (on, button) in [(a, if i.phone { X } else { A }), (x, if i.phone { A } else { X }), (y, if i.phone { B } else { Y })] {
            if on {
                out.buttons |= button;
            }
        }
        if i.left_click {
            out.buttons |= LEFT_STICK;
        }
        if i.right_click {
            out.buttons |= RIGHT_STICK;
        }
        let [mut lb, mut rb] = i.grips;
        if matches!(i.place, Place::Foot | Place::Seat) && !i.phone {
            [rb, lb] = i.grips;
        }
        if matches!(i.place, Place::Foot | Place::Wheel | Place::Seat) && !i.phone && !i.wheel {
            let alone = self.shift(i, now, &mut out);
            if i.place == Place::Wheel { lb = alone } else { rb = alone }
        } else {
            self.shift = None;
            // The hand that steers does not keep the weapon wheel open.
            lb &= i.place != Place::Wheel || i.phone || !i.steers;
        }
        if self.lb.step(lb || chooses, now) {
            out.buttons |= LEFT_SHOULDER;
        }
        if self.rb.step(rb, now) {
            out.buttons |= RIGHT_SHOULDER;
        }
        self.click(i, now, &mut out);
        out.buttons |= if i.phone { if b { Y } else { 0 } } else { self.b(i, b, now) };
        out
    }

    /// X itself, for a tap, and whether it is the weapon wheel's button, held.
    fn x_at_the_wheel(&mut self, down: bool, now: Instant) -> [bool; 2] {
        let since = |at: Instant| now.saturating_duration_since(at);
        let chooses = down && since(*self.x.get_or_insert(now)) >= PRESS;
        if !down && self.x.take().is_some_and(|at| since(at) < PRESS) {
            self.camera.tap(now);
        }
        [self.camera.step(false, now), chooses]
    }

    /// The left grip: with its stick the D-pad. Whether it is the title's button, RB, or at the
    /// wheel LB while the hand has nothing to steer.
    fn shift(&mut self, i: &Held, now: Instant, out: &mut Given) -> bool {
        let [x, y] = i.stick;
        let far = x.abs().max(y.abs());
        let steers = i.place == Place::Wheel && i.steers;
        if !i.grips[0] {
            self.direction = 0;
            let tapped = self.shift.take().is_some_and(|s| !s.used && now.saturating_duration_since(s.since) < ALONE);
            return tapped && !steers;
        }
        let shift = self.shift.get_or_insert(Shift { since: now, walks: far > 0.35, used: false });
        shift.walks &= far > 0.35;
        if shift.walks {
            return !steers && now.saturating_duration_since(shift.since) >= ALONE;
        }
        out.stick_taken = true;
        // Kept until the stick is nearly back, so that one push is one press.
        if far < 0.35 {
            self.direction = 0;
        } else if far > 0.55 && self.direction == 0 {
            self.direction = match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
                (true, true, _) => RIGHT,
                (true, false, _) => LEFT,
                (false, _, true) => UP,
                (false, _, false) => DOWN,
            };
            self.pushed = Some(now);
        }
        shift.used |= self.direction != 0;
        let since = self.pushed.map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        if self.direction != UP || !(UP_TAP..UP_HELD).contains(&since) {
            out.buttons |= self.direction;
        }
        !shift.used && !steers && now.saturating_duration_since(shift.since) >= ALONE
    }

    fn click(&mut self, i: &Held, now: Instant, out: &mut Given) {
        let other = i.left_click || i.phone || i.wheel || i.grips[0] || i.place != Place::Foot;
        let mut covers = false;
        if i.right_click {
            let click = self.click.get_or_insert(Click { since: now, other });
            click.other |= other;
            covers = !click.other && now.saturating_duration_since(click.since) >= COVER;
        } else if let Some(click) = self.click.take()
            && !click.other
            && now.saturating_duration_since(click.since) < COVER
        {
            self.crouch.tap(now);
        }
        out.crouch = self.crouch.step(false, now);
        out.cover = self.cover.step(covers, now);
    }

    /// B, and twice the map. At the wheel one press waits for the other: it is the lights.
    fn b(&mut self, i: &Held, down: bool, now: Instant) -> u32 {
        let waits = i.place == Place::Wheel && !i.wheel;
        let twice = waits || (i.place != Place::Menu && !i.wheel && !i.magazine);
        if down && self.b.is_none() {
            let second = twice && self.first.take().is_some_and(|at| now.saturating_duration_since(at) < TWICE);
            if second {
                self.map.tap(now);
            } else if twice {
                self.first = Some(now);
            }
            self.b = Some((now, !second));
        }
        let mut title = false;
        if let Some((since, titles)) = self.b {
            title = titles && down && (!waits || now.saturating_duration_since(since) >= TWICE);
            if !down {
                self.b = None;
            }
        }
        if self.first.is_some_and(|at| now.saturating_duration_since(at) >= TWICE) {
            self.first = None;
            if waits && !down {
                self.lights.tap(now);
            }
        }
        let lights = self.lights.step(false, now);
        let map = self.map.step(false, now);
        (if title || lights { B } else { 0 }) | if map { VIEW } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Held = Held {
        place: Place::Foot, phone: false, wheel: false, magazine: false, grips: [false; 2], stick: [0.0; 2],
        left_click: false, right_click: false, keys: [false; 4], steers: true,
    };

    /// Runs steps of (milliseconds, input) and gives what came out of each.
    fn run(steps: &[(u64, Held)]) -> Vec<Given> {
        let (t0, mut hands) = (Instant::now(), Hands::new());
        steps.iter().map(|(ms, held)| hands.step(held, t0 + Duration::from_millis(*ms))).collect()
    }

    fn buttons(steps: &[(u64, Held)]) -> Vec<u32> {
        run(steps).iter().map(|g| g.buttons).collect()
    }

    #[test]
    fn the_right_grip_is_the_weapon_and_a_short_squeeze_is_long_enough() {
        let grip = Held { grips: [false, true], ..REST };
        assert_eq!(buttons(&[(0, grip), (50, REST), (190, REST), (210, REST)]), [LEFT_SHOULDER, LEFT_SHOULDER, LEFT_SHOULDER, 0]);
        // Held is the wheel, in which the other grip changes its page.
        let wheel = Held { wheel: true, grips: [true, true], ..REST };
        assert_eq!(buttons(&[(0, grip), (900, grip), (1000, wheel)]), [LEFT_SHOULDER, LEFT_SHOULDER, LEFT_SHOULDER | RIGHT_SHOULDER]);
        // The title's menus keep the tabs left and right.
        let menu = |grips| Held { place: Place::Menu, grips, ..REST };
        assert_eq!(buttons(&[(0, menu([true, false])), (300, menu([false, false])), (400, menu([false, true]))]), [LEFT_SHOULDER, 0, RIGHT_SHOULDER]);
        let phone = Held { phone: true, grips: [true, false], ..REST };
        assert_eq!(buttons(&[(0, phone)]), [LEFT_SHOULDER]);
        // An aircraft turns with them, stick and all.
        let air = Held { place: Place::Air, stick: [0.0, 1.0], ..phone };
        assert_eq!(buttons(&[(0, Held { phone: false, ..air })]), [LEFT_SHOULDER]);
    }

    #[test]
    fn the_left_grip_makes_the_stick_a_d_pad() {
        let grip = |x, y| Held { grips: [true, false], stick: [x, y], ..REST };
        let out = run(&[(0, grip(0.0, 0.0)), (100, grip(0.0, 0.9)), (900, grip(0.2, 0.5)), (950, grip(0.0, 0.1)), (1000, grip(-0.9, 0.0)), (1100, REST)]);
        assert_eq!(out.iter().map(|g| g.buttons).collect::<Vec<_>>(), [0, UP, 0, 0, LEFT, 0]);
        assert!(out[..5].iter().all(|g| g.stick_taken) && !out[5].stick_taken);
        // Without the stick it is RB: held, or for a tap once it is let go.
        assert_eq!(buttons(&[(0, grip(0.0, 0.0)), (390, grip(0.0, 0.0)), (410, grip(0.0, 0.0)), (900, REST)]), [0, 0, RIGHT_SHOULDER, 0]);
        assert_eq!(buttons(&[(0, grip(0.0, 0.0)), (100, REST), (290, REST), (310, REST)]), [0, RIGHT_SHOULDER, RIGHT_SHOULDER, 0]);
    }

    #[test]
    fn up_is_the_phone_and_not_its_assistant_however_long_it_is_pushed() {
        let up = Held { grips: [true, false], stick: [0.0, 1.0], ..REST };
        let from = Held { stick: [0.0; 2], ..up };
        assert_eq!(buttons(&[(0, from), (50, up), (210, up), (230, up), (900, up), (960, up), (2000, up)]), [0, UP, UP, 0, 0, UP, UP]);
        let down = Held { stick: [0.0, -1.0], ..up };
        assert_eq!(buttons(&[(0, from), (50, down), (230, down), (900, down)]), [0, DOWN, DOWN, DOWN]);
    }

    #[test]
    fn closing_the_grip_while_walking_does_not_open_the_phone() {
        let grip = |y| Held { grips: [true, false], stick: [0.0, y], ..REST };
        let out = run(&[(0, grip(1.0)), (100, grip(0.9)), (150, grip(0.1)), (200, grip(0.9))]);
        assert_eq!(out.iter().map(|g| (g.buttons, g.stick_taken)).collect::<Vec<_>>(), [(0, false), (0, false), (0, true), (UP, true)]);
    }

    #[test]
    fn the_right_stick_clicked_crouches_held_takes_cover_and_always_reaches_the_title() {
        let click = Held { right_click: true, ..REST };
        let out = run(&[(0, click), (150, click), (160, REST), (350, REST), (370, REST)]);
        assert_eq!(out.iter().map(|g| (g.buttons, g.crouch, g.cover)).collect::<Vec<_>>(),
            [(RIGHT_STICK, false, false), (RIGHT_STICK, false, false), (0, true, false), (0, true, false), (0, false, false)]);
        let out = run(&[(0, click), (390, click), (410, click), (900, click), (910, REST)]);
        assert_eq!(out.iter().map(|g| (g.crouch, g.cover)).collect::<Vec<_>>(), [(false, false), (false, false), (false, true), (false, true), (false, false)]);
        // Both sticks, a place chosen with the D-pad held, the phone, a vehicle: only the title's.
        for other in [
            Held { left_click: true, ..click },
            Held { grips: [true, false], stick: [0.0, -1.0], ..click },
            Held { phone: true, ..click },
            Held { place: Place::Wheel, ..click },
        ] {
            let out = run(&[(0, click), (50, other), (100, click), (150, REST), (200, REST)]);
            assert!(out.iter().all(|g| !g.crouch && !g.cover), "{other:?}");
            assert!(out[1].buttons & RIGHT_STICK != 0);
        }
    }

    #[test]
    fn b_is_the_titles_and_twice_the_map() {
        let b = Held { keys: [false, true, false, false], ..REST };
        assert_eq!(buttons(&[(0, b), (80, REST), (200, b), (390, b), (410, b), (420, REST), (900, REST)]), [B, 0, VIEW, VIEW, 0, 0, 0]);
        assert_eq!(buttons(&[(0, b), (80, REST), (400, b)]), [B, 0, B]);
        // It drops the magazine: never the map.
        let armed = |down| Held { magazine: true, keys: [false, down, false, false], ..REST };
        assert_eq!(buttons(&[(0, armed(true)), (80, armed(false)), (200, armed(true))]), [B, 0, B]);
    }

    #[test]
    fn at_the_wheel_b_twice_leaves_the_lights_alone() {
        let b = |down| Held { place: Place::Wheel, keys: [false, down, false, false], ..REST };
        assert_eq!(buttons(&[(0, b(true)), (80, b(false)), (200, b(true)), (300, b(false)), (390, b(false)), (410, b(false)), (900, b(false))]), [0, 0, VIEW, VIEW, VIEW, 0, 0]);
        assert_eq!(buttons(&[(0, b(true)), (80, b(false)), (290, b(false)), (310, b(false)), (500, b(false)), (520, b(false))]), [0, 0, 0, B, B, 0]);
        // Held to duck.
        assert_eq!(buttons(&[(0, b(true)), (290, b(true)), (310, b(true)), (900, b(true)), (910, b(false)), (1000, b(false))]), [0, 0, B, B, 0, 0]);
    }

    #[test]
    fn the_phone_is_worked_by_the_hand_that_holds_it() {
        let keys = |keys| Held { phone: true, keys, ..REST };
        for (pressed, given) in [([true, false, false, false], X), ([false, true, false, false], Y), ([false, false, true, false], A), ([false, false, false, true], B)] {
            assert_eq!(buttons(&[(0, keys(pressed))]), [given]);
        }
    }

    #[test]
    fn x_held_at_the_wheel_is_the_weapon_wheel_while_the_other_hand_steers() {
        let x = |down, wheel| Held { place: Place::Wheel, wheel, grips: [true, false], keys: [false, false, down, false], ..REST };
        assert_eq!(buttons(&[(0, x(true, false)), (190, x(true, false)), (210, x(true, false)), (900, x(true, true)), (1500, x(false, true)), (1800, x(false, false))]),
            [0, 0, LEFT_SHOULDER, LEFT_SHOULDER, 0, 0]);
        // A tap is X, for long enough.
        assert_eq!(buttons(&[(0, x(true, false)), (90, x(false, false)), (250, x(false, false)), (300, x(false, false))]), [0, X, X, 0]);
        let on_foot = Held { keys: [false, false, true, false], ..REST };
        assert_eq!(buttons(&[(0, on_foot), (900, on_foot)]), [X, X]);
    }

    #[test]
    fn the_left_grip_at_the_wheel_only_steers_and_is_the_d_pad() {
        let grip = |x| Held { place: Place::Wheel, grips: [true, false], stick: [x, 0.0], ..REST };
        assert_eq!(buttons(&[(0, grip(0.0)), (900, grip(0.0)), (1000, grip(1.0)), (1100, grip(0.0)), (1200, Held { place: Place::Wheel, ..REST })]), [0, 0, RIGHT, 0, 0]);
        // The other hand shoots, also while this one steers.
        let shoots = Held { grips: [true, true], ..grip(0.0) };
        assert_eq!(buttons(&[(0, grip(0.0)), (500, shoots), (900, shoots)]), [0, RIGHT_SHOULDER, RIGHT_SHOULDER]);
        // Without steering by hand the left grip is the weapon wheel.
        let still = |wheel| Held { steers: false, wheel, ..grip(0.0) };
        assert_eq!(buttons(&[(0, still(false)), (300, still(false)), (450, still(false)), (1000, still(true)), (2000, still(true))]), [0, 0, LEFT_SHOULDER, LEFT_SHOULDER, LEFT_SHOULDER]);
    }
}
