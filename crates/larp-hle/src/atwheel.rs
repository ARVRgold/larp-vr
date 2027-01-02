//! The hands in a vehicle. They follow the controllers (`larp_gpu::vr::vehicle_hands`), and hold the
//! steering wheel or the handlebar only from a grip that closes there until it opens: then the hand
//! stays on it, turns with it and steers (`larp_gpu::vr::set_hand_steers`).
//!
//! The Cyberpunk VR port takes the wheel this way.
use super::*;
use std::f32::consts::FRAC_1_SQRT_2;
use std::sync::atomic::AtomicBool;

use helm::{Helm, Shape};

/// Where the hand holds a rim or a grip, from the wrist (ahead, up, right), left and right: its
/// middle, a rim's half thickness off the palm.
const PALM: [V; 2] = [[0.088, 0.0, 0.016], [0.088, 0.0, -0.016]];
/// The title's hands lie on a rim a little open.
const TITLES: [V; 2] = [[0.09, 0.0, 0.03], [0.09, 0.0, -0.03]];
/// How near the palm has to be to the rim or a grip (m), and how far before or behind the middle.
/// Towards the driver, where nothing else is, distances count this much.
const REACH: f32 = 0.12;
const DEPTH: f32 = 0.10;
const SHORT: f32 = 0.65;
/// How near the wrist has to be to one of the title's, in a vehicle that does not say where its
/// wheel is (m).
const WRISTS: f32 = 0.28;
/// How large a wheel is (m), until the title's hands were seen on it, and what it can be.
const RIM: f32 = 0.185;
const RIMS: std::ops::Range<f32> = 0.14..0.25;
/// A sailing boat's is larger. One hand that far out may as well be at something else, so both have to
/// say the same, this near to each other.
const LARGE: std::ops::Range<f32> = 0.25..0.70;
const AGREE: f32 = 0.05;
/// A grip closed for less than this at the wheel does not take it: it draws, as elsewhere.
const TAP: Duration = Duration::from_millis(180);
/// How long the hand takes to the rim, and away from it (s).
const THERE: f32 = 0.12;
const BACK: f32 = 0.18;

/// A free hand that is pushed onto the middle of the wheel sounds the horn: no farther out than this
/// (of the rim), and as near as this before the wheel (m). Back out by that much more it stops.
const PAD: f32 = 0.62;
const TOUCHES: f32 = 0.03;
const LEAVES: f32 = 0.025;
/// Deeper than this, or farther before the wheel, a hand is not on its way to it (m).
const THROUGH: f32 = 0.20;
const BEFORE: f32 = 0.30;
/// From the palm to the fingertips (m).
const TIPS: f32 = 0.085;

/// The title's command that tells whether a vehicle's engine runs, and the one that starts it
/// (1.0.2.1; viper-community/viper, GPL-3.0-or-later).
const RUNS: (u64, usize) = (0xD336_13CF_E552_CF8A, 0x04A8_39C0);
const START: (u64, usize) = (0x3465_D187_49B3_05EB, 0x04A9_3160);
/// An engine that does not start is asked again after this.
const AGAIN: Duration = Duration::from_millis(700);

/// Where the title has the hands on the wheel, left and right, seen from the body, at the
/// skeleton's own size.
struct Seen {
    player: usize,
    vehicle: usize,
    at: [Option<Target>; 2],
    /// How large its wheel is, from the hands seen on it, and how many that were.
    rim: (f32, u32),
    /// How often they were looked at for it.
    looked: u32,
}
static SEEN: Mutex<Seen> = Mutex::new(Seen { player: 0, vehicle: 0, at: [None; 2], rim: (0.0, 0), looked: 0 });
/// That hand is there; its grip closed there.
static NEAR: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static HOLDS: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
/// With a weapon out, a shot or gas is asked for.
static FIRES: AtomicBool = AtomicBool::new(false);

