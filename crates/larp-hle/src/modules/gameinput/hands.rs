//! One job per hand (`larp_gpu::vr::one_job_per_hand`). The right hand holds the weapon: its grip is
//! LB, the click of its stick crouches and, held, takes cover. The left hand is the D-pad while its
//! grip is held, also on the phone, which it holds and where the click of its stick selects. At the
//! wheel its stick drives, and the triggers do as well until a weapon is out: then the right one is its,
//! and the left one still brakes. Where that cannot be told the right trigger shoots while the right
//! grip is held.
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
/// A hand that draws only at its places on the body closes for many things: that long it is not yet the
/// weapon wheel. And then LB is held for so long at least, for a shorter press draws.
const BARE: Duration = Duration::from_millis(400);
const OPENS: Duration = Duration::from_millis(350);
/// One program of the phone is left by then, or the phone is away.
const LEAVES: Duration = Duration::from_millis(900);
/// After the weapon wheel closed, a weapon chosen there is out by then.
const CHOSEN: Duration = Duration::from_millis(900);
/// How long a pull waits for its shot: an arm at rest is raised first, which takes the title 350 ms.
const LATE: Duration = Duration::from_millis(700);
/// The arm stays raised this long after a pull, for the next one.
const RAISED: Duration = Duration::from_millis(2000);
/// The left stick is gas and brake from here, and all of it there: not already when it steers.
const STICK_FROM: f32 = 0.25;
const STICK_FULL: f32 = 0.9;
/// This far off its side (degrees) the stick drives a little, and from the second on fully: a sharp
/// turn needs gas, too.
const STICK_OFF_SIDE: [f32; 2] = [10.0, 40.0];
const STICK_LITTLE: f32 = 0.25;

/// What the left stick gives at the wheel besides steering: gas, or below zero the brake.
fn stick_gas([x, y]: [f32; 2]) -> f32 {
    let far = ((x.hypot(y) - STICK_FROM) / (STICK_FULL - STICK_FROM)).clamp(0.0, 1.0);
    let off_side = y.abs().atan2(x.abs()).to_degrees() - STICK_OFF_SIDE[0];
    if off_side < 0.0 {
        return 0.0;
    }
    let part = (off_side / (STICK_OFF_SIDE[1] - STICK_OFF_SIDE[0])).min(1.0);
    far * (STICK_LITTLE + (1.0 - STICK_LITTLE) * part) * y.signum()
}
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

/// What the right grip of an empty hand does where weapons are drawn at their places on the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bare {
    /// It is not empty, or draws anywhere.
    No,
    /// It is at none of those places.
    Away,
    /// It is, in a vehicle: there it draws the last one. On foot `holster` sees to that.
    There,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub place: Place,
    /// The title's map is open: it has a D-pad of its own for what it shows.
    pub map: bool,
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
    pub bare: Bare,
    /// The left hand steers while its grip is held.
    pub steers: bool,
    /// The hands follow the controllers at the wheel: a grip that holds it is not among `grips`.
    pub loose: bool,
    /// At the wheel a weapon is known to be out: the triggers are its.
    pub gun: bool,
    /// The vehicle has a gun of its own and no use for others: the right grip and the trigger fire it.
    pub own_gun: bool,
    /// How often it has been fired, if that can be told.
    pub shots: Option<u32>,
    /// The left stick is gas and brake, too.
    pub stick_drives: bool,
    /// The left hand has a magazine, or is taking one.
    pub busy: bool,
    /// The title has something there to pick up, for which its button is LB.
    pub pickup: bool,
    /// The title has something in the right hand that is no weapon: the grip only holds on to it.
    pub full: bool,
    /// It is food or a drink, which the hand brings to the mouth: no RB for it.
    pub eats: bool,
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
    /// Puts the one in the hand away.
    pub away: bool,
    /// Aims from a vehicle, without which the title does not shoot.
    pub aims: bool,
    /// The left stick is the D-pad now: sideways, and up and down.
    pub stick_taken: [bool; 2],
    /// The right stick is.
    pub right_taken: bool,
    pub left_trigger: f32,
    pub right_trigger: f32,
}

/// Whose a trigger is at the wheel, from the pull until it is let go.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Whose {
    Nobody,
    Car,
    Gun,
}

