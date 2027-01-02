//! A kayak's paddle in both hands (LarpCity VR, ini `hand_paddle`). A grip that closes at it takes it
//! there, and with both it lies from one hand to the other, whatever the title's own arms do. A blade that
//! goes back through the water drives the boat ahead and turns it away from that side; forward through it
//! brakes. The title does the driving: it gets the triggers and the stick, and a fast stroke is the A it
//! wants for more speed. That alone goes slowly and turns in a wide bow, so the blade pushes the boat as
//! well where it is in the water. Whoever pulls a trigger or pushes the stick paddles the title's way.
//! An inflatable has no paddle and goes at a walking pace: there the hands are the blades.
use super::*;
use std::sync::atomic::AtomicBool;

use atwheel::Mine;

/// How near the palm has to be to the shaft to take it (m).
const REACH: f32 = 0.28;
/// Both hands stay this far from the paddle's middle, and its blades are there (m).
const SHAFT: f32 = 0.95;
const BLADE: f32 = 0.98;
/// Hands nearer together than this say nothing about which way it lies (m).
const APART: f32 = 0.12;
/// The water is so much above the boat's own point (m).
const WATER: f32 = 0.04;
/// Slower than this a blade only steers, or is lifted out (m/s). A faster one was lost and found again.
const LEAST: f32 = 0.35;
const JUMP: f32 = 12.0;
/// What a metre of a stroke gives of all the gas and of the whole stick, and how long that lasts (s).
const GAIN: f32 = 0.75;
const TURNS: f32 = 0.60;
const GLIDE: f32 = 1.5;
const TURNED: f32 = 0.8;
/// Below this nothing is given; the title takes no notice of a trigger that is pulled less than `FROM`.
const STILL: f32 = 0.06;
const FROM: f32 = 0.2;
/// From here on a stroke also presses A.
const FAST: f32 = 0.8;
/// What a metre of a stroke gives the boat besides, at the blade (m/s), and how much more one that
/// pushes ahead: that is for turning and to stop. Faster than this (m/s) it is pushed no more.
const PUSHES: f32 = 0.9;
const BACKS: f32 = 1.7;
const TOP: f32 = 7.0;
/// So far from the boat's middle the blade is in the water (m).
const BESIDE: f32 = 0.85;
/// The same for hands beside an inflatable.
const HAND_PUSHES: f32 = 2.4;
const HAND_BACKS: f32 = 1.0;
const HAND_TOP: f32 = 4.0;
const HAND_BESIDE: f32 = 0.5;
/// A hand this far from its middle is beside the player, in the water up to this high above it when it
/// pulls, for nobody reaches down there in a chair, and this high when it pushes ahead, which brakes.
/// The water stands so much under the inflatable's own point (m).
const RING: f32 = 0.30;
const PULLS_AT: f32 = 0.35;
const BRAKES_AT: f32 = 0.05;
const FLOAT_WATER: f32 = -0.10;
/// Of a hand's ways to and fro the lower one is the stroke. One that pulls may be this much higher
/// than it pushed, one that pushes must be this much lower than it pulled (m), so long ago at most.
const PULLS_OVER: f32 = 0.04;
const PUSHES_UNDER: f32 = 0.06;
const TO_AND_FRO: Duration = Duration::from_secs(4);
/// How long the speed of a blade is taken over (s).
const SMOOTH: f32 = 0.05;
/// How often one is looked for (the title makes it when somebody gets in).
const LOOKS: Duration = Duration::from_millis(500);

/// That hand is at it; its grip closed there.
static NEAR: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
static HOLDS: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
/// The boat and its paddle.
static FOUND: Mutex<(usize, Option<grab::Thing>, Option<Instant>)> = Mutex::new((0, None, None));
static STATE: Mutex<Paddle> = Mutex::new(Paddle::NONE);