fn drives() -> bool {
    matches!(crate::vehicle::seat(), crate::vehicle::Seat::Driver | crate::vehicle::Seat::BoatDriver)
}

/// Whether the hands are the player's own at the wheel. In third person none are seen.
pub fn on() -> bool {
    vr::vehicle_hands() != 0 && vr::one_job_per_hand() && vr::larp_arms() && crate::firstperson::on()
}

/// Which hands hold the wheel, by the grips as they are, and the grips for everything else.
/// `free`: the hand has nothing else in it.
pub fn claim(grips: [bool; 2], at_wheel: bool, free: [bool; 2], now: Instant) -> ([bool; 2], [bool; 2]) {
    static MINE: Mutex<[Mine; 2]> = Mutex::new([Mine::NONE; 2]);
    let mut mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    let at_wheel = at_wheel && on();
    let mut rest = grips;
    let holds = std::array::from_fn(|k| {
        let (holds, left) = mine[k].step(grips[k], at_wheel, free[k] && NEAR[k].load(Acquire), k == 1, now);
        rest[k] = left;
        HOLDS[k].store(holds, Release);
        holds
    });
    (holds, rest)
}

/// Which hands have the controls of an aircraft (`on`), and the grips for everything else: a tap is
/// still the title's button. They are taken wherever the hand is, by a grip that closes in the seat.
pub fn flies(grips: [bool; 2], on: bool, now: Instant) -> ([bool; 2], [bool; 2]) {
    static MINE: Mutex<[Mine; 2]> = Mutex::new([Mine::NONE; 2]);
    let mut mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    let both: [(bool, bool); 2] = std::array::from_fn(|k| mine[k].step(grips[k], on, on, true, now));
    (both.map(|b| b.0), both.map(|b| b.1))
}

/// Whether the pilot sits on the left side of the aircraft: then the throttle is to the right, between
/// the seats.
pub fn pilot_on_the_left() -> bool {
    /// So far from its middle (m).
    const ASIDE: f32 = 0.15;
    let Some(vehicle) = crate::vehicle::vehicle() else { return false };
    let player = read::<usize>(BASE.load(Acquire) + PLAYER_SLOT).filter(|&p| p >= 65536);
    let (Some(rows), Some(at)) = (read::<Matrix>(vehicle + 0x40), player.and_then(|p| read::<[f32; 4]>(p + 0x70))) else { return false };
    let aside = basis(rows).map_or(0.0, |axes| dot(axes[0], sub(world(at), world(rows[3]))));
    static SAID: AtomicU64 = AtomicU64::new(0);
    if SAID.swap(vehicle as u64, Relaxed) != vehicle as u64 {
        vr::log_msg(&format!("vr: flying: the pilot sits {aside:.2} m to the right of the middle"));
    }
    aside < -ASIDE
}

/// Whether a hand has the wheel.
pub fn holds() -> bool {
    HOLDS.iter().any(|on| on.load(Acquire))
}

/// Whether that hand has it.
pub(super) fn holding(side: usize) -> bool {
    HOLDS[side].load(Acquire)
}

/// With a weapon out the vehicle is asked for a shot, or to go.
pub fn fires(on: bool) {
    FIRES.store(on, Release);
}

/// A grip is the wheel's or not from when it closes until it opens.
#[derive(Clone, Copy)]
pub(super) struct Mine {
    grip: Option<(bool, Instant)>,
    /// A tap is passed on after it was one, for as long as it was.
    tap: Option<(Instant, Instant)>,
}

impl Mine {
    pub(super) const NONE: Self = Self { grip: None, tap: None };