impl Whose {
    fn step(&mut self, pull: f32, gun: bool) {
        if pull < 0.1 {
            *self = Self::Nobody;
        } else if *self == Self::Nobody {
            *self = if gun { Self::Gun } else { Self::Car };
        }
    }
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

/// The right grip closed while the left hand has the phone. The title opens no weapon wheel with the
/// phone out: held, the grip puts it away first, and with nothing chosen it comes back.
#[derive(Clone, Copy)]
struct Beside {
    since: Instant,
    /// B was pressed last then: in one of its programs that only leaves the program.
    away: Option<Instant>,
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
    /// The right grip was closed by an empty hand: when, if it can become the weapon wheel, and whether it
    /// has. And whether it is closed at all.
    bare: Option<(Option<Instant>, bool)>,
    closed: bool,
    /// The right grip closed on foot, and whether it is LB by now.
    squeeze: Option<(Instant, bool)>,
    beside: Option<Beside>,
    /// The trigger of a gun beside the phone was pulled: when B was last pressed for that.
    shut: Option<Instant>,
    /// The phone went away for the weapon wheel, which is open or was until then.
    back: Option<Instant>,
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
    /// The left and the right trigger's.
    whose: [Whose; 2],
    pulled: bool,
    /// When the trigger was pulled, and how often the weapon had been fired by then.
    fire: Option<(Instant, Option<u32>)>,
    /// When it last shot.
    raised: Option<Instant>,
}

impl Hands {
    pub(super) const fn new() -> Self {
        const FREE: Press = Press(None);
        Self { lb: FREE, rb: FREE, bare: None, closed: false, squeeze: None, beside: None, shut: None, back: None, crouch: FREE, cover: FREE, map: FREE, lights: FREE, up: FREE, shift: None, direction: 0, pushed: None, stale: false, rests: false, phone: false, click: None, b: None, first: None, shots: None, whose: [Whose::Nobody; 2], pulled: false, fire: None, raised: None }
    }

