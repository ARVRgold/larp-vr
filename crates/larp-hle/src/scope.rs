//! Looking through a rifle's scope along the rifle (LarpCity VR, `rifle_scope`). The title's own scope
//! follows the head and knows nothing of the hands. Here the camera goes to the muzzle and looks along
//! the barrel with a narrow lens, and the headset shows its picture as a round window (`larp-gpu`,
//! `vr/scope.rs`). With the scope raised to an eye the window is where the rifle points. The left grip
//! closed on the rifle opens it too, until it is let go, and so does the left trigger: then it is in the
//! middle of the view and its horizon level. While it is open that grip and the left stick set how much
//! it enlarges. Shots go where the cross is.
use super::*;

/// Half the window's height on the display, as a tangent: 37 degrees wide in the middle of the view,
/// 53 with the scope at the eye.
const WINDOW: [f32; 2] = [1.0 / 3.0, 0.50];
/// How much it enlarges, by `scope_zoom` from 1 on: at first, and after a push of the stick.
const ZOOMS: [[f32; 2]; 4] = [[3.0, 6.0], [4.0, 8.0], [6.0, 12.0], [8.0, 16.0]];
/// The stick is pushed from here on, and back below the second.
const STICK: [f32; 2] = [0.7, 0.25];
/// An eye is this far beside the middle of the head (m).
const HALF_EYES: f32 = 0.032;
/// So long at the eye before it opens: a rifle passing the face is none.
const SETTLES: Duration = Duration::from_millis(80);
/// What the title's camera takes on.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub at: V,
    /// To the right, ahead and up.
    pub axes: [V; 3],
    /// Vertical field of view (degrees).
    pub fov: f32,
    pub lens: vr::ScopeLens,
    /// Through binoculars, which a vehicle does not shut.
    pub glasses: bool,
}

/// What the left hand does for the scope: its grip, with the stick, and the trigger.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Claim {
    pub grip: bool,
    pub trigger: bool,
}

/// Where the eye is that is nearer to the scope's line: behind its rear lens, and beside the line to
/// the right and up (m). And how far the view is turned from the rifle (degrees).
#[derive(Clone, Copy, Debug)]
struct Eye {
    behind: f32,
    beside: [f32; 2],
    turned: f32,
}

fn eye(rear: V, axes: [V; 3], middle: V, view: [V; 3]) -> Eye {
    let seen = |x: f32| {
        let to = sub(add(middle, scale(view[0], x)), rear);
        [dot(to, axes[0]), -dot(to, axes[1]), dot(to, axes[2])]
    };
    let aside = |v: &V| v[0].hypot(v[2]);
    let [right, behind, up] = [seen(-HALF_EYES), seen(HALF_EYES)].into_iter().min_by(|a, b| aside(a).total_cmp(&aside(b))).unwrap_or_default();
    Eye { behind, beside: [right, up], turned: dot(view[1], axes[1]).clamp(-1.0, 1.0).acos().to_degrees() }
}

/// How far `up` is turned to the left from `level`, seen along `ahead` (radians).
fn tilt(ahead: V, up: V, level: V) -> f32 {
    let right = |up| unit(cross(ahead, up));
    let Some((is, was)) = right(up).zip(right(level)) else { return 0.0 };
    dot(is, cross(was, ahead)).atan2(dot(is, was))
}

/// Whether the scope is at the eye. Once it is, it takes more to leave it.
fn at_eye(e: &Eye, was: bool) -> bool {
    let (room, beside, turned) = if was { (-0.10..0.45, 0.12, 40.0) } else { (-0.04..0.32, 0.065, 25.0) };
    room.contains(&e.behind) && e.beside[0].hypot(e.beside[1]) < beside && e.turned < turned
}

/// What a shot does to the picture: it rises within a moment, stays there and then comes back. The
/// hands' own kick would throw it out of the window.
#[derive(Clone, Copy, Default)]
struct Kick {
    shots: u32,
    /// Up and to the left (degrees): all of it, and the part the last shot added.
    at: [f32; 2],
    new: [f32; 2],
    since: Option<(Instant, Instant)>,
}
impl Kick {
    /// How far a shot goes at 6x with both hands on the rifle (degrees), and how much farther with one.
    /// At any other zoom it looks the same.
    const FAR: [f32; 2] = [4.0, 2.6];
    const RISES: f32 = 0.16;
    const STAYS: f32 = 0.5;
    /// The shots of a row differ.
    const UP: [f32; 5] = [1.0, 0.9, 0.7, 0.85, 1.1];
    const LEFT: [f32; 6] = [0.0, -0.12, 0.18, 0.10, -0.20, -0.08];