    /// Whether it holds the wheel, and whether it is closed for everything else.
    pub(super) fn step(&mut self, grip: bool, at_wheel: bool, near: bool, taps: bool, now: Instant) -> (bool, bool) {
        if !grip {
            if let Some((true, since)) = self.grip.take()
                && taps
                && at_wheel
                && now.saturating_duration_since(since) < TAP
            {
                self.tap = Some((now, now + now.saturating_duration_since(since)));
            }
            self.tap = self.tap.filter(|(_, until)| now < *until);
            return (false, self.tap.is_some());
        }
        self.tap = None;
        let (mine, since) = self.grip.unwrap_or((near, now));
        let mine = mine && at_wheel;
        self.grip = Some((mine, since));
        (mine, !mine)
    }
}

/// The title's own hand has something else then: the left one its weapon, the right one its phone.
fn elsewhere() -> [bool; 2] {
    [weapon_out_in_vehicle(), phone_out()]
}

/// Notes where the title's animation has the wrists.
pub(super) fn note(player: usize, wrists: [Option<Target>; 2]) {
    if !drives() {
        return;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let vehicle = crate::vehicle::vehicle().unwrap_or(0);
    if (seen.player, seen.vehicle) != (player, vehicle) {
        *seen = Seen { player, vehicle, at: [None; 2], rim: (0.0, 0), looked: 0 };
    }
    for ((at, now), elsewhere) in seen.at.iter_mut().zip(wrists).zip(elsewhere()) {
        if let Some(now) = now.filter(|_| !elsewhere) {
            *at = Some(now);
        }
    }
}

/// Where a hand took the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    /// How far around, from the right, on the wheel as it turns; and whether the thumb points the
    /// way that counts (1) or back (-1).
    Rim(f32, f32),
    /// The left or the right grip.
    Grip(usize),
}

fn palm(t: &Target, side: usize) -> V {
    add(t.wrist, qrot(t.rotation, PALM[side]))
}

/// A point as the wheel sees it: to the right, along the column away from the driver, up.
fn on_wheel(helm: &Helm, at: V) -> V {
    helm.axes.map(|a| dot(a, sub(at, helm.at)))
}

/// Whether a palm there takes it.
fn reaches(helm: &Helm, rim: f32, palm: V) -> bool {
    match helm.shape {
        Shape::Wheel => {
            let [x, along, z] = on_wheel(helm, palm);
            let (out, along) = (x.hypot(z), if along < 0.0 { along * SHORT } else { along });
            (out - rim).hypot(along) < REACH || (out < rim && along.abs() < DEPTH)
        }
        Shape::Bar(grips) => grips.iter().any(|&g| length(sub(palm, g)) < REACH),
    }
}

impl Spot {
    fn new(helm: &Helm, side: usize, hand: &Target) -> Self {
        let palm = palm(hand, side);
        match helm.shape {
            Shape::Wheel => {
                let [x, _, z] = on_wheel(helm, palm);
                let turn = z.atan2(x);
                let way = dot(along_rim(helm, turn), qrot(hand.rotation, [0.0, 1.0, 0.0]));
                Self::Rim(turn, if way < 0.0 { -1.0 } else { 1.0 })
            }
            Shape::Bar(grips) => {
                let far = grips.map(|g| length(sub(palm, g)));
                Self::Grip(usize::from(far[1] < far[0]))
            }
        }
    }