/// Where it is, as the player's body sees it: its middle, along it, and where its flat side points.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shaft {
    at: V,
    along: V,
    flat: V,
}
impl Shaft {
    /// Where along it a place is, and how far from it.
    fn of(&self, p: V) -> (f32, f32) {
        let off = sub(p, self.at);
        let s = dot(off, self.along).clamp(-SHAFT, SHAFT);
        (s, length(sub(off, scale(self.along, s))))
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Blade {
    at: Option<V>,
    /// How fast it goes back (m/s).
    back: f32,
    strokes: bool,
}

struct Paddle {
    /// Where along it the hands have it.
    at: [Option<f32>; 2],
    shaft: Option<Shaft>,
    blades: [Blade; 2],
    /// -1 to 1: astern or ahead, to the left or to the right.
    speed: f32,
    turn: f32,
    /// How far each side's blade went back through the water since the title's last tick (m).
    went: [f32; 2],
    last: Option<Instant>,
    /// How high each hand last pulled and pushed, and when.
    heights: [[Option<(f32, Instant)>; 2]; 2],
}

impl Paddle {
    const NONE: Self = Self { heights: [[None; 2]; 2], at: [None; 2], shaft: None, blades: [Blade { at: None, back: 0.0, strokes: false }; 2], speed: 0.0, turn: 0.0, went: [0.0; 2], last: None };

    /// `title`: where the title has it; `palms`: of the hands that hold it.
    fn hold(&mut self, title: Shaft, palms: [Option<V>; 2]) {
        let was = self.shaft.unwrap_or(title);
        for k in 0..2 {
            self.at[k] = palms[k].map(|p| self.at[k].unwrap_or_else(|| was.of(p).0));
        }
        let now = match (palms, self.at) {
            ([Some(a), Some(b)], [Some(x), Some(y)]) => {
                let (way, apart) = (sub(b, a), length(sub(b, a)));
                if apart < APART {
                    Shaft { at: sub(scale(add(a, b), 0.5), scale(was.along, 0.5 * (x + y))), ..was }
                } else {
                    // The same end stays with the same hand.
                    let same = if (y - x).abs() > 0.5 * APART { y - x } else { dot(way, was.along) };
                    let along = scale(way, same.signum() / apart);
                    // Both slide along it by as much as they come together or go apart.
                    let more = 0.5 * (apart * same.signum() - (y - x));
                    let (x, y) = (x - more, y + more);
                    let over = (x.max(y) - SHAFT).max(0.0) + (x.min(y) + SHAFT).min(0.0);
                    self.at = [Some(x - over), Some(y - over)];
                    Shaft { at: sub(a, scale(along, x - over)), along, flat: was.flat }
                }
            }
            ([Some(p), None], [Some(s), _]) | ([None, Some(p)], [_, Some(s)]) => Shaft { at: sub(p, scale(was.along, s)), ..was },
            _ => {
                self.shaft = None;
                return;
            }
        };
        // Its blades stand across the way they go.
        let ahead = [0.0, was.flat[1].signum(), 0.0];
        let flat = unit(sub(ahead, scale(now.along, dot(ahead, now.along)))).unwrap_or(was.flat);
        self.shaft = Some(Shaft { flat, ..now });
    }

    /// `water`: how high it stands, `middle`: where the boat is to the right, both as the body sees them.
    /// Gives the sides whose blade has just begun a stroke.
    fn stroke(&mut self, water: f32, middle: f32, now: Instant) -> [bool; 2] {
        let ends = self.shaft.map_or([None; 2], |s| [-BLADE, BLADE].map(|end| Some(add(s.at, scale(s.along, end)))));
        self.pull(ends, |_, at, _| at[2] < water, middle, now)
    }

    /// The same with the hands.
    fn stroke_by_hand(&mut self, palms: [Option<V>; 2], water: f32, middle: f32, now: Instant) -> [bool; 2] {
        let mut heights = self.heights;
        let wet = |k: usize, at: V, back: f32| {
            let pushes = usize::from(back <= 0.0);
            let other = heights[k][1 - pushes].filter(|h| now.saturating_duration_since(h.1) < TO_AND_FRO).map(|h| h.0);
            if back.abs() > LEAST {
                let was = heights[k][pushes].map_or(at[2], |h| h.0);
                heights[k][pushes] = Some((was + 0.2 * (at[2] - was), now));
            }
            let under = |high: f32, more: f32| at[2] < water + high && other.is_none_or(|o| at[2] < o + more);
            (at[0] - middle).abs() > RING && if pushes == 0 { under(PULLS_AT, PULLS_OVER) } else { under(BRAKES_AT, -PUSHES_UNDER) }
        };
        let begun = self.pull(palms, wet, middle, now);
        self.heights = heights;
        begun
    }

    /// `ends`: the blades, `wet`: whether this one, which goes back this fast, is in the water there.
    fn pull(&mut self, ends: [Option<V>; 2], mut wet: impl FnMut(usize, V, f32) -> bool, middle: f32, now: Instant) -> [bool; 2] {
        let dt = self.last.replace(now).map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32());
        let mut begun = [false; 2];
        self.speed *= (-dt / GLIDE).exp();
        self.turn *= (-dt / TURNED).exp();
        if !(0.0005..0.25).contains(&dt) {
            self.blades = [Blade::default(); 2];
            return begun;
        }
        for (k, (blade, end)) in self.blades.iter_mut().zip(ends).enumerate() {
            let Some(at) = end else {
                *blade = Blade::default();
                continue;
            };
            let Some(v) = blade.at.replace(at).map(|was| scale(sub(at, was), 1.0 / dt)).filter(|v| length(*v) < JUMP) else {
                (blade.back, blade.strokes) = (0.0, false);
                continue;
            };
            blade.back += (-v[1] - blade.back) * (1.0 - (-dt / SMOOTH).exp());
            let strokes = wet(k, at, blade.back) && blade.back.abs() > if blade.strokes { 0.6 * LEAST } else { LEAST };
            let side = usize::from(at[0] > middle);
            begun[side] |= strokes && !blade.strokes;
            blade.strokes = strokes;
            if strokes {
                let way = blade.back * dt;
                self.went[side] += way;
                self.speed = (self.speed + way * GAIN).clamp(-1.0, 1.0);
                self.turn = (self.turn + if side == 1 { -way } else { way } * TURNS).clamp(-1.0, 1.0);
            }
        }
        begun
    }

    /// The title's brake and gas and how far to push the stick to the right.
    fn gives(&self) -> [f32; 3] {
        let much = |x: f32| if x > STILL { FROM + (1.0 - FROM) * x } else { 0.0 };
        [much(-self.speed), much(self.speed), if self.turn.abs() > STILL { self.turn } else { 0.0 }]
    }
}

fn on() -> bool {
    vr::hand_paddle() != 0 && atwheel::on() && (crate::vehicle::paddled() || crate::vehicle::floats())
}

/// Which hands hold it, by the grips that nothing else has, and the grips for everything else.
pub fn claim(grips: [bool; 2], free: [bool; 2], now: Instant) -> ([bool; 2], [bool; 2]) {
    static MINE: Mutex<[Mine; 2]> = Mutex::new([Mine::NONE; 2]);
    let mut mine = MINE.lock().unwrap_or_else(|e| e.into_inner());
    let (on, mut rest) = (on(), grips);
    let holds = std::array::from_fn(|k| {
        let (holds, left) = mine[k].step(grips[k], on, free[k] && NEAR[k].load(Acquire), k == 1, now);
        rest[k] = left;
        HOLDS[k].store(holds, Release);
        holds
    });
    (holds, rest)
}

/// The title's brake and gas with it, and how far to push the stick to the right.
pub fn gives([brake, gas]: [f32; 2]) -> ([f32; 2], f32) {
    if !on() || brake.max(gas) > FROM {
        return ([brake, gas], 0.0);
    }
    let [less, more, turn] = STATE.lock().unwrap_or_else(|e| e.into_inner()).gives();
    ([brake.max(less), gas.max(more)], turn)
}

/// Whether that hand has it.
pub(super) fn holding(side: usize) -> bool {
    HOLDS[side].load(Acquire)
}

/// Whether a model is one: 2.3 m long, with a blade at each end.
fn is_one((_, lo, hi): (u64, V, V)) -> bool {
    let size = sub(hi, lo);
    (1.9..2.7).contains(&size[0]) && size[1] < 0.12 && (0.10..0.35).contains(&size[2])
}

/// On the title's own thread: finds the paddle of the boat the player is in.
pub(super) fn tick(base: usize, boat: Option<usize>) {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let Some(boat) = boat.filter(|_| on()) else {
        *found = (0, None, None);
        return;
    };
    if crate::vehicle::floats() {
        *found = (boat, None, None);
        return push(base, boat);
    }
    let Some(pool) = grab::Pool::objects(base) else { return };
    if found.0 != boat || found.1.is_some_and(|t| !pool.alive(t)) {
        *found = (boat, None, None);
    }
    if found.1.is_some() {
        push(base, boat);
    }
    if found.1.is_some() || found.2.is_some_and(|at| at.elapsed() < LOOKS) {
        return;
    }
    found.2 = Some(Instant::now());
    let Some(at) = read::<[f32; 4]>(boat + 0x70).map(world) else { return };
    let mut all = Vec::new();
    pool.near(0..usize::MAX, &[at], 2.0, &mut all);
    found.1 = all.into_iter().find(|t| grab::model_of(t.at).is_some_and(is_one));
    if found.1.is_some() {
        vr::log_msg("vr: paddle: found");
    }
}

/// Gives the boat what the blades did since the last time.
fn push(base: usize, boat: usize) {
    static WAS: Mutex<Option<(Instant, V, V)>> = Mutex::new(None);
    let Some(rows) = read::<Matrix>(boat + 0x40) else { return };
    let Some([right, ahead, _]) = basis(rows) else { return };
    let (now, at) = (Instant::now(), world(rows[3]));
    // Where it is changes with the title's steps, not with each of its pictures.
    let v = {
        let mut was = WAS.lock().unwrap_or_else(|e| e.into_inner());
        let (since, from, v) = was.unwrap_or((now, at, [0.0; 3]));
        let dt = now.saturating_duration_since(since).as_secs_f32();
        let v = if dt > 0.08 { Some(scale(sub(at, from), 1.0 / dt)).filter(|v| dt < 0.5 && length(*v) < 40.0).unwrap_or([0.0; 3]) } else { v };
        *was = Some(if dt > 0.08 { (now, at, v) } else { (since, from, v) });
        v
    };
    let went = std::mem::take(&mut STATE.lock().unwrap_or_else(|e| e.into_inner()).went);
    if went.iter().all(|w| w.abs() < 0.001) || !grab::there(base, &[limp::PUSH]) {
        return;
    }
    let goes = dot(v, ahead);
    for (side, way) in went.into_iter().enumerate().filter(|(_, w)| w.abs() >= 0.001) {
        let float = crate::vehicle::floats();
        let give = if float { given_by_hand(way, goes) } else { given(way, goes) };
        let at = scale(right, if float { HAND_BESIDE } else { BESIDE } * if side == 1 { 1.0 } else { -1.0 });
        // The third switch: by its weight, so that this is a speed.
        let args = grab::Args::default().entity(grab::handle(base, boat)).slot(limp::AT_ONCE).vector(scale(ahead, give)).vector(at);
        let args = args.slot(0).yes(false).yes(false).yes(true).yes(false).yes(false);
        // SAFETY: the command's own arguments, on the title's thread with a live boat.
        unsafe { grab::run(base, limp::PUSH, args, 0) };
    }
    #[cfg(feature = "lab")]
    vr::log_msg(&format!("vr: lab: paddle pushes {went:.3?} at {goes:.2} m/s"));
}

/// The push of a blade that went so far back (m), for a boat that goes ahead this fast (m/s).
fn given(way: f32, goes: f32) -> f32 {
    let way = if way < 0.0 { way * BACKS } else { way };
    way * PUSHES * (1.0 - goes * way.signum() / TOP).clamp(0.0, 1.0)
}

/// The same of a hand beside an inflatable.
fn given_by_hand(way: f32, goes: f32) -> f32 {
    let way = if way < 0.0 { way * HAND_BACKS } else { way };
    way * HAND_PUSHES * (1.0 - goes * way.signum() / HAND_TOP).clamp(0.0, 1.0)
}

/// In an inflatable: the hands beside it, as the player's `body` sees them.
fn float(palms: [Option<V>; 2], body: Matrix, boat: usize) {
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some((rows, into)) = read::<Matrix>(boat + 0x40).zip(basis(body)) else { return };
    let off = sub(world(rows[3]), world(body[3]));
    let middle = into.map(|a| dot(a, off));
    let begun = state.stroke_by_hand(palms, middle[2] + FLOAT_WATER, middle[0], Instant::now());
    (0..2).filter(|&k| begun[k]).for_each(|k| vr::pulse(k, 0.3, 60));
    #[cfg(feature = "lab")]
    {
        static SAID: AtomicU64 = AtomicU64::new(0);
        if SAID.fetch_add(1, Relaxed) % 30 == 0 {
            vr::log_msg(&format!("vr: lab: float: palms={palms:.3?} boat={middle:.3?} gives={:.2?}", state.gives()));
        }
    }
}

/// Moves it with the hands that have it. `palms` as the player's `body` sees them.
pub(super) fn step(palms: [Option<V>; 2], body: Matrix) -> bool {
    if on() && crate::vehicle::floats() {
        NEAR.iter().chain(&HOLDS).for_each(|on| on.store(false, Release));
        if let Some(boat) = crate::vehicle::vehicle() {
            float(palms, body, boat);
        }
        return true;
    }
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let (boat, paddle, _) = *FOUND.lock().unwrap_or_else(|e| e.into_inner());
    let seen = paddle.filter(|_| on()).and_then(|t| {
        let (rows, boat, into) = (read::<Matrix>(t.at + 0x40)?, read::<Matrix>(boat + 0x40)?, basis(body)?);
        let axes = basis(rows)?;
        let turned = |v: V| into.map(|a| dot(a, v));
        let middle = |m: &Matrix| turned(sub(world(m[3]), world(body[3])));
        Some((Shaft { at: middle(&rows), along: turned(axes[0]), flat: turned(axes[1]) }, middle(&boat)))
    });
    let Some((title, boat)) = seen else {
        NEAR.iter().chain(&HOLDS).for_each(|on| on.store(false, Release));
        *state = Paddle::NONE;
        return on();
    };
    let at = state.shaft.unwrap_or(title);
    #[cfg(feature = "lab")]
    {
        static SAID: AtomicU64 = AtomicU64::new(0);
        if SAID.fetch_add(1, Relaxed) % 30 == 0 {
            vr::log_msg(&format!("vr: lab: paddle: {:.3?} {:.3?} {:.3?} palms={palms:.3?} boat={boat:.3?} gives={:.2?}", title.at, title.along, title.flat, state.gives()));
        }
    }
    for k in 0..2 {
        NEAR[k].store(palms[k].is_some_and(|p| at.of(p).1 < REACH), Release);
    }
    let held = state.at.map(|at| at.is_some());
    state.hold(title, std::array::from_fn(|k| palms[k].filter(|_| holding(k))));
    let now = state.at.map(|at| at.is_some());
    (0..2).filter(|&k| now[k] && !held[k]).for_each(|k| vr::pulse(k, 0.5, 40));
    if now != held {
        vr::log_msg(&format!("vr: paddle: hands={now:?} at {:.2?}, ahead {:.2}", state.at, state.speed));
    }
    let begun = state.stroke(boat[2] + WATER, boat[0], Instant::now());
    for k in (0..2).filter(|&k| begun[k]) {
        vr::pulse(k, 0.35, 60);
        if state.speed > FAST {
            vr::press(vr::Presses::Blocks, 80);
        }
    }
    true
}

/// Where to draw `entity`, if it is the paddle and a hand has it.
pub(super) fn shown(entity: usize, body: Matrix, mut rows: Matrix) -> Option<Matrix> {
    if !HOLDS.iter().any(|h| h.load(Acquire)) || FOUND.lock().unwrap_or_else(|e| e.into_inner()).1.is_none_or(|t| t.at != entity) {
        return None;
    }
    let shaft = STATE.lock().unwrap_or_else(|e| e.into_inner()).shaft?;
    let axes = basis(body)?;
    let out = |v: V| -> V { std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * v[k]).sum()) };
    for (row, v) in rows.iter_mut().zip([shaft.along, shaft.flat, cross(shaft.along, shaft.flat)]) {
        row[..3].copy_from_slice(&out(v));
    }
    let sector = sub(world(rows[3]), xyz(rows[3]));
    rows[3][..3].copy_from_slice(&sub(add(world(body[3]), out(shaft.at)), sector));
    rows.iter().all(|r| r[..3].iter().all(|x| x.is_finite())).then_some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Shaft = Shaft { at: [0.0, 0.35, 0.1], along: [-1.0, 0.0, 0.0], flat: [0.0, -1.0, 0.0] };

    fn held(a: V, b: V) -> Paddle {
        let mut p = Paddle::NONE;
        p.hold(REST, [Some([-0.35, 0.35, 0.1]), Some([0.35, 0.35, 0.1])]);
        p.hold(REST, [Some(a), Some(b)]);
        p
    }

    #[test]
    fn it_lies_from_hand_to_hand() {
        let (a, b) = ([-0.25, 0.45, 0.30], [0.30, 0.35, 0.05]);
        let p = held(a, b);
        let s = p.shaft.unwrap();
        assert!(s.of(a).1 < 1e-3 && s.of(b).1 < 1e-3, "{s:?}");
        // The end that was on the right is there still, and its flat side goes along with the strokes.
        assert!(s.along[0] < -0.8 && s.flat[1] < -0.8 && dot(s.along, s.flat).abs() < 1e-4, "{s:?}");
        let [Some(x), Some(y)] = p.at else { panic!() };
        assert!((x + y).abs() < 1e-3 && x > 0.0, "{x} {y}");
        // One hand alone carries it as it lay.
        let mut one = Paddle::NONE;
        one.hold(REST, [None, Some([0.4, 0.35, 0.1])]);
        one.hold(REST, [None, Some([0.4, 0.55, 0.3])]);
        let o = one.shaft.unwrap();
        assert!(length(sub(o.at, [0.0, 0.55, 0.3])) < 1e-4 && o.along == REST.along);
        one.hold(REST, [None; 2]);
        assert!(one.shaft.is_none());
    }

    /// Strokes on the sides given, each from ahead to behind in 0.6 s and as long through the air.
    fn strokes(sides: &[f32], way: f32) -> Paddle {
        let (mut p, t0) = (Paddle::NONE, Instant::now());
        for (n, side) in sides.iter().enumerate() {
            for i in 0..36u64 {
                let k = i as f32 / 35.0;
                // The hand of that side goes down and back, the other one is high and goes ahead.
                let (low, high) = ([0.38 * side, 0.45 - 0.35 * k * way, 0.05], [-0.32 * side, 0.35 + 0.15 * k * way, 0.50]);
                let palms = if *side > 0.0 { [high, low] } else { [low, high] };
                p.hold(REST, palms.map(Some));
                p.stroke(0.0, 0.0, t0 + Duration::from_millis(n as u64 * 600 + i * 16));
            }
        }
        p
    }

    #[test]
    fn strokes_drive_and_turn_the_boat() {
        let both = strokes(&[1.0, -1.0, 1.0, -1.0], 1.0).gives();
        assert!(both[0] == 0.0 && both[1] > 0.5 && both[2].abs() < 0.4, "{both:?}");
        // All on the right turn it to the left, and the other way round.
        let (right, left) = (strokes(&[1.0; 4], 1.0).gives(), strokes(&[-1.0; 4], 1.0).gives());
        assert!(right[2] < -0.4 && left[2] > 0.4, "{right:?} {left:?}");
        // Pushed ahead through the water it goes astern.
        let back = strokes(&[1.0, -1.0, 1.0], -1.0).gives();
        assert!(back[0] > 0.3 && back[1] == 0.0, "{back:?}");
    }

    #[test]
    fn hands_beside_an_inflatable_push_it() {
        // Both hands from ahead to behind beside the ring, and back again a little higher.
        let paddles = |height: f32, out: f32, lifts: f32| {
            let (mut p, t0) = (Paddle::NONE, Instant::now());
            for i in 0..240u64 {
                let (k, pulls) = ((i % 40) as f32 / 40.0, i / 40 % 2 == 0);
                let (y, z) = if pulls { (0.4 - 0.6 * k, height) } else { (-0.2 + 0.6 * k, height + lifts) };
                p.stroke_by_hand([Some([-out, y, z]), Some([out, y, z])], 0.0, 0.0, t0 + Duration::from_millis(i * 16));
            }
            p
        };
        // At the height of an armrest as well as in the water; the hands that come back do not brake.
        for height in [-0.10, 0.25] {
            let p = paddles(height, 0.5, 0.2);
            assert!(p.went[0] > 1.4 && (p.went[0] - p.went[1]).abs() < 1e-3, "{height}: {:?}", p.went);
            assert!(p.gives()[1] > 0.5 && p.gives()[2] == 0.0, "{:?}", p.gives());
        }
        // To and fro at one height goes ahead all the same.
        assert!(paddles(0.1, 0.5, 0.0).went[0] > 1.4);
        // Neither over the lap nor high up.
        assert!(paddles(0.0, 0.2, 0.2).went == [0.0; 2] && paddles(0.5, 0.5, 0.0).went == [0.0; 2]);
        // Pushed ahead through the water and back over it: astern.
        let p = paddles(0.15, 0.5, -0.3);
        assert!(p.went[0] < -0.9 && p.gives()[0] > 0.3 && p.gives()[1] == 0.0, "{:?} {:?}", p.went, p.gives());
        assert!(given_by_hand(0.5, 0.0) > 0.6 && given_by_hand(0.5, HAND_TOP) == 0.0 && given_by_hand(-0.5, 1.0) < 0.0);
    }

    #[test]
    fn a_blade_pushes_where_it_is() {
        let right = strokes(&[1.0; 3], 1.0);
        assert!(right.went[1] > 0.5 && right.went[0] == 0.0, "{:?}", right.went);
        let left = strokes(&[-1.0; 3], -1.0);
        assert!(left.went[0] < -0.5 && left.went[1] == 0.0, "{:?}", left.went);
        // Less and less the faster it goes, and against its way in full.
        assert!(given(0.5, 0.0) > given(0.5, 3.0) && given(0.5, 7.5) == 0.0);
        assert!(given(-0.5, 3.0) < -given(0.5, 0.0));
    }

    #[test]
    fn in_the_air_nothing_drives_and_it_glides_on() {
        let mut p = strokes(&[1.0, -1.0, 1.0], 1.0);
        let (was, t) = (p.speed, p.last.unwrap());
        p.hold(REST, [Some([-0.3, 0.4, 0.5]), Some([0.3, 0.4, 0.5])]);
        p.stroke(0.0, 0.0, t + Duration::from_millis(20));
        for i in 0..50u64 {
            let y = 0.4 - 0.006 * i as f32;
            p.hold(REST, [Some([-0.3, y, 0.5]), Some([0.3, y, 0.5])]);
            assert_eq!(p.stroke(0.0, 0.0, t + Duration::from_millis(40 + 20 * i)), [false; 2]);
        }
        assert!((0.4..0.7).contains(&(p.speed / was)), "{was} {}", p.speed);
    }
}