    fn now(&self, idle: f32) -> [f32; 2] {
        let t = (idle / Self::RISES).min(1.0);
        let rest = 1.0 - t * t * (3.0 - 2.0 * t);
        [0, 1].map(|i| self.at[i] - self.new[i] * rest)
    }
    /// `shots`: those fired so far, `far`: how far one of them goes (degrees).
    fn step(&mut self, shots: u32, far: f32, now: Instant) -> [f32; 2] {
        let past = |at: Instant| now.saturating_duration_since(at).as_secs_f32();
        let mut idle = f32::MAX;
        if let Some((shot, last)) = &mut self.since {
            idle = past(*shot);
            if idle > Self::STAYS {
                let k = (-9.0 * past(*last)).exp();
                self.at = self.at.map(|v| v * k);
                self.new = self.new.map(|v| v * k);
            }
            *last = now;
        }
        if shots != self.shots {
            let was = self.now(idle);
            let n = shots as usize;
            self.at = [(was[0] + far * Self::UP[n % 5]).min(20.0), was[1] + far * Self::LEFT[n % 6]];
            self.new = [self.at[0] - was[0], self.at[1] - was[1]];
            (self.shots, self.since, idle) = (shots, Some((now, now)), 0.0);
        }
        self.now(idle)
    }
}

struct Scope {
    /// At the eye, or since when it is on its way to be.
    raised: bool,
    near: Option<Instant>,
    /// The left grip is closed: whether it is the scope's, and whether it opened it.
    grip: Option<(bool, bool)>,
    pulled: bool,
    open: bool,
    /// Opened in the middle of the view.
    ahead: bool,
    /// The larger of its two enlargements.
    closer: bool,
    pushed: bool,
    kick: Kick,
    view: Option<View>,
    /// Where a shot starts, and the rifle's axes: ahead, to the left and up.
    line: Option<(V, [V; 3], Instant)>,
}
impl Scope {
    const NEW: Self = Self { raised: false, near: None, grip: None, pulled: false, open: false, ahead: false, closer: false, pushed: false, kick: Kick { shots: 0, at: [0.0; 2], new: [0.0; 2], since: None }, view: None, line: None };
}
static SCOPE: Mutex<Scope> = Mutex::new(Scope::NEW);

/// Since when each is so (`now_ms`): a rifle with a scope is in the hand, its scope can be looked
/// through, the left hand is on it, and it is open.
static THERE: AtomicU64 = AtomicU64::new(0);
static READY: AtomicU64 = AtomicU64::new(0);
static HELD: AtomicU64 = AtomicU64::new(0);
static OPEN: AtomicU64 = AtomicU64::new(0);
fn is(what: &AtomicU64) -> bool {
    let at = what.load(Acquire);
    at != 0 && now_ms().saturating_sub(at) < 300
}
fn mark(what: &AtomicU64, on: bool) {
    what.store(if on { now_ms() } else { 0 }, Release);
}

/// The picture is the scope's, which has a kick of its own.
pub fn open() -> bool {
    is(&OPEN)
}

/// A rifle with a scope is in the hand: the title's aim is its own scope, which only the player opens.
pub fn on_the_rifle() -> bool {
    is(&THERE)
}

impl Scope {
    fn shut(&mut self) {
        (self.raised, self.near, self.open, self.view, self.line) = (false, None, false, None, None);
    }

    /// `ready`: a rifle whose scope can be looked through; `held`: the left hand is on it.
    fn claim(&mut self, grip: bool, trigger: Option<f32>, stick: f32, [ready, held]: [bool; 2]) -> Claim {
        self.grip = grip.then(|| match self.grip {
            Some((true, opened)) => (true, opened),
            // Closed for something else, it zooms once the scope is open.
            _ if ready && (held || self.open) => (true, !self.open),
            _ => (false, false),
        });
        let trigger = trigger.filter(|_| ready);
        self.pulled = trigger.is_some_and(|t| t > if self.pulled { 0.25 } else { 0.5 });
        let mine = ready && self.grip.is_some_and(|g| g.0);
        // A push up changes between the two, one down goes back. Each push counts once.
        let pushed = stick.abs() > STICK[usize::from(self.pushed)];
        let before = std::mem::replace(&mut self.pushed, pushed);
        if mine && self.open && pushed && !before {
            let to = stick > 0.0 && !self.closer;
            if std::mem::replace(&mut self.closer, to) != to {
                vr::pulse(0, 0.25, 12);
            }
        }
        Claim { grip: mine, trigger: trigger.is_some() }
    }