    /// The hand closed around it. `hand`: the controller's, which still turns it about the rim.
    fn hold(self, helm: &Helm, rim: f32, side: usize, hand: Option<&Target>) -> Option<Target> {
        let (point, thumb, ahead) = match (self, helm.shape) {
            (Self::Rim(turn, way), Shape::Wheel) => {
                let out = add(scale(helm.axes[0], turn.cos()), scale(helm.axes[2], turn.sin()));
                (add(helm.at, scale(out, rim)), scale(along_rim(helm, turn), way), helm.axes[1])
            }
            (Self::Grip(grip), Shape::Bar(grips)) => {
                let right = unit(sub(grips[1], grips[0]))?;
                // Over the bar and a little down on it, thumbs to the middle.
                let ahead = unit(sub([0.0, 1.0, 0.0], scale(right, right[1])))?;
                let down = cross(ahead, right);
                (grips[grip], scale(right, if grip == 1 { -1.0 } else { 1.0 }), unit(add(ahead, scale(down, 0.35)))?)
            }
            _ => return None,
        };
        let ahead = unit(sub(ahead, scale(thumb, dot(ahead, thumb))))?;
        // The wrist bends no further than this around what it holds.
        let own = hand.and_then(|t| {
            let own = qrot(t.rotation, [1.0, 0.0, 0.0]);
            unit(sub(own, scale(thumb, dot(own, thumb))))
        });
        let ahead = own.map_or(Some(ahead), |own| {
            let along = dot(own, ahead);
            if along >= FRAC_1_SQRT_2 {
                return Some(own);
            }
            let aside = unit(sub(own, scale(ahead, along))).unwrap_or([0.0; 3]);
            unit(add(ahead, aside))
        })?;
        let rotation = qfrom_columns(ahead, thumb, cross(ahead, thumb));
        Some(Target { wrist: sub(point, qrot(rotation, PALM[side])), rotation })
    }
}

/// How deep the palm or the fingertips of a hand are in the middle of the wheel, seen from the
/// driver, if they are over it (m; less than 0 is before it).
fn pushes(helm: &Helm, rim: f32, side: usize, hand: &Target) -> Option<f32> {
    if helm.shape != Shape::Wheel {
        return None;
    }
    let palm = palm(hand, side);
    [palm, add(palm, qrot(hand.rotation, [TIPS, 0.0, 0.0]))]
        .into_iter()
        .map(|p| on_wheel(helm, p))
        .filter(|[x, _, z]| x.hypot(*z) < rim * PAD)
        .map(|p| p[1])
        .reduce(f32::max)
        .filter(|deep| (-BEFORE..THROUGH).contains(deep))
}

/// A hand at the horn: nowhere near, before it, or on it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Horn {
    Away,
    Before,
    On,
}
impl Horn {
    /// Only a push from the front sounds it, not a hand that comes from the lap or along the rim.
    fn step(self, deep: Option<f32>) -> Self {
        match (self, deep) {
            (_, None) => Self::Away,
            (Self::On, Some(deep)) if deep > -TOUCHES - LEAVES => Self::On,
            (Self::Before, Some(deep)) if deep > -TOUCHES => Self::On,
            (_, Some(deep)) if deep <= -TOUCHES => Self::Before,
            _ => Self::Away,
        }
    }
}

/// The rim's direction there, as it counts: up on the right, to the left at the top.
fn along_rim(helm: &Helm, turn: f32) -> V {
    sub(scale(helm.axes[2], turn.cos()), scale(helm.axes[0], turn.sin()))
}

/// One hand on its way to the rim, on it, or on its way back.
struct Hand {
    spot: Option<Spot>,
    part: f32,
    horn: Horn,
}
impl Hand {
    const NONE: Self = Self { spot: None, part: 0.0, horn: Horn::Away };
}

