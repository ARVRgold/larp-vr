//! One job per hand (`larp_gpu::vr::one_job_per_hand`). The right hand holds the weapon: its grip is
//! LB, the click of its stick crouches and, held, takes cover. The left hand is the D-pad while its
//! grip is held, also on the phone, which it holds and works with its own X and Y; and it steers. At
//! the wheel the right trigger is the gas, and shoots while the right grip is held.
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
/// On foot LB held longer than about 250 ms is the weapon wheel, which a normal squeeze often is: it
/// only is LB after this, or when the right stick chooses already.
const SQUEEZE: Duration = Duration::from_millis(150);
/// At the wheel LB draws the weapon or puts it away when it is let go in less than 200 ms, and is
/// the weapon wheel after that.
const DRAWS: Duration = Duration::from_millis(190);
const DRAW: Duration = Duration::from_millis(150);
/// How long the right grip waits there for the trigger before it is LB: with a weapon out it aims.
const EMPTY: Duration = Duration::from_millis(200);
const AIMED: Duration = Duration::from_millis(700);
/// A weapon that is not out by then is none: the title does what it does without one.
const DRAWN: Duration = Duration::from_millis(1500);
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
    /// The right hand has the phone: B takes it out, and its stick and the title's own keys work it.
    pub phone_right: bool,
    /// The title asks for nothing: where it does, B is for that.
    pub free: bool,
    /// The weapon wheel is open.
    pub wheel: bool,
    /// B drops a magazine now.
    pub magazine: bool,
    /// A weapon is drawn, or in a vehicle whether one is cannot be told.
    pub armed: bool,
    /// The hand is empty and the last weapon can be drawn without LB.
    pub draws: bool,
    /// The left hand steers while its grip is held.
    pub steers: bool,
    /// The left hand has a magazine, or is taking one.
    pub busy: bool,
    /// Left and right, without the presses that belong to a key of both.
    pub grips: [bool; 2],
    pub stick: [f32; 2],
    pub left_click: bool,
    pub right_click: bool,
    pub right_stick: [f32; 2],
    /// A, B, X, Y.
    pub keys: [bool; 4],
    pub triggers: [f32; 2],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Given {
    pub buttons: u32,
    pub crouch: bool,
    pub cover: bool,
    /// Draws the last weapon.
    pub draws: bool,
    /// Aims from a vehicle, without which the title does not shoot.
    pub aims: bool,
    /// The left stick is the D-pad now: sideways, and up and down.
    pub stick_taken: [bool; 2],
    /// The right stick is.
    pub right_taken: bool,
    pub right_trigger: f32,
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

/// The right grip closed at the wheel.
#[derive(Clone, Copy)]
struct Shots {
    /// What the car keeps.
    gas: f32,
    /// The trigger was let go since.
    free: bool,
    pulled: bool,
    since: Instant,
    /// Since when it is LB.
    lb: Option<Instant>,
    /// The first pull: the grip no longer is the weapon wheel. With whether a weapon was out, or
    /// had just been chosen.
    first: Option<(Instant, bool)>,
    /// Something was chosen in the weapon wheel, and this pull took it.
    picked: bool,
    chose: bool,
}

fn pushed([x, y]: [f32; 2]) -> bool {
    x.hypot(y) > 0.5
}

pub(super) struct Hands {
    lb: Press,
    rb: Press,
    /// The right grip closed on foot, and whether it is LB by now.
    squeeze: Option<(Instant, bool)>,
    crouch: Press,
    cover: Press,
    map: Press,
    lights: Press,
    /// Takes the phone out.
    up: Press,
    shift: Option<Shift>,
    direction: u32,
    /// When the stick was pushed that way.
    pushed: Option<Instant>,
    /// It was already when the phone came out.
    stale: bool,
    /// The stick was the D-pad when the grip opened: it does not walk before it was let go.
    rests: bool,
    phone: bool,
    click: Option<Click>,
    /// B went down, and whether that press is the title's as it is.
    b: Option<(Instant, bool)>,
    /// When a press of B began that may be the first of two, and whether it waited for the second.
    first: Option<(Instant, bool)>,
    shots: Option<Shots>,
}

impl Hands {
    pub(super) const fn new() -> Self {
        const FREE: Press = Press(None);
        Self { lb: FREE, rb: FREE, squeeze: None, crouch: FREE, cover: FREE, map: FREE, lights: FREE, up: FREE, shift: None, direction: 0, pushed: None, stale: false, rests: false, phone: false, click: None, b: None, first: None, shots: None }
    }

    pub(super) fn step(&mut self, i: &Held, now: Instant) -> Given {
        let mut out = Given::default();
        let [a, b, x, y] = i.keys;
        let left_phone = i.phone && !i.phone_right;
        for (on, button) in [(a, if left_phone { X } else { A }), (x, if left_phone { A } else { X }), (y, if left_phone { B } else { Y })] {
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
        self.stale |= i.phone && !self.phone && self.direction != 0;
        self.phone = i.phone;
        if i.phone && b {
            // Whatever it does there, it does not take the phone out again.
            (self.b, self.first) = (Some((now, false)), None);
        }
        let by_hand = matches!(i.place, Place::Foot | Place::Wheel | Place::Seat);
        let [left, right] = i.grips;
        let weapon = self.squeeze(i, now, &mut out);
        let (mut lb, mut rb) = match i.place {
            Place::Menu | Place::Air => (left, right),
            // The left one is for the phone's stick.
            Place::Foot if i.phone => (false, right),
            _ if i.phone => (false, false),
            Place::Foot => (weapon, left),
            // The hand that steers does not turn the weapon wheel's pages.
            _ => (right, left && !(i.place == Place::Wheel && i.steers)),
        };
        if by_hand && !i.phone && !i.wheel && !i.busy {
            rb = self.shift(i, now, &mut out);
        } else {
            if left_phone {
                self.phone_stick(i, now, &mut out);
            } else if i.phone {
                self.shift = None;
                out.right_taken = true;
                let direction = self.push(i.right_stick, now);
                if !self.stale {
                    out.buttons |= direction;
                }
            } else {
                (self.shift, self.direction) = (None, 0);
            }
            rb &= !i.busy;
        }
        let pushed = i.stick[0].abs().max(i.stick[1].abs()) >= 0.35;
        self.rests = pushed && (out.stick_taken[0] || self.rests);
        out.stick_taken[0] |= self.rests;
        out.stick_taken[1] |= self.rests;
        let drives = i.place == Place::Wheel && !i.phone;
        out.right_trigger = self.trigger(drives && right, i, now);
        if drives {
            // Its times are its own.
            let (wheel, shoots, aims) = self.right_grip(i, now);
            if wheel {
                out.buttons |= LEFT_SHOULDER;
            }
            (lb, out.aims) = (false, aims);
            if shoots {
                out.buttons |= RIGHT_SHOULDER;
            }
        }
        if self.lb.step(lb, now) {
            out.buttons |= LEFT_SHOULDER;
        }
        if self.rb.step(rb, now) {
            out.buttons |= RIGHT_SHOULDER;
        }
        self.click(i, now, &mut out);
        out.buttons |= match (i.phone, b) {
            (false, _) => self.b(i, b, now),
            (true, true) if left_phone && i.place == Place::Foot => Y,
            // It would get out.
            (true, true) => B,
            (true, false) => 0,
        };
        out
    }

    /// The right grip on foot: whether it is LB, held for the weapon wheel. Let go before, it draws
    /// the weapon or puts it away.
    fn squeeze(&mut self, i: &Held, now: Instant, out: &mut Given) -> bool {
        if i.place != Place::Foot || i.phone || i.wheel {
            self.squeeze = i.grips[1].then_some((now, true));
            return i.grips[1];
        }
        if !i.grips[1] {
            if self.squeeze.take().is_some_and(|(_, lb)| !lb) {
                if i.draws { out.draws = true } else { self.lb.tap(now) }
            }
            return false;
        }
        let (since, lb) = self.squeeze.get_or_insert((now, false));
        *lb |= pushed(i.right_stick) || now.saturating_duration_since(*since) >= SQUEEZE;
        *lb
    }

    /// The left stick on the phone, on which the title takes only the D-pad. With the grip it is
    /// that; without, it still walks and steers.
    fn phone_stick(&mut self, i: &Held, now: Instant, out: &mut Given) {
        let far = i.stick[0].abs().max(i.stick[1].abs());
        if !i.grips[0] {
            self.shift = None;
        } else {
            // What took the phone out is no walk.
            let walks = far > 0.35 && !self.stale && !self.rests;
            let shift = self.shift.get_or_insert(Shift { since: now, walks, used: true });
            shift.walks &= far > 0.35;
            if shift.walks && i.place == Place::Foot {
                return;
            }
        }
        if i.place == Place::Foot && !i.grips[0] {
            self.direction = 0;
            self.stale &= far >= 0.35;
            return;
        }
        let sideways = i.place == Place::Seat || i.grips[0];
        let direction = self.push([if sideways { i.stick[0] } else { 0.0 }, i.stick[1]], now);
        out.stick_taken = [sideways, true];
        // What took the phone out does not also move on it.
        if !self.stale {
            out.buttons |= direction;
        }
    }

    /// The direction the stick is pushed in. Kept until it is nearly back, so that one push is one
    /// press.
    fn push(&mut self, [x, y]: [f32; 2], now: Instant) -> u32 {
        let far = x.abs().max(y.abs());
        if far < 0.35 {
            (self.direction, self.stale) = (0, false);
        } else if far > 0.55 && self.direction == 0 {
            self.direction = match (x.abs() > y.abs(), x > 0.0, y > 0.0) {
                (true, true, _) => RIGHT,
                (true, false, _) => LEFT,
                (false, _, true) => UP,
                (false, _, false) => DOWN,
            };
            self.pushed = Some(now);
        }
        self.direction
    }

    /// The gas. While the right grip is held the trigger shoots, once it was let go; the car keeps
    /// the gas it had then, until it brakes or the grip opens.
    fn trigger(&mut self, grip: bool, i: &Held, now: Instant) -> f32 {
        let [brake, pull] = i.triggers;
        if !grip {
            if self.shots.take().is_some_and(|s| s.first.is_none() && s.lb.is_none() && now.saturating_duration_since(s.since) < EMPTY + DRAW) {
                self.lb.0 = Some(now + DRAW);
            }
            return pull;
        }
        let shots = self.shots.get_or_insert(Shots { gas: pull, free: false, pulled: false, since: now, lb: None, first: None, picked: false, chose: false });
        if brake > 0.1 {
            shots.gas = 0.0;
        }
        if !shots.free {
            shots.free = pull < 0.1;
            // Not the trigger's way back.
            shots.gas = shots.gas.max(if brake > 0.1 { 0.0 } else { pull });
            return if shots.free { shots.gas } else { pull };
        }
        shots.pulled = pull > if shots.pulled { 0.25 } else { 0.45 };
        shots.picked = i.wheel && (shots.picked || pushed(i.right_stick));
        shots.chose = shots.pulled && (shots.chose || shots.picked);
        if shots.pulled && shots.first.is_none() {
            // A weapon that was chosen is on its way.
            shots.first = Some((now, i.armed || shots.picked));
        }
        shots.gas
    }

    /// The right grip at the wheel: LB, whether it shoots and whether it aims. Held it is LB, for the
    /// weapon wheel, until the trigger is pulled. With no weapon out that draws one first.
    fn right_grip(&mut self, i: &Held, now: Instant) -> (bool, bool, bool) {
        let Some(shots) = &mut self.shots else { return (false, false, false) };
        let Some((at, armed)) = shots.first else {
            if pushed(i.right_stick) || i.wheel || now.saturating_duration_since(shots.since) >= if i.armed { AIMED } else { EMPTY } {
                shots.lb.get_or_insert(now);
            }
            return (shots.lb.is_some(), false, i.armed && !i.wheel);
        };
        let after = now.saturating_duration_since(at);
        let held = shots.lb.map(|lb| at.saturating_duration_since(lb));
        let lb = match held {
            // Let go now it would put the weapon away.
            Some(held) if armed => held < DRAWS && held + after < DRAWS + DRAW / 2,
            // Let go now it draws.
            Some(held) if held < DRAWS => false,
            Some(_) => (DRAW..2 * DRAW).contains(&after),
            None => !armed && after < DRAW,
        };
        let shoots = shots.pulled && !shots.chose && !i.wheel && !lb && (armed || i.armed || after >= DRAWN);
        (lb, shoots, shoots || (i.armed && !i.wheel))
    }

    /// The left grip: with its stick the D-pad. Whether it is the title's button, RB, which at the
    /// wheel it only is while the hand has nothing to steer.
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
        out.stick_taken = [true; 2];
        self.push(i.stick, now);
        let Some(shift) = &mut self.shift else { return false };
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

    /// B, and twice the map. At the wheel, and where it takes the phone out, one press waits for the
    /// other.
    fn b(&mut self, i: &Held, down: bool, now: Instant) -> u32 {
        let phones = i.phone_right && i.free && i.place == Place::Foot && !i.armed && !i.wheel;
        let waits = phones || (i.place == Place::Wheel && !i.wheel);
        let twice = waits || (i.place != Place::Menu && !i.wheel && !i.magazine);
        if down && self.b.is_none() {
            let second = twice && self.first.take().is_some_and(|(at, _)| now.saturating_duration_since(at) < TWICE);
            if second {
                self.map.tap(now);
            } else if twice {
                self.first = Some((now, waits));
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
        if let Some((_, waited)) = self.first.filter(|(at, _)| now.saturating_duration_since(*at) >= TWICE) {
            self.first = None;
            if waited && waits && !down {
                if phones { &mut self.up } else { &mut self.lights }.tap(now);
            }
        }
        let lights = self.lights.step(false, now);
        let map = self.map.step(false, now);
        let up = self.up.step(false, now);
        (if title || lights { B } else { 0 }) | if map { VIEW } else { 0 } | if up { UP } else { 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Held = Held {
        place: Place::Foot, phone: false, wheel: false, magazine: false, grips: [false; 2], stick: [0.0; 2],
        left_click: false, right_click: false, phone_right: false, free: true, right_stick: [0.0; 2], keys: [false; 4], armed: true, draws: false, steers: true, busy: false, triggers: [0.0; 2],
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
        assert_eq!(buttons(&[(0, grip), (50, REST), (240, REST), (260, REST)]), [0, LEFT_SHOULDER, LEFT_SHOULDER, 0]);
        // Never long enough for the weapon wheel, unless it is held on.
        assert_eq!(buttons(&[(0, grip), (160, grip), (300, REST), (370, REST)]), [0, LEFT_SHOULDER, LEFT_SHOULDER, 0]);
        // The stick already chooses in it.
        assert_eq!(buttons(&[(0, grip), (20, Held { right_stick: [1.0, 0.0], ..grip })]), [0, LEFT_SHOULDER]);
        // An empty hand draws at once, without the button.
        let empty = |right| Held { armed: false, draws: true, grips: [false, right], ..REST };
        let out = run(&[(0, empty(true)), (100, empty(false)), (110, empty(false))]);
        assert_eq!(out.iter().map(|g| (g.buttons, g.draws)).collect::<Vec<_>>(), [(0, false), (0, true), (0, false)]);
        // Held is the wheel, in which the other grip changes its page.
        let wheel = Held { wheel: true, grips: [true, true], ..REST };
        assert_eq!(buttons(&[(0, grip), (900, grip), (1000, wheel)]), [0, LEFT_SHOULDER, LEFT_SHOULDER | RIGHT_SHOULDER]);
        // The title's menus keep the tabs left and right.
        let menu = |grips| Held { place: Place::Menu, grips, ..REST };
        assert_eq!(buttons(&[(0, menu([true, false])), (300, menu([false, false])), (400, menu([false, true]))]), [LEFT_SHOULDER, 0, RIGHT_SHOULDER]);
        // An aircraft turns with them, stick and all.
        let air = Held { place: Place::Air, stick: [0.0, 1.0], grips: [true, false], ..REST };
        assert_eq!(run(&[(0, air)]).iter().map(|g| (g.buttons, g.stick_taken)).collect::<Vec<_>>(), [(LEFT_SHOULDER, [false; 2])]);
    }

    #[test]
    fn the_left_grip_makes_the_stick_a_d_pad() {
        let grip = |x, y| Held { grips: [true, false], stick: [x, y], ..REST };
        let out = run(&[(0, grip(0.0, 0.0)), (100, grip(0.0, 0.9)), (900, grip(0.2, 0.5)), (950, grip(0.0, 0.1)), (1000, grip(-0.9, 0.0)), (1100, REST)]);
        assert_eq!(out.iter().map(|g| g.buttons).collect::<Vec<_>>(), [0, UP, 0, 0, LEFT, 0]);
        assert!(out[..5].iter().all(|g| g.stick_taken == [true; 2]) && out[5].stick_taken == [false; 2]);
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
        assert_eq!(out.iter().map(|g| (g.buttons, g.stick_taken)).collect::<Vec<_>>(), [(0, [false; 2]), (0, [false; 2]), (0, [true; 2]), (UP, [true; 2])]);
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
        let phone = |stick, left| Held { phone: true, stick, grips: [left, false], ..REST };
        let seen = |steps: &[(u64, Held)]| run(steps).iter().map(|g| (g.buttons, g.stick_taken)).collect::<Vec<_>>();
        // Without the grip the stick walks. With it, it moves on the phone, and does not walk on
        // when the grip opens first.
        assert_eq!(seen(&[(0, phone([0.9, 0.0], false)), (100, phone([0.0; 2], true)), (200, phone([0.9, 0.0], true)), (300, phone([0.9, 0.0], false)), (400, phone([0.0; 2], false)), (500, phone([0.9, 0.0], false))]),
            [(0, [false; 2]), (0, [true; 2]), (RIGHT, [true; 2]), (0, [true; 2]), (0, [false; 2]), (0, [false; 2])]);
        // Walking goes on while the grip closes.
        assert_eq!(seen(&[(0, phone([0.0, 1.0], false)), (100, phone([0.0, 1.0], true)), (200, phone([0.0; 2], true)), (300, phone([0.0, 1.0], true))]),
            [(0, [false; 2]), (0, [false; 2]), (0, [true; 2]), (UP, [true; 2])]);
        // The push that took it out neither moves on it nor walks.
        let out = Held { phone: false, ..phone([0.0, 1.0], true) };
        assert_eq!(seen(&[(0, Held { stick: [0.0; 2], ..out }), (50, out), (300, phone([0.0, 1.0], true)), (400, phone([0.0, 1.0], false)), (500, phone([0.0; 2], true)), (600, phone([0.0, -1.0], true))])[2..],
            [(0, [true; 2]), (0, [true; 2]), (0, [true; 2]), (DOWN, [true; 2])]);
    }

    #[test]
    fn on_the_phone_in_a_car_y_does_not_get_out_and_the_stick_still_steers() {
        let phone = |stick, left| Held { place: Place::Wheel, phone: true, stick, grips: [left, false], ..REST };
        for (pressed, given) in [([true, false, false, false], X), ([false, true, false, false], B), ([false, false, true, false], A), ([false, false, false, true], B)] {
            assert_eq!(buttons(&[(0, Held { keys: pressed, ..phone([0.0; 2], false) })]), [given]);
        }
        let seen = |steps: &[(u64, Held)]| run(steps).iter().map(|g| (g.buttons, g.stick_taken)).collect::<Vec<_>>();
        assert_eq!(seen(&[(0, phone([0.9, 0.1], false)), (100, phone([0.1, -0.9], false)), (200, phone([0.0; 2], false)), (300, phone([0.9, 0.1], true))]),
            [(0, [false, true]), (DOWN, [false, true]), (0, [false, true]), (RIGHT, [true, true])]);
        // The push that took it out is over first.
        let out = Held { phone: false, ..phone([0.0, 1.0], true) };
        let rest = Held { stick: [0.0; 2], ..out };
        assert_eq!(buttons(&[(0, rest), (50, out), (100, phone([0.0, 1.0], true)), (900, phone([0.0; 2], true)), (950, phone([0.0, 1.0], true))]), [0, UP, 0, 0, UP]);
        // Neither the weapon wheel nor shots.
        let grip = Held { grips: [false, true], triggers: [0.0, 1.0], ..phone([0.0; 2], false) };
        assert_eq!(run(&[(0, Held { triggers: [0.0; 2], ..grip }), (900, grip)]).iter().map(|g| (g.buttons, g.right_trigger)).collect::<Vec<_>>(), [(0, 0.0), (0, 1.0)]);
    }

    #[test]
    fn in_the_right_hand_b_takes_the_phone_out_and_the_right_stick_works_it() {
        let rest = Held { phone_right: true, armed: false, ..REST };
        let b = |held| Held { keys: [false, true, false, false], ..held };
        let phone = Held { phone: true, ..rest };
        // Out, and away again without coming back.
        assert_eq!(buttons(&[(0, b(rest)), (80, rest), (290, rest), (310, rest), (500, rest), (520, rest), (700, phone), (900, b(phone)), (950, b(rest)), (1300, rest), (1400, rest)]),
            [0, 0, 0, UP, UP, 0, 0, B, 0, 0, 0]);
        assert_eq!(buttons(&[(0, b(rest)), (80, rest), (200, b(rest)), (390, rest), (410, rest), (900, rest)]), [0, 0, VIEW, VIEW, 0, 0]);
        // Held it is the title's, and with a weapon in the hand it is at once.
        assert_eq!(buttons(&[(0, b(rest)), (290, b(rest)), (310, b(rest)), (900, rest), (1300, rest)]), [0, 0, B, 0, 0]);
        assert_eq!(buttons(&[(0, b(Held { armed: true, magazine: true, ..rest })), (80, rest), (500, rest)]), [B, 0, 0]);
        assert_eq!(buttons(&[(0, b(Held { free: false, ..rest })), (80, rest), (500, rest)]), [B, 0, 0]);
        // Its keys are the title's, and the left hand walks and steers.
        for place in [Place::Foot, Place::Wheel, Place::Seat] {
            let phone = Held { place, stick: [0.0, 1.0], grips: [true, false], ..phone };
            let out = run(&[(0, phone), (100, Held { right_stick: [1.0, 0.0], ..phone }), (200, phone), (300, Held { keys: [true, false, true, true], ..phone })]);
            assert_eq!(out.iter().map(|g| g.buttons).collect::<Vec<_>>(), [0, RIGHT, 0, A | X | Y], "{place:?}");
            assert!(out.iter().all(|g| g.right_taken && g.stick_taken == [false; 2]));
        }
    }

    #[test]
    fn at_the_wheel_the_right_grip_is_the_weapon_wheel_and_with_the_trigger_it_shoots() {
        let at = |right, pull, wheel| Held { place: Place::Wheel, grips: [true, right], triggers: [0.0, pull], wheel, ..REST };
        let seen = |steps: &[(u64, Held)]| run(steps).iter().map(|g| (g.buttons, g.aims, g.right_trigger)).collect::<Vec<_>>();
        // The trigger still held is the gas, which stays when it is let go.
        assert_eq!(seen(&[(0, at(false, 0.8, false)), (100, at(true, 0.8, false)), (400, at(true, 0.5, false)), (420, at(true, 0.0, false)),
            (700, at(true, 1.0, false)), (900, at(true, 0.0, false)), (1700, at(true, 0.0, false)), (1800, at(false, 0.0, false))]),
            [(0, false, 0.8), (0, true, 0.8), (0, true, 0.5), (0, true, 0.8), (RIGHT_SHOULDER, true, 0.8), (0, true, 0.8), (0, true, 0.8), (0, false, 0.0)]);
        // The wheel opens for the right stick, or after a while. Then the trigger takes what is
        // chosen, and shoots with its next pull.
        let push = |held| Held { right_stick: [0.0, 1.0], ..held };
        assert_eq!(seen(&[(0, at(true, 0.0, false)), (100, push(at(true, 0.0, false))), (350, push(at(true, 0.0, true))), (900, at(true, 1.0, true)), (1000, at(true, 1.0, false)), (1100, at(true, 0.0, false)), (1200, at(true, 1.0, false))]),
            [(0, true, 0.0), (LEFT_SHOULDER, true, 0.0), (LEFT_SHOULDER, false, 0.0), (0, false, 0.0), (0, true, 0.0), (0, true, 0.0), (RIGHT_SHOULDER, true, 0.0)]);
        assert_eq!(buttons(&[(0, at(true, 0.0, false)), (690, at(true, 0.0, false)), (710, at(true, 0.0, false)), (1100, at(true, 0.0, true)), (1200, at(true, 1.0, true)), (1300, at(true, 1.0, false))]),
            [0, 0, LEFT_SHOULDER, LEFT_SHOULDER, 0, RIGHT_SHOULDER]);
        // The brake ends the gas.
        let brakes = Held { triggers: [0.6, 0.0], ..at(true, 0.0, false) };
        assert_eq!(seen(&[(0, at(true, 0.8, false)), (100, at(true, 0.0, false)), (200, brakes), (300, at(true, 0.0, false))]).iter().map(|s| s.2).collect::<Vec<_>>(), [0.8, 0.8, 0.0, 0.0]);
        // X is the title's.
        let x = Held { keys: [false, false, true, false], ..at(false, 0.0, false) };
        assert_eq!(buttons(&[(0, x), (900, x)]), [X, X]);
    }

    #[test]
    fn a_short_grip_at_the_wheel_draws_and_the_trigger_never_puts_away() {
        let at = |right, pull, armed| Held { place: Place::Wheel, grips: [false, right], triggers: [0.0, pull], armed, ..REST };
        for armed in [false, true] {
            assert_eq!(buttons(&[(0, at(true, 0.0, armed)), (150, at(false, 0.0, armed)), (290, at(false, 0.0, armed)), (310, at(false, 0.0, armed))]), [0, LEFT_SHOULDER, LEFT_SHOULDER, 0]);
        }
        assert_eq!(buttons(&[(0, at(true, 0.0, true)), (100, at(true, 1.0, true)), (200, at(false, 0.0, true)), (400, at(false, 0.0, true))]), [0, RIGHT_SHOULDER, 0, 0]);
        // With none out it draws first, and shoots once it is out.
        assert_eq!(buttons(&[(0, at(true, 0.0, false)), (100, at(true, 1.0, false)), (240, at(true, 1.0, false)), (260, at(true, 1.0, false)), (600, at(true, 1.0, false)), (700, at(true, 1.0, true))]),
            [0, LEFT_SHOULDER, LEFT_SHOULDER, 0, 0, RIGHT_SHOULDER]);
        // The weapon wheel is about to open, or open: let go in time that draws, later it takes a press of its own.
        assert_eq!(buttons(&[(0, at(true, 0.0, false)), (210, at(true, 0.0, false)), (350, at(true, 1.0, false)), (550, at(true, 1.0, false))]), [0, LEFT_SHOULDER, 0, 0]);
        assert_eq!(buttons(&[(0, at(true, 0.0, false)), (210, at(true, 0.0, false)), (900, at(true, 1.0, false)), (1100, at(true, 1.0, false)), (1250, at(true, 1.0, false)), (2300, at(true, 1.0, false)), (2450, at(true, 1.0, false))]),
            [0, LEFT_SHOULDER, 0, LEFT_SHOULDER, 0, 0, RIGHT_SHOULDER]);
    }

    #[test]
    fn the_left_grip_at_the_wheel_only_steers_and_is_the_d_pad() {
        let grip = |x| Held { place: Place::Wheel, grips: [true, false], stick: [x, 0.0], ..REST };
        assert_eq!(buttons(&[(0, grip(0.0)), (900, grip(0.0)), (1000, grip(1.0)), (1100, grip(0.0)), (1200, Held { place: Place::Wheel, ..REST })]), [0, 0, RIGHT, 0, 0]);
        let wheel = Held { wheel: true, grips: [true, true], ..grip(0.0) };
        assert_eq!(buttons(&[(0, wheel)]), [LEFT_SHOULDER]);
        // Without steering by hand it is the title's button, as on foot.
        let still = Held { steers: false, ..grip(0.0) };
        assert_eq!(buttons(&[(0, still), (300, still), (450, still)]), [0, 0, RIGHT_SHOULDER]);
    }

    #[test]
    fn a_hand_with_a_magazine_presses_nothing_else() {
        let grip = |busy| Held { grips: [true, false], stick: [0.0, 0.0], busy, ..REST };
        assert_eq!(buttons(&[(0, grip(false)), (50, grip(true)), (900, grip(true)), (950, Held { grips: [false; 2], ..grip(true) }), (1000, REST)]), [0; 5]);
    }
}