    /// Whether it is open now. `how`: which of the two ways count besides the trigger, the eye's and
    /// the grip's.
    fn step(&mut self, e: &Eye, how: [bool; 2], now: Instant) -> bool {
        let there = how[0] && at_eye(e, self.raised);
        if there && !self.raised {
            self.raised = now.saturating_duration_since(*self.near.get_or_insert(now)) >= SETTLES;
        } else if !there {
            (self.raised, self.near) = (false, None);
        }
        let asked = self.pulled || how[1] && self.grip == Some((true, true));
        let was = std::mem::replace(&mut self.open, self.raised || asked);
        if self.open && !was {
            // Where it opened it stays, and it starts with the wider view.
            (self.ahead, self.closer) = (!self.raised, false);
        }
        self.open
    }
}

/// The left hand's controls, for each sample of the controllers.
pub fn claim(grip: bool, trigger: f32, stick: f32) -> Claim {
    // Where the trigger takes the weapon with both hands it cannot open the scope as well.
    let trigger = (vr::two_hand_grab() == 1).then_some(trigger);
    SCOPE.lock().unwrap_or_else(|e| e.into_inner()).claim(grip, trigger, stick, [is(&READY), is(&HELD)])
}

/// Once per camera, after the weapon has its place. `held`: the left hand is on it.
pub(super) fn look(cam: Matrix, held: bool) {
    let now = Instant::now();
    let sight = gunplay::sight();
    mark(&THERE, sight.is_some());
    mark(&HELD, held);
    let how = vr::rifle_scope();
    let ready = how != 0 && vr::one_job_per_hand() && vr::native_stereo() && !vr::in_vehicle() && !vr::radial_wheel_open() && !phone_out();
    let mut s = SCOPE.lock().unwrap_or_else(|e| e.into_inner());
    s.view = None;
    let was = s.open;
    let found = sight.filter(|_| ready).zip(basis(cam));
    mark(&READY, found.is_some());
    if let Some(((at, [ahead, left, up], rear, own), view)) = found {
        let axes = [scale(left, -1.0), ahead, up];
        let e = eye(rear, axes, world(cam[3]), view);
        if s.step(&e, [how != 2, how != 1], now) {
            // As the title has it for this rifle, or the player's choice for all.
            let zooms = (vr::scope_zoom() as usize).checked_sub(1).and_then(|n| ZOOMS.get(n)).copied().unwrap_or(own);
            let (zoom, window) = (zooms[usize::from(s.closer)], WINDOW[usize::from(!s.ahead)]);
            // Its horizon and its lines are level, however the rifle is tilted to the side, or all
            // of it turns with the rifle.
            let level = if ahead[2].abs() < 0.98 { [0.0, 0.0, 1.0] } else { up };
            let up = if vr::scope_upright() != 0 { level } else { up };
            let tilt = tilt(ahead, up, level);
            let far = Kick::FAR[0] * if held { 1.0 } else { Kick::FAR[1] } * gunplay::recoil_strength() * 6.0 / zoom;
            if !was {
                s.kick = Kick { shots: gunplay::shots(), ..Default::default() };
            }
            let kick = s.kick.step(gunplay::shots(), far, now);
            if let Some(right) = unit(cross(ahead, up)) {
                let up = cross(right, ahead);
                let (aim, over) = (ahead, up);
                let turned = |a: V, b: V, deg: f32| {
                    let (sin, cos) = deg.to_radians().sin_cos();
                    [add(scale(a, cos), scale(b, sin)), sub(scale(b, cos), scale(a, sin))]
                };
                let [ahead, up] = turned(ahead, up, kick[0]);
                let [ahead, left] = turned(ahead, scale(right, -1.0), kick[1]);
                let right = scale(left, -1.0);
                // Room to move before it goes dark, only at the eye: held away it always shows all.
                let beside = eye(rear, [cross(aim, over), aim, over], world(cam[3]), view).beside;
                let far = beside[0].hypot(beside[1]);
                let dark = if s.raised && !s.ahead { ((far - 0.025) / 0.075).clamp(0.0, 1.0) / far.max(1e-4) } else { 0.0 };
                let lens = vr::ScopeLens { half: window, zoom, beside: beside.map(|v| v * dark), ahead: s.ahead, tilt };
                s.view = Some(View { at, axes: [right, ahead, up], fov: 2.0 * (window / zoom).atan().to_degrees(), lens, glasses: false });
                s.line = Some((at, [ahead, scale(right, -1.0), up], now));
            }
        } else {
            s.line = None;
        }
        static SAID: AtomicUsize = AtomicUsize::new(0);
        if s.open != was && SAID.fetch_add(1, Relaxed) < 80 {
            vr::log_msg(&format!("vr: scope open={} raised={} ahead={} grip={:?} trigger={} held={held} closer={} {e:.3?}", s.open, s.raised, s.ahead, s.grip, s.pulled, s.closer));
        }
    } else {
        s.shut();
        s.view = from_the_seat(cam);
    }
    mark(&OPEN, s.open);
    vr::set_scope_open(s.open);
    if s.open && !was {
        vr::pulse(1, 0.2, 15);
    }
}