/// Puts the hands that hold the wheel on it. `size`: as the player is drawn.
pub(super) fn hands(targets: &mut [Option<Target>; 2], player: usize, size: f32, body: Matrix) {
    static HANDS: Mutex<([Hand; 2], Option<Instant>)> = Mutex::new(([const { Hand::NONE }; 2], None));
    let mut state = HANDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !drives() || !on() {
        seen.at = [None; 2];
        state.0.iter_mut().for_each(|h| *h = Hand::NONE);
        NEAR.iter().chain(&HOLDS).for_each(|on| on.store(false, Release));
        throttle::step(None, [None; 2]);
        return;
    }
    let now = Instant::now();
    let passed = state.1.replace(now).map_or(0.0, |was| now.saturating_duration_since(was).as_secs_f32().min(0.1));
    let at = if seen.player == player { seen.at } else { [None; 2] }.map(|t| t.map(|t| Target { wrist: scale(t.wrist, size), ..t }));
    let elsewhere = elsewhere();
    // The player's own hands: the weapon in the right one, the phone where they want it.
    let phone = phone_out().then(|| usize::from(!vr::phone_in_left_hand()));
    let busy = [phone == Some(0), phone == Some(1) || weapon_out_in_vehicle()];
    let helm = helm::from(body);
    if let Some(helm) = helm.filter(|h| h.shape == Shape::Wheel && seen.rim.1 < 60) {
        let there: [Option<V>; 2] = std::array::from_fn(|side| {
            at[side].filter(|_| !elsewhere[side]).map(|t| on_wheel(&helm, add(t.wrist, qrot(t.rotation, TITLES[side]))))
        });
        for out in rims(there) {
            seen.rim = (seen.rim.0 + out, seen.rim.1 + 1);
        }
        seen.looked = seen.looked.saturating_add(1);
        if seen.looked == 300 && seen.rim.1 == 0 {
            vr::log_msg(&format!("vr: at the wheel: the title's hands are not on it: {there:.2?}"));
        }
        if seen.rim.1 >= 60 {
            vr::log_msg(&format!("vr: at the wheel: {:.3} m to the title's hands on it, wheel at {:.2?}", seen.rim.0 / seen.rim.1 as f32, helm.at));
        }
    }
    let rim = if seen.rim.1 == 0 { RIM } else { seen.rim.0 / seen.rim.1 as f32 };
    // The lever beside the wheel goes before its rim.
    let palms: [Option<V>; 2] = std::array::from_fn(|k| targets[k].as_ref().map(|t| palm(t, k)));
    // A kayak has none of them.
    if paddle::step(palms, body) {
        state.0.iter_mut().for_each(|h| *h = Hand::NONE);
        NEAR.iter().chain(&HOLDS).for_each(|on| on.store(false, Release));
        return;
    }
    let lever = throttle::reached(helm.as_ref(), palms);
    if let Some((side, at)) = throttle::step(helm.as_ref(), palms)
        && let (Some(target), Some(palm)) = (&mut targets[side], palms[side])
    {
        target.wrist = add(target.wrist, sub(at, palm));
    }
    for (side, target) in targets.iter_mut().enumerate() {
        let held = HOLDS[side].load(Acquire);
        let there = lever[side].is_none() && target.is_some_and(|t| helm.map_or_else(|| near(t.wrist, &at), |h| reaches(&h, rim, palm(&t, side))));
        NEAR[side].store(there, Release);
        let hand = &mut state.0[side];
        let Some(helm) = helm else {
            *hand = Hand::NONE;
            if held {
                *target = at[side].filter(|_| elsewhere[side]);
            }
            continue;
        };
        if held && hand.spot.is_none() {
            hand.spot = target.as_ref().map(|t| Spot::new(&helm, side, t));
        }
        hand.part = if held { hand.part + passed / THERE } else { hand.part - passed / BACK }.clamp(0.0, 1.0);
        // A hand with something in it is not free, and one that just let go of the rim neither.
        let deep = target.as_ref().filter(|_| hand.part <= 0.0 && !busy[side]).and_then(|t| pushes(&helm, rim, side, t));
        let was = hand.horn;
        hand.horn = was.step(deep);
        if let (Horn::On, Some(deep), Some(t)) = (hand.horn, deep, target.as_mut()) {
            vr::press(vr::Presses::Horn, 80);
            // The drawn hand stays on the wheel.
            t.wrist = sub(t.wrist, scale(helm.axes[1], (deep + TOUCHES).max(0.0)));
            if was != Horn::On {
                vr::pulse(side, 0.45, 40);
                vr::log_msg("vr: at the wheel: horn");
            }
        }
        let on = hand.spot.and_then(|spot| spot.hold(&helm, rim, side, target.as_ref()));
        if hand.part <= 0.0 && !held {
            hand.spot = None;
        } else if let Some(on) = on {
            let part = hand.part * hand.part * (3.0 - 2.0 * hand.part);
            *target = Some(target.map_or(on, |own| Target {
                wrist: add(scale(own.wrist, 1.0 - part), scale(on.wrist, part)),
                rotation: qblend(own.rotation, on.rotation, part),
            }));
        }
    }
    static LAST: AtomicUsize = AtomicUsize::new(0);
    let bits = (0..2).fold(0, |all, k| all | usize::from(HOLDS[k].load(Acquire)) << k | usize::from(NEAR[k].load(Acquire)) << (k + 2));
    if LAST.swap(bits, Relaxed) != bits {
        vr::log_msg(&format!("vr: at the wheel holds={} near={} spots={:.2?} hands={:.2?}", bits & 3, bits >> 2, state.0.each_ref().map(|h| h.spot), targets.map(|t| t.map(|t| t.wrist))));
    }
}