    pub(super) fn step(&mut self, i: &Held, now: Instant) -> Given {
        let mut out = Given::default();
        let bare = self.bare(i, now);
        let i = &Held { grips: [i.grips[0], i.grips[1] && bare.is_none()], ..*i };
        let bare = bare == Some(true);
        let [a, b, x, y] = i.keys;
        let left_phone = i.phone && !i.phone_right;
        // The hand that has the phone selects with a click of its stick. Y is the phone's own key,
        // but in a vehicle the title would get out with it.
        let selects = left_phone && i.left_click && i.grips[0];
        let y = y && !(left_phone && i.place != Place::Foot);
        for (on, button) in [(a || selects, A), (x, X), (y, Y), (i.left_click && !selects, LEFT_STICK)] {
            if on {
                out.buttons |= button;
            }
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
        let first = self.gun_first(i, now, left_phone);
        let away = self.wheel_beside(i, now, left_phone, &mut out) || first;
        let (mut lb, mut rb) = match i.place {
            Place::Menu | Place::Air => (left, right),
            // The left one is for the phone's stick, and the right one is the weapon wheel's, for which
            // the phone goes away.
            _ if i.phone => (false, false),
            Place::Foot => (weapon, left),
            // The hand that steers does not turn the weapon wheel's pages.
            _ => (right, left && !(i.place == Place::Wheel && i.steers && !i.loose)),
        };
        // A wheel the D-pad opened, the radio's, stays open for as long as it is held.
        let holds_open = i.wheel && self.direction != 0 && left && !right;
        if i.map {
            // The squeeze that came here from the next tab does not also leave again.
            let came = left && self.shift.is_none() && self.lb.0.is_some();
            lb = self.shift(i, now, &mut out);
            if let Some(shift) = self.shift.as_mut().filter(|_| came) {
                shift.used = true;
                lb = false;
            }
        } else if by_hand && !i.phone && (!i.wheel || holds_open) && !i.busy {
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
        // The left one is the brake, also with a weapon out: that aims with the hand.
        for (whose, (pull, gun)) in self.whose.iter_mut().zip(i.triggers.into_iter().zip([false, i.gun])) {
            // The one that puts the phone away is the gun's from then on.
            whose.step(pull, drives && (gun || ((right || bare) && i.wheel)) || gun && left_phone && i.place == Place::Wheel);
        }
        out.left_trigger = if self.whose[0] == Whose::Gun { 0.0 } else { i.triggers[0] };
        out.right_trigger = if left_phone && i.gun { 0.0 } else { self.trigger(drives && right, i, now) };
        if drives {
            // Its times are its own.
            let (wheel, shoots, aims) = self.right_grip(i, now);
            if wheel {
                out.buttons |= LEFT_SHOULDER;
            }
            lb = false;
            let shoots = self.shoots(shoots, i, now);
            out.aims = aims || shoots || (i.gun && !i.wheel && self.raised.is_some());
            if shoots {
                out.buttons |= RIGHT_SHOULDER;
            }
        } else {
            (self.pulled, self.fire, self.raised) = (false, None, None);
        }
        if i.place == Place::Wheel && i.stick_drives && !out.stick_taken[1] {
            let gas = stick_gas(i.stick);
            // A trigger that drives already knows better.
            if gas > 0.0 && self.whose[0] != Whose::Car {
                out.right_trigger = out.right_trigger.max(gas);
            } else if gas < 0.0 && self.whose[1] != Whose::Car {
                out.left_trigger = out.left_trigger.max(-gas);
            }
        }
        if self.lb.step(lb || bare, now) {
            out.buttons |= LEFT_SHOULDER;
        }
        if self.rb.step(rb, now) && !(i.eats && i.place == Place::Foot && !i.phone) {
            out.buttons |= RIGHT_SHOULDER;
        }
        self.click(i, now, &mut out);
        out.buttons |= if i.phone { if b || away { B } else { 0 } } else { self.b(i, b, now) };
        out
    }

    /// Whether the weapon shoots, at the wheel. With `gripped`, what the right grip and the trigger
    /// say; a weapon known to be out takes the trigger alone. A short pull lasts until its shot.
    fn shoots(&mut self, gripped: bool, i: &Held, now: Instant) -> bool {
        let alone = i.gun && self.whose[1] == Whose::Gun && self.shots.is_none() && !i.wheel;
        self.pulled = alone && i.triggers[1] > if self.pulled { 0.25 } else { 0.45 };
        let pulled = gripped || self.pulled;
        if pulled {
            self.fire.get_or_insert((now, i.shots));
            self.raised = Some(now);
        }
        let waits = |(at, shots): (Instant, Option<u32>)| i.gun && shots.is_some() && shots == i.shots && now.saturating_duration_since(at) < LATE;
        let on = pulled || self.fire.is_some_and(waits);
        if !on {
            self.fire = None;
        }
        self.raised = self.raised.filter(|at| i.gun && now.saturating_duration_since(*at) < RAISED);
        on
    }

    /// Whether the right grip was closed by an empty hand that draws only at its places ([`Bare`]), and if
    /// so, whether it is the weapon wheel by now. Otherwise it does nothing there.
    fn bare(&mut self, i: &Held, now: Instant) -> Option<bool> {
        let closes = !std::mem::replace(&mut self.closed, i.grips[1]);
        if !i.grips[1] || i.phone || matches!(i.place, Place::Air | Place::Menu) {
            self.bare = None;
            return None;
        }
        if closes {
            self.bare = match i.bare {
                Bare::No => None,
                Bare::Away => Some((Some(now).filter(|_| !i.full), false)),
                Bare::There => {
                    self.lb.0 = Some(now + DRAW);
                    Some((None, false))
                }
            };
        }
        let (since, wheel) = self.bare.as_mut()?;
        if !*wheel && since.is_some_and(|since| now.saturating_duration_since(since) >= BARE) {
            *wheel = true;
            self.lb.0 = Some(now + OPENS);
        }
        Some(*wheel)
    }

    /// The right grip on foot: whether it is LB, held for the weapon wheel. Let go before, it draws
    /// the weapon or puts it away.
    fn squeeze(&mut self, i: &Held, now: Instant, out: &mut Given) -> bool {
        if i.place != Place::Foot || i.phone || i.wheel {
            self.squeeze = i.grips[1].then_some((now, true));
            return i.grips[1];
        }
        if i.full {
            self.squeeze = None;
            return false;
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

    /// The title does not shoot with the phone out: the trigger of a gun beside it puts the phone away
    /// first, and held on it then shoots. Whether that is B now.
    fn gun_first(&mut self, i: &Held, now: Instant, left_phone: bool) -> bool {
        let gun = if i.place == Place::Foot { i.armed && !i.full } else { i.gun };
        if !left_phone || !gun || i.triggers[1] < 0.5 {
            self.shut = None;
            return false;
        }
        let at = self.shut.filter(|at| now.saturating_duration_since(*at) < LEAVES).unwrap_or(now);
        self.shut = Some(at);
        now.saturating_duration_since(at) < PRESS
    }

    /// The right grip while the phone is out: whether B puts it away for the weapon wheel, which the
    /// grip is as soon as it is gone. On foot a short squeeze puts a weapon away; of an empty hand it is
    /// RB, which some of the phone has a use for.
    fn wheel_beside(&mut self, i: &Held, now: Instant, left_phone: bool, out: &mut Given) -> bool {
        if !i.phone {
            self.beside = None;
            let gun = if i.place == Place::Foot { i.armed } else { i.gun };
            if gun || i.grips[0] || matches!(i.place, Place::Menu | Place::Air) {
                self.back = None;
            } else if i.grips[1] || i.wheel {
                self.back = self.back.map(|_| now);
            } else if self.back.is_some_and(|at| now.saturating_duration_since(at) >= CHOSEN) {
                self.back = None;
                self.up.tap(now);
            }
            return false;
        }
        self.back = None;
        if !i.grips[1] {
            if self.beside.take().is_some_and(|b| b.away.is_none() && now.saturating_duration_since(b.since) < DRAWS) && i.place == Place::Foot {
                if i.armed { out.away = true } else { self.rb.tap(now) }
            }
            return false;
        }
        let beside = self.beside.get_or_insert(Beside { since: now, away: None });
        if !left_phone || now.saturating_duration_since(beside.since) < DRAWS {
            return false;
        }
        self.back = Some(now);
        let at = beside.away.filter(|at| now.saturating_duration_since(*at) < LEAVES).unwrap_or(now);
        beside.away = Some(at);
        now.saturating_duration_since(at) < PRESS
    }

    /// The left stick on the phone, on which the title takes only the D-pad. With the grip it is
    /// that; without, it still walks and drives.
    fn phone_stick(&mut self, i: &Held, now: Instant, out: &mut Given) {
        let far = i.stick[0].abs().max(i.stick[1].abs());
        if !i.grips[0] {
            self.shift = None;
        } else {
            // What took the phone out is no walk.
            let walks = far > 0.35 && !self.stale && !self.rests;
            let shift = self.shift.get_or_insert(Shift { since: now, walks, used: true });
            shift.walks &= far > 0.35;
            if shift.walks && i.place != Place::Seat {
                return;
            }
        }
        // At the wheel it drives, as on foot it walks.
        if i.place != Place::Seat && !i.grips[0] {
            self.direction = 0;
            self.stale &= far >= 0.35;
            return;
        }
        let direction = self.push(i.stick, now);
        out.stick_taken = [true; 2];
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

    /// The gas of the right trigger. While the right grip is held it shoots, once it was let go; the
    /// car keeps the gas it had then, until it brakes or the grip opens.
    fn trigger(&mut self, grip: bool, i: &Held, now: Instant) -> f32 {
        let [brake, pull] = i.triggers;
        let guns = self.whose[1] == Whose::Gun;
        if !grip {
            if self.shots.take().is_some_and(|s| !i.own_gun && s.first.is_none() && s.lb.is_none() && now.saturating_duration_since(s.since) < EMPTY + DRAW) {
                self.lb.0 = Some(now + DRAW);
            }
            return if guns { 0.0 } else { pull };
        }
        // It closes around a weapon that already shoots.
        let shooting = guns && i.gun && !i.wheel;
        let shots = self.shots.get_or_insert(Shots {
            gas: if guns { 0.0 } else { pull }, free: shooting, pulled: shooting, since: now, lb: None, first: shooting.then_some((now, true)), picked: false, chose: false,
        });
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
        if shots.pulled {
            // Not the car's when the grip opens first.
            self.whose[1] = Whose::Gun;
        }
        shots.gas
    }

    /// The right grip at the wheel: LB, whether it shoots and whether it aims. Held it is LB, for the
    /// weapon wheel, until the trigger is pulled. With no weapon out that draws one first.
    fn right_grip(&mut self, i: &Held, now: Instant) -> (bool, bool, bool) {
        let Some(shots) = &mut self.shots else { return (false, false, false) };
        if i.own_gun {
            return (false, shots.pulled, false);
        }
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
        // There the title would shoot.
        let loose = i.place == Place::Wheel && i.loose;
        if !i.grips[0] {
            self.direction = 0;
            let tapped = self.shift.take().is_some_and(|s| !s.used && now.saturating_duration_since(s.since) < ALONE);
            if tapped && i.pickup {
                self.lb.tap(now);
                return false;
            }
            return tapped && !steers && !loose;
        }
        let shift = self.shift.get_or_insert(Shift { since: now, walks: far > 0.35, used: false });
        if i.pickup && !shift.used && self.direction == 0 && now.saturating_duration_since(shift.since) >= SQUEEZE {
            // Either hand takes what lies there, and the title knows one button for it.
            shift.used = true;
            self.lb.tap(now);
        }
        shift.walks &= far > 0.35;
        if shift.walks {
            return !steers && !loose && now.saturating_duration_since(shift.since) >= ALONE;
        }
        out.stick_taken = [true; 2];
        self.push(i.stick, now);
        let Some(shift) = &mut self.shift else { return false };
        shift.used |= self.direction != 0;
        let since = self.pushed.map_or(Duration::ZERO, |at| now.saturating_duration_since(at));
        if self.direction != UP || !(UP_TAP..UP_HELD).contains(&since) {
            out.buttons |= self.direction;
        }
        !shift.used && !steers && !loose && now.saturating_duration_since(shift.since) >= ALONE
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
        place: Place::Foot, map: false, phone: false, wheel: false, magazine: false, grips: [false; 2], stick: [0.0; 2],
        left_click: false, right_click: false, phone_right: false, free: true, right_stick: [0.0; 2], keys: [false; 4], armed: true, draws: false, bare: Bare::No, steers: true, busy: false, pickup: false, full: false, eats: false, triggers: [0.0; 2],
        loose: false, gun: false, own_gun: false, shots: None, stick_drives: false,
    };
    /// At the wheel with the hands off it, and the left stick to drive.
    const DRIVING: Held = Held { place: Place::Wheel, steers: false, loose: true, armed: false, stick_drives: true, ..REST };

    /// Runs steps of (milliseconds, input) and gives what came out of each.
    fn run(steps: &[(u64, Held)]) -> Vec<Given> {
        let (t0, mut hands) = (Instant::now(), Hands::new());
        steps.iter().map(|(ms, held)| hands.step(held, t0 + Duration::from_millis(*ms))).collect()
    }

    fn buttons(steps: &[(u64, Held)]) -> Vec<u32> {
        run(steps).iter().map(|g| g.buttons).collect()
    }

    #[test]
    fn an_empty_hand_draws_only_at_the_body() {
        let bare = |place, bare, right| Held { place, bare, armed: false, grips: [false, right], ..REST };
        for place in [Place::Foot, Place::Wheel, Place::Seat] {
            // Away from the body a squeeze is nothing, however long it takes, until it is the wheel: and that opens.
            let away = |right| bare(place, Bare::Away, right);
            assert_eq!(buttons(&[(0, away(true)), (390, away(true)), (395, away(false)), (600, away(false))]), [0; 4], "{place:?}");
            assert_eq!(buttons(&[(0, away(true)), (410, away(true)), (420, away(false)), (740, away(false)), (770, away(false))]), [0, LEFT_SHOULDER, LEFT_SHOULDER, LEFT_SHOULDER, 0], "{place:?}");
        }
        // In a car it draws at the hip, once, and the trigger stays the car's until the weapon is out.
        let there = |gun, right| Held { gun, armed: gun, triggers: [0.0, 0.5], loose: true, ..bare(Place::Wheel, if gun { Bare::No } else { Bare::There }, right) };
        let out = run(&[(0, there(false, true)), (100, there(false, true)), (160, there(false, true)), (900, there(true, true))]);
        assert_eq!(out.iter().map(|g| g.buttons).collect::<Vec<_>>(), [LEFT_SHOULDER, LEFT_SHOULDER, 0, 0]);
        assert!(out.iter().all(|g| g.right_trigger == 0.5 && !g.aims));
        // And the grip that is still closed then does not keep that weapon from shooting.
        let pulls = |gun, pull| Held { triggers: [0.0, pull], ..there(gun, true) };
        let out = run(&[(0, pulls(false, 0.0)), (500, pulls(true, 0.0)), (600, pulls(true, 1.0)), (700, pulls(true, 1.0))]);
        assert_eq!(out.iter().map(|g| g.buttons & RIGHT_SHOULDER != 0).collect::<Vec<_>>(), [false, false, true, true]);
        // With something in the hand that is no weapon it holds on to that.
        let full = |right| Held { full: true, ..bare(Place::Foot, Bare::Away, right) };
        assert_eq!(buttons(&[(0, full(true)), (900, full(true)), (950, full(false))]), [0; 3]);
    }

    #[test]
    fn the_trigger_of_a_gun_beside_the_phone_puts_that_away() {
        let phone = |phone, armed, pull| Held { phone, armed, triggers: [0.0, pull], ..REST };
        let press = PRESS.as_millis() as u64;
        let out = run(&[(0, phone(true, true, 1.0)), (press + 20, phone(true, true, 1.0)), (press + 40, phone(false, true, 1.0))]);
        assert_eq!(out.iter().map(|g| (g.buttons & B != 0, g.right_trigger)).collect::<Vec<_>>(), [(true, 1.0), (false, 1.0), (false, 1.0)]);
        // Another of its programs was open.
        let leaves = LEAVES.as_millis() as u64;
        assert_eq!(buttons(&[(0, phone(true, true, 1.0)), (leaves - 10, phone(true, true, 1.0)), (leaves + 10, phone(true, true, 1.0))]), [B, 0, B]);
        assert_eq!(buttons(&[(0, phone(true, false, 1.0)), (100, phone(true, true, 0.2))]), [0, 0], "an empty hand, and no pull");
        // At the wheel it is no gas meanwhile.
        let car = run(&[(0, Held { phone: true, gun: true, armed: true, loose: true, triggers: [0.0, 1.0], ..DRIVING })]);
        assert!(car[0].right_trigger == 0.0 && car[0].buttons & B != 0);
    }

    #[test]
    fn a_weapon_beside_the_phone_is_put_away_by_a_short_squeeze() {
        let phone = |armed, right| Held { phone: true, armed, grips: [false, right], ..REST };
        let out = run(&[(0, phone(true, true)), (120, phone(true, false)), (130, phone(false, false))]);
        assert_eq!(out.iter().map(|g| (g.buttons, g.away)).collect::<Vec<_>>(), [(0, false), (0, true), (0, false)]);
        assert_eq!(buttons(&[(0, phone(false, true)), (120, phone(false, false))]), [0, RIGHT_SHOULDER]);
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
    fn the_right_grip_and_the_trigger_fire_a_tanks_gun() {
        let tank = |grip, pull| Held { own_gun: true, grips: [false, grip], triggers: [0.0, pull], ..DRIVING };
        let out = run(&[(0, tank(false, 1.0)), (50, tank(true, 1.0)), (900, tank(true, 0.0)), (950, tank(true, 1.0)), (1000, tank(true, 0.0)), (1300, tank(false, 0.0))]);
        // It neither draws anything nor opens the weapon wheel, and the tank keeps its gas.
        assert_eq!(out.iter().map(|g| g.buttons).collect::<Vec<_>>(), [0, 0, 0, RIGHT_SHOULDER, 0, 0]);
        assert_eq!(out.iter().map(|g| g.right_trigger).collect::<Vec<_>>(), [1.0, 1.0, 1.0, 1.0, 1.0, 0.0]);
        assert_eq!(buttons(&[(0, tank(true, 0.0)), (100, tank(false, 0.0)), (200, tank(false, 0.0))]), [0; 3]);
    }

    #[test]
    fn a_drink_in_the_hand_stays_there() {
        let grip = |grips| Held { grips, armed: false, full: true, eats: true, ..REST };
        assert_eq!(buttons(&[(0, grip([false, true])), (100, grip([false; 2])), (200, grip([false, true])), (900, grip([false, true])), (1000, grip([false; 2])), (1100, REST)]), [0; 6]);
        // The mouth does what RB would.
        assert_eq!(buttons(&[(0, grip([true, false])), (100, grip([false; 2])), (200, grip([false; 2]))]), [0; 3]);
        let pack = |left| Held { grips: [left, false], full: false, eats: false, armed: false, ..REST };
        assert_eq!(buttons(&[(0, pack(true)), (100, pack(false)), (400, pack(false))]), [0, RIGHT_SHOULDER, 0]);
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
    fn on_the_map_the_left_grip_is_the_d_pad_and_a_squeeze_still_the_tab_before() {
        let map = Held { place: Place::Menu, map: true, ..REST };
        let grip = Held { grips: [true, false], ..map };
        let down = Held { stick: [0.0, -1.0], ..grip };
        // Without the grip the stick moves the map.
        let moved = run(&[(0, Held { stick: [0.0, -1.0], ..map })]);
        assert_eq!((moved[0].buttons, moved[0].stick_taken), (0, [false; 2]));
        let given = run(&[(0, map), (10, grip), (60, down), (120, down), (160, grip), (200, down), (260, grip), (900, grip), (950, map), (960, map)]);
        assert_eq!(given.iter().map(|g| g.buttons).collect::<Vec<_>>(), [0, 0, DOWN, DOWN, 0, DOWN, 0, 0, 0, 0]);
        assert!(given[2].stick_taken == [true; 2] && !given[9].stick_taken[1]);
        assert_eq!(buttons(&[(0, map), (10, grip), (100, map), (250, map), (400, map)]), [0, 0, LEFT_SHOULDER, LEFT_SHOULDER, 0]);
        // From the tab after it, with the grip still closed.
        let tab = Held { map: false, ..grip };
        assert_eq!(buttons(&[(0, tab), (50, grip), (300, grip), (900, grip), (950, map), (1200, map)])[1..], [LEFT_SHOULDER, 0, 0, 0, 0]);
        // The right grip is the tab after it, as in every menu.
        assert_eq!(buttons(&[(0, Held { grips: [false, true], ..map })]), [RIGHT_SHOULDER]);
    }

    #[test]
    fn either_grip_takes_what_lies_there() {
        let near = |left, pickup| Held { pickup, armed: false, grips: [left, false], ..REST };
        // Short, and held: LB once and not RB.
        let taps = |given: Vec<u32>| given.windows(2).filter(|w| w[0] & LEFT_SHOULDER == 0 && w[1] & LEFT_SHOULDER != 0).count();
        for held in [100, 900] {
            let at = |ms: u64| near((10..10 + held).contains(&ms), true);
            let given = buttons(&(0..1600).step_by(10).map(|ms| (ms, at(ms))).collect::<Vec<_>>());
            assert!(given.iter().all(|b| b & RIGHT_SHOULDER == 0));
            assert_eq!(taps(given), 1, "{held}");
        }
        // With nothing there it is the title's own button.
        let given = buttons(&(0..900).step_by(10).map(|ms| (ms, near((10..110).contains(&ms), false))).collect::<Vec<_>>());
        assert!(given.iter().any(|b| b & RIGHT_SHOULDER != 0) && given.iter().all(|b| b & LEFT_SHOULDER == 0));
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
        for (pressed, given) in [([true, false, false, false], A), ([false, true, false, false], B), ([false, false, true, false], X), ([false, false, false, true], Y)] {
            assert_eq!(buttons(&[(0, keys(pressed))]), [given]);
        }
        // The click of its stick selects while the grip has the stick for the phone.
        let click = |left| Held { left_click: true, grips: [left, false], ..keys([false; 4]) };
        assert_eq!([buttons(&[(0, click(true))]), buttons(&[(0, click(false))])], [[A], [LEFT_STICK]]);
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
        let phone = |stick, left| Held { phone: true, stick, grips: [left, false], ..DRIVING };
        for (pressed, given) in [([true, false, false, false], A), ([false, true, false, false], B), ([false, false, true, false], X), ([false, false, false, true], 0)] {
            assert_eq!(buttons(&[(0, Held { keys: pressed, ..phone([0.0; 2], false) })]), [given]);
        }
        let seen = |steps: &[(u64, Held)]| run(steps).iter().map(|g| (g.buttons, g.stick_taken, g.left_trigger.max(g.right_trigger) > 0.5)).collect::<Vec<_>>();
        assert_eq!(seen(&[(0, phone([0.9, 0.1], false)), (100, phone([0.1, -0.9], false)), (200, phone([0.0; 2], false)), (300, phone([0.0; 2], true)), (400, phone([0.1, 0.9], true))]),
            [(0, [false; 2], false), (0, [false; 2], true), (0, [false; 2], false), (0, [true; 2], false), (UP, [true; 2], false)]);
        // Driving goes on while the grip closes.
        assert_eq!(seen(&[(0, phone([0.0, 0.9], false)), (100, phone([0.0, 0.9], true)), (200, phone([0.0; 2], true)), (300, phone([0.0, 0.9], true))]),
            [(0, [false; 2], true), (0, [false; 2], true), (0, [true; 2], false), (UP, [true; 2], false)]);
        // Somebody else drives.
        let seat = Held { place: Place::Seat, ..phone([0.0, 0.9], false) };
        assert_eq!(seen(&[(0, Held { stick: [0.0; 2], ..seat }), (100, seat)]), [(0, [true; 2], false), (UP, [true; 2], false)]);
        // The push that took it out is over first.
        let out = Held { phone: false, ..phone([0.0, 1.0], true) };
        let rest = Held { stick: [0.0; 2], ..out };
        assert_eq!(buttons(&[(0, rest), (50, out), (100, phone([0.0, 1.0], true)), (900, phone([0.0; 2], true)), (950, phone([0.0, 1.0], true))]), [0, UP, 0, 0, UP]);
        // A short squeeze does nothing, and there are no shots.
        let grip = Held { grips: [false, true], triggers: [0.0, 1.0], ..phone([0.0; 2], false) };
        assert_eq!(run(&[(0, Held { triggers: [0.0; 2], ..grip }), (100, grip), (150, Held { grips: [false; 2], ..grip })]).iter().map(|g| (g.buttons, g.right_trigger)).collect::<Vec<_>>(), [(0, 0.0), (0, 1.0), (0, 1.0)]);
    }

    #[test]
    fn beside_the_phone_the_right_grip_is_the_weapon_wheel_when_it_is_held() {
        for place in [Place::Foot, Place::Wheel, Place::Seat] {
            let phone = |on| Held { place, phone: true, armed: false, grips: [false, on], ..REST };
            let gone = |on, wheel| Held { phone: false, wheel, ..phone(on) };
            // In one of its programs it takes B twice.
            let puts = [(0, phone(true)), (180, phone(true)), (200, phone(true)), (400, phone(true)), (1110, phone(true)), (1130, phone(true))];
            assert_eq!(buttons(&puts), [0, 0, B, 0, B, B], "{place:?}");
            let away = [(0, phone(true)), (200, phone(true)), (600, gone(true, false)), (850, gone(true, false)), (900, gone(true, true)), (2000, gone(false, true))];
            let seen = buttons(&away);
            assert_eq!((seen[1], seen[3], seen[4]), (B, LEFT_SHOULDER, LEFT_SHOULDER), "{place:?}");
            // Nothing chosen: it comes back. With a weapon it does not.
            let after = |gun: bool| {
                let end = Held { armed: gun, gun, ..gone(false, false) };
                buttons(&[&away[..], &[(2300, gone(false, false)), (2800, end), (3000, end), (3020, end)]].concat())[6..].iter().any(|b| b & UP != 0)
            };
            assert!(after(false) && !after(true), "{place:?}");
            let short = if place == Place::Foot { RIGHT_SHOULDER } else { 0 };
            assert_eq!(buttons(&[(0, phone(true)), (100, phone(false)), (400, phone(false))]), [0, short, 0], "{place:?}");
        }
    }

    #[test]
    fn a_wheel_the_d_pad_opened_stays_open_while_it_is_held() {
        let held = |x, wheel| Held { grips: [true, false], stick: [x, 0.0], wheel, ..REST };
        let seen = buttons(&[(0, held(0.0, false)), (100, held(-1.0, false)), (900, held(-1.0, true)), (2000, held(-1.0, true)), (2100, held(0.0, true)), (2200, held(0.0, false))]);
        assert_eq!(seen.iter().map(|b| b & LEFT).collect::<Vec<_>>(), [0, LEFT, LEFT, LEFT, 0, 0]);
        // The weapon wheel is the right hand's: there the left stick is not it.
        let both = Held { grips: [true, true], ..held(-1.0, true) };
        assert_eq!(buttons(&[(0, both)])[0] & LEFT, 0);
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
    fn the_left_stick_drives_and_leaves_the_triggers_to_the_weapon() {
        let at = |y, triggers, gun| Held { stick: [0.0, y], triggers, gun, armed: gun, shots: Some(0), ..DRIVING };
        let seen = |steps: &[(u64, Held)]| run(steps).iter().map(|g| (g.buttons, g.aims, g.left_trigger, g.right_trigger)).collect::<Vec<_>>();
        assert_eq!(seen(&[(0, at(1.0, [0.0; 2], false)), (100, at(-1.0, [0.0; 2], false)), (200, at(0.2, [0.0; 2], false)), (300, at(0.0, [0.3, 0.0], false)), (400, at(0.0, [0.0, 0.7], false))]),
            [(0, false, 0.0, 1.0), (0, false, 1.0, 0.0), (0, false, 0.0, 0.0), (0, false, 0.3, 0.0), (0, false, 0.0, 0.7)]);
        // Never both at once: the trigger is meant.
        assert_eq!(seen(&[(0, at(1.0, [0.6, 0.0], false)), (100, at(0.0, [0.0; 2], false)), (200, at(-1.0, [0.0, 0.6], false))]), [(0, false, 0.6, 0.0), (0, false, 0.0, 0.0), (0, false, 0.0, 0.6)]);
        // Pushed to the side it only steers. A little forward or back of it, it drives as well.
        let gas = |deg: f32| {
            let (sin, cos) = deg.to_radians().sin_cos();
            let given = seen(&[(0, Held { stick: [sin, cos], ..at(0.0, [0.0; 2], false) })])[0];
            given.3 - given.2
        };
        assert_eq!([82.0, 90.0, 98.0, -90.0].map(gas), [0.0; 4]);
        assert!([79.0, -79.0].iter().all(|d| (0.25..0.3).contains(&gas(*d))) && [101.0, -101.0].iter().all(|d| (-0.3..-0.25).contains(&gas(*d))));
        assert!([0.0, 45.0, -50.0].iter().all(|d| gas(*d) > 0.99) && [180.0, 135.0].iter().all(|d| gas(*d) < -0.99));
        assert_eq!(seen(&[(0, Held { stick_drives: false, ..at(1.0, [0.0; 2], false) })])[0].3, 0.0);
        // With the weapon out: gas from the stick, shots from the trigger, and the other one brakes.
        assert_eq!(seen(&[(0, at(1.0, [0.0; 2], true)), (100, at(1.0, [0.0, 1.0], true)), (900, at(1.0, [0.0, 1.0], true)), (1000, at(1.0, [0.0; 2], true)), (3100, at(1.0, [0.0; 2], true)), (3200, at(1.0, [1.0, 0.0], true))]),
            [(0, false, 0.0, 1.0), (RIGHT_SHOULDER, true, 0.0, 1.0), (RIGHT_SHOULDER, true, 0.0, 1.0), (0, true, 0.0, 1.0), (0, false, 0.0, 1.0), (0, false, 1.0, 0.0)]);
        // The gas that is held while the weapon comes out stays the gas until it is let go, and the
        // other way around.
        assert_eq!(seen(&[(0, at(0.0, [0.0, 0.8], false)), (100, at(0.0, [0.0, 0.8], true)), (200, at(0.0, [0.0; 2], true)), (300, at(0.0, [0.0, 0.8], true)), (1100, at(0.0, [0.0, 0.8], false)), (1200, at(0.0, [0.0; 2], false)), (1300, at(0.0, [0.0, 0.8], false))])
            .iter().map(|s| (s.0, s.3)).collect::<Vec<_>>(), [(0, 0.8), (0, 0.8), (0, 0.0), (RIGHT_SHOULDER, 0.0), (0, 0.0), (0, 0.0), (0, 0.8)]);
    }

    #[test]
    fn a_short_pull_at_the_wheel_lasts_until_its_shot() {
        let at = |pull, shots| Held { triggers: [0.0, pull], gun: true, armed: true, shots: Some(shots), ..DRIVING };
        assert_eq!(buttons(&[(0, at(1.0, 7)), (80, at(0.0, 7)), (380, at(0.0, 7)), (400, at(0.0, 8)), (420, at(0.0, 8))]), [RIGHT_SHOULDER, RIGHT_SHOULDER, RIGHT_SHOULDER, 0, 0]);
        // It is empty.
        assert_eq!(buttons(&[(0, at(1.0, 7)), (80, at(0.0, 7)), (690, at(0.0, 7)), (710, at(0.0, 7))]), [RIGHT_SHOULDER, RIGHT_SHOULDER, RIGHT_SHOULDER, 0]);
        // With the grip closed around it too, before or after the pull, and never away again.
        let grip = |held| Held { grips: [false, true], ..held };
        let shoots = |steps: &[(u64, Held)]| assert_eq!(buttons(steps).iter().map(|b| b & (LEFT_SHOULDER | RIGHT_SHOULDER)).collect::<Vec<_>>(), [0, RIGHT_SHOULDER, RIGHT_SHOULDER, 0, 0]);
        shoots(&[(0, grip(at(0.0, 7))), (100, grip(at(1.0, 7))), (500, grip(at(1.0, 8))), (600, grip(at(0.0, 8))), (700, at(0.0, 8))]);
        shoots(&[(0, at(0.0, 7)), (100, at(1.0, 7)), (200, grip(at(1.0, 8))), (300, grip(at(0.0, 8))), (400, at(0.0, 8))]);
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
        // Off the wheel it is the D-pad, turns the pages of the weapon wheel, and never shoots.
        let off = |x| Held { grips: [true, false], stick: [x, 0.0], ..DRIVING };
        assert_eq!(buttons(&[(0, off(0.0)), (900, off(0.0)), (1000, off(1.0)), (1100, off(0.0)), (1200, DRIVING)]), [0, 0, RIGHT, 0, 0]);
        assert_eq!(buttons(&[(0, off(0.0)), (100, DRIVING)]), [0, 0]);
        assert_eq!(buttons(&[(0, Held { wheel: true, grips: [true, true], ..off(0.0) })]), [LEFT_SHOULDER | RIGHT_SHOULDER]);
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