/// The title's hash of their name.
pub(super) const BINOCULARS: u32 = 0xa120_af7b;

/// Binoculars held to the eyes open the title's own view through them, as its left trigger does.
#[derive(Debug)]
struct Glasses {
    near: Option<Instant>,
    up: bool,
}
impl Glasses {
    /// Where the right controller is then, from the middle of the eyes: right, up and back (m). And how
    /// far from there it may be, before they are up and after.
    const AT: V = [0.06, -0.04, -0.07];
    const ROOM: [f32; 2] = [0.13, 0.22];

    /// `held`: they are in the hand. The title may put them away while it shows the view.
    fn step(&mut self, held: bool, hand: Option<V>, now: Instant) -> bool {
        let there = (held || self.up) && hand.is_some_and(|h| length(sub(h, Self::AT)) < Self::ROOM[usize::from(self.up)]);
        if there {
            self.up |= now.saturating_duration_since(*self.near.get_or_insert(now)) >= SETTLES;
        } else {
            (self.near, self.up) = (None, false);
        }
        self.up
    }
}
static THROUGH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Whether the window below is for what is looked through, or would be.
fn own_glasses() -> bool {
    vr::rifle_scope() != 0 && vr::native_stereo() && (THROUGH.load(Acquire) || is(&IN_HAND))
}
/// Whether scopes and binoculars are looked through the way of this file. Otherwise the title's own
/// view through them fills the headset, and `vr` steadies and focuses it.
pub fn at_work() -> bool {
    vr::own_scopes() || own_glasses()
}
/// The window for the title's view through them: wider than a rifle's, without a cross. The title
/// leaves black what is above and below three fifths of its picture, which fill the window here.
/// `zoomed`: the title looks through something. It may have put them out of the hand by then.
pub fn binoculars(zoomed: bool) -> Option<vr::ScopeLens> {
    let through = zoomed && own_glasses();
    if THROUGH.swap(through, Release) != through {
        vr::log_msg(&format!("vr: the title's view through the binoculars: {through}"));
    }
    through.then_some(vr::ScopeLens { half: 1.0, zoom: 0.0, beside: [0.0; 2], ahead: true, tilt: 0.0 })
}
/// How much they enlarge where the title does not look through them, and after the right stick was
/// pushed ahead.
const SEATED: [f32; 2] = [5.0, 10.0];
/// The view starts this far before the eyes (m), past the binoculars themselves and the hands.
const PAST_THEM: f32 = 0.35;
/// Since when they are at the eyes of somebody in a vehicle. The title opens no view for them there.
static SEATED_UP: AtomicU64 = AtomicU64::new(0);
/// The view through them from a seat: what the head looks at, its horizon level.
fn from_the_seat(cam: Matrix) -> Option<View> {
    static CLOSER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !is(&SEATED_UP) || !vr::native_stereo() {
        CLOSER.store(false, Release);
        return None;
    }
    let stick = vr::playing_state().right_y;
    if stick.abs() > STICK[0] {
        CLOSER.store(stick > 0.0, Release);
    }
    let [_, ahead, up] = basis(cam)?;
    let level = if ahead[2].abs() < 0.98 { [0.0, 0.0, 1.0] } else { up };
    let right = unit(cross(ahead, level))?;
    let zoom = SEATED[usize::from(CLOSER.load(Acquire))];
    let lens = vr::ScopeLens { half: 1.0, zoom: 0.0, beside: [0.0; 2], ahead: true, tilt: 0.0 };
    Some(View { at: add(world(cam[3]), scale(ahead, PAST_THEM)), axes: [right, ahead, cross(right, ahead)], fov: 2.0 * (1.0 / zoom).atan().to_degrees(), lens, glasses: true })
}
static GLASSES: Mutex<Glasses> = Mutex::new(Glasses { near: None, up: false });
static IN_HAND: AtomicU64 = AtomicU64::new(0);
pub(super) fn note_glasses(held: bool) {
    mark(&IN_HAND, held);
}
/// For each sample of the controllers: whether the title's view is to be open.
pub fn glasses() -> bool {
    let on = !matches!(vr::rifle_scope(), 0 | 2) && vr::one_job_per_hand() && !phone_out();
    let hand = vr::grip_samples().filter(|_| on).and_then(|h| h[1]).map(|h| scale(h.offset, 1.0 / vr::world_scale().max(0.1)));
    let mut g = GLASSES.lock().unwrap_or_else(|e| e.into_inner());
    let was = g.up;
    let up = g.step(is(&IN_HAND), hand, Instant::now());
    if up != was {
        vr::log_msg(&format!("vr: binoculars at the eyes: {up}, hand {hand:.2?}, in a vehicle {}", vr::in_vehicle()));
    }
    mark(&SEATED_UP, up && vr::in_vehicle());
    up && !vr::in_vehicle()
}