/// How far out the title's hands hold the rim, of those that do.
fn rims(there: [Option<V>; 2]) -> impl Iterator<Item = f32> {
    let out = there.map(|at| at.filter(|[_, along, _]| along.abs() < 0.06).map(|[x, _, z]| x.hypot(z)));
    let large = matches!(out, [Some(a), Some(b)] if (a - b).abs() < AGREE && LARGE.contains(&a) && LARGE.contains(&b));
    out.into_iter().flatten().filter(move |out| large || RIMS.contains(out))
}

/// Either hand takes either side of the wheel.
fn near(wrist: V, at: &[Option<Target>; 2]) -> bool {
    at.iter().flatten().any(|t| length(sub(wrist, t.wrist)) < WRISTS)
}

/// After the title's own tick, on its thread.
///
/// The title starts the engine with the first gas, but not with a weapon out, and from a vehicle
/// whose engine is off it lets nobody shoot.
pub fn tick() {
    let base = BASE.load(Acquire);
    if base == 0 {
        return;
    }
    let vehicle = crate::vehicle::vehicle().filter(|_| drives());
    helm::tick(base, vehicle.filter(|_| on()));
    paddle::tick(base, vehicle);
    let Some(vehicle) = vehicle.filter(|_| FIRES.load(Acquire) && grab::settled(base)) else { return };
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|at| at.elapsed() < AGAIN) || !grab::there(base, &[RUNS, START]) {
        return;
    }
    *last = Some(Instant::now());
    let handle = grab::handle(base, vehicle);
    // SAFETY: both commands were checked just now; on the title's thread with a live vehicle.
    let runs = unsafe { grab::run(base, RUNS, grab::Args::default().entity(handle), 1) } & 1 != 0;
    if !runs {
        let args = grab::Args::default().entity(handle).yes(true).yes(false).yes(false);
        // SAFETY: as above.
        unsafe { grab::run(base, START, args, 0) };
        vr::log_msg("vr: at the wheel: a weapon out and the engine off, started it");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDES: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const CAR: Helm = Helm { vehicle: 1, at: [0.0, 0.25, 0.29], axes: [[1.0, 0.0, 0.0], [0.0, 0.915, -0.403], [0.0, 0.403, 0.915]], shape: Shape::Wheel, sides: SIDES, lever: None };
    const MOTORCYCLE: Helm = Helm { vehicle: 1, at: [0.0, 0.7, 0.2], axes: SIDES, shape: Shape::Bar([[-0.29, 0.65, 0.18], [0.29, 0.65, 0.18]]), sides: SIDES, lever: None };

    fn hand(wrist: V) -> Target {
        // Straight ahead, thumb up.
        Target { wrist, rotation: qfrom_columns([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]) }
    }

    #[test]
    fn a_grip_that_closes_at_the_wheel_holds_it_until_it_opens() {
        let (t0, mut mine) = (Instant::now(), Mine::NONE);
        let mut at = |ms, grip, near| mine.step(grip, true, near, true, t0 + Duration::from_millis(ms));
        // Near alone holds nothing, and the hand may move away while it holds.
        assert_eq!([at(0, false, true), at(10, true, true), at(500, true, false), at(510, false, false), at(520, false, false)],
            [(false, false), (true, false), (true, false), (false, false), (false, false)]);
        // Closed elsewhere it does not take the wheel on the way past it.
        assert_eq!([at(600, true, false), at(700, true, true), at(800, false, true), at(900, true, true)],
            [(false, true), (false, true), (false, false), (true, false)]);
        // Out of the seat with the grip still closed.
        assert_eq!(mine.step(true, false, true, true, t0 + Duration::from_secs(1)), (false, true));
        assert_eq!(mine.step(true, true, true, true, t0 + Duration::from_secs(2)), (false, true));
    }

    #[test]
    fn a_short_squeeze_at_the_wheel_still_draws() {
        let (t0, mut mine) = (Instant::now(), Mine::NONE);
        let mut at = |ms, grip| mine.step(grip, true, true, true, t0 + Duration::from_millis(ms)).1;
        assert_eq!([at(0, true), at(100, true), at(120, false), at(200, false), at(239, false), at(241, false)], [false, false, true, true, true, false]);
        // The left hand has nothing to draw.
        let mut left = Mine::NONE;
        left.step(true, true, true, false, t0);
        assert_eq!(left.step(false, true, true, false, t0 + Duration::from_millis(100)), (false, false));
    }

    #[test]
    fn a_hand_takes_the_rim_where_it_is_and_turns_with_it() {
        let left = hand([-0.24, 0.17, 0.30]);
        // There, and a little short of it.
        assert!(reaches(&CAR, RIM, palm(&left, 0)) && reaches(&CAR, RIM, palm(&hand([-0.20, 0.03, 0.34]), 0)));
        // On the lap, at the window, and held up with a weapon in it.
        for away in [[-0.15, 0.05, 0.02], [-0.50, 0.25, 0.45], [0.15, 0.35, 0.62]] {
            assert!(!reaches(&CAR, RIM, palm(&hand(away), 0)), "{away:?}");
        }
        let spot = Spot::new(&CAR, 0, &left);
        let Spot::Rim(turn, way) = spot else { panic!("{spot:?}") };
        assert!(turn.abs() > 2.8 && way == -1.0, "{spot:?}");
        let on = spot.hold(&CAR, RIM, 0, Some(&left)).unwrap();
        // Its palm is on the rim, thumb up, and it has hardly moved.
        let [x, along, z] = on_wheel(&CAR, palm(&on, 0));
        assert!((x.hypot(z) - RIM).abs() < 1e-3 && along.abs() < 1e-3 && x < 0.0);
        assert!(qrot(on.rotation, [0.0, 1.0, 0.0])[2] > 0.8 && length(sub(on.wrist, left.wrist)) < 0.10, "{on:?}");
        // A quarter to the right puts it at the top.
        let turned = Helm { axes: [scale(CAR.axes[2], -1.0), CAR.axes[1], CAR.axes[0]], ..CAR };
        let top = palm(&spot.hold(&turned, RIM, 0, Some(&left)).unwrap(), 0);
        assert!(top[2] > CAR.at[2] + 0.15 && top[0].abs() < 0.05, "{top:?}");
    }

    #[test]
    fn a_push_on_the_middle_of_the_wheel_sounds_the_horn() {
        // Along the column, `deep` from the wheel, for the palm.
        let at = |deep: f32, up: f32| {
            let palm = add(add(CAR.at, scale(CAR.axes[1], deep)), scale(CAR.axes[2], up));
            let mut hand = hand([0.0; 3]);
            // Flat against it, fingers up.
            hand.rotation = qfrom_columns(CAR.axes[2], [1.0, 0.0, 0.0], cross(CAR.axes[2], [1.0, 0.0, 0.0]));
            hand.wrist = sub(palm, qrot(hand.rotation, PALM[1]));
            pushes(&CAR, RIM, 1, &hand)
        };
        assert!(at(-0.10, -0.03).is_some_and(|d| (d + 0.10).abs() < 0.01) && at(-0.10, 0.30).is_none());
        let mut horn = Horn::Away;
        let mut go = |deep| {
            horn = horn.step(deep);
            horn == Horn::On
        };
        assert_eq!([Some(-0.15), Some(-0.05), Some(-0.02), Some(0.03), Some(-0.05), Some(-0.07)].map(&mut go), [false, false, true, true, true, false]);
        // From the side or from below into it: nothing, until it comes from the front.
        assert_eq!([None, Some(0.01), Some(-0.01), Some(-0.06), Some(0.0)].map(&mut go), [false, false, false, false, true]);
        // A motorcycle has no such place.
        assert!(pushes(&MOTORCYCLE, RIM, 0, &hand([0.0, 0.6, 0.2])).is_none());
    }

    #[test]
    fn a_handlebar_is_held_by_its_grips() {
        let right = hand([0.32, 0.55, 0.24]);
        assert!(reaches(&MOTORCYCLE, RIM, palm(&right, 1)) && !reaches(&MOTORCYCLE, RIM, palm(&hand([0.1, 0.3, 0.4]), 1)));
        let spot = Spot::new(&MOTORCYCLE, 1, &right);
        assert_eq!(spot, Spot::Grip(1));
        let on = spot.hold(&MOTORCYCLE, RIM, 1, Some(&right)).unwrap();
        let (thumb, back) = (qrot(on.rotation, [0.0, 1.0, 0.0]), qrot(on.rotation, [0.0, 0.0, 1.0]));
        // Thumb to the middle, the back of the hand up, the wrist behind the grip.
        assert!(length(sub(palm(&on, 1), [0.29, 0.65, 0.18])) < 1e-3 && thumb[0] < -0.99 && back[2] > 0.8, "{on:?}");
        assert!(on.wrist[1] < 0.60 && on.wrist[2] > 0.18, "{on:?}");
        let left = Spot::Grip(0).hold(&MOTORCYCLE, RIM, 0, None).unwrap();
        assert!(qrot(left.rotation, [0.0, 1.0, 0.0])[0] > 0.99 && qrot(left.rotation, [0.0, 0.0, 1.0])[2] < -0.8, "{left:?}");
    }

    #[test]
    fn a_large_wheel_needs_both_hands_to_say_so() {
        let all = |there| rims(there).collect::<Vec<_>>();
        assert_eq!(all([Some([-0.18, 0.02, 0.0]), None]), [0.18]);
        // One hand far out is at the gear lever; two that agree hold a sailing boat's.
        assert!(all([None, Some([0.42, 0.0, 0.0])]).is_empty());
        assert_eq!(all([Some([-0.18, 0.02, 0.0]), Some([0.42, 0.0, 0.0])]), [0.18]);
        assert_eq!(all([Some([-0.43, 0.02, 0.0]), Some([0.42, 0.0, 0.0])]), [0.43, 0.42]);
    }

    #[test]
    fn without_the_wheels_place_the_titles_hands_say_it() {
        let hand = |wrist| Some(Target { wrist, rotation: [0.0, 0.0, 0.0, 1.0] });
        let at = [hand([-0.18, 0.45, 0.25]), hand([0.18, 0.45, 0.25])];
        assert!(near([-0.30, 0.40, 0.30], &at) && near([0.0, 0.45, 0.35], &at));
        assert!(!near([0.35, 0.10, 0.0], &at) && !near([-0.45, 0.40, 0.45], &at));
        assert!(!near([-0.18, 0.45, 0.25], &[None; 2]));
    }
}