/// The camera for the picture that is about to be drawn, if it is one through the scope.
pub fn view() -> Option<View> {
    SCOPE.lock().unwrap_or_else(|e| e.into_inner()).view.take()
}

/// Where a shot through the open scope starts, and its way.
pub(super) fn line() -> Option<(V, [V; 3])> {
    SCOPE.lock().unwrap_or_else(|e| e.into_inner()).line.filter(|(.., at)| at.elapsed() < Duration::from_millis(150)).map(|(at, axes, _)| (at, axes))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Looking along +Y: to the right, ahead, up.
    const LEVEL: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    fn turned(deg: f32) -> [V; 3] {
        let (s, c) = deg.to_radians().sin_cos();
        [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
    }

    #[test]
    fn a_scope_is_at_the_eye_that_is_behind_it() {
        // The right eye 12 cm behind the rear lens, which is a little too low.
        let e = eye([0.03, 0.12, -0.02], LEVEL, [0.0; 3], LEVEL);
        assert!((e.behind - 0.12).abs() < 1e-5 && (e.beside[0] - 0.002).abs() < 1e-5 && (e.beside[1] - 0.02).abs() < 1e-5 && e.turned < 0.1);
        assert!(at_eye(&e, false));
        // At the hip, at arm's length, and turned aside.
        assert!(!at_eye(&eye([0.2, 0.3, -0.5], LEVEL, [0.0; 3], LEVEL), true));
        assert!(!at_eye(&eye([0.03, 0.5, 0.0], LEVEL, [0.0; 3], LEVEL), true));
        let aside = eye([0.03, 0.12, 0.0], turned(32.0), [0.0; 3], LEVEL);
        assert!((aside.turned - 32.0).abs() < 0.1 && !at_eye(&aside, false));
        // What just does not open it does not close it either.
        let low = eye([0.03, 0.12, -0.09], LEVEL, [0.0; 3], LEVEL);
        assert!(!at_eye(&low, false) && at_eye(&low, true));
    }

    #[test]
    fn binoculars_at_the_eyes_stay_up_until_the_hand_goes_down() {
        let (mut g, t) = (Glasses { near: None, up: false }, Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        let (eyes, chest) = (Some([0.08, -0.06, -0.09]), Some([0.15, -0.30, -0.30]));
        assert!(!g.step(true, eyes, at(0)) && g.step(true, eyes, at(90)));
        // The title takes them out of the hand for its view, and the hand sinks a little.
        assert!(g.step(false, Some([0.10, -0.18, -0.15]), at(200)));
        assert!(!g.step(true, chest, at(300)) && !g.step(true, eyes, at(310)));
        // An empty hand at the face is none, and neither is one that only passes.
        assert!(!g.step(true, None, at(320)) && !g.step(false, eyes, at(400)) && !g.step(false, eyes, at(900)));
    }

    #[test]
    fn a_rifle_turned_to_the_left_tilts_the_picture_to_the_left() {
        let (s, c) = 0.4f32.sin_cos();
        // Looking along +Y with +X at the right: turned to the left its top goes to -X.
        assert!((tilt(LEVEL[1], [-s, 0.0, c], LEVEL[2]) - 0.4).abs() < 1e-5);
        assert!((tilt(LEVEL[1], [s, 0.0, c], LEVEL[2]) + 0.4).abs() < 1e-5);
        assert_eq!(tilt(LEVEL[1], LEVEL[2], LEVEL[2]), 0.0);
    }

    #[test]
    fn the_eye_the_grip_and_the_trigger_open_it() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let near = Eye { behind: 0.1, beside: [0.0; 2], turned: 3.0 };
        let far = Eye { behind: 0.6, beside: [0.1, 0.4], turned: 20.0 };
        let both = [true, true];
        let mut s = Scope::NEW;
        assert!(!s.step(&near, both, at(0)) && !s.step(&near, both, at(50)) && s.step(&near, both, at(90)) && !s.ahead);
        assert!(!s.step(&far, both, at(120)) && !s.step(&near, both, at(150)));
        // Not by the eye when only the grip counts.
        let mut s = Scope::NEW;
        assert!(!s.step(&near, [false, true], at(0)) && !s.step(&near, [false, true], at(500)));
        // The grip closed on the rifle opens it wherever the rifle is, until it is let go.
        assert_eq!(s.claim(true, Some(0.0), 0.0, both), Claim { grip: true, trigger: true });
        assert!(s.step(&far, both, at(520)));
        s.claim(true, Some(0.0), 0.0, [true, false]);
        // In the middle of the view then, also with the rifle turned far away.
        assert!(s.step(&Eye { turned: 70.0, ..far }, both, at(540)) && s.ahead);
        // Raised with the grip still closed it stays there.
        assert!(s.step(&near, both, at(545)) && s.step(&near, both, at(555)) && s.ahead);
        s.claim(false, Some(0.0), 0.0, both);
        assert!(!s.step(&far, both, at(570)));
        // Not when only the eye counts, but the hand on the rifle is no D-pad then either.
        assert!(s.claim(true, Some(0.0), 0.0, both).grip && !s.step(&far, [true, false], at(590)));
        s.claim(false, Some(0.9), 0.0, both);
        assert!(s.step(&far, [true, false], at(610)));
        // Where the trigger takes the weapon it is not the scope's.
        assert!(!s.claim(false, None, 0.0, both).trigger && !s.step(&far, both, at(630)));
    }

    #[test]
    fn a_grip_closed_at_the_eye_only_zooms() {
        let t = Instant::now();
        let both = [true, true];
        let mut s = Scope::NEW;
        // Closed elsewhere it is the D-pad's, and the stick with it.
        assert_eq!(s.claim(true, Some(0.0), 1.0, [true, false]), Claim { grip: false, trigger: true });
        assert!(!s.closer);
        (s.raised, s.open) = (true, true);
        // A stick that was pushed before does not count.
        assert!(s.claim(true, Some(0.0), 1.0, [true, false]).grip && !s.closer);
        let mut zoom = |stick: f32| {
            s.claim(true, Some(0.0), 0.0, both);
            s.claim(true, Some(0.0), stick, both);
            // Held on it stays.
            s.claim(true, Some(0.0), stick * 0.8, both);
            s.closer
        };
        assert_eq!([zoom(0.5), zoom(1.0), zoom(1.0), zoom(1.0), zoom(-1.0), zoom(-1.0)], [false, true, false, true, false, false]);
        // Lowered with the grip still closed it is closed, too.
        assert!(!s.step(&Eye { behind: 0.6, beside: [0.1, 0.4], turned: 20.0 }, both, t));
        // Without such a rifle nothing is taken.
        assert_eq!(s.claim(true, Some(1.0), 1.0, [false, true]), Claim::default());
    }

    #[test]
    fn a_shot_lifts_the_picture_which_stays_and_comes_back() {
        let t = Instant::now();
        let mut kick = Kick { shots: 7, ..Default::default() };
        let mut at = |shots: u32, ms: u64| kick.step(shots, 2.0, t + Duration::from_millis(ms))[0];
        assert_eq!(at(7, 0), 0.0);
        assert_eq!(at(8, 20), 0.0);
        let rising = at(8, 100);
        assert!(rising > 0.5 && rising < 1.2, "{rising}");
        let top = at(8, 200);
        assert!((top - 1.7).abs() < 1e-4 && at(8, 500) == top);
        // Another on top of it starts from there.
        assert!((at(9, 510) - top).abs() < 1e-4 && at(9, 700) > top + 1.5);
        for ms in (720..2400).step_by(20) {
            at(9, ms);
        }
        assert!(at(9, 2400).abs() < 0.01);
    }
}
