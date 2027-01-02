//! Weapon hands and the manual reload (LarpCity VR).
//!
//! From dariulone/VI-vr-port (GPL-3.0-or-later): the finger angles per weapon
//! (`weapon_poses.txt`) and how they are put on a hand (crates/vr-runtime/src/vrik.rs), the
//! title's ammunition and sound entry points (vi-vr-proxy/src/reload_hooks.rs), the weapon slot
//! table, and how a magazine lies in the hand (vi-vr-proxy/src/vrik_hooks.rs).
//!
//! The reload itself is written for this project: a magazine slides on a straight rail between
//! the mouth of its well and its seat. It uses nothing of that port's `reload_physics.rs`,
//! which its author took from another game.
use super::*;
use larp_gpu::vr::VrControllerState;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Four angles for each finger, thumb first, in degrees.
pub type Fingers = [[f32; 4]; 5];

pub struct Spec {
    pub name: &'static str,
    /// A magazine that is pushed in from below, straight or rocking.
    box_magazine: bool,
    /// Loose rounds in a cylinder that swings out.
    cylinder: bool,
    launcher: bool,
    pistol: bool,
    shotgun: bool,
    /// Shells pushed one by one into a tube under the barrel.
    tube: bool,
    /// Barrels that tip down to take their shells.
    tips: bool,
    sniper: bool,
    /// Its bolt is worked by hand for each round.
    bolt: bool,
    /// How much the title's own scope enlarges: at first and at most.
    zoom: [f32; 2],
    /// How far one shot turns the weapon up in one hand, in degrees, and pushes it back.
    kick: [f32; 2],
    grip: Fingers,
    support: Fingers,
    magazine: Fingers,
    rack: Fingers,
}

/// The rifles with a bolt: the title waits 1.3 s between their shots. The Fairview FF-50 loads itself.
const BOLTS: [u32; 4] = [0x3db0_3763, 0x2f82_4957, 0x13a8_dc79, 0xc4e9_d4ed];

fn parse_specs(text: &'static str) -> HashMap<u32, Spec> {
    let fingers = |s: &str| -> Option<Fingers> {
        let v: Vec<f32> = s.split_whitespace().map_while(|v| v.parse().ok()).collect();
        (v.len() == 20).then(|| std::array::from_fn(|f| std::array::from_fn(|k| v[f * 4 + k])))
    };
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|line| {
            let c: Vec<&str> = line.split('|').collect();
            let [hash, name, kind, load, _ahead, grip, support, magazine, rack] = c[..] else { return None };
            let hash = u32::from_str_radix(hash, 16).ok()?;
            Some((
                hash,
                Spec {
                    name,
                    box_magazine: matches!(load, "Linear" | "Hinge"),
                    cylinder: load == "Cylinder" && matches!(kind, "Revolver" | "Launcher"),
                    launcher: kind == "Launcher",
                    pistol: kind == "Handgun",
                    shotgun: kind == "Shotgun",
                    tube: load == "Tube",
                    tips: load == "BreakAction" && matches!(kind, "Shotgun" | "Launcher"),
                    sniper: kind == "Sniper",
                    bolt: BOLTS.contains(&hash),
                    // The title's lens, measured: 54 degrees at rest, 18.2 to 8.6 in the scope, and
                    // 11.7 to 5 in the one of the Fairview FF-50.
                    zoom: if hash == 0xf6f0_83a9 { [5.0, 11.7] } else { [3.2, 6.8] },
                    kick: match kind {
                        "Revolver" => [20.0, 0.030],
                        "Smg" => [3.5, 0.010],
                        "AssaultRifle" => [5.5, 0.018],
                        "TacticalRifle" => [10.0, 0.030],
                        "Shotgun" => [20.0, 0.050],
                        "Sniper" => [17.0, 0.055],
                        "Lmg" => [4.5, 0.015],
                        "Launcher" => [14.0, 0.040],
                        _ => [13.0, 0.022],
                    },
                    grip: fingers(grip)?,
                    support: fingers(support)?,
                    magazine: fingers(magazine)?,
                    rack: fingers(rack)?,
                },
            ))
        })
        .collect()
}

fn spec(hash: u32) -> Option<&'static Spec> {
    static SPECS: OnceLock<HashMap<u32, Spec>> = OnceLock::new();
    SPECS.get_or_init(|| parse_specs(include_str!("weapon_poses.txt"))).get(&hash)
}

// ---- The reload, in the weapon's frame (+X muzzle, +Y left, +Z up) ----

/// Where a weapon's moving parts rest.
#[derive(Clone, Copy, Debug)]
pub struct Mech {
    seat: V,
    /// From the well's mouth to the seat.
    up: V,
    travel: f32,
    slide: Option<V>,
    pistol: bool,
    /// Of a revolver, or a gun whose barrels tip open. Its slide is the cylinder, or the barrels:
    /// at the back means open.
    drum: Option<Drum>,
    /// Shells go into a tube: `seat` is its gate, the slide the pump.
    tube: bool,
    /// It has to be pumped after each shot.
    pump: bool,
    /// Its slide is a bolt with a handle, which stays shut until a hand works it.
    bolt: bool,
    /// Its magazine is inside: rounds are pushed in through the port while the bolt is open.
    single: bool,
}

/// A revolver's cylinder: the place it swings out about, and where its rounds sit. Or the
/// barrels of a shotgun that tips open.
#[derive(Clone, Copy, Debug)]
struct Drum {
    /// Axis and degrees of its way open.
    way: (V, f32),
    hinge: V,
    chambers: [V; 8],
    count: usize,
}
impl Drum {
    /// The turn of the cylinder when it is `open` (0 to 1).
    fn turn(&self, open: f32) -> Q {
        turn_about(self.way.0, self.way.1 * open)
    }
    /// Where a place on the cylinder is then.
    fn swung(&self, at: V, open: f32) -> V {
        add(self.hinge, qrot(self.turn(open), sub(at, self.hinge)))
    }
    /// Between its chambers.
    fn middle(&self) -> V {
        let all = &self.chambers[..self.count.clamp(1, 8)];
        scale(all.iter().fold([0.0; 3], |s, v| add(s, *v)), 1.0 / all.len() as f32)
    }
    /// Where the hand's `carry` rounds go: the next empty chamber, or all of them at once.
    fn goal(&self, loaded: i32, carry: i32) -> V {
        if carry > 1 { self.middle() } else { self.chambers[(loaded.max(0) as usize).min(7)] }
    }
}
impl Mech {
    /// Its barrels tip down, about an axis across.
    fn tips(&self) -> bool {
        self.drum.is_some_and(|d| d.way.0[1] > 0.5)
    }
    fn slide_travel(&self) -> f32 {
        if self.bolt { 0.100 } else if self.tube { 0.070 } else if self.pistol { 0.048 } else { 0.068 }
    }
    fn mouth(&self) -> V {
        sub(self.seat, scale(self.up, self.travel))
    }
    /// Where what it held falls from: out of the well, or over the right side past an open bolt.
    fn drops(&self) -> V {
        if self.single { add(self.seat, [0.0, -0.05, 0.04]) } else { self.mouth() }
    }
    /// From where under the weapon a new magazine flies in.
    fn below(&self) -> V {
        sub(self.mouth(), scale(self.up, 0.05))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mag {
    Seated,
    /// Let go of: when, and its pose then.
    Falling(Instant, Q, V),
    Out,
    Hand,
    /// In the well: 0 at the mouth, 1 seated.
    Rail(f32),
}

/// The left hand on the slide: the wrist where it took hold, the slide's place then, now, and
/// the farthest it was drawn.
#[derive(Clone, Copy, Debug)]
struct Pull {
    from: V,
    began: f32,
    now: f32,
    far: f32,
    /// It was at its back, and was heard there.
    back: bool,
}

#[derive(Clone, Copy, Debug)]
struct Reload {
    mag: Mag,
    /// Loaded, but no round in the chamber yet.
    rack: bool,
    on_slide: Option<Pull>,
    /// The weapon's bones were moved: from now on their rest is written too.
    touched: bool,
    was_trigger: bool,
    was_button: bool,
    /// A revolver's: whether the cylinder is out, how far, the rounds put in since, and
    /// whether what falls is all it held.
    out: bool,
    open: f32,
    loaded: i32,
    /// Rounds the hand took from the belt together.
    carry: i32,
    /// A magazine on the rest of its way home by itself: since when, and from where.
    home: Option<(Instant, f32)>,
    /// How far along the well's line the one in the hand was: a fast push jumps over its mouth.
    came: Option<f32>,
    /// Where the palm took the magazine.
    took: Option<V>,
    /// From where the magazine flies to its new place, and since when.
    flies: Option<(Instant, Q, V)>,
    /// Since when its magazine is empty.
    dry: Option<Instant>,
    /// The clip of the step before.
    seen: i32,
    emptied: bool,
    when: Option<Instant>,
    /// For how long the weapon has been turning fast enough to fall shut (s).
    flicked: f32,
    /// The rounds the title still has in it while the pump or the bolt waits for a hand.
    owed: Option<i32>,
}
impl Default for Reload {
    fn default() -> Self {
        Self { mag: Mag::Seated, rack: false, on_slide: None, touched: false, was_trigger: false, was_button: false, out: false, open: 0.0, loaded: 0, carry: 1, home: None, came: None, took: None, flies: None, dry: None, seen: 0, emptied: false, when: None, flicked: 0.0, owed: None }
    }
}

#[derive(Clone, Copy)]
struct Input {
    now: Instant,
    /// The left wrist in the weapon's frame.
    left: Option<(V, Q)>,
    at_belt: bool,
    trigger: f32,
    button: bool,
    clip: i32,
    total: i32,
    max: i32,
    down: V,
    /// How fast the weapon turns (degrees/s), about its own axes.
    turning: V,
    holds: Holds,
    /// A revolver's rounds all together, as with a speedloader.
    whole: bool,
    /// A pump gun is pumped by hand after each shot.
    pumped: bool,
    /// The bolt of a rifle that has one is worked by hand: 1 to reload, 2 after each shot as well.
    bolted: u32,
    /// What the hand brings is drawn to its place, and goes home by itself.
    guided: bool,
    /// An empty weapon lets go of its magazine by itself, and a new one lifted near it flies in.
    eager: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Eject,
    Take,
    Enter,
    Seat,
    Rack,
    Fill,
    /// The spent shell is still in: nothing to fire until the pump is worked.
    Hold,
    /// A bolt went home.
    Shut,
}

/// Where the left hand goes next: an arrow's end and its tip on the weapon, or the pocket with what
/// it takes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cue {
    On([V; 2]),
    Pocket,
}

#[derive(Debug, Default)]
struct Output {
    cue: Option<Cue>,
    events: Vec<Event>,
    /// Turn, place and scale of the magazine.
    mag: Option<(Q, V, f32)>,
    slide: f32,
    /// The left wrist, held to a magazine in the well.
    left: Option<(V, Q)>,
    busy: bool,
    /// Of a revolver: rounds in the cylinder, and whether `mag` moves all of them.
    loaded: i32,
    carry: i32,
    emptied: bool,
}

const UNTURNED: Q = [0.0, 0.0, 0.0, 1.0];

/// The turn whose first axis is `x` and whose second lies toward `y`.
fn frame(x: V, y: V) -> Q {
    let x = unit(x).unwrap_or([1.0, 0.0, 0.0]);
    let z = unit(cross(x, y)).unwrap_or([0.0, 0.0, 1.0]);
    qfrom_columns(x, cross(z, x), z)
}

/// Places in the left hand (+X fingers, +Y thumb, +Z out of the palm): where the thumb and the
/// index finger meet, and the middle of what the closed fingers hold.
#[derive(Clone, Copy, Debug)]
struct Holds {
    pinch: V,
    fist: V,
}
/// Of an ordinary hand, until the player's own is measured.
const USUAL_HOLDS: Holds = Holds { pinch: [0.125, 0.045, 0.045], fist: [0.085, -0.005, 0.030] };

/// How a magazine or a round lies in the left hand: its turn and the place of its seat point.
fn in_hand(m: &Mech, holds: &Holds) -> (Q, V) {
    let (up, base, along) = if m.drum.is_some() || m.tube {
        // Pinched near its rim, the bullet ahead.
        ([1.0, 0.0, 0.0], holds.pinch, -0.010)
    } else if m.single {
        // Pinched across the fingers, for the palm to push it down into the open breech.
        return (qmul(frame([0.0, 0.0, 1.0], [0.0, -1.0, 0.0]), conj(frame([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]))), add(holds.pinch, [0.0, 0.0, 0.010]));
    } else {
        // The fist round its lower end, the rest standing out above the thumb.
        ([0.288, 0.958, 0.0], holds.fist, if m.pistol { 0.085 } else { m.travel * 0.5 + 0.050 })
    };
    let up = unit(up).unwrap_or(up);
    (qmul(frame(up, [0.0, 0.0, -1.0]), conj(frame(m.up, [0.0, 1.0, 0.0]))), add(base, scale(up, along)))
}

/// How far the hand has slid down a pistol's magazine that is `t` in: its fist would otherwise
/// go into the one round the grip.
fn slid(m: &Mech, t: f32) -> f32 {
    if m.pistol { 0.050 * t } else { 0.0 }
}

/// A flick turns a revolver about its barrel, or a gun that tips open up or down, faster than this
/// (degrees/s) for so long (s).
const FLICKS: [f32; 2] = [330.0, 260.0];
const FLICKED: f32 = 0.03;
/// How far in a guided load has to be to go home by itself, and how long that takes.
const HOME: f32 = 0.6;
const HOMEWARD: Duration = Duration::from_millis(70);
/// Lifted by so much (m) near the weapon a new magazine goes in, flying for so long.
const LIFTED: f32 = 0.06;
/// The way of a single round into a bolt rifle: through the port on the right, under the scope.
const PORT: V = [0.0, 0.8, -0.6];
const FLIGHT: Duration = Duration::from_millis(120);
/// How far back a bolt has to go, of all its way.
const BACK: f32 = 0.7;

/// A magazine close to its well turns to it and is drawn to its mouth: its pose, and how much of
/// that is the well's.
fn drawn_in(m: &Mech, q: Q, p: V) -> (Q, V, f32) {
    let mouth = sub(m.seat, scale(m.up, m.travel));
    let d = sub(p, mouth);
    let near = ((0.15 - length(d)) / 0.08).clamp(0.0, 1.0);
    let much = near * ((dot(qrot(q, m.up), m.up) - 0.2) / 0.4).clamp(0.0, 1.0);
    let much = much * much * (3.0 - 2.0 * much);
    let on = add(mouth, scale(m.up, dot(d, m.up).min(0.0)));
    (partly(q, much), add(p, scale(sub(on, p), much)), much)
}

/// A turn, that much of its way to none.
fn partly(q: Q, much: f32) -> Q {
    let to = if q[3] < 0.0 { -much } else { much };
    let k = 1.0 - much;
    qnorm([q[0] * k, q[1] * k, q[2] * k, q[3] * k + to])
}

impl Reload {
    fn step(&mut self, m: &Mech, i: &Input) -> Output {
        if let Some(drum) = &m.drum {
            return self.step_drum(m, drum, i);
        }
        if m.tube {
            return self.step_tube(m, i);
        }
        let mut out = Output::default();
        let squeeze = i.trigger >= if self.was_trigger { 0.25 } else { 0.5 };
        let (pressed, button) = (squeeze && !self.was_trigger, i.button && !self.was_button);
        (self.was_trigger, self.was_button) = (squeeze, i.button);
        let (turn, off) = in_hand(m, &i.holds);
        let carried = i.left.map(|(p, q)| (qnorm(qmul(q, turn)), add(p, qrot(q, off))));
        let palm = i.left.map(|(p, q)| add(p, qrot(q, LEFT_PALM)));
        let bolt = m.bolt && m.slide.is_some() && i.bolted > 0;

        // The case of a shot stays in until the bolt is worked. `loaded`: the rounds behind it.
        if self.loaded > 0 && i.clip > 0 {
            (self.loaded, self.rack) = (0, false);
        } else if bolt && i.bolted > 1 && self.mag == Mag::Seated && !self.rack && i.clip > 0 && i.clip == self.seen - 1 {
            (self.loaded, self.rack) = (i.clip, true);
            out.events.push(Event::Hold);
        } else if i.clip > 0 && self.seen == 0 {
            // Loaded by the title.
            self.rack = false;
        }
        self.seen = i.clip;

        if button {
            if self.rack {
                self.rack = false;
                out.events.extend([Event::Rack, Event::Fill]);
            } else if self.mag == Mag::Seated && i.max > 0 {
                self.mag = Mag::Falling(i.now, UNTURNED, m.drops());
                self.touched = true;
                out.events.push(Event::Eject);
            }
        }
        // For a new one an empty weapon lets the old one go by itself. A bolt does it when it is drawn.
        let more = i.total > i.clip.max(0);
        let dry = self.mag == Mag::Seated && i.clip <= 0 && !self.rack;
        let since = self.dry.filter(|_| dry).unwrap_or(i.now);
        self.dry = dry.then_some(since);
        let spent = i.guided && dry && !(m.single && bolt);
        if i.eager && dry && more && !bolt && i.max > 0 && i.now.saturating_duration_since(since) > Duration::from_millis(300) {
            self.mag = Mag::Falling(i.now, UNTURNED, m.drops());
            self.touched = true;
            out.events.push(Event::Eject);
        }
        match self.mag {
            Mag::Falling(..) | Mag::Out | Mag::Seated if pressed && i.at_belt && i.left.is_some() && i.total > i.clip.max(0) && (spent || self.mag != Mag::Seated) => {
                if spent {
                    self.touched = true;
                    out.events.push(Event::Eject);
                }
                self.mag = Mag::Hand;
                self.took = palm;
                out.events.push(Event::Take);
            }
            Mag::Falling(at, ..) if i.now.saturating_duration_since(at) > Duration::from_millis(700) => self.mag = Mag::Out,
            _ => {}
        }
        if let (Mag::Hand | Mag::Rail(_), Some((q, p))) = (self.mag, carried) {
            let d = sub(p, m.seat);
            let along = dot(d, m.up);
            let aside = length(sub(d, scale(m.up, along)));
            let upright = dot(qrot(q, m.up), m.up);
            let ahead = qrot(q, [1.0, 0.0, 0.0])[0];
            let railed = matches!(self.mag, Mag::Rail(_));
            let fits = match (railed, i.guided) {
                (true, false) => aside < 0.10 && along > -m.travel - 0.07,
                (true, true) => aside < 0.14 && along > -m.travel - 0.02,
                (false, false) => aside < 0.04 && (-m.travel - 0.035..0.02).contains(&along) && upright > 0.77 && ahead > 0.3,
                (false, true) => {
                    let mouth = -m.travel * 0.35;
                    let through = along < 0.06 && self.came.is_some_and(|came| came < mouth);
                    aside < 0.07 && along > -m.travel - 0.005 && (along < mouth || through) && (upright > 0.5 || m.single) && ahead > 0.0
                }
            };
            self.came = Some(along);
            let mut home = None;
            // A round for an open breech is brought over it first: down from the highest place counts.
            if let (true, Some(from), Some(at)) = (m.single, &mut self.took, palm)
                && dot(sub(at, *from), m.up) < 0.0
            {
                *from = at;
            }
            // Lifted near the weapon it flies in from where it is.
            let lifted = i.eager && squeeze && !railed && self.took.zip(palm).is_some_and(|(from, at)| {
                dot(sub(at, from), m.up) >= LIFTED && length(sub(at, m.below())) < 0.15
            });
            if lifted {
                self.flies = Some((i.now, q, p));
                home = Some(1.0);
            } else if !squeeze {
                self.mag = match self.mag {
                    Mag::Rail(t) if i.guided && t > 0.3 => {
                        home = Some(t);
                        Mag::Rail(t)
                    }
                    Mag::Rail(t) => Mag::Falling(i.now, UNTURNED, sub(m.seat, scale(m.up, (1.0 - t) * m.travel))),
                    _ => Mag::Falling(i.now, q, p),
                };
            } else if fits {
                if !railed {
                    out.events.push(Event::Enter);
                }
                let t = (1.0 + along / m.travel).clamp(0.0, 1.0);
                self.mag = Mag::Rail(t);
                home = (t >= if i.guided { HOME } else { 0.92 }).then_some(t);
            } else {
                self.mag = Mag::Hand;
            }
            if let Some(t) = home {
                self.mag = Mag::Seated;
                self.home = (i.guided && !lifted).then_some((i.now, t));
                (self.loaded, self.took) = (0, None);
                out.events.push(Event::Seat);
                if bolt {
                    // It closes behind every new magazine, also with a round still in the chamber.
                    self.rack = true;
                    if i.clip > 0 {
                        out.events.push(Event::Hold);
                    }
                } else if i.clip > 0 || m.slide.is_none() {
                    out.events.push(Event::Fill);
                } else {
                    self.rack = true;
                }
            }
        } else {
            self.came = None;
            if matches!(self.mag, Mag::Hand | Mag::Rail(_)) {
                self.mag = Mag::Out;
            }
        }
        // The slide waits at the back with an empty chamber. The hand can draw it at any time;
        // let go after most of its way it loads.
        let empty = self.rack || i.clip == 0;
        // The bolt over an inner magazine stays open from the hand that drew it to the one that shuts it.
        let open = m.single && (self.mag != Mag::Seated || self.rack && self.loaded == 0);
        let rest = if m.slide.is_some() && (open || !m.bolt && empty) { 1.0 } else { 0.0 };
        // Drawn, the bolt lets the empty magazine go.
        let frees = bolt && self.mag == Mag::Seated && i.clip <= 0 && !self.rack && i.max > 0 && more;
        let needed = self.rack || frees;
        let near_slide = m.slide.zip(palm).is_some_and(|(s, palm)| {
            let gap = off_segment(palm, add(s, [-0.10, 0.0, 0.01]), add(s, [0.05, 0.0, 0.01]));
            // Without need it takes a hand at the slide itself, not one going for the grip.
            if needed { gap < if m.bolt { 0.20 } else if i.eager { 0.15 } else { 0.12 } } else { gap < 0.07 && palm[2] > s[2] - 0.015 }
        });
        let shut = self.mag == Mag::Seated || m.single && self.mag == Mag::Out;
        if let (true, true, Some((p, _)), true) = (pressed, near_slide, i.left, shut) {
            self.on_slide = Some(Pull { from: p, began: rest, now: rest, far: rest, back: false });
            self.touched = true;
        }
        if let Some(pull) = &mut self.on_slide {
            let hand = i.left.filter(|_| squeeze);
            if let Some((p, _)) = hand {
                pull.now = (pull.began + (pull.from[0] - p[0]) / m.slide_travel()).clamp(0.0, 1.0);
                pull.far = pull.far.max(pull.now);
            }
            if pull.far > BACK && !pull.back {
                pull.back = true;
                // One that already waited there makes no sound before it is let go.
                if m.bolt || pull.began < 0.5 {
                    out.events.push(Event::Rack);
                }
                if frees {
                    self.mag = Mag::Falling(i.now, UNTURNED, m.drops());
                    out.events.push(Event::Eject);
                }
            }
            // A bolt can be pushed home, too.
            if hand.is_none() || pull.back && pull.now < 0.25 {
                if m.single && self.mag != Mag::Seated {
                    // Let go of it stays open. Pushed home with nothing in, it has to be drawn again.
                    if hand.is_some() {
                        self.mag = Mag::Seated;
                        out.events.push(Event::Shut);
                    }
                } else if m.bolt {
                    if pull.back {
                        out.events.push(Event::Shut);
                        if self.rack {
                            self.rack = false;
                            out.events.push(Event::Fill);
                        }
                    }
                } else if pull.back {
                    out.events.push(Event::Shut);
                    if std::mem::take(&mut self.rack) {
                        out.events.push(Event::Fill);
                    }
                }
                self.on_slide = None;
            }
        }
        // Loaded just now: the slide goes home without waiting for the count.
        let rest = if self.rack || i.clip == 0 || m.single && self.mag != Mag::Seated { rest } else { 0.0 };
        out.slide = self.on_slide.map_or(rest, |p| p.now);
        if let Some((pull, (_, q))) = self.on_slide.zip(i.left) {
            let back = (pull.now - pull.began) * m.slide_travel();
            out.left = Some((sub(pull.from, [back, 0.0, 0.0]), q));
        }
        let (mut held, hand) = (None, conj(turn));
        let mut on_rail = |t: f32| {
            let p = sub(m.seat, scale(m.up, (1.0 - t) * m.travel));
            held = Some((sub(sub(p, qrot(hand, off)), scale(m.up, slid(m, t))), hand));
            Some((UNTURNED, p, 1.0))
        };
        if !matches!(self.mag, Mag::Seated) {
            self.home = None;
        }
        out.mag = match self.mag {
            Mag::Seated => match self.home.map(|(at, t)| (i.now.saturating_duration_since(at).as_secs_f32() / HOMEWARD.as_secs_f32(), t)) {
                // The hand goes with it.
                Some((k, t)) if k < 1.0 => on_rail(t + (1.0 - t) * k),
                _ => {
                    self.home = None;
                    self.touched.then_some((UNTURNED, m.seat, 1.0))
                }
            },
            Mag::Out => Some((UNTURNED, m.seat, 0.0)),
            Mag::Falling(at, q, p) => {
                let t = i.now.saturating_duration_since(at).as_secs_f32();
                Some((qmul(turn_about([0.0, 1.0, 0.0], t * 200.0), q), add(p, scale(i.down, 4.905 * t * t)), 1.0))
            }
            Mag::Hand => carried.map(|(q, p)| {
                let (q, p, drawn) = if i.guided { drawn_in(m, q, p) } else { (q, p, 0.0) };
                if drawn > 0.0 {
                    let hand = qnorm(qmul(q, conj(turn)));
                    held = Some((sub(p, qrot(hand, off)), hand));
                }
                (q, p, 1.0)
            }),
            Mag::Rail(t) => on_rail(t),
        };
        if let (Some((at, q, p)), Some(mag)) = (self.flies, &mut out.mag) {
            let k = i.now.saturating_duration_since(at).as_secs_f32() / FLIGHT.as_secs_f32();
            if k < 1.0 {
                let k = k * k * (3.0 - 2.0 * k);
                (mag.0, mag.1) = (qblend(q, mag.0, k), add(p, scale(sub(mag.1, p), k)));
            } else {
                self.flies = None;
            }
        }
        // To the slide, and up into the well beside the magazine.
        let pulls = m.slide.filter(|_| (self.rack || frees) && self.mag == Mag::Seated && self.on_slide.is_none());
        out.cue = if let Some(s) = pulls {
            let from = add(s, [0.0, if m.bolt { -0.03 } else { 0.0 }, 0.05]);
            let to = sub(from, [0.09, 0.0, 0.0]);
            // An open one is pushed home.
            Some(Cue::On(if open { [to, from] } else { [from, to] }))
        } else if self.mag == Mag::Hand {
            let from = add(sub(m.below(), scale(m.up, 0.05)), if m.single { [0.0, 0.0, 0.035] } else { [0.0, 0.045, 0.0] });
            Some(Cue::On([from, add(from, scale(m.up, 0.09))]))
        } else {
            (more && (spent || matches!(self.mag, Mag::Out | Mag::Falling(..)))).then_some(Cue::Pocket)
        };
        out.left = held.or(out.left);
        out.busy = matches!(self.mag, Mag::Hand | Mag::Rail(_)) || self.on_slide.is_some() || self.home.is_some();
        out
    }

    /// A revolver: open and empty the cylinder, put rounds in one at a time, close it with as
    /// many as there are.
    fn step_drum(&mut self, m: &Mech, drum: &Drum, i: &Input) -> Output {
        let mut out = Output::default();
        let squeeze = i.trigger >= if self.was_trigger { 0.25 } else { 0.5 };
        let (pressed, button) = (squeeze && !self.was_trigger, i.button && !self.was_button);
        (self.was_trigger, self.was_button) = (squeeze, i.button);
        let dt = self.when.map_or(0.0, |t| i.now.saturating_duration_since(t).as_secs_f32());
        self.when = Some(i.now);
        self.open = (self.open + if self.out { dt } else { -dt } / 0.15).clamp(0.0, 1.0);
        // The height of the hand seen from the hinge, in turns of the barrels' whole way.
        let lift = i.left.map(|(p, q)| {
            let d = sub(add(p, qrot(q, LEFT_PALM)), drum.hinge);
            1.25 * d[2].atan2(d[0].max(0.02)).to_degrees() / drum.way.1
        });
        if let (true, Some(pull), Some(lift)) = (m.tips(), &mut self.on_slide, lift) {
            // The barrels go with the hand that lifts them.
            pull.now = (pull.began - (lift - pull.from[0])).clamp(0.0, 1.0);
            self.open = pull.now;
        }
        let (turn, mut off) = in_hand(m, &i.holds);
        let swung = drum.turn(self.open);
        let up = qrot(swung, m.up);

        let mut close = button && self.out;
        if button && !self.out && i.max > 0 {
            self.out = true;
            self.touched = true;
            self.loaded = 0;
            self.emptied = true;
            let back = sub(drum.swung(m.seat, 1.0), scale(qrot(drum.turn(1.0), m.up), m.travel));
            self.mag = Mag::Falling(i.now, drum.turn(1.0), back);
            out.events.push(Event::Eject);
        }
        // A flick of the right hand throws it shut: a cylinder aside, barrels up or down.
        let fast = if m.tips() { i.turning[1].abs() > FLICKS[1] } else { i.turning[0].abs() > FLICKS[0] };
        self.flicked = if fast && self.out && self.open >= 1.0 && self.loaded > 0 && !matches!(self.mag, Mag::Hand | Mag::Rail(_)) { self.flicked + dt } else { 0.0 };
        close |= self.flicked > FLICKED;
        // With nothing in the hand, the hand at the cylinder closes it when it lets go.
        let at_drum = i.left.is_some_and(|(p, q)| {
            let palm = add(p, qrot(q, LEFT_PALM));
            let at = |ahead: f32| drum.swung(add(m.seat, [ahead, 0.0, 0.0]), self.open);
            if m.tips() { off_segment(palm, at(-0.05), at(0.35)) < 0.17 } else { length(sub(palm, at(0.0))) < 0.10 }
        });
        let room = drum.count.min(i.max.max(0) as usize) as i32;
        let takes = pressed && self.out && i.at_belt && i.left.is_some() && self.loaded < room && i.total > self.loaded
            && (m.tips() || self.loaded == 0 || !at_drum);
        if pressed && self.out && at_drum && !takes && (self.loaded > 0 || m.tips()) && !matches!(self.mag, Mag::Hand | Mag::Rail(_)) {
            self.on_slide = Some(Pull { from: [lift.unwrap_or(0.0), 0.0, 0.0], began: self.open, now: self.open, far: 1.0, back: false });
        } else if !squeeze {
            // A cylinder closes when it is let go; barrels when they were lifted most of the way.
            close |= self.on_slide.take().is_some_and(|p| self.out && (!m.tips() || p.now < 0.65));
        } else if m.tips() && self.on_slide.is_some_and(|p| p.now < 0.25) {
            close |= self.out;
        }
        if let Mag::Falling(at, ..) = self.mag {
            if i.now.saturating_duration_since(at) > Duration::from_millis(700) {
                self.mag = Mag::Out;
                self.emptied = false;
            }
        }
        if takes {
            self.mag = Mag::Hand;
            self.carry = if i.whole { room.min(i.total) - self.loaded } else { 1 };
            self.emptied = false;
            out.events.push(Event::Take);
        }
        let together = self.carry > 1;
        if together {
            // Held at their rims, all ahead of the fingertips.
            off = add(off, scale(qrot(turn, m.up), 0.016));
        }
        let chamber = drum.swung(drum.goal(self.loaded, self.carry), self.open);
        let along_rail = |t: f32| sub(chamber, scale(up, (1.0 - t) * m.travel));
        let carried = i.left.map(|(p, q)| (qnorm(qmul(q, turn)), add(p, qrot(q, off))));
        if let (Mag::Hand | Mag::Rail(_), Some((q, p))) = (self.mag, carried) {
            let d = sub(p, chamber);
            let along = dot(d, up);
            let aside = length(sub(d, scale(up, along)));
            let railed = matches!(self.mag, Mag::Rail(_));
            let fits = if railed {
                aside < 0.08 && along > -m.travel - 0.05
            } else {
                aside < match (together, i.guided) { (_, true) => 0.065, (true, _) => 0.045, _ => 0.035 } && (-m.travel - 0.03..0.02).contains(&along) && dot(qrot(q, m.up), up) > 0.70
            };
            if !squeeze || close {
                self.mag = match self.mag {
                    Mag::Rail(t) => Mag::Falling(i.now, swung, along_rail(t)),
                    _ => Mag::Falling(i.now, q, p),
                };
            } else if fits {
                if !railed {
                    out.events.push(Event::Enter);
                }
                let t = (1.0 + along / m.travel).clamp(0.0, 1.0);
                self.mag = Mag::Rail(t);
                if t >= if i.guided { HOME } else { 0.92 } {
                    self.loaded += self.carry;
                    self.mag = Mag::Out;
                    out.events.push(Event::Seat);
                }
            } else {
                self.mag = Mag::Hand;
            }
        } else if matches!(self.mag, Mag::Hand | Mag::Rail(_)) {
            self.mag = Mag::Out;
        }
        if close {
            self.out = false;
            self.on_slide = None;
            out.events.extend([Event::Rack, Event::Fill]);
        }
        out.mag = match self.mag {
            Mag::Seated | Mag::Out => None,
            Mag::Falling(at, q, p) => {
                let t = i.now.saturating_duration_since(at).as_secs_f32();
                Some((qmul(turn_about([0.0, 1.0, 0.0], t * 200.0), q), add(p, scale(i.down, 4.905 * t * t)), 1.0))
            }
            Mag::Hand => carried.map(|(q, p)| (q, p, 1.0)),
            Mag::Rail(t) => {
                let hand = qmul(swung, conj(turn));
                out.left = Some((sub(along_rail(t), qrot(hand, off)), hand));
                Some((swung, along_rail(t), 1.0))
            }
        };
        out.cue = match self.mag {
            Mag::Hand => Some(Cue::On([0.13, 0.04].map(|back| sub(chamber, scale(up, m.travel + back))))),
            _ if self.out && self.loaded < room && i.total > self.loaded => Some(Cue::Pocket),
            _ => None,
        };
        out.slide = self.open;
        out.loaded = if self.touched { self.loaded } else { -1 };
        out.carry = self.carry;
        out.emptied = self.emptied;
        out.busy = matches!(self.mag, Mag::Hand | Mag::Rail(_)) || self.on_slide.is_some();
        out
    }

    /// A tube under the barrel: shells go in one at a time whenever there is room. From empty
    /// the pump has to be worked before the first shot.
    fn step_tube(&mut self, m: &Mech, i: &Input) -> Output {
        let mut out = Output::default();
        let squeeze = i.trigger >= if self.was_trigger { 0.25 } else { 0.5 };
        let (pressed, button) = (squeeze && !self.was_trigger, i.button && !self.was_button);
        (self.was_trigger, self.was_button) = (squeeze, i.button);
        self.rack &= i.clip == 0;
        if !self.rack {
            self.loaded = i.clip;
            if m.pump && i.pumped && i.clip > 0 && i.clip == self.seen - 1 {
                self.rack = true;
                out.events.push(Event::Hold);
            }
        }
        self.seen = i.clip;
        let worked = button && self.rack;
        let free = !matches!(self.mag, Mag::Hand | Mag::Rail(_));
        // The hand's way from the grip, whichever way the weapon points: with both hands on it
        // the left one steers.
        let near = m.slide.zip(i.left).filter(|_| squeeze && self.rack && free).is_some_and(|(s, (p, q))| {
            let palm = add(p, qrot(q, LEFT_PALM));
            off_segment(palm, add(s, [-0.09, 0.0, 0.0]), add(s, [0.09, 0.0, 0.0])) < 0.12
                || (!pressed && (length(palm) - length(s)).abs() < 0.14)
        });
        let reach = i.left.map(|(p, _)| length(p));
        if let (true, None, Some(reach)) = (near, self.on_slide, reach) {
            self.on_slide = Some(Pull { from: [reach, 0.0, 0.0], began: 0.0, now: 0.0, far: 0.0, back: false });
            self.touched = true;
        }
        if let Some(pull) = &mut self.on_slide {
            if let (true, Some(reach)) = (squeeze, reach) {
                if pull.far < 0.3 {
                    pull.from[0] = pull.from[0].max(reach);
                }
                pull.now = ((pull.from[0] - reach) / m.slide_travel()).clamp(0.0, 1.0);
                pull.far = pull.far.max(pull.now);
            }
            if pull.far > 0.7 && !std::mem::replace(&mut pull.back, true) {
                out.events.push(Event::Rack);
            }
            let done = pull.far > 0.7 && (pull.now < 0.3 || !squeeze);
            if done || !squeeze || reach.is_none() {
                self.on_slide = None;
            }
            if done && std::mem::take(&mut self.rack) {
                out.events.extend([Event::Shut, Event::Fill]);
            }
        }
        if worked && std::mem::take(&mut self.rack) {
            out.events.extend([Event::Rack, Event::Fill]);
        }
        if matches!(self.mag, Mag::Falling(at, ..) if i.now.saturating_duration_since(at) > Duration::from_millis(700)) {
            self.mag = Mag::Out;
        }
        if pressed && self.on_slide.is_none() && i.at_belt && i.left.is_some() && self.loaded < i.max && i.total > self.loaded {
            self.mag = Mag::Hand;
            self.touched = true;
            out.events.push(Event::Take);
        }
        let (turn, off) = in_hand(m, &i.holds);
        let along_rail = |t: f32| sub(m.seat, scale(m.up, (1.0 - t) * m.travel));
        let carried = i.left.map(|(p, q)| (qnorm(qmul(q, turn)), add(p, qrot(q, off))));
        if let (Mag::Hand | Mag::Rail(_), Some((q, p))) = (self.mag, carried) {
            let d = sub(p, m.seat);
            let along = dot(d, m.up);
            let aside = length(sub(d, scale(m.up, along)));
            let railed = matches!(self.mag, Mag::Rail(_));
            let fits = if railed {
                aside < 0.09 && along > -m.travel - 0.05
            } else {
                aside < if i.guided { 0.075 } else { 0.05 } && (-m.travel - 0.03..0.03).contains(&along) && dot(qrot(q, m.up), m.up) > 0.4
            };
            if !squeeze {
                self.mag = match self.mag {
                    Mag::Rail(t) => Mag::Falling(i.now, UNTURNED, along_rail(t)),
                    _ => Mag::Falling(i.now, q, p),
                };
            } else if fits {
                if !railed {
                    out.events.push(Event::Enter);
                }
                let t = (1.0 + along / m.travel).clamp(0.0, 1.0);
                self.mag = Mag::Rail(t);
                if t >= if i.guided { HOME } else { 0.90 } {
                    self.rack |= i.clip == 0;
                    self.loaded += 1;
                    self.mag = Mag::Out;
                    out.events.push(Event::Seat);
                    if !self.rack {
                        out.events.push(Event::Fill);
                    }
                }
            } else {
                self.mag = Mag::Hand;
            }
        } else if matches!(self.mag, Mag::Hand | Mag::Rail(_)) {
            self.mag = Mag::Out;
        }
        // The one shell that is shown is the title's own, back at its place while none is held.
        out.carry = 1;
        out.mag = match self.mag {
            Mag::Seated | Mag::Out => {
                out.carry = 0;
                self.touched.then_some((UNTURNED, m.seat, 1.0))
            }
            Mag::Falling(at, q, p) => {
                let t = i.now.saturating_duration_since(at).as_secs_f32();
                Some((qmul(turn_about([0.0, 1.0, 0.0], t * 200.0), q), add(p, scale(i.down, 4.905 * t * t)), 1.0))
            }
            Mag::Hand => carried.map(|(q, p)| (q, p, 1.0)),
            Mag::Rail(t) => {
                let hand = conj(turn);
                out.left = Some((sub(along_rail(t), qrot(hand, off)), hand));
                Some((UNTURNED, along_rail(t), 1.0))
            }
        };
        // Below the next shell, or over the pump.
        out.cue = if self.mag == Mag::Hand {
            Some(Cue::On([0.13, 0.04].map(|back| add(sub(m.seat, scale(m.up, m.travel + back)), [0.0, 0.0, -0.03]))))
        } else if let Some(s) = m.slide.filter(|_| self.rack && self.on_slide.is_none()) {
            Some(Cue::On([0.045, -0.045].map(|x| add(s, [x, 0.0, 0.08]))))
        } else {
            (i.clip <= 0 && self.loaded <= 0 && i.total > 0).then_some(Cue::Pocket)
        };
        out.slide = self.on_slide.map_or(0.0, |p| p.now);
        // On the pump the left hand still holds and steers the weapon.
        out.busy = matches!(self.mag, Mag::Hand | Mag::Rail(_));
        out
    }
}

// ---- The title ----

const GET_WEAPON: usize = 0x0523_F870;
const SET_CLIP: usize = 0x00DF_A360;
const PLAY_SOUND: usize = 0x004A_75B0;
const GET_WEAPON_SLOTS: usize = 0x050E_1520;
const OBJECT_POOL: usize = 0x0ABB_E2E8;

fn heap(p: usize) -> bool {
    p >= 0x1_0000_0000 && p >> 47 == 0 && p % 8 == 0
}

/// The title's name hash of the weapon object in hand, from the player's weapon slots.
fn weapon_hash(player: usize, entity: usize) -> Option<u32> {
    let base = BASE.load(Acquire);
    let handle = read::<u32>(player + 0x9c)?;
    if base == 0 || handle & 0x003E_0000 != 0x0006_0000 {
        return None;
    }
    // SAFETY: the title's own table lookup by handle, at its address in the one supported
    // build (`BASE` is set for that build only).
    let slots = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + GET_WEAPON_SLOTS) }(handle);
    let pool = read::<usize>(base + OBJECT_POOL).filter(|&p| heap(p))?;
    let (storage, size) = (read::<usize>(pool)?, read::<u32>(pool + 8)? as usize);
    if !heap(slots) || size < 0x80 {
        return None;
    }
    (0..32).find_map(|s| {
        let item = read::<usize>(slots + 136 + s * 40).filter(|&p| heap(p))?;
        let object = (read::<u32>(item + 24)? & 0x1_FFFF) as usize;
        let hash = read::<u32>(item + 40)?;
        (object != 0x1_FFFF && storage + object * size == entity && hash != 0).then_some(hash)
    })
}

/// Whether an object is one of the player's weapons, not a part of one. Asked once per object.
pub(super) fn is_weapon(player: usize, entity: usize, handle: u32) -> bool {
    hash_in_slots(player, entity, handle).is_some()
}

/// Which of the player's weapons an object is. As above.
pub(super) fn hash_in_slots(player: usize, entity: usize, handle: u32) -> Option<u32> {
    static KNOWN: Mutex<Vec<(usize, u32, Option<u32>, Instant)>> = Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    // A "no" is asked again: a weapon can be drawn before its slot is filled in.
    if let Some(k) = known.iter().find(|k| k.0 == entity && k.1 == handle && (k.2.is_some() || k.3.elapsed() < Duration::from_millis(250))) {
        return k.2;
    }
    let is = weapon_hash(player, entity);
    known.retain(|k| k.0 != entity);
    known.push((entity, handle, is, Instant::now()));
    if known.len() > 24 {
        known.remove(0);
    }
    is
}

/// A weapon's ammunition: the weapon, its slot, rounds in it, rounds in all, and its capacity.
#[derive(Clone, Copy, Debug)]
struct Ammo {
    weapon: usize,
    slot: u32,
    clip: i32,
    total: i32,
    max: i32,
}

fn ammo(handle: u32) -> Option<Ammo> {
    let base = BASE.load(Acquire);
    if base == 0 || handle == 0 {
        return None;
    }
    // SAFETY: as in `weapon_hash`.
    let weapon = unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + GET_WEAPON) }(handle);
    if !heap(weapon) || read::<u8>(weapon + 4555)? & 2 == 0 {
        return None;
    }
    let slot = read::<u32>(weapon + 824)?;
    let slots = read::<usize>(weapon + 808).filter(|&p| heap(p))?;
    if slot >= u32::from(read::<u16>(weapon + 816)?).min(32) {
        return None;
    }
    let [clip, total] = read::<[i32; 2]>(slots + slot as usize * 20 + 12)?;
    Some(Ammo { weapon, slot, clip: clip.max(0), total: total.max(0), max: read::<i32>(weapon + 4512)?.clamp(1, 200) })
}

/// The gun in the right hand: its hash, all its rounds, and how many it takes at once.
pub(super) fn rounds() -> Option<(u32, i32, i32)> {
    let held = (*super::HOLD.lock().unwrap_or_else(|e| e.into_inner())).filter(|c| c.drawn.elapsed() < Duration::from_secs(1))?;
    let a = ammo(held.handle)?;
    Some((hash_of(held.handle)?, a.total, a.max))
}

fn set_clip(a: &Ammo, rounds: i32) {
    let base = BASE.load(Acquire);
    let rounds = rounds.min(a.total).clamp(0, a.max) as u32;
    // SAFETY: the title's own setter on the weapon it just returned, on its game thread.
    let set = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u32, u32)>(base + SET_CLIP) };
    set(a.weapon, rounds, a.slot);
    // Loaded by hand: the weapon leaves its "empty" state.
    if rounds > 0 && region(a.weapon + 0x1058, 0x180, true) {
        // SAFETY: committed, writable bytes of that weapon.
        unsafe {
            ((a.weapon + 0x1058) as *mut u8).write(0);
            ((a.weapon + 0x11C9) as *mut u8).write(0);
        }
    }
    vr::log_msg(&format!("vr: reload clip {} -> {rounds} of {} (total {})", a.clip, a.max, a.total));
}

/// What a weapon's reload sounds like, by how it is loaded.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Works {
    Slide,
    Bolt,
    /// A tube under a pump.
    Pump,
    Cylinder,
    /// The barrels tip open.
    Breaks,
}
impl Mech {
    fn works(&self) -> Works {
        if self.tips() {
            Works::Breaks
        } else if self.drum.is_some() {
            Works::Cylinder
        } else if self.tube {
            Works::Pump
        } else if self.bolt {
            Works::Bolt
        } else {
            Works::Slide
        }
    }
}

/// The sounds of one of `events`, which came together: the title's own names, as it plays them in
/// its reload of such a weapon. Every weapon has its own for each.
fn sounds(event: Event, events: &[Event], works: Works) -> &'static [u32] {
    // By the button, from where it waited.
    let released = event == Event::Rack && events.contains(&Event::Fill);
    match (works, event) {
        (_, Event::Fill | Event::Hold) => &[],
        (Works::Cylinder, Event::Eject) => &[0x001B_447E, 0x001B_456E],
        (Works::Cylinder, Event::Seat) => &[0x001B_44F6],
        (Works::Cylinder, Event::Rack) => &[0x001B_4436],
        (Works::Breaks, Event::Eject) => &[0x001B_44AE, 0x001B_4556],
        (Works::Breaks, Event::Seat) => &[0x001B_44DE],
        (Works::Breaks, Event::Rack) => &[0x001B_44C6],
        (Works::Pump, Event::Seat) => &[0x001B_44DE],
        (Works::Pump, Event::Rack) if !released => &[0x001B_447E, 0x001B_453E],
        (Works::Cylinder | Works::Breaks | Works::Pump, Event::Take) => &[0x001B_44F6],
        (Works::Cylinder | Works::Breaks | Works::Pump, Event::Enter) => &[],
        (Works::Bolt, Event::Rack) if !released => &[0x001B_4496, 0x001B_453E],
        (Works::Bolt, Event::Rack | Event::Shut) => &[0x001B_44AE, 0x001B_447E],
        (Works::Slide, Event::Rack) if !released => &[0x001B_447E],
        (_, Event::Rack | Event::Shut) => &[0x001B_4496],
        (_, Event::Eject) => &[0x001B_4466],
        (_, Event::Take) => &[0x001B_4406],
        (_, Event::Enter) => &[0x001B_441E],
        (_, Event::Seat) => &[0x001B_4436],
    }
}

/// The title works a pump or a bolt by itself after each shot, and is heard doing it.
const CYCLES: [u32; 7] = [0x001B_4406, 0x001B_447E, 0x001B_4496, 0x001B_453E, 0x001B_44AE, 0x001B_456E, 0x001B_44C6];
/// The weapon on which the hand does that instead, and until when that is known (ms).
static WORKED: (AtomicUsize, AtomicU64) = (AtomicUsize::new(0), AtomicU64::new(0));
static SOUND: AtomicUsize = AtomicUsize::new(0);
const SOUND_PROLOGUE: [u8; 7] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53];
thread_local! {
    /// This project plays one of them.
    static OURS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the title is to be silent about it.
fn twice(on: usize, sound: u64, worked: (usize, u64), now: u64) -> bool {
    on != 0 && on == worked.0 && now < worked.1 && CYCLES.contains(&(sound as u32))
}
unsafe extern "system" fn sound_hook(on: usize, sound: u64, c: usize, d: usize) -> u64 {
    if !OURS.get() && twice(on, sound, (WORKED.0.load(Acquire), WORKED.1.load(Acquire)), super::now_ms()) {
        #[cfg(feature = "lab")]
        vr::log_msg(&format!("vr: gunplay: not twice: {:x}", sound as u32));
        return 0;
    }
    let original = SOUND.load(Acquire);
    // SAFETY: the title's own function with the arguments it was called with.
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize, u64, usize, usize) -> u64>(original)(on, sound, c, d) }
}

/// Listens to the title's sounds, for the pump and the bolt.
///
/// # Safety
/// `base` must be the mapped title image base before any title threads start.
pub unsafe fn install(base: usize) {
    // SAFETY: by contract; the first bytes are compared.
    let done = unsafe { larp_loader::detour(base + PLAY_SOUND, &SOUND_PROLOGUE, &[], sound_hook as *const () as usize, &SOUND) };
    vr::log_msg(&format!("vr: gunplay: sounds heard={:?}", done.map_err(|e| e.to_string())));
}

fn play(a: &Ammo, name: u32) {
    // Of the weapon's own.
    let sound = 0xFFFF_FFFF_0000_0000 | u64::from(name);
    let base = BASE.load(Acquire);
    // SAFETY: the title's own call on the weapon's sound entity; it fills missing parameters.
    let start = unsafe { std::mem::transmute::<usize, extern "system" fn(usize, u64, usize, usize) -> u64>(base + PLAY_SOUND) };
    OURS.set(true);
    let _voice = start(a.weapon + 848, sound, 0, 0);
    OURS.set(false);
    #[cfg(feature = "lab")]
    vr::log_msg(&format!("vr: lab: sound {name:06x} voice={_voice:x}"));
}

/// A bone the reload moves: its entry in the skeleton's buffer, its parent's, its rest pose.
#[derive(Clone, Copy)]
struct Moved {
    entry: usize,
    parent: Option<usize>,
    rest: Bone,
}

struct Parts {
    skeleton: usize,
    active: usize,
    mag: Vec<Moved>,
    mag_at: V,
    slide: Vec<Moved>,
    /// What a bolt turns about.
    slide_at: V,
    /// A revolver's rounds, by chamber.
    rounds: Vec<Vec<Moved>>,
}

/// The weapon in hand, as far as the reload needs it.
struct Gun {
    entity: usize,
    handle: u32,
    model: u32,
    hash: Option<u32>,
    /// It has a barrel, as the title sees it: also what is not in this project's list.
    shoots: bool,
    mech: Option<Mech>,
    parts: Option<Parts>,
    /// The muzzle on the weapon.
    muzzle: Option<V>,
    /// The middle of its trigger guard.
    finger: Option<V>,
    /// The rear lens of its scope.
    rear: Option<V>,
}
static GUN: Mutex<Option<Gun>> = Mutex::new(None);
/// What the weapon's bones should show: magazine, slide, and until when the slide is written.
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
#[derive(Clone, Copy)]
struct Shown {
    skeleton: usize,
    mag: Option<(Q, V, f32)>,
    slide: f32,
    until: Instant,
    /// Of a revolver, as in [`Output`]; below 0 its rounds are the title's.
    loaded: i32,
    carry: i32,
    emptied: bool,
}

struct Named {
    part: usize,
    name: String,
}

/// All bones in the order of the skeleton's own tables.
fn named_bones(skeleton: usize, parts: usize) -> Option<Vec<Named>> {
    let mut all = Vec::new();
    for part in 0..parts {
        let data = read::<usize>(skeleton + 24 + 8 * part).filter(|&d| heap(d))?;
        let count = read::<u16>(data + 0x6c)? as usize;
        let bones = read::<usize>(data + 0x28)?;
        if count > 512 {
            return None;
        }
        for bone in 0..count {
            let name = read::<usize>(bones + bone * 0x50 + 0x30).and_then(read_name).unwrap_or_default();
            all.push(Named { part, name: name.to_ascii_lowercase() });
        }
    }
    Some(all)
}

fn find_parts(skeleton: usize, parts: usize, mech: &Mech) -> Option<Parts> {
    let names = named_bones(skeleton, parts)?;
    let buffer = read::<usize>(skeleton)?;
    let [_, total, active] = read::<[u32; 3]>(skeleton + 0x1d0)?.map(|v| v as usize);
    let first = buffer + 0x30 + active * 48;
    let table = first + active * 48;
    if !region(first, active * 48, true) || !region(table, total * 4, false) {
        return None;
    }
    let map = |i: usize| read::<i16>(table + 2 * i).and_then(|v| usize::try_from(v).ok()).filter(|&v| v < active);
    let parents: Vec<Option<usize>> =
        (0..total).map(|i| read::<i16>(table + 2 * total + 2 * i).and_then(|v| usize::try_from(v).ok())).collect();
    let tree = |socket: &str, part: &str, loose: &[&str]| -> (Vec<Moved>, Option<V>) {
        let parts: Vec<usize> = names.iter().filter(|n| n.name == part && !part.is_empty()).map(|n| n.part).collect();
        let own = |i: usize| names.get(i).is_some_and(|n| (n.name == socket && !socket.is_empty()) || parts.contains(&n.part) || loose.contains(&n.name.as_str()));
        let belongs = |mut i: usize| {
            (0..32).any(|_| {
                if own(i) {
                    return true;
                }
                match parents.get(i).copied().flatten().filter(|&p| p != i) {
                    Some(p) => i = p,
                    None => return false,
                }
                false
            })
        };
        let mut bones = Vec::new();
        let mut root = None;
        for i in (0..total.min(names.len())).filter(|&i| belongs(i)) {
            let Some(entry) = map(i) else { continue };
            let Some(bone) = read::<Bone>(first + entry * 48).filter(|b| b.iter().all(|v| v.is_finite())) else { continue };
            if root.is_none() || names[i].name == socket {
                root = Some(position(bone));
            }
            let parent = parents[i].filter(|&p| p != i).and_then(map);
            bones.push(Moved { entry, parent, rest: bone });
        }
        (bones, root)
    };
    if let Some(drum) = mech.drum {
        let rounds: Vec<Vec<Moved>> = (1..=drum.count)
            .map(|n| tree("", "", &[&format!("wpn_loc_ammo_{n:02}"), &format!("wpn_anim_ammo_{n:02}")]).0)
            .collect();
        // The barrels with all that is on them.
        let on_barrels: Vec<&str> = names.iter().map(|n| n.name.as_str()).filter(|n| TIPPING.iter().any(|w| n.contains(w))).collect();
        let (mut slide, _) = if mech.tips() { tree("wap_barrel", "aap_barrel", &on_barrels) } else { tree("", "", &["wpn_loc_crane", "wpn_anim_crane", "wpn_loc_cylinder", "wpn_anim_cylinder", "wpn_loc_ejector", "wpn_anim_ejector"]) };
        slide.retain(|b| !rounds.iter().flatten().any(|m| m.entry == b.entry));
        vr::log_msg(&format!(
            "vr: reload bones total={total} active={active} rounds={:?} cylinder={} all=[{}]",
            rounds.iter().map(Vec::len).collect::<Vec<_>>(), slide.len(),
            if mech.tips() { names.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(" ") } else { String::new() },
        ));
        return Some(Parts { skeleton, active, mag: Vec::new(), mag_at: mech.seat, slide, slide_at: [0.0; 3], rounds });
    }
    if mech.tube {
        let named = |words: &[&str]| names.iter().map(|n| n.name.as_str()).filter(|n| words.iter().any(|w| n.contains(w))).collect::<Vec<_>>();
        // One loose shell, and the pump.
        let shell = ["wpn_loc_ammo_01", "wpn_anim_ammo_01", "wpn_loc_ammo"].into_iter().find(|w| names.iter().any(|n| n.name == *w));
        let (mag, mag_at) = shell.map_or((Vec::new(), None), |n| tree("", "", &[n]));
        let (slide, _) = tree("wap_slide", "aap_slide", &named(&PUMP));
        vr::log_msg(&format!(
            "vr: reload bones total={total} active={active} shell={shell:?}:{} at={mag_at:.3?} pump={} all=[{}]",
            mag.len(), slide.len(), names.iter().map(|n| n.name.as_str()).collect::<Vec<_>>().join(" "),
        ));
        return Some(Parts { skeleton, active, mag, mag_at: mag_at.unwrap_or(mech.seat), slide, slide_at: [0.0; 3], rounds: Vec::new() });
    }
    // Of an inner magazine the round in the chamber is moved, with all that hangs on it.
    let (mag, mag_at) = if mech.single { tree("", "", &["wpn_loc_ammo_01"]) } else { tree("wap_mag", "aap_mag", &[]) };
    let (mut slide, mut slide_at) = tree("wap_slide", "aap_slide", &[]);
    if slide.is_empty() {
        (slide, slide_at) = tree("wap_bolt", "aap_bolt", &["wpn_anim_bolt"]);
    }
    vr::log_msg(&format!("vr: reload bones total={total} active={active} magazine={} at={mag_at:.3?} slide={}", mag.len(), slide.len()));
    Some(Parts { skeleton, active, mag, mag_at: mag_at?, slide, slide_at: slide_at.unwrap_or_default(), rounds: Vec::new() })
}

/// Some bones of something the title draws, by their names, where it has them now.
#[derive(Clone)]
pub(super) struct Bones {
    pub(super) skeleton: usize,
    active: usize,
    entries: Vec<usize>,
    /// What the first one hangs on.
    parent: Option<usize>,
}
impl Bones {
    pub(super) fn of(entity: usize, which: &[&str]) -> Option<Self> {
        let (_, skeleton, parts) = title_skeleton(entity).or_else(|| find_skeleton(entity))?;
        let names = named_bones(skeleton, parts)?;
        let [_, total, active] = read::<[u32; 3]>(skeleton + 0x1d0)?.map(|v| v as usize);
        let table = read::<usize>(skeleton)? + 0x30 + 2 * active * 48;
        let entry = |name: &&str| {
            let i = names.iter().position(|n| n.name == **name).filter(|&i| i < total)?;
            read::<i16>(table + 2 * i).and_then(|v| usize::try_from(v).ok()).filter(|&v| v < active)
        };
        let entries = which.iter().map(entry).collect::<Option<Vec<_>>>();
        vr::log_msg(&format!("vr: bones {which:?} of {total}: {entries:?}"));
        let first = which.first().and_then(|name| names.iter().position(|n| n.name == **name)).filter(|&i| i < total)?;
        let parent = read::<i16>(table + 2 * total + 2 * first).and_then(|v| usize::try_from(v).ok()).filter(|&p| p < total && p != first);
        let parent = parent.and_then(|p| read::<i16>(table + 2 * p)).and_then(|v| usize::try_from(v).ok()).filter(|&v| v < active);
        Some(Self { skeleton, active, entries: entries?, parent })
    }
    /// Which of its poses they are.
    pub(super) fn entries(&self) -> Vec<usize> {
        self.entries.clone()
    }
    /// Of all bones of the thing, the one that is farthest along that axis.
    pub(super) fn farthest(&self, axis: usize) -> Option<V> {
        let first = read::<usize>(self.skeleton)? + 0x30 + self.active * 48;
        (0..self.active).filter_map(|i| read::<Bone>(first + i * 48)).filter(|b| valid(*b)).map(position).max_by(|a, b| a[axis].total_cmp(&b[axis]))
    }
    /// Turns them about `middle`, in the thing's own axes. The others hang on the first one.
    pub(super) fn turn(&self, turn: Q, middle: V) {
        let Some(buffer) = read::<usize>(self.skeleton).filter(|_| read::<u32>(self.skeleton + 0x1d8) == Some(self.active as u32)) else { return };
        if !region(buffer, 0x30 + self.active * 96, true) {
            return;
        }
        let first = buffer + 0x30 + self.active * 48;
        for (i, &entry) in self.entries.iter().enumerate() {
            let at = (first + entry * 48) as *mut Bone;
            // SAFETY: a bone of a live skeleton, inside its checked buffer, and the same one's own pose
            // from which the title makes the former again.
            unsafe {
                let mut bone = at.read_unaligned();
                if !valid(bone) {
                    return;
                }
                let place = add(middle, qrot(turn, sub(position(bone), middle)));
                let q = qnorm(qmul(turn, orientation(bone)));
                bone[..4].copy_from_slice(&q);
                bone[4..7].copy_from_slice(&place);
                at.write_unaligned(bone);
                if let Some(parent) = self.parent.filter(|_| i == 0) {
                    let over = ((first + parent * 48) as *const Bone).read_unaligned();
                    if valid(over) {
                        let back = conj(qnorm(orientation(over)));
                        let to = (buffer + entry * 48) as *mut Bone;
                        let mut own = to.read_unaligned();
                        own[..4].copy_from_slice(&qnorm(qmul(back, q)));
                        own[4..7].copy_from_slice(&qrot(back, sub(place, position(over))));
                        to.write_unaligned(own);
                    }
                }
            }
        }
    }
    /// Where that one is in the thing's own axes.
    pub(super) fn place(&self, which: usize) -> Option<V> {
        let first = read::<usize>(self.skeleton).filter(|_| read::<u32>(self.skeleton + 0x1d8) == Some(self.active as u32))? + 0x30 + self.active * 48;
        let bone = read::<Bone>(first + self.entries.get(which)? * 48)?;
        bone.iter().all(|v| v.is_finite()).then(|| position(bone))
    }
}

/// How far a bolt's handle turns up, in degrees, and on how much of the pull.
const HANDLE: f32 = -60.0;
const LIFTS: f32 = 0.25;

/// In the names of a pump's bones, of what the barrels tip about, and of what tips with them.
const PUMP: [&str; 4] = ["pump", "forend", "fore_end", "foregrip"];
const HINGE: [&str; 2] = ["hinge", "pivot"];
const TIPPING: [&str; 7] = ["handguard", "forend", "fore_end", "forearm", "foregrip", "frontgrip", "gripsecondary"];

/// Places of a weapon's moving parts from its named points.
fn mech(points: &[Point], spec: &Spec) -> Option<Mech> {
    let pistol = spec.pistol;
    let find = |n: &str| points.iter().find(|p| p.name == n).and_then(|p| Some(add(part_origin(points, p.part, 0)?, p.at)));
    if spec.cylinder {
        let hinge = find("wpn_anim_crane").or_else(|| find("wpn_loc_crane"))?;
        let seat = find("wpn_anim_cylinder").or_else(|| find("wpn_loc_cylinder"))?;
        let mut chambers = [seat; 8];
        let mut count = 0;
        while count < 8 {
            let n = count + 1;
            let Some(at) = find(&format!("wpn_anim_ammo_{n:02}")).or_else(|| find(&format!("wpn_loc_ammo_{n:02}"))) else { break };
            chambers[count] = at;
            count = n;
        }
        let drum = Drum { way: ([1.0, 0.0, 0.0], -85.0), hinge, chambers, count };
        return (count > 0).then_some(Mech { seat, up: [1.0, 0.0, 0.0], travel: 0.040, slide: Some(seat), pistol: true, drum: Some(drum), tube: false, pump: false, bolt: false, single: false });
    }
    if spec.tube || spec.tips {
        let like = |words: &[&str]| points.iter().find(|p| words.iter().any(|w| p.name.contains(w))).and_then(|p| Some(add(part_origin(points, p.part, 0)?, p.at)));
        // The breech: where spent shells leave, or a little ahead of and above the trigger.
        let breech = like(&["wpn_vfx_eject"])
            .or_else(|| find("wpn_loc_trigger").map(|t| add(t, [0.070, 0.0, 0.045])))
            .unwrap_or([0.080, 0.0, 0.050]);
        let breech = [breech[0], 0.0, breech[2]];
        let ahead = [1.0, 0.0, 0.0];
        if spec.tube {
            let pump = like(&PUMP).unwrap_or_else(|| grip_points(points).0.map_or(add(breech, [0.22, 0.0, -0.02]), |g| g.1));
            // Its gate is under the receiver.
            let gate = like(&["loadport", "load_port", "loading"]).unwrap_or(add(breech, [0.010, 0.0, -0.045]));
            return Some(Mech { seat: gate, up: ahead, travel: 0.045, slide: Some(pump), pistol: false, drum: None, tube: true, pump: points.iter().any(|p| p.name.contains("pump")), bolt: false, single: false });
        }
        let round = |n: usize| find(&format!("wpn_anim_ammo_{n:02}")).or_else(|| find(&format!("wpn_loc_ammo_{n:02}")));
        let mut chambers = [breech; 8];
        let count = if round(1).is_some() && round(2).is_none() { 1 } else { 2 };
        for (n, side) in [(0, 0.012), (1, -0.012)] {
            chambers[n] = round(n + 1).unwrap_or(add(breech, [0.0, side, 0.0]));
        }
        let hinge = like(&HINGE).filter(|h| (-0.02..0.14).contains(&(h[0] - chambers[0][0]))).unwrap_or(add(chambers[0], [0.060, 0.0, -0.035]));
        let drum = Drum { way: ([0.0, 1.0, 0.0], 32.0), hinge: [hinge[0], 0.0, hinge[2]], chambers, count };
        let barrels = add(drum.middle(), [0.16, 0.0, 0.0]);
        return Some(Mech { seat: barrels, up: ahead, travel: 0.050, slide: Some(barrels), pistol: false, drum: Some(drum), tube: false, pump: false, bolt: false, single: false });
    }
    let Some(seat) = find("wap_mag").or_else(|| find("wpn_loc_mag")) else {
        // A bolt over a magazine inside the rifle: its rounds lie one above the other.
        let (seat, slide) = (find("wpn_loc_ammo_02")?, find("wap_bolt")?);
        return spec.bolt.then_some(Mech { seat, up: PORT, travel: 0.060, slide: Some(slide), pistol, drum: None, tube: false, pump: false, bolt: true, single: true });
    };
    let mouth = find("wap_magwell").unwrap_or_else(|| add(seat, [-0.02, 0.0, -0.09]));
    let way = sub(seat, mouth);
    // A socket at the seat itself says nothing about the well.
    let (up, travel) = if length(way) > 0.03 && way[2] > 0.0 { (unit(way)?, length(way)) } else { ([0.0, 0.0, 1.0], 0.09) };
    let slide = find("wap_slide").or_else(|| find("wap_bolt"));
    Some(Mech { seat, up, travel: travel.clamp(0.055, 0.18), slide, pistol, drum: None, tube: false, pump: false, bolt: spec.bolt, single: false })
}

/// The skeleton the title itself uses for an entity.
pub(super) fn title_skeleton(entity: usize) -> Option<(String, usize, usize)> {
    let base = BASE.load(Acquire);
    if base == 0 {
        return None;
    }
    // SAFETY: the title's own getter on the live entity it is drawing. Address from
    // dariulone/VI-vr-port (GPL-3.0-or-later).
    let at = unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(base + 0x04E2_58A0) }(entity);
    let found = skeleton_parts(at).map(|n| ("title".to_owned(), at, n));
    let searched = find_skeleton(entity).map(|(path, s, _)| (path, s));
    vr::log_msg(&format!("vr: weapon skeleton title={at:x} valid={} searched={searched:x?}", found.is_some()));
    found
}

/// The front end of the barrel, the farthest of the points that mark one.
pub(super) fn muzzle(points: &[Point]) -> Option<V> {
    points
        .iter()
        .filter(|p| matches!(p.name.as_str(), "wap_muzzle" | "gun_muzzle" | "wpn_vfx_muzzle" | "wpn_vfx_barrel"))
        .filter_map(|p| Some(add(part_origin(points, p.part, 0)?, p.at)))
        .filter(|v| (0.0..1.5).contains(&v[0]) && v[1].abs() < 0.1 && v[2].abs() < 0.3)
        .max_by(|a, b| a[0].total_cmp(&b[0]))
}

/// The middle of the rear lens of its scope. A scope sits on the rail for it, and its part says no more
/// than that it is there. A sniper rifle always counts as having one, and a shotgun never: what is on its
/// rail is a plain sight.
fn rear_lens(points: &[Point], sniper: bool) -> Option<V> {
    let scoped = points.iter().any(|p| p.first && p.name.starts_with("aap_scope"));
    (scoped || sniper).then(|| {
        let at = |n: &str| points.iter().find(|p| p.name == n).and_then(|p| Some(add(part_origin(points, p.part, 0)?, p.at)));
        let rail = ["wap_scope", "wap_rail_optics", "wap_sight_r"].iter().find_map(|n| at(n)).unwrap_or([-0.10, 0.0, 0.080]);
        add(rail, [-0.12, 0.0, 0.035])
    })
}

/// Where the finger goes through the trigger guard: below the trigger's hinge.
pub(super) fn finger(points: &[Point]) -> Option<V> {
    let at = |n: &str| points.iter().find(|p| p.name == n).and_then(|p| Some(add(part_origin(points, p.part, 0)?, p.at)));
    ["wap_trigger", "wpn_anim_trigger", "wpn_loc_trigger", "gun_trigger"].iter().find_map(|n| at(n)).map(|v| add(v, [0.006, 0.0, -0.012]))
}
pub(super) fn finger_at(handle: u32) -> V {
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    gun.as_ref().filter(|g| g.handle == handle).and_then(|g| g.finger).unwrap_or([0.030, 0.0, 0.0])
}

/// Whether the thing in hand is a firearm, as far as is known: only then is it aimed along
/// itself.
pub(super) fn is_gun(handle: u32) -> bool {
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    gun.as_ref().filter(|g| g.handle == handle).is_none_or(|g| g.hash.is_none_or(|h| spec(h).is_some()) || g.shoots)
}

/// A weapon known to be a gun, by its name in the title. [`is_gun`] also takes what is not known yet.
pub(super) fn is_known_gun(handle: u32) -> bool {
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    gun.as_ref().filter(|g| g.handle == handle).and_then(|g| g.hash).is_some_and(|h| spec(h).is_some())
}

/// A pistol or a revolver.
pub(super) fn is_pistol(handle: u32) -> bool {
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    gun.as_ref().filter(|g| g.handle == handle).and_then(|g| g.hash).and_then(spec).is_some_and(|s| s.pistol || s.cylinder && !s.launcher)
}

/// Two corners, on the weapon, of what of it is no part of its own model: its magazine, and the
/// barrel in front of a drum.
pub(super) fn beside_model(handle: u32) -> Option<[V; 2]> {
    let pistol = is_pistol(handle);
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    let g = gun.as_ref().filter(|g| g.handle == handle)?;
    let mut all: Vec<(V, V)> = g.muzzle.iter().map(|&m| (sub(m, [0.0, 0.03, 0.03]), add(m, [0.06, 0.03, 0.03]))).collect();
    if let Some(m) = &g.mech {
        if let Some(d) = m.drum {
            let r = d.chambers[..d.count].iter().map(|&c| length(sub([0.0, c[1], c[2]], [0.0, m.seat[1], m.seat[2]]))).fold(0.0, f32::max) + 0.03;
            all.push((sub(m.seat, [0.05, r, r]), add(m.seat, [0.05, r, r])));
        } else if !m.tube && !m.single {
            // Long ones are bent to the front, and round ones are wide. A pistol's are neither.
            let (long, [back, ahead, side]) = if pistol { (PISTOL_MAGAZINE, [0.03, 0.03, 0.02]) } else { (MAGAZINE, [0.05, 0.09, 0.065]) };
            let foot = sub(m.seat, scale(m.up, long));
            all.push((sub(foot, [back, side, 0.0]), add(foot, [ahead, side, 0.0])));
        }
    }
    let corner = |pick: fn(f32, f32) -> f32, of: fn(&(V, V)) -> V| all.iter().map(of).reduce(|a, b| std::array::from_fn(|i| pick(a[i], b[i])));
    Some([corner(f32::min, |b| b.0)?, corner(f32::max, |b| b.1)?])
}
/// From its seat down a long magazine reaches this far (m).
const MAGAZINE: f32 = 0.25;
const PISTOL_MAGAZINE: f32 = 0.20;

/// A blade or a club: one of the title's weapons, without a barrel or rounds.
pub(super) fn is_melee(handle: u32) -> bool {
    melee(handle).is_some()
}
/// Whether the entity with that number is one of the title's weapons, in a hand or on the ground.
pub(super) fn on_its_own(id: u32) -> bool {
    let base = BASE.load(Acquire);
    // SAFETY: as in `weapon_hash`.
    base != 0 && heap(unsafe { std::mem::transmute::<usize, extern "system" fn(u32) -> usize>(base + GET_WEAPON) }(id))
}
/// Which of the title's weapons is in the hand, if it is this one.
pub(super) fn hash_of(handle: u32) -> Option<u32> {
    GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|g| g.handle == handle).and_then(|g| g.hash)
}
/// Which one it is, if it is a blade or a club.
pub(super) fn melee(handle: u32) -> Option<u32> {
    hash_of(handle).filter(|&h| spec(h).is_none() && ammo(handle).is_none() && !is_gun(handle))
}

// ---- Recoil ----

/// The weapon in the hands after a shot: springs that bring it back to the controllers. Written
/// for this project; nothing of VI-vr-port's `recoil.rs`, which its author took from another game.
#[derive(Clone, Copy, Default)]
struct Recoil {
    /// Up and to the left in degrees, and back in metres: place and speed.
    at: [f32; 3],
    speed: [f32; 3],
    when: Option<Instant>,
    last: Option<Instant>,
    shots: u32,
    rising: bool,
    both: bool,
}
static RECOIL: Mutex<Option<Recoil>> = Mutex::new(None);

impl Recoil {
    /// Of the springs: how fast they swing, and how much of it is damped.
    const SWING: f32 = 13.0;
    const DAMP: f32 = 0.80;
    fn shot(&mut self, [up, back]: [f32; 2], long: bool) {
        self.shots = self.shots.wrapping_add(1);
        self.rising = true;
        // The left hand holds the barrel down. A long weapon in one hand has nothing to.
        let (k, b) = match (self.both, long) {
            (true, _) => (0.60, 0.90),
            (false, true) => (1.35, 1.2),
            _ => (1.0, 1.0),
        };
        // A spring struck once goes this far for each unit of speed.
        let d = Self::DAMP;
        let root = (1.0 - d * d).sqrt();
        let reach = (-d / root * d.acos()).exp() / Self::SWING;
        let aside = (self.shots.wrapping_mul(2_654_435_769) >> 16) as f32 / 65_535.0 - 0.5;
        self.speed[0] += up * k / reach;
        self.speed[1] += up * k * 0.4 * aside / reach;
        self.speed[2] += back * b / reach;
    }
    fn step(&mut self, now: Instant) {
        let dt = self.when.map_or(0.0, |w| now.saturating_duration_since(w).as_secs_f32()).min(0.1);
        self.when = Some(now);
        let n = (dt / 0.002).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as u32 {
            for i in 0..3 {
                self.speed[i] += (-Self::SWING * Self::SWING * self.at[i] - 2.0 * Self::DAMP * Self::SWING * self.speed[i]) * h;
                self.at[i] += self.speed[i] * h;
            }
        }
        for (v, most) in self.at.iter_mut().zip([38.0, 12.0, 0.10]) {
            *v = v.clamp(-most, most);
        }
    }
}

/// What the player chose for it.
pub(super) fn recoil_strength() -> f32 {
    [0.0, 0.5, 1.0, 1.6][vr::weapon_recoil() as usize & 3]
}

/// Moves the hands with the weapon that was fired. `turn` is the weapon's in the right hand.
pub(super) fn recoil(targets: &mut [Option<Target>; 2], turn: Q, both: bool) {
    let mut state = RECOIL.lock().unwrap_or_else(|e| e.into_inner());
    let state = state.get_or_insert_default();
    state.both = both;
    state.step(Instant::now());
    if state.rising && state.speed[0] <= 0.0 {
        state.rising = false;
        if state.shots <= 20 {
            vr::log_msg(&format!("vr: recoil shot={} rose to {:.1?}", state.shots, state.at));
        }
    }
    let how = recoil_strength();
    if how == 0.0 {
        return;
    }
    let [up, left, back] = state.at.map(|v| v * how);
    // Through a scope the picture has a kick of its own.
    let [up, left] = if scope::open() { [0.0; 2] } else { [up, left] };
    if let Some(right) = targets[1].filter(|_| up.abs() > 0.02 || left.abs() > 0.02 || back.abs() > 0.0001) {
        let weapon = qmul(right.rotation, turn);
        let axis = |v: V| qrot(weapon, v);
        let kick = qmul(turn_about(axis([0.0, -1.0, 0.0]), up), turn_about(axis([0.0, 0.0, 1.0]), left));
        let wrist = sub(right.wrist, scale(axis([1.0, 0.0, 0.0]), back));
        let moved = |t: Target| Target { wrist: add(wrist, qrot(kick, sub(t.wrist, right.wrist))), rotation: qnorm(qmul(kick, t.rotation)) };
        targets[0] = targets[0].map(|t| if both { moved(t) } else { t });
        targets[1] = Some(moved(right));
    }
}

/// When the weapon in the hand last waited for its pump or bolt (ms). Until a hand works that it fires
/// nothing. Its rounds stay where they are: with none the title would begin to reload, and would be at
/// it still when the bolt is shut.
static OWED: AtomicU64 = AtomicU64::new(0);
pub fn waits_for_hand() -> bool {
    super::now_ms().saturating_sub(OWED.load(Relaxed)) < 200
}

/// How often the player has fired, each pellet for one, and when the last time (ms).
static FIRED: AtomicUsize = AtomicUsize::new(0);
static FIRED_AT: AtomicU64 = AtomicU64::new(0);

/// When the title works the pump or the bolt by itself after a shot, it shakes the controller once more.
/// Where the hand does that, this is the time (ms after the shot) to keep it still: the shot's own
/// shaking is over after 0.25 s, a sniper rifle's comes back at 0.3 s like a second shot, and the
/// bolt's begins after 0.55 s and is as strong.
const SHAKES: std::ops::Range<u64> = 285..1500;
pub fn since_shot() -> u64 {
    super::now_ms().saturating_sub(FIRED_AT.load(Relaxed))
}
pub fn shakes_twice() -> bool {
    WORKED.0.load(Relaxed) != 0 && super::now_ms() < WORKED.1.load(Relaxed) && SHAKES.contains(&since_shot())
}

pub fn shots() -> u32 {
    FIRED.load(Relaxed) as u32
}

/// Called before the title fires `weapon`: a shot of ours strikes the springs, all its pellets once.
pub fn fired(weapon: usize, shot: usize) {
    let player = BASE.load(Acquire).checked_add(PLAYER_SLOT).filter(|&at| at > PLAYER_SLOT).and_then(read::<usize>);
    if player.is_some_and(|p| p >= 65536 && read::<usize>(shot + 0x50) == Some(p)) {
        FIRED.fetch_add(1, Relaxed);
        FIRED_AT.store(super::now_ms(), Relaxed);
    }
    if vr::weapon_recoil() == 0 || !vr::larp_arms() || weapon < 65536 {
        return;
    }
    let barrel = (*BARREL.lock().unwrap_or_else(|e| e.into_inner())).filter(|b| b.when.elapsed() < Duration::from_millis(150));
    let object = read::<usize>(weapon + 0x340).unwrap_or(0);
    let Some(b) = barrel.filter(|b| read::<usize>(shot + 0x50) == Some(b.player) && (object < 65536 || object == b.entity)) else { return };
    let spec = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|g| g.entity == b.entity).and_then(|g| g.hash).and_then(spec);
    let Some(spec) = spec else { return };
    let mut state = RECOIL.lock().unwrap_or_else(|e| e.into_inner());
    let state = state.get_or_insert_default();
    if state.last.is_some_and(|t| t.elapsed() < Duration::from_millis(30)) {
        return;
    }
    state.last = Some(Instant::now());
    state.shot(spec.kick, !(spec.pistol || spec.cylinder));
    if state.shots <= 20 {
        vr::log_msg(&format!("vr: recoil shot={} {} kick={:?} both_hands={}", state.shots, spec.name, spec.kick, state.both));
    }
}

/// The muzzle in the world and the way the barrel points, for one player and weapon.
#[derive(Clone, Copy)]
struct Barrel {
    player: usize,
    entity: usize,
    at: V,
    ahead: V,
    axes: [V; 3],
    /// The rear lens of its scope, and how much that enlarges in the title.
    rear: Option<V>,
    zoom: [f32; 2],
    /// Fires several pellets: each keeps the title's own direction, for their spread.
    pellets: bool,
    when: Instant,
}
static BARREL: Mutex<Option<Barrel>> = Mutex::new(None);

/// Whether shots leave the barrel. In a vehicle always: there the title aims with the view.
fn by_barrel() -> bool {
    vr::barrel_shots() != 0 || vr::in_vehicle()
}

/// Keeps the barrel of the weapon in hand, once per camera, and the line of its shots. `moved`: how
/// far the headset took the camera from the title's own, where the shots start otherwise.
pub(super) fn note_muzzle(player: usize, carried: Option<&Carried>, right: Option<Target>, body: Matrix, cam: Matrix, moved: V) {
    let muzzle = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| {
        carried.filter(|c| c.handle == g.handle)?;
        let spec = g.hash.and_then(spec);
        Some((g.muzzle?, g.rear, spec.is_some_and(|s| s.shotgun), spec.map_or([3.2, 6.8], |s| s.zoom)))
    });
    let barrel = muzzle.zip(carried).zip(right).zip(basis(body)).map(|((((m, rear, pellets, zoom), c), right), axes)| {
        let out = |v: V| add(add(scale(axes[0], v[0]), scale(axes[1], v[1])), scale(axes[2], v[2]));
        let turn = qnorm(qmul(right.rotation, c.hold.turn));
        let at = |v: V| add(world(body[3]), out(add(add(right.wrist, qrot(right.rotation, c.hold.origin)), qrot(turn, scale(v, c.hold.size)))));
        let axis = |v: V| out(qrot(turn, v));
        Barrel {
            player,
            entity: c.entity,
            at: at(m),
            rear: rear.map(at),
            zoom,
            ahead: axis([1.0, 0.0, 0.0]),
            axes: [axis([1.0, 0.0, 0.0]), axis([0.0, 1.0, 0.0]), axis([0.0, 0.0, 1.0])],
            pellets,
            when: Instant::now(),
        }
    });
    let eye = world(cam[3]);
    let line = basis(cam).and_then(|view| {
        // What is thrown here goes where the hand points.
        if barrel.is_none() && hurl::holds_trigger() {
            let ([right, ahead, up], hand) = (basis(body)?, right?.wrist);
            let hand = add(add(scale(right, hand[0]), scale(ahead, hand[1])), scale(up, hand[2]));
            // Past the thing itself.
            return hurl::pointed(1, Some(cam)).map(|way| (add(add(world(body[3]), hand), scale(way, 0.35)), way, view));
        }
        if by_barrel() {
            return barrel.map(|b| (b.at, b.ahead, view));
        }
        let [x, ahead, y] = vr::title_aim()?;
        Some((sub(eye, moved), add(add(scale(view[0], x), scale(view[1], ahead)), scale(view[2], y)), view))
    });
    // Which way the head, the weapon and the title's aim point in the room, for `_tools` (degrees, up and to the left).
    #[cfg(feature = "lab")]
    if let (true, Some(level), Some([right, ahead, up])) = (std::env::var_os("LARP_LAB_AIM").is_some(), vr::camera_level(), basis(cam)) {
        let way = |v: V| {
            let v = qrot(level, [dot(right, v), dot(up, v), -dot(ahead, v)]);
            [v[1].asin(), (-v[0]).atan2(-v[2])].map(f32::to_degrees)
        };
        vr::log_msg(&format!("vr: lab aim head={:.2?} weapon={:.2?} title={:.2?}", way(ahead), barrel.map(|b| way(b.ahead)), line.map(|(_, w, _)| way(w))));
    }
    vr::set_aim_line(line.map(|(from, way, view)| (view.map(|a| dot(a, sub(from, eye))), view.map(|a| dot(a, way)))));
    aim::set(line.map(|(from, way, _)| (from, way)));
    *BARREL.lock().unwrap_or_else(|e| e.into_inner()) = barrel;
}

/// Where the barrel of the gun in the hand is, and its direction.
pub(super) fn barrel_line() -> Option<(V, V)> {
    let barrel = BARREL.lock().unwrap_or_else(|e| e.into_inner());
    let b = barrel.as_ref().filter(|b| b.when.elapsed() < Duration::from_millis(150))?;
    Some((b.at, unit(b.ahead)?))
}

/// The muzzle, the weapon's axes (ahead, to the left, up), the rear lens of its scope and how much that
/// enlarges in the title, if it has one.
pub(super) fn sight() -> Option<(V, [V; 3], V, [f32; 2])> {
    let barrel = BARREL.lock().unwrap_or_else(|e| e.into_inner());
    let b = barrel.as_ref().filter(|b| b.when.elapsed() < Duration::from_millis(150))?;
    Some((b.at, b.axes, b.rear?, b.zoom))
}

/// Where a shot starts and ends when it leaves the barrel: as far as the title meant it to go.
fn along_barrel(b: &Barrel, start: V, end: V) -> Option<(V, V)> {
    let range = length(sub(end, start));
    // Elsewhere, or in other coordinates: not a shot of this weapon.
    let near = length(sub(b.at, start)) < 4.0 && range.is_finite() && b.at.iter().chain(&b.ahead).all(|v| v.is_finite());
    let way = if b.pellets { unit(sub(end, start))? } else { b.ahead };
    near.then(|| (b.at, add(b.at, scale(way, range.clamp(30.0, 500.0)))))
}

/// Called before the title fires `weapon`; `shot` describes the shot. Layout from
/// dariulone/VI-vr-port (GPL-3.0-or-later).
pub fn aim_shot(weapon: usize, shot: usize) {
    // Through the scope it goes where the cross is.
    let scoped = scope::line();
    if !(scoped.is_some() || by_barrel()) || !vr::larp_arms() || weapon < 65536 || !region(shot, 0x160, true) {
        return;
    }
    let Some(b) = (*BARREL.lock().unwrap_or_else(|e| e.into_inner())).filter(|b| b.when.elapsed() < Duration::from_millis(150)) else {
        return;
    };
    let b = scoped.map_or(b, |(at, axes)| Barrel { at, ahead: axes[0], axes, ..b });
    let object = read::<usize>(weapon + 0x340).unwrap_or(0);
    if read::<usize>(shot + 0x50) != Some(b.player) || (object >= 65536 && object != b.entity) {
        return;
    }
    let (Some(start), Some(end)) = (read::<[f32; 4]>(shot + 0x110), read::<[f32; 4]>(shot + 0x120)) else { return };
    let aimed = along_barrel(&b, xyz(start), xyz(end));
    static SHOTS: AtomicUsize = AtomicUsize::new(0);
    let n = SHOTS.fetch_add(1, Relaxed);
    if n < 40 || n % 100 == 0 {
        let was = unit(sub(xyz(end), xyz(start))).map_or(0.0, |d| dot(d, b.ahead).clamp(-1.0, 1.0).acos().to_degrees());
        vr::log_msg(&format!("vr: shot {n} from the barrel={} start={start:.2?} muzzle={:.2?} turned_deg={was:.2}", aimed.is_some(), b.at));
    }
    let Some((from, to)) = aimed else { return };
    let row = |v: V| [v[0], v[1], v[2], 0.0f32];
    let matrix = read::<usize>(shot + 0x68).filter(|&m| region(m, 64, true));
    // SAFETY: fields of the live shot and its muzzle matrix, both checked writable.
    unsafe {
        ((shot + 0x110) as *mut [f32; 4]).write_unaligned(row(from));
        for at in [0x120, 0x140, 0x150] {
            ((shot + at) as *mut [f32; 4]).write_unaligned(row(to));
        }
        if let Some(m) = matrix {
            (m as *mut [[f32; 4]; 4]).write_unaligned([row(b.axes[0]), row(b.axes[1]), row(b.axes[2]), row(from)]);
        }
    }
}

/// Called from the attachment hook for the weapon in the right hand.
pub(super) fn note(player: usize, entity: usize, handle: u32, model: u32) {
    // Weapons put away, with their rest poses: a magazine left out must not become its rest.
    static PAST: Mutex<Vec<Gun>> = Mutex::new(Vec::new());
    let is = |g: &Gun| g.entity == entity && g.handle == handle && g.model == model;
    if !GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(is) {
        let mut past = PAST.lock().unwrap_or_else(|e| e.into_inner());
        let known = past.iter().position(is).map(|i| past.remove(i));
        // The title is asked without `GUN` held: its calls may come back through `show`.
        let gun = known.unwrap_or_else(|| {
            let hash = weapon_hash(player, entity);
            let spec = hash.and_then(spec);
            let skeleton = title_skeleton(entity).or_else(|| find_skeleton(entity));
            let mech = spec
                .filter(|s| s.box_magazine || s.cylinder || s.tube || s.tips)
                .zip(skeleton.as_ref())
                .and_then(|(s, (_, at, n))| mech(&read_points(*at, *n), s));
            let muzzle = spec.and(skeleton.as_ref()).and_then(|(_, at, n)| muzzle(&read_points(*at, *n)));
            let finger = spec.and(skeleton.as_ref()).and_then(|(_, at, n)| finger(&read_points(*at, *n)));
            let rear = spec.zip(skeleton.as_ref()).and_then(|(s, (_, at, n))| rear_lens(&read_points(*at, *n), s.sniper).filter(|_| !s.shotgun));
            let parts = mech.zip(skeleton).and_then(|(m, (_, at, n))| find_parts(at, n, &m));
            vr::log_msg(&format!(
                "vr: gunplay weapon model={model:08x} hash={hash:08x?} name={} ammo={:?} mech={mech:.3?} muzzle={muzzle:.3?} finger={finger:.3?} scope={rear:.3?} parts={}",
                spec.map_or("unknown", |s| s.name), ammo(handle), parts.is_some(),
            ));
            let shoots = hash.is_some_and(|h| spec.is_some() || arsenal::shoots(BASE.load(Acquire), h));
            Gun { entity, handle, model, hash, shoots, mech, parts, muzzle, finger, rear }
        });
        if let Some(old) = GUN.lock().unwrap_or_else(|e| e.into_inner()).replace(gun) {
            past.push(old);
            if past.len() > 12 {
                past.remove(0);
            }
        }
    }
    let skeleton = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| g.parts.as_ref()).map(|p| p.skeleton);
    if let Some(s) = skeleton {
        show(s, 0);
    }
}

/// The skeleton of [`SHOWN`], for the callbacks that run for every skeleton.
static SHOWN_ON: AtomicUsize = AtomicUsize::new(0);

/// The callback round the title's weapon drawing. As in dariulone/VI-vr-port, the bones are put
/// again after the title's own pass.
pub fn round_weapon_draw(entity: usize, after: bool) {
    super::fish::show_on(entity);
    let skeleton = SHOWN_ON.load(Acquire);
    if skeleton == 0 {
        return;
    }
    let ours = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|g| g.entity == entity);
    if ours {
        show(skeleton, if after { 3 } else { 2 });
    }
}

/// Puts the magazine and the slide where the reload has them.
pub(super) fn show(skeleton: usize, route: usize) {
    if skeleton == 0 || skeleton != SHOWN_ON.load(Acquire) {
        return;
    }
    let Some(Shown { skeleton: at, mag, slide, until, loaded, carry, emptied }) = *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) else { return };
    if at != skeleton {
        return;
    }
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    let Some((parts, m)) = gun.as_ref().and_then(|g| g.parts.as_ref().zip(g.mech)) else { return };
    let Some(buffer) = read::<usize>(skeleton).filter(|_| parts.skeleton == skeleton) else { return };
    if read::<u32>(skeleton + 0x1d8) != Some(parts.active as u32) || !region(buffer, 0x30 + parts.active * 96, true) {
        return;
    }
    let first = buffer + 0x30 + parts.active * 48;
    let mut undone = false;
    let mut put = |bone: &Moved, turn: Q, from: V, place: V, size: f32| {
        let mut b = bone.rest;
        b[..4].copy_from_slice(&qnorm(qmul(turn, orientation(bone.rest))));
        b[4..7].copy_from_slice(&add(place, qrot(turn, sub(position(bone.rest), from))));
        b[8..11].iter_mut().for_each(|v| *v *= size);
        let at = (first + bone.entry * 48) as *mut Bone;
        // SAFETY: a bone of the live weapon skeleton, inside its checked buffer.
        unsafe {
            undone |= length(sub(position(at.read_unaligned()), position(b))) > 0.002;
            at.write_unaligned(b);
        }
    };
    let mut moved: Vec<&Moved> = Vec::new();
    if let Some(drum) = m.drum.filter(|_| loaded >= 0) {
        let swung = drum.turn(slide);
        for (n, round) in parts.rounds.iter().enumerate() {
            let (turn, from, place, size) = match mag {
                Some((q, p, k)) if emptied => (q, m.seat, p, k),
                Some((q, p, k)) if (loaded..loaded + carry).contains(&(n as i32)) => (q, drum.goal(loaded, carry), p, k),
                _ => (swung, drum.hinge, drum.hinge, if (n as i32) < loaded { 1.0 } else { 0.0 }),
            };
            round.iter().for_each(|b| put(b, turn, from, place, size));
            moved.extend(round);
        }
    } else if let Some((turn, place, size)) = mag {
        let place = match (m.tube, carry) {
            (true, 0) => parts.mag_at,
            (true, _) => place,
            // In the magazine until the bolt takes it along.
            _ if m.single => if place == m.seat && slide < 0.3 { parts.mag_at } else { place },
            _ => add(parts.mag_at, sub(place, m.seat)),
        };
        parts.mag.iter().for_each(|b| put(b, turn, parts.mag_at, place, size));
        moved.extend(&parts.mag);
    }
    if slide > 0.0 || Instant::now() < until {
        if let Some(drum) = m.drum {
            parts.slide.iter().for_each(|b| put(b, drum.turn(slide), drum.hinge, drum.hinge, 1.0));
        } else if m.bolt {
            // Its handle goes up first.
            let (up, back) = ((slide / LIFTS).min(1.0), ((slide - LIFTS) / (1.0 - LIFTS)).max(0.0));
            let (turn, place) = (turn_about([1.0, 0.0, 0.0], HANDLE * up), sub(parts.slide_at, [back * m.slide_travel(), 0.0, 0.0]));
            parts.slide.iter().for_each(|b| put(b, turn, parts.slide_at, place, 1.0));
        } else {
            let back = [-slide * m.slide_travel(), 0.0, 0.0];
            parts.slide.iter().for_each(|b| put(b, UNTURNED, [0.0; 3], back, 1.0));
        }
        moved.extend(&parts.slide);
    }
    // The poses relative to the parents, from which the title rebuilds the ones above.
    for bone in &moved {
        let Some(parent) = bone.parent.filter(|&p| p < parts.active) else { continue };
        // SAFETY: as above.
        unsafe {
            let own = ((first + bone.entry * 48) as *const Bone).read_unaligned();
            let over = ((first + parent * 48) as *const Bone).read_unaligned();
            if !valid(over) {
                continue;
            }
            let back = conj(qnorm(orientation(over)));
            let to = (buffer + bone.entry * 48) as *mut Bone;
            let mut local = to.read_unaligned();
            local[..4].copy_from_slice(&qnorm(qmul(back, orientation(own))));
            local[4..7].copy_from_slice(&qrot(back, sub(position(own), position(over))));
            local[8..11].copy_from_slice(&own[8..11]);
            to.write_unaligned(local);
        }
    }
    if !moved.is_empty() {
        static ROUTES: Mutex<([u32; 5], [u32; 5])> = Mutex::new(([0; 5], [0; 5]));
        let mut routes = ROUTES.lock().unwrap_or_else(|e| e.into_inner());
        routes.0[route] += 1;
        routes.1[route] += u32::from(undone);
        if routes.0.iter().sum::<u32>() % 1500 == 1 {
            vr::log_msg(&format!("vr: reload bones put [attach,-,draw,drawn,palette]={:?} undone={:?} slide={slide:.2} magazine={mag:.3?}", routes.0, routes.1));
        }
    }
}

/// Finger poses wanted now, left and right, and since when.
static HANDS: Mutex<[Option<(Fingers, Instant)>; 2]> = Mutex::new([None, None]);
/// Set while the title's own reload has to stay away.
static BY_HAND: Mutex<Option<(usize, Instant)>> = Mutex::new(None);

static NO_RELOAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Without its callback the title's reload would run beside this one.
pub fn disable_reload() {
    NO_RELOAD.store(true, Release);
}

/// Whether the title's own reload of `player` is replaced now.
pub fn blocks_reload(player: usize) -> bool {
    (*BY_HAND.lock().unwrap_or_else(|e| e.into_inner()))
        .is_some_and(|(p, at)| p == player && at.elapsed() < Duration::from_millis(500))
}

/// B, with one job per hand. Otherwise a short click of the right stick, on its release. Together
/// with the left stick it is a combination of its own and does not count.
fn clicked(cs: &VrControllerState) -> bool {
    if vr::one_job_per_hand() {
        static WAS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
        let down = cs.b && !(cs.left_grip && cs.right_grip) && !vr::radial_wheel_open();
        // A press that began on the phone was the phone's, also when it put it away.
        return !WAS.swap(down, std::sync::atomic::Ordering::AcqRel) && down && !super::phone_out();
    }
    static DOWN: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut down = DOWN.lock().unwrap_or_else(|e| e.into_inner());
    if cs.right_stick_click {
        let (since, both) = down.unwrap_or((Instant::now(), false));
        *down = Some((since, both || cs.left_stick_click));
        return false;
    }
    down.take().is_some_and(|(since, both)| !both && since.elapsed() < Duration::from_millis(600))
}

/// How far the left hand is closed on what it loads with: its trigger, and with one job per hand
/// its grip as well, which is how a hand takes a thing.
fn squeezed(cs: &VrControllerState) -> f32 {
    if super::phone_out() && vr::phone_in_left_hand() {
        return 0.0;
    }
    // That trigger is the brake.
    if vr::in_vehicle() {
        return if cs.left_grip && !super::atwheel::holding(0) { 1.0 } else { 0.0 };
    }
    if vr::one_job_per_hand() && cs.left_grip && !cs.right_grip { 1.0 } else { cs.left_trigger }
}

static LEFT_BUSY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The left hand holds a magazine, a round, a slide or a pump, and its grip is for that.
pub fn left_hand_busy() -> bool {
    let at = LEFT_BUSY.load(Acquire);
    at != 0 && super::now_ms().saturating_sub(at) < 150
}

/// How far behind its place on the weapon the left hand may take it (m). A pump that is worked by hand
/// is only where it is.
pub(super) fn reach_back(handle: u32) -> f32 {
    let gun = GUN.lock().unwrap_or_else(|e| e.into_inner());
    let pump = vr::shotgun_pump() != 0 && gun.as_ref().filter(|g| g.handle == handle).and_then(|g| g.mech.as_ref()).is_some_and(|m| m.tube);
    if pump { 0.03 } else { 0.22 }
}

static PUMPED: AtomicUsize = AtomicUsize::new(0);
/// How far back the pump is, in metres, with the hand on it.
pub(super) fn pumped() -> f32 {
    PUMPED.load(Acquire) as f32 * 1e-6
}

/// What the left and the right hand feel of it: how strong, and for how long (ms).
fn felt(event: Event) -> [(f32, u64); 2] {
    match event {
        Event::Eject => [(0.0, 0), (0.45, 45)],
        Event::Take | Event::Enter => [(0.40, 45), (0.0, 0)],
        Event::Seat => [(0.90, 70), (0.55, 70)],
        Event::Rack => [(0.70, 60), (0.55, 60)],
        Event::Shut => [(0.45, 40), (0.35, 40)],
        Event::Fill | Event::Hold => [(0.0, 0); 2],
    }
}

/// How fast (degrees/s) something turned from `was` to `now` in `dt` seconds, about its own axes.
fn turned_by(was: Q, now: Q, dt: f32) -> V {
    let q = qnorm(qmul(conj(was), now));
    let sign = if q[3] < 0.0 { -1.0 } else { 1.0 };
    let axis = [q[0], q[1], q[2]];
    let sine = length(axis);
    if sine < 1e-6 || !(0.002..0.2).contains(&dt) {
        return [0.0; 3];
    }
    scale(axis, sign * (2.0 * sine.atan2(q[3].abs())).to_degrees() / (sine * dt))
}

/// The left wrist `p`, turned by `q`, where its palm is `by` times as far from the weapon's origin.
fn resized(p: V, q: Q, by: f32) -> V {
    let palm = qrot(q, LEFT_PALM);
    sub(scale(add(p, palm), by), palm)
}

/// A magazine that was let go of. It falls to the ground and lies there on its side, until its model is
/// needed for the next one.
#[derive(Clone, Copy, Debug)]
struct Fallen {
    handle: u32,
    since: Instant,
    /// How it was in the weapon's axes at first.
    drops: (Q, V),
    from: Option<Drop>,
}
/// The same in the world: its seat, along it, across it, and how high the ground is.
#[derive(Clone, Copy, Debug)]
struct Drop {
    at: V,
    up: V,
    side: V,
    ground: f32,
}
static FALLEN: Mutex<Option<Fallen>> = Mutex::new(None);
/// The player's own point is so far above the ground, and a magazine's middle when it lies (m).
const STANDS: f32 = 1.0;
const LIES: f32 = 0.014;
/// It is left there for so long, and so far away (m).
const LEFT_THERE: Duration = Duration::from_secs(20);
const LEFT_BEHIND: f32 = 6.0;

impl Drop {
    /// Its seat, along it and across it after so many seconds.
    fn after(&self, t: f32) -> (V, V, V) {
        const G: f32 = 9.81;
        let floor = self.ground + LIES;
        let high = (self.at[2] - floor).max(0.0);
        let lands = (2.0 * high / G).sqrt();
        // It jumps once, a little.
        let z = if t < lands {
            floor + high - 0.5 * G * t * t
        } else {
            floor + (0.2 * G * lands * (t - lands) - 0.5 * G * (t - lands).powi(2)).max(0.0)
        };
        let much = (t / lands.max(0.05)).min(1.0).powi(2);
        let flat = unit([self.up[0], self.up[1], 0.0]).unwrap_or([1.0, 0.0, 0.0]);
        let over = [0.0, 0.0, if self.side[2] < 0.0 { -1.0 } else { 1.0 }];
        let to = |a: V, b: V| add(scale(a, 1.0 - much), scale(b, much));
        ([self.at[0], self.at[1], z], to(self.up, flat), to(self.side, over))
    }
}

/// Puts the magazine that fell where it is in the world, whatever the weapon does: after everything that
/// moves that in the hand.
pub(super) fn fallen(right: Option<Target>, carried: Option<&Carried>, body: Matrix) {
    let mut fallen = FALLEN.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = fallen.as_mut() else { return };
    let known = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| Some((g.handle, g.mech?, g.parts.as_ref()?.skeleton)));
    let (Some(c), Some(right), Some((handle, mech, skeleton)), Some(axes)) = (carried, right, known, basis(body)) else { return };
    let passed = f.since.elapsed();
    if handle != f.handle || c.handle != handle || passed > LEFT_THERE {
        *fallen = None;
        return;
    }
    let (turn, size, middle) = (qnorm(qmul(right.rotation, c.hold.turn)), c.hold.size, world(body[3]));
    let origin = add(right.wrist, qrot(right.rotation, c.hold.origin));
    let across = [0.0, 1.0, 0.0];
    let out = |v: V| -> V { std::array::from_fn(|i| (0..3).map(|k| axes[k][i] * v[k]).sum()) };
    let drop = *f.from.get_or_insert_with(|| {
        let (q, p) = f.drops;
        let way = |v: V| out(qrot(turn, qrot(q, v)));
        Drop { at: add(middle, out(add(origin, qrot(turn, scale(p, size))))), up: way(mech.up), side: way(across), ground: middle[2] - STANDS }
    });
    let (at, up, side) = drop.after(passed.as_secs_f32());
    let inward = |v: V| qrot(conj(turn), axes.map(|a| dot(a, v)));
    let place = scale(sub(inward(sub(at, middle)), qrot(conj(turn), origin)), 1.0 / size);
    if length(place) > LEFT_BEHIND {
        *fallen = None;
        return;
    }
    if let Some(s) = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).as_mut().filter(|s| s.skeleton == skeleton) {
        s.mag = Some((qmul(frame(inward(up), inward(side)), conj(frame(mech.up, across))), place, 1.0));
    }
}

/// One step per camera: reload, magazine in hand and finger poses. Returns whether the left
/// hand is taken by the reload.
pub(super) fn step(player: usize, targets: &mut [Option<Target>; 2], carried: Option<&Carried>, head: Option<V>, down: V) -> bool {
    static STATES: Mutex<Vec<(u32, Reload)>> = Mutex::new(Vec::new());
    PUMPED.store(0, Release);
    let quiet = || {
        *BY_HAND.lock().unwrap_or_else(|e| e.into_inner()) = None;
        false
    };
    let known = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| {
        carried.filter(|c| c.handle == g.handle)?;
        Some((g.handle, g.model, g.mech, g.parts.as_ref().map(|p| p.skeleton)))
    });
    let (Some(carried), Some(right), Some((handle, model, Some(mech), Some(skeleton)))) = (carried, targets[1], known) else {
        return quiet();
    };
    // In a vehicle the left hand has to let go of the wheel for it.
    let seated = vr::in_vehicle() && vr::one_job_per_hand() && super::atwheel::on() && super::weapon_out_in_vehicle();
    let Some(ammo) = (vr::manual_reload() != 0 && (!vr::in_vehicle() || seated) && !NO_RELOAD.load(Acquire)).then(|| ammo(handle)).flatten() else {
        SHOWN_ON.store(0, Release);
        *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return quiet();
    };
    *BY_HAND.lock().unwrap_or_else(|e| e.into_inner()) = Some((player, Instant::now()));
    // The weapon in the actor's frame.
    let turn = qnorm(qmul(right.rotation, carried.hold.turn));
    let origin = add(right.wrist, qrot(right.rotation, carried.hold.origin));
    let inward = |v: V| qrot(conj(turn), v);
    // All below is in the weapon's own measure, drawn larger or not.
    let size = carried.hold.size;
    let left = targets[0].map(|t| {
        let q = qnorm(qmul(conj(turn), t.rotation));
        (resized(inward(sub(t.wrist, origin)), q, 1.0 / size), q)
    });
    let at_belt = targets[0].zip(head).is_some_and(|(t, h)| {
        let d = sub(add(t.wrist, qrot(t.rotation, LEFT_PALM)), h);
        (-0.95..-0.42).contains(&d[2]) && d[0].hypot(d[1]) < 0.42
    });
    let cs: VrControllerState = vr::playing_state();
    let now = Instant::now();
    let turning = {
        static LAST: Mutex<Option<(Instant, u32, Q)>> = Mutex::new(None);
        let last = LAST.lock().unwrap_or_else(|e| e.into_inner()).replace((now, model, turn));
        last.filter(|l| l.1 == model).map_or([0.0; 3], |(at, _, was)| turned_by(was, turn, now.saturating_duration_since(at).as_secs_f32()))
    };
    let by_hand = mech.pump && vr::shotgun_pump() != 0 || mech.bolt && vr::bolt_by_hand() > 1;
    let mut states = STATES.lock().unwrap_or_else(|e| e.into_inner());
    let i = states.iter().position(|(m, _)| *m == model).unwrap_or_else(|| {
        states.push((model, Reload::default()));
        states.len() - 1
    });
    let state = &mut states[i].1;
    // Also when it was put away meanwhile.
    state.owed = state.owed.filter(|clip| by_hand && ammo.clip > 0 && *clip == ammo.clip);
    OWED.store(if state.owed.is_some() { super::now_ms() } else { 0 }, Relaxed);
    let input = Input {
        now,
        left,
        at_belt,
        trigger: squeezed(&cs),
        // B is for the lights there, and the left hand goes back to the wheel: the slide closes by itself.
        button: if seated { state.rack && state.mag == Mag::Seated && state.on_slide.is_none() && !mech.bolt } else { clicked(&cs) },
        clip: if state.owed.is_some() { 0 } else { ammo.clip },
        total: ammo.total,
        max: ammo.max,
        down: inward(down),
        turning,
        holds: MEASURED.lock().unwrap_or_else(|e| e.into_inner()).map_or(USUAL_HOLDS, |(h, _)| h),
        whole: vr::revolver_reload() != 0,
        pumped: vr::shotgun_pump() != 0,
        bolted: vr::bolt_by_hand(),
        guided: vr::manual_reload() != 2,
        eager: vr::manual_reload() != 2,
    };
    WORKED.0.store(if by_hand { ammo.weapon + 848 } else { 0 }, Release);
    WORKED.1.store(super::now_ms() + 500, Release);
    let out = state.step(&mech, &input);
    // The left palm in the weapon's frame, for `_tools` that reload by themselves.
    #[cfg(feature = "lab")]
    if std::env::var_os("LARP_LAB_AIM").is_some() {
        let palm = left.map(|(p, q)| add(p, qrot(q, LEFT_PALM)));
        vr::log_msg(&format!("vr: lab palm={palm:.3?} turn={turn:.4?} slide={:.2} rack={} mag={:?} clip={} busy={}", out.slide, state.rack, state.mag, ammo.clip, out.busy));
    }
    for &event in &out.events {
        vr::log_msg(&format!("vr: reload {event:?} model={model:08x} left={left:.3?}"));
        for &name in sounds(event, &out.events, mech.works()) {
            play(&ammo, name);
        }
        for (hand, (strength, ms)) in felt(event).into_iter().enumerate().filter(|(_, p)| p.1 != 0) {
            vr::pulse(hand, strength, ms);
        }
        if let Some(what) = match event {
            Event::Fill => Some(outing::Did::Loads),
            Event::Rack => Some(outing::Did::Racks),
            Event::Eject => Some(outing::Did::Opens),
            Event::Seat => Some(outing::Did::Seats),
            _ => None,
        } {
            outing::did(what);
        }
        match event {
            // A magazine leaves the round in the chamber; a cylinder is emptied.
            Event::Eject => set_clip(&ammo, if mech.drum.is_some() { 0 } else { ammo.clip.min(1) }),
            Event::Hold if by_hand => {
                state.owed = Some(ammo.clip);
                OWED.store(super::now_ms(), Relaxed);
            }
            Event::Hold => set_clip(&ammo, 0),
            Event::Fill => {
                state.owed = None;
                OWED.store(0, Relaxed);
                let rounds = if mech.drum.is_some() || mech.tube || state.loaded > 0 { state.loaded } else { ammo.max };
                // The title does not shoot for a moment after it is told, also the same number again.
                if ammo.clip <= 0 || rounds.min(ammo.total) != ammo.clip {
                    set_clip(&ammo, rounds);
                }
            }
            _ => {}
        }
    }
    // One like it is needed for the next, in the hand.
    if seated || state.mag == Mag::Seated || matches!(state.mag, Mag::Hand | Mag::Rail(_)) || mech.drum.is_some() || mech.tube || mech.single {
        *FALLEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    } else if let Mag::Falling(since, q, p) = state.mag {
        let mut fallen = FALLEN.lock().unwrap_or_else(|e| e.into_inner());
        if fallen.is_none_or(|f| f.since != since) {
            *fallen = Some(Fallen { handle, since, drops: (q, p), from: None });
        }
    }
    let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    let until = match *shown {
        // What a hand works stays as that left it, whatever the title does with it.
        Some(s) if s.skeleton == skeleton && s.slide <= out.slide && !by_hand => s.until,
        _ => Instant::now() + Duration::from_millis(250),
    };
    *shown = Some(Shown { skeleton, mag: out.mag, slide: out.slide, until, loaded: if mech.drum.is_some() { out.loaded } else { -1 }, carry: out.carry, emptied: out.emptied });
    SHOWN_ON.store(skeleton, Release);
    drop(shown);
    let arrow = out.cue.filter(|_| vr::reload_arrows() != 0 || crate::settings::practising()).and_then(|c| Some(match c {
        Cue::On(ends) => ends.map(|v| add(origin, qrot(turn, scale(v, size)))),
        Cue::Pocket => {
            let from = add(origin, qrot(turn, scale(mech.seat, size)));
            let way = unit(sub(add(head?, POCKET), from))?;
            [0.06, 0.20].map(|far| add(from, scale(way, far)))
        }
    }));
    *CUE.lock().unwrap_or_else(|e| e.into_inner()) = arrow.map(|a| (a, input.now));
    PUMPED.store(if mech.tube { (out.slide * mech.slide_travel() * size * 1e6) as usize } else { 0 }, Release);
    // Where the hand is let go of, it comes back to the controller's place within a moment.
    static AWAY: Mutex<Option<(Instant, V, Q)>> = Mutex::new(None);
    let mut away = AWAY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((p, q)) = out.left {
        let (wrist, rotation) = (add(origin, qrot(turn, resized(p, q, size))), qnorm(qmul(turn, q)));
        *away = targets[0].map(|t| (input.now, sub(wrist, t.wrist), qnorm(qmul(rotation, conj(t.rotation)))));
        targets[0] = Some(Target { wrist, rotation });
    } else if let (Some((at, by, turned)), Some(t)) = (*away, &mut targets[0]) {
        let k = input.now.saturating_duration_since(at).as_secs_f32() / 0.16;
        if k < 1.0 {
            let k = k * k * (3.0 - 2.0 * k);
            t.wrist = add(t.wrist, scale(by, 1.0 - k));
            t.rotation = qnorm(qmul(partly(turned, k), t.rotation));
        } else {
            *away = None;
        }
    }
    drop(away);
    if out.busy && vr::weapon_fingers() != 0 {
        let hash = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| g.hash);
        if let Some(s) = hash.and_then(spec) {
            let pinch = MEASURED.lock().unwrap_or_else(|e| e.into_inner()).map(|(_, pose)| pose);
            let pose = match (state.on_slide.is_some(), mech.drum.is_some() || mech.tube || mech.single) {
                (true, false) => s.rack,
                (true, true) => s.support,
                (false, true) => pinch.unwrap_or(PINCH),
                (false, false) if mech.pistol => FIST,
                (false, false) => s.magazine,
            };
            HANDS.lock().unwrap_or_else(|e| e.into_inner())[0] = Some((pose, Instant::now()));
        }
    }
    // The squeeze that loaded does not also take the weapon with both hands.
    static HELD_OVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let held = out.busy || (HELD_OVER.load(Acquire) && squeezed(&cs) >= 0.25);
    HELD_OVER.store(held, Release);
    if held {
        LEFT_BUSY.store(super::now_ms(), Release);
    }
    held
}

/// The left pocket, from the head in the actor's frame (right, ahead, up).
const POCKET: V = [-0.20, 0.06, -0.62];
/// An arrow to what the left hand does next, in the actor's frame.
static CUE: Mutex<Option<([V; 2], Instant)>> = Mutex::new(None);

/// Shows it, with the player at `body` and the camera at `cam`.
pub(super) fn cue(body: Matrix, cam: Matrix) {
    let cue = CUE.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, at)| at.elapsed() < Duration::from_millis(100));
    let seen = cue.zip(basis(body)).zip(basis(cam)).map(|(((ends, _), axes), [right, ahead, up])| ends.map(|v| {
        let at = add(world(body[3]), add(add(scale(axes[0], v[0]), scale(axes[1], v[1])), scale(axes[2], v[2])));
        let d = sub(at, world(cam[3]));
        [dot(right, d), dot(up, d), -dot(ahead, d)]
    }));
    vr::show_arrow(seen);
}

/// The poses of a hand on the weapon: the right one on its grip, the left one on its support. A
/// hand with nothing of the title's in it has its fingers where the player's are on the controller.
pub(super) fn hold_pose(carried: Option<&Carried>, [supported, loads]: [bool; 2], cs: &VrControllerState) {
    let hash = GUN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|g| {
        carried.filter(|c| c.handle == g.handle)?;
        g.hash
    });
    if vr::hand_fingers() != 0 {
        let phone = super::phone_out();
        let phone_side = usize::from(!super::hands_changed_over());
        // The title's own fingers are round a fishing rod.
        let full = [supported || loads || super::fish::held_by(0), carried.is_some() || vr::attachment_axis().is_some()];
        let fists = vr::unarmed_fist_levels();
        let free: [_; 2] = std::array::from_fn(|side| {
            // Round food and drinks as well.
            let title = phone && phone_side == side || super::food::full(side);
            (!full[side] && !title).then(|| {
                if super::gesture::finger(side) {
                    return fingers::MIDDLE;
                }
                if super::poke::points(side) {
                    return fingers::POINT;
                }
                let trigger = [cs.left_trigger, cs.right_trigger][side];
                // Without the hands of `vehicle_hands` a closed grip is on the wheel.
                let steers = if super::atwheel::on() { super::atwheel::holding(side) } else { vr::in_vehicle() && [cs.left_grip, cs.right_grip][side] } || super::paddle::holding(side);
                let mut touch = cs.touch[side];
                if steers {
                    // The thumb goes round it, wherever it is on the controller.
                    touch.thumb = None;
                }
                let holds = steers || super::grab::holds(side) || super::people::holds(side) || side == 1 && super::fish::cranks();
                fingers::free(&fingers::Controller { touch, trigger, squeeze: cs.squeeze[side], holds, fist: fists[side] })
            })
        });
        let mut hands = HANDS.lock().unwrap_or_else(|e| e.into_inner());
        for (hand, pose) in hands.iter_mut().zip(free) {
            if let Some(pose) = pose {
                *hand = Some((pose, Instant::now()));
            }
        }
    }
    let Some(s) = hash.and_then(spec).filter(|_| vr::weapon_fingers() != 0) else { return };
    let trigger = cs.right_trigger;
    let mut hands = HANDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut grip = s.grip;
    let pull = ((trigger - 0.05) / 0.95).clamp(0.0, 1.0);
    for (joint, deg) in [(1, 10.0), (2, 18.0), (3, 12.0)] {
        grip[1][joint] += deg * pull;
    }
    if vr::hand_fingers() != 0 {
        grip[1] = fingers::along_the_gun(cs.touch[1].trigger, trigger, grip[1]);
    }
    if let Some((_, open)) = carried.and_then(|c| super::spin::turned(c.handle)) {
        grip = fingers::round_the_finger(grip, open);
    }
    hands[1] = Some((grip, Instant::now()));
    if supported {
        hands[0] = Some((s.support, Instant::now()));
    }
}

// ---- Fingers ----

/// A hand's fingers in the player's skeleton: their bones from the root on, and every bone
/// below them with its rest pose relative to its parent.
pub struct FingerRig {
    pub(super) chains: [Vec<usize>; 5],
    below: Vec<(usize, usize, Q, V)>,
    /// Each bone with the same one of the other hand, and the turn between the two's own axes once
    /// the other's is mirrored.
    pairs: Vec<(usize, usize, Q)>,
}

/// `names` are the skeleton's bone names, `rest` the inverses of their rest matrices.
fn finger_rig(side: usize, names: &[String], parents: &[i16], rest: &[(Q, V)]) -> Option<FingerRig> {
    let letter = ["l", "r"][side];
    let chains: [Vec<usize>; 5] = std::array::from_fn(|f| {
        (0..4).map_while(|j| names.iter().position(|n| *n == format!("skel_{letter}_finger{f}{j}"))).collect()
    });
    if chains.iter().any(|c| c.len() < 2) {
        return None;
    }
    let mut inside = vec![false; names.len()];
    let mut below = Vec::new();
    for i in 0..names.len() {
        let Some(p) = usize::try_from(parents[i]).ok().filter(|&p| p < i) else { continue };
        if inside[p] || chains.iter().any(|c| c[0] == i) {
            inside[i] = true;
            let ((pq, pp), (q, at)) = (rest[p], rest[i]);
            below.push((i, p, qnorm(qmul(conj(pq), q)), qrot(conj(pq), sub(at, pp))));
        }
    }
    let hand = |letter: &str| names.iter().position(|n| *n == format!("skel_{letter}_hand"));
    let (own, other) = (format!("_{letter}_"), format!("_{}_", ["r", "l"][side]));
    let pairs = hand(letter).zip(hand(["r", "l"][side])).map_or_else(Vec::new, |(here, there)| {
        below.iter().filter_map(|&(i, ..)| {
            let j = names.iter().position(|n| *n == names[i].replacen(&own, &other, 1)).filter(|&j| j != i)?;
            let turn = |hand: usize, bone: usize| qnorm(qmul(conj(rest[hand].0), rest[bone].0));
            Some((i, j, qnorm(qmul(conj(mirrored(turn(there, j))), turn(here, i)))))
        }).collect()
    });
    Some(FingerRig { chains, below, pairs })
}

/// Fingers closed round a magazine, and about to pinch a round (the thumb, the index and the
/// middle finger are then brought to it for the player's own hand).
const FIST: Fingers = [[30.0, 25.0, 14.0, 10.0], [2.0, 46.0, 62.0, 30.0], [0.0, 50.0, 66.0, 32.0], [-2.0, 54.0, 68.0, 34.0], [-4.0, 56.0, 68.0, 34.0]];
const PINCH: Fingers = [[34.0, 18.0, 10.0, 8.0], [2.0, 44.0, 46.0, 24.0], [-2.0, 50.0, 48.0, 26.0], [-2.0, 66.0, 64.0, 36.0], [-4.0, 70.0, 66.0, 36.0]];

/// The player's left hand: its places and its pinch.
static MEASURED: Mutex<Option<(Holds, Fingers)>> = Mutex::new(None);

/// Where the index finger of each hand ends when it points, from the wrist.
static POINTS: Mutex<[Option<V>; 2]> = Mutex::new([None; 2]);

pub(super) fn pointing_at(side: usize) -> Option<V> {
    POINTS.lock().unwrap_or_else(|e| e.into_inner())[side]
}

/// A finger's tip pad: past its last bone, along it.
fn pad(chain: &[(V, Q)]) -> Option<V> {
    let [.., before, last] = chain else { return None };
    let shaft = qrot(conj(before.1), unit(sub(last.0, before.0))?);
    Some(add(last.0, scale(qrot(last.1, shaft), 0.016)))
}

/// Finds where a hand pinches and holds. `chains` are its fingers at rest in the wrist's frame.
fn measure(right_hand: bool, chains: &[Vec<(V, Q)>; 5]) -> Option<(Holds, Fingers)> {
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let bent = |f: usize, angles: [f32; 4]| {
        let mut c = chains[f].clone();
        bend(right_hand, f == 0, axes, &mut c, angles, |_, _, _| {});
        c
    };
    let pads = |p: &Fingers| Some([pad(&bent(0, p[0]))?, pad(&bent(1, p[1]))?, pad(&bent(2, p[2]))?]);
    // The round lies along the fingers, in the groove between the two, the thumb against it.
    let middle = |[t, i, m]: [V; 3]| scale(add(t, scale(add(i, m), 0.5)), 0.5);
    // The skin of each touches it: half a round's thickness and half a finger's away.
    let cost = |p: &Fingers| {
        let Some(at) = pads(p) else { return f32::INFINITY };
        let c = middle(at);
        let touch: f32 = at.iter().zip([0.0150, 0.0135, 0.0135]).map(|(v, far)| {
            let d = sub(*v, c);
            ((d[1].hypot(d[2]) - far) * 1000.0).powi(2) + (d[0] * 1000.0).powi(2) * 0.10
        }).sum();
        let strain: f32 = (0..3).flat_map(|f| (0..4).map(move |k| (f, k))).map(|(f, k)| (p[f][k] - PINCH[f][k]).powi(2)).sum();
        touch + strain * 0.004
    };
    let mut pose = PINCH;
    let mut best = cost(&pose);
    for step in [8.0f32, 4.0, 2.0, 1.0] {
        for _ in 0..12 {
            let before = best;
            for (f, k, d) in (0..3).flat_map(|f| (0..4).flat_map(move |k| [(f, k, step), (f, k, -step)])) {
                let mut next = pose;
                let (lo, hi) = if f == 0 { ([10.0, -30.0, 0.0, 0.0][k], [56.0, 42.0, 30.0, 22.0][k]) } else { ([-12.0, 10.0, 10.0, 5.0][k], [12.0, 80.0, 80.0, 50.0][k]) };
                next[f][k] = (next[f][k] + d).clamp(lo, hi);
                let c = cost(&next);
                if c < best {
                    (pose, best) = (next, c);
                }
            }
            if best >= before {
                break;
            }
        }
    }
    let pinch = middle(pads(&pose)?);
    // The middle of the bent middle and ring fingers, from the knuckle to the tip.
    let mut inside = Vec::new();
    for f in [2, 3] {
        let c = bent(f, FIST[f]);
        inside.push(pad(&c)?);
        inside.extend(c.iter().skip(usize::from(c.len() >= 4)).map(|j| j.0));
    }
    let n = inside.len() as f32;
    let fist = scale(inside.iter().fold([0.0; 3], |s, v| add(s, *v)), 1.0 / n);
    let holds = Holds { pinch, fist };
    // A hand read wrongly is worse than an ordinary one.
    let sane = |v: V| (0.03..0.22).contains(&v[0]) && v[1].abs() < 0.09 && v[2].abs() < 0.10;
    (sane(holds.pinch) && sane(holds.fist)).then_some((holds, pose))
}

/// The names of the skeleton's bones, and their rest pose in model space.
pub(super) fn read_skeleton(data: usize, parents: &[i16]) -> Option<(Vec<String>, Vec<(Q, V)>)> {
    let (bones, inverse) = (read::<usize>(data + 0x28)?, read::<usize>(data + 0x30)?);
    let n = parents.len().min(read::<u16>(data + 0x6c)? as usize);
    let mut names = Vec::with_capacity(n);
    let mut rest = Vec::with_capacity(n);
    for i in 0..n {
        names.push(read::<usize>(bones + i * 0x50 + 0x30).and_then(read_name).unwrap_or_default().to_ascii_lowercase());
        let m = read::<[f32; 16]>(inverse + i * 64)?;
        // The inverse's columns are the bone's axes.
        let axis = |k: usize| unit([m[k], m[4 + k], m[8 + k]]).unwrap_or([0.0; 3]);
        rest.push((qfrom_columns(axis(0), axis(1), axis(2)), rest_place(&m)));
    }
    Some((names, rest))
}

/// The finger bones of the player's skeleton.
pub(super) fn read_finger_rigs(skeleton: Option<(Vec<String>, Vec<(Q, V)>)>, parents: &[i16]) -> [Option<FingerRig>; 2] {
    let Some((names, rest)) = skeleton else { return [None, None] };
    let rigs = [0, 1].map(|side| finger_rig(side, &names, &parents[..names.len()], &rest));
    vr::log_msg(&format!("vr: finger rig bones={} left={} right={}", names.len(), rigs[0].is_some(), rigs[1].is_some()));
    let hand = names.iter().position(|n| n == "skel_l_hand").map(|h| rest[h]);
    let measured = hand.zip(rigs[0].as_ref()).and_then(|((at, q), rig)| {
        let local = |b: usize| (qrot(conj(at), sub(rest[b].1, q)), qnorm(qmul(conj(at), rest[b].0)));
        measure(false, &std::array::from_fn(|f| rig.chains[f].iter().map(|&b| local(b)).collect()))
    });
    let points: [Option<V>; 2] = std::array::from_fn(|side| {
        let (at, q) = rest[names.iter().position(|n| n == ["skel_l_hand", "skel_r_hand"][side])?];
        let bones = &rigs[side].as_ref()?.chains[1];
        let mut chain: Vec<_> = bones.iter().map(|&b| (qrot(conj(at), sub(rest[b].1, q)), qnorm(qmul(conj(at), rest[b].0)))).collect();
        bend(side == 1, false, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], &mut chain, fingers::POINT[1], |_, _, _| {});
        pad(&chain).filter(|v| (0.08..0.28).contains(&length(*v)))
    });
    *POINTS.lock().unwrap_or_else(|e| e.into_inner()) = points;
    vr::log_msg(&format!("vr: left hand measured {measured:.3?} fingers point to {points:.3?}"));
    if measured.is_some() {
        *MEASURED.lock().unwrap_or_else(|e| e.into_inner()) = measured;
    }
    rigs
}

/// Bends one finger to `angles`: each bone is turned the short way to its absolute direction.
/// `turned(j, pivot, turn)` moves what hangs on bone `j`.
fn bend(right_hand: bool, thumb: bool, axes: [V; 3], chain: &mut [(V, Q)], angles: [f32; 4], mut turned: impl FnMut(usize, V, Q)) {
    let [fwd, up, right] = axes;
    let palm = if right_hand { scale(right, -1.0) } else { right };
    let along = |parts: [(V, f32); 3]| parts.iter().fold([0.0; 3], |s, (v, k)| add(s, scale(*v, *k)));
    let deg = |v: f32, lo: f32, hi: f32| v.clamp(lo, hi).to_radians();
    let mut dirs = Vec::new();
    if thumb {
        let (se, ce) = deg(angles[0], 8.0, 58.0).sin_cos();
        let (sa, ca) = deg(angles[1], -34.0, 70.0).sin_cos();
        let first = unit(along([(palm, se), (fwd, ca * ce), (up, sa * ce)])).unwrap_or(fwd);
        let inward = sub(scale(palm, 0.35), scale(up, 0.93));
        let inward = unit(sub(inward, scale(first, dot(inward, first)))).unwrap_or(scale(up, -1.0));
        let (a, b) = (deg(angles[2], 0.0, 32.0), deg(angles[3], 0.0, 24.0));
        dirs.push((0, first));
        for (j, t) in [(1, a), (2, a + b)] {
            dirs.push((j, add(scale(first, t.cos()), scale(inward, t.sin()))));
        }
    } else {
        // The first of four bones lies in the palm.
        let start = usize::from(chain.len() >= 4);
        let (sa, ca) = deg(angles[0], -22.0, 22.0).sin_cos();
        let straight = add(scale(fwd, ca), scale(up, sa));
        let mut sum = 0.0;
        for k in 0..3 {
            sum += deg(angles[1 + k], -8.0, 105.0);
            dirs.push((start + k, add(scale(straight, sum.cos()), scale(palm, sum.sin()))));
        }
    }
    let mut shaft = None;
    let bones = chain.len();
    for (j, to) in dirs.into_iter().filter(|(j, _)| *j < bones) {
        let now = match chain.get(j + 1).map(|c| c.0) {
            Some(next) => unit(sub(next, chain[j].0)),
            // The last bone has no next one: it points along the same axis as the one before.
            None => shaft.map(|s| qrot(chain[j].1, s)),
        };
        let Some(now) = now else { continue };
        shaft = Some(qrot(conj(chain[j].1), now));
        let Some(q) = qbetween(now, to) else { continue };
        let pivot = chain[j].0;
        for (k, (p, r)) in chain.iter_mut().enumerate().skip(j) {
            if k > j {
                *p = add(pivot, qrot(q, sub(*p, pivot)));
            }
            *r = qnorm(qmul(q, *r));
        }
        turned(j, pivot, q);
    }
}

/// The poses of all finger bones for a hand at `wrist`.
fn fingers(rig: &FingerRig, right_hand: bool, wrist: (V, Q), palm_bones: impl Fn(usize) -> Option<(V, Q)>, pose: &Fingers) -> HashMap<usize, (V, Q)> {
    let mut at: HashMap<usize, (V, Q)> = HashMap::new();
    for &(i, p, q, v) in &rig.below {
        let Some((pp, pq)) = at.get(&p).copied().or_else(|| palm_bones(p)) else { continue };
        at.insert(i, (add(pp, qrot(pq, v)), qnorm(qmul(pq, q))));
    }
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| qrot(wrist.1, v));
    for (f, bones) in rig.chains.iter().enumerate() {
        let Some(mut chain) = bones.iter().map(|b| at.get(b).copied()).collect::<Option<Vec<_>>>() else { continue };
        let mut turns = Vec::new();
        bend(right_hand, f == 0, axes, &mut chain, pose[f], |j, pivot, q| turns.push((j, pivot, q)));
        // Nails, pads and knuckle helpers follow the bone they hang on.
        for (j, pivot, q) in turns {
            let mut moved = vec![bones[j]];
            for &(i, p, ..) in &rig.below {
                if moved.contains(&p) {
                    moved.push(i);
                    if !bones.contains(&i) {
                        if let Some((v, r)) = at.get_mut(&i) {
                            *v = add(pivot, qrot(q, sub(*v, pivot)));
                            *r = qnorm(qmul(q, *r));
                        }
                    }
                }
            }
        }
        for (b, pose) in bones.iter().zip(chain) {
            at.insert(*b, pose);
        }
    }
    at
}

/// A turn as a mirror across the hand shows it.
fn mirrored(q: Q) -> Q {
    [-q[0], -q[1], q[2], q[3]]
}

/// Gives each hand the other's animated fingers while `over`: the phone the title has in the right
/// hand lies in the left one. `index` and `wrists` as for [`pose_fingers`].
pub(super) fn change_over(rigs: &[Option<FingerRig>; 2], wrists: [usize; 2], over: bool, index: impl Fn(usize) -> Option<usize>, changes: &mut [(usize, Bone)]) {
    static WEIGHT: Mutex<f32> = Mutex::new(0.0);
    let w = {
        let mut weight = WEIGHT.lock().unwrap_or_else(|e| e.into_inner());
        *weight = (*weight + if over { 0.15 } else { -0.15 }).clamp(0.0, 1.0);
        *weight
    };
    let [Some(left), Some(right)] = rigs else { return };
    if w < 0.01 {
        return;
    }
    let places: HashMap<usize, usize> = changes.iter().enumerate().map(|(k, (idx, _))| (*idx, k)).collect();
    let place = |bone: usize| index(bone).and_then(|i| places.get(&i).copied());
    let at = |bone: usize| place(bone).map(|k| (position(changes[k].1), qnorm(orientation(changes[k].1))));
    let (Some(l), Some(r)) = (at(wrists[0]), at(wrists[1])) else { return };
    let mut writes = Vec::new();
    for (rig, here, there) in [(left, l, r), (right, r, l)] {
        for &(i, j, axes) in &rig.pairs {
            let Some((k, (p, q))) = place(i).zip(at(j)) else { continue };
            let v = qrot(conj(there.1), sub(p, there.0));
            let q = mirrored(qmul(conj(there.1), q));
            writes.push((k, add(here.0, qrot(here.1, [v[0], v[1], -v[2]])), qnorm(qmul(here.1, qmul(q, axes)))));
        }
    }
    for (k, p, q) in writes {
        let bone = &mut changes[k].1;
        let mut next = *bone;
        next[..4].copy_from_slice(&qblend(orientation(*bone), q, w));
        next[4..7].copy_from_slice(&add(scale(position(*bone), 1.0 - w), scale(p, w)));
        if valid(next) {
            *bone = next;
        }
    }
}

/// Replaces the animated fingers in `changes` by the weapon poses in force. `index` maps a
/// bone to its entry; `wrists` are the bones of both hands.
pub(super) fn pose_fingers(rigs: &[Option<FingerRig>; 2], wrists: [usize; 2], index: impl Fn(usize) -> Option<usize>, changes: &mut [(usize, Bone)]) {
    static WEIGHT: Mutex<[f32; 2]> = Mutex::new([0.0; 2]);
    static LAST: Mutex<[Option<Fingers>; 2]> = Mutex::new([None, None]);
    if vr::weapon_fingers() == 0 && vr::hand_fingers() == 0 {
        return;
    }
    let wanted = *HANDS.lock().unwrap_or_else(|e| e.into_inner());
    let mut weight = WEIGHT.lock().unwrap_or_else(|e| e.into_inner());
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let places: HashMap<usize, usize> = changes.iter().enumerate().map(|(k, (idx, _))| (*idx, k)).collect();
    for side in 0..2 {
        let now = wanted[side].filter(|(_, at)| at.elapsed() < Duration::from_millis(150)).map(|(p, _)| p);
        weight[side] = (weight[side] + if now.is_some() { 0.15 } else { -0.15 }).clamp(0.0, 1.0);
        if let Some(to) = now {
            // Between two poses (support to magazine) the fingers move, they do not jump.
            last[side] = Some(last[side].filter(|_| weight[side] > 0.2).map_or(to, |from| {
                std::array::from_fn(|f| std::array::from_fn(|k| from[f][k] + (to[f][k] - from[f][k]) * 0.35))
            }));
        }
        let (Some(rig), Some(pose), true) = (&rigs[side], last[side], weight[side] > 0.01) else { continue };
        let place = |bone: usize| index(bone).and_then(|i| places.get(&i).copied());
        let at = |bone: usize| place(bone).map(|k| (position(changes[k].1), orientation(changes[k].1)));
        let Some(wrist) = at(wrists[side]) else { continue };
        let posed = fingers(rig, side == 1, wrist, at, &pose);
        let writes: Vec<(usize, V, Q)> = posed.into_iter().filter_map(|(b, (p, q))| Some((place(b)?, p, q))).collect();
        for (k, p, q) in writes {
            let bone = &mut changes[k].1;
            let (was_p, was_q) = (position(*bone), orientation(*bone));
            let w = weight[side];
            let mut next = *bone;
            next[..4].copy_from_slice(&qblend(was_q, q, w));
            next[4..7].copy_from_slice(&add(scale(was_p, 1.0 - w), scale(p, w)));
            if valid(next) {
                *bone = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn near(a: V, b: V, by: f32) {
        assert!(length(sub(a, b)) < by, "{a:?} != {b:?}");
    }
    fn pistol() -> Mech {
        Mech { seat: [-0.01, 0.0, -0.02], up: unit([0.29, 0.0, 0.957]).unwrap(), travel: 0.10, slide: Some([0.0, 0.0, 0.03]), pistol: true, drum: None, tube: false, pump: false, bolt: false, single: false }
    }
    fn input(now: Instant) -> Input {
        Input { now, left: Some(([0.3, 0.3, -0.5], UNTURNED)), at_belt: false, trigger: 0.0, button: false, clip: 5, total: 40, max: 17, down: [0.0, 0.0, -1.0], turning: [0.0; 3], holds: USUAL_HOLDS, whole: false, pumped: true, bolted: 2, guided: false, eager: false }
    }
    /// The wrist that holds a magazine upright `below` its seat and `aside` of it.
    fn wrist_for(m: &Mech, below: f32, aside: f32) -> (V, Q) {
        let (turn, off) = in_hand(m, &USUAL_HOLDS);
        let q = conj(turn);
        (sub(add(sub(m.seat, scale(m.up, below)), [0.0, aside, 0.0]), qrot(q, off)), q)
    }

    #[test]
    fn a_magazine_falls_to_the_ground_and_stays_there() {
        let drop = Drop { at: [5.0, 6.0, 11.2], up: [0.2, 0.1, 0.97], side: [0.1, 0.9, -0.1], ground: 10.0 };
        let (at, up, side) = drop.after(0.0);
        assert!(length(sub(at, drop.at)) < 1e-4 && up == drop.up && side == drop.side);
        assert!(drop.after(0.3).0[2] > 10.6);
        for t in [0.5, 0.55, 0.7, 3.0, 19.0] {
            let (at, up, side) = drop.after(t);
            assert!((10.0..10.1).contains(&at[2]), "{t} {at:?}");
            // On its side.
            assert!(up[2].abs() < 1e-3 && side[2] < -0.999, "{up:?} {side:?}");
        }
        assert_eq!(drop.after(5.0), drop.after(9.0));
    }

    #[test]
    fn the_title_is_silent_only_for_the_gun_that_was_just_worked_by_hand() {
        let worked = (7, 500);
        assert!(CYCLES.iter().all(|&c| twice(7, 0xFFFF_FFFF_0000_0000 | u64::from(c), worked, 400)));
        assert!(!twice(7, u64::from(CYCLES[0]), worked, 500) && !twice(8, u64::from(CYCLES[0]), worked, 400));
        assert!(!twice(7, 1, worked, 400) && !twice(0, u64::from(CYCLES[0]), (0, 500), 400));
    }

    #[test]
    fn every_weapon_has_its_poses() {
        let all = parse_specs(include_str!("weapon_poses.txt"));
        assert_eq!(all.len(), 53);
        assert!(all[&0x362c_337e].pistol && all[&0x362c_337e].box_magazine);
        assert_eq!(all.values().filter(|s| s.box_magazine).count(), 36);
        assert_eq!(all.values().filter(|s| s.cylinder).count(), 5);
    }

    #[test]
    fn a_magazine_is_dropped_taken_pushed_in_and_the_slide_let_go() {
        for m in [pistol(), Mech { pistol: false, travel: 0.15, ..pistol() }] {
            let mut s = Reload::default();
            let t0 = Instant::now();
            let at = |ms: u64| t0 + Duration::from_millis(ms);
            // Untouched weapons are left alone.
            let o = s.step(&m, &input(t0));
            assert!(o.mag.is_none() && o.slide == 0.0 && !o.busy && o.events.is_empty());
            // Out, and it falls.
            let o = s.step(&m, &Input { button: true, clip: 0, ..input(at(20)) });
            assert_eq!(o.events, [Event::Eject]);
            let o = s.step(&m, &Input { button: true, clip: 0, ..input(at(220)) });
            assert!(o.events.is_empty() && o.mag.unwrap().1[2] < m.seat[2] - m.travel * 0.9 - 0.15);
            let o = s.step(&m, &Input { clip: 0, ..input(at(900)) });
            assert_eq!(o.mag.unwrap().2, 0.0);
            // The trigger away from the belt takes nothing; without rounds left neither.
            s.step(&m, &Input { trigger: 1.0, clip: 0, ..input(at(920)) });
            assert_eq!(s.mag, Mag::Out);
            s.step(&m, &Input { clip: 0, ..input(at(940)) });
            s.step(&m, &Input { trigger: 1.0, at_belt: true, clip: 0, total: 0, ..input(at(960)) });
            assert_eq!(s.mag, Mag::Out);
            s.step(&m, &Input { clip: 0, ..input(at(980)) });
            let held = |ms, left| Input { trigger: 1.0, clip: 0, left: Some(left), ..input(at(ms)) };
            let o = s.step(&m, &Input { at_belt: true, ..held(1000, ([0.0, 0.3, -0.6], UNTURNED)) });
            assert!(o.events == [Event::Take] && o.busy);
            // Beside the well it does not go in; under it, it does, along the rail.
            s.step(&m, &held(1020, wrist_for(&m, m.travel, 0.07)));
            assert_eq!(s.mag, Mag::Hand);
            let o = s.step(&m, &held(1040, wrist_for(&m, m.travel, 0.03)));
            assert_eq!(o.events, [Event::Enter]);
            let o = s.step(&m, &held(1060, wrist_for(&m, m.travel * 0.5, 0.05)));
            assert!(matches!(s.mag, Mag::Rail(t) if (t - 0.5).abs() < 0.02));
            near(o.mag.unwrap().1, sub(m.seat, scale(m.up, m.travel * 0.5)), 0.002);
            // The hand stays on the magazine.
            near(o.left.unwrap().0, sub(wrist_for(&m, m.travel * 0.5, 0.0).0, scale(m.up, slid(&m, 0.5))), 0.002);
            // Home: with an empty chamber it still has to be racked.
            let o = s.step(&m, &held(1080, wrist_for(&m, 0.0, 0.0)));
            assert!(o.events == [Event::Seat] && s.rack && o.slide == 1.0);
            s.step(&m, &Input { clip: 0, ..input(at(1100)) });
            let on = (sub(m.slide.unwrap(), LEFT_PALM), UNTURNED);
            let o = s.step(&m, &held(1120, on));
            assert!(o.busy && o.slide == 1.0);
            let o = s.step(&m, &Input { clip: 0, ..input(at(1140)) });
            assert_eq!(o.events, [Event::Shut, Event::Fill]);
            let o = s.step(&m, &Input { clip: 17, ..input(at(1160)) });
            assert!(!o.busy && o.slide == 0.0 && o.mag == Some((UNTURNED, m.seat, 1.0)));
        }
    }

    #[test]
    fn a_guided_magazine_is_drawn_to_its_well_and_goes_home_by_itself() {
        for m in [pistol(), Mech { pistol: false, travel: 0.15, ..pistol() }] {
            let mut s = Reload::default();
            let t0 = Instant::now();
            let at = |ms: u64| t0 + Duration::from_millis(ms);
            let held = |ms, left| Input { trigger: 1.0, clip: 0, guided: true, left: Some(left), ..input(at(ms)) };
            // With rounds left the belt gives nothing until the button; empty, the old one goes by itself.
            let belt = ([0.0, 0.3, -0.6], UNTURNED);
            assert!(s.step(&m, &Input { at_belt: true, clip: 3, ..held(0, belt) }).events.is_empty());
            s.step(&m, &Input { trigger: 0.0, ..held(10, belt) });
            let o = s.step(&m, &Input { at_belt: true, ..held(20, belt) });
            assert!(o.events == [Event::Eject, Event::Take] && o.left.is_none());
            // From far away the hand is its own; closer it bends to the well without a jump.
            let mut before: Option<(V, V)> = None;
            let mut ms = 20;
            for step in 0..75 {
                ms += 10;
                let below = m.travel + 0.20 - step as f32 * 0.003;
                let raw = wrist_for(&m, below, 0.06);
                let o = s.step(&m, &held(ms, raw));
                let now = (o.mag.unwrap().1, o.left.map_or(raw.0, |l| l.0));
                if step == 0 {
                    assert!(o.left.is_none());
                }
                if let Some(b) = before {
                    assert!(length(sub(now.0, b.0)) < 0.018 && length(sub(now.1, b.1)) < 0.018, "{step} {b:?} {now:?}");
                }
                before = Some(now);
            }
            assert!(matches!(s.mag, Mag::Rail(_)), "{:?}", s.mag);
            // Past its middle it goes home, the hand with it, and that is all.
            let o = s.step(&m, &held(1000, wrist_for(&m, m.travel * 0.35, 0.05)));
            assert!(o.events == [Event::Seat] && s.rack && o.busy);
            let o = s.step(&m, &held(1035, wrist_for(&m, m.travel * 0.35, 0.05)));
            assert!(o.events.is_empty() && o.busy);
            near(o.mag.unwrap().1, sub(m.seat, scale(m.up, m.travel * 0.175)), 0.003);
            let o = s.step(&m, &held(1100, wrist_for(&m, m.travel * 0.35, 0.05)));
            assert!(!o.busy && o.left.is_none() && o.mag == Some((UNTURNED, m.seat, 1.0)));
            // Pushed in so fast that no image shows it in the mouth. From the side it stays out.
            for (from, seats) in [(m.travel + 0.05, true), (m.travel * 0.2, false)] {
                let mut s = Reload { mag: Mag::Hand, was_trigger: true, ..Reload::default() };
                let aside = if seats { 0.02 } else { 0.12 };
                s.step(&m, &held(1200, wrist_for(&m, from, aside)));
                let o = s.step(&m, &held(1220, wrist_for(&m, m.travel * 0.1, 0.03)));
                assert_eq!(o.events.contains(&Event::Seat), seats);
            }
            // Let go of in the well it goes home too, just inside it falls.
            for (below, seated) in [(0.6, true), (0.9, false)] {
                let mut s = Reload { mag: Mag::Rail(0.1), was_trigger: true, ..Reload::default() };
                let left = wrist_for(&m, m.travel * below, 0.0);
                s.step(&m, &held(2000, left));
                let o = s.step(&m, &Input { trigger: 0.0, clip: 1, ..held(2010, left) });
                assert_eq!(o.events == [Event::Seat, Event::Fill], seated);
                assert_eq!(matches!(s.mag, Mag::Falling(..)), !seated);
            }
            // Beside the weapon, or upside down, it stays in the hand.
            let mut s = Reload { mag: Mag::Hand, was_trigger: true, ..Reload::default() };
            s.step(&m, &held(3000, wrist_for(&m, m.travel, 0.09)));
            assert_eq!(s.mag, Mag::Hand);
        }
        near(qrot(partly(turn_about([0.0, 0.0, 1.0], 90.0), 0.5), [1.0, 0.0, 0.0]), unit([1.0, 1.0, 0.0]).unwrap(), 1e-4);
    }

    #[test]
    fn a_round_in_the_chamber_needs_no_rack_and_the_button_frees_the_slide() {
        let m = pistol();
        let t0 = Instant::now();
        let mut s = Reload { mag: Mag::Hand, was_trigger: true, ..Reload::default() };
        let held = |clip, below| Input { trigger: 1.0, clip, left: Some(wrist_for(&m, below, 0.0)), ..input(t0) };
        s.step(&m, &held(1, 0.1));
        assert_eq!(s.step(&m, &held(1, 0.0)).events, [Event::Seat, Event::Fill]);
        let mut s = Reload { rack: true, ..Reload::default() };
        assert_eq!(s.step(&m, &Input { button: true, clip: 0, ..input(t0) }).events, [Event::Rack, Event::Fill]);
        // A loaded weapon's slide follows the hand and goes back; no round is spent.
        let mut s = Reload::default();
        let on = |back: f32| Input { trigger: 1.0, left: Some((sub(sub(m.slide.unwrap(), LEFT_PALM), [back, 0.0, 0.0]), UNTURNED)), ..input(t0) };
        assert_eq!(s.step(&m, &on(0.0)).slide, 0.0);
        let o = s.step(&m, &on(0.024));
        assert!((o.slide - 0.5).abs() < 0.01 && o.busy);
        let o = s.step(&m, &on(0.10));
        assert_eq!(o.events, [Event::Rack]);
        near(o.left.unwrap().0, on(0.048).left.unwrap().0, 1e-4);
        let o = s.step(&m, &input(t0));
        assert!(o.events == [Event::Shut] && o.slide == 0.0);
        // Letting go of a magazine drops it.
        let mut s = Reload { mag: Mag::Hand, was_trigger: true, ..Reload::default() };
        s.step(&m, &input(t0));
        assert!(matches!(s.mag, Mag::Falling(..)));
    }

    #[test]
    fn a_revolver_takes_its_rounds_one_at_a_time() {
        let seat = [0.02, 0.0, 0.02];
        let chambers = std::array::from_fn(|n| {
            let a = (n as f32 * 60.0).to_radians();
            add(seat, [0.0, 0.013 * a.sin(), 0.013 * a.cos()])
        });
        let drum = Drum { way: ([1.0, 0.0, 0.0], -85.0), hinge: [0.02, 0.0, -0.01], chambers, count: 6 };
        let m = Mech { seat, up: [1.0, 0.0, 0.0], travel: 0.04, slide: Some(seat), pistol: true, drum: Some(drum), tube: false, pump: false, bolt: false, single: false };
        // Open, the cylinder is at the weapon's left side.
        let side = drum.swung(seat, 1.0);
        assert!(side[1] > 0.025 && side[2] < 0.0);
        let mut s = Reload::default();
        let t0 = Instant::now();
        let mut ms = 0;
        let mut next = |s: &mut Reload, i: &dyn Fn(Input) -> Input| {
            ms += 20;
            s.step(&m, &i(Input { clip: 0, max: 6, ..input(t0 + Duration::from_millis(ms)) }))
        };
        // Untouched, its rounds are the title's; empty and closed it stays closed.
        let o = next(&mut s, &|i| i);
        assert!(o.loaded == -1 && o.slide == 0.0);
        let o = next(&mut s, &|i| Input { button: true, ..i });
        assert!(o.events == [Event::Eject] && o.emptied && o.mag.is_some());
        for _ in 0..40 {
            next(&mut s, &|i| i);
        }
        assert!(s.open == 1.0 && s.mag == Mag::Out && !s.emptied);
        let (turn, off) = in_hand(&m, &USUAL_HOLDS);
        let q = qmul(drum.turn(1.0), conj(turn));
        let hold = |n: usize, back: f32| Some((sub(sub(drum.swung(chambers[n], 1.0), [back, 0.0, 0.0]), qrot(q, off)), q));
        for n in 0..2 {
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, at_belt: true, ..i }).events, [Event::Take]);
            let o = next(&mut s, &|i| Input { trigger: 1.0, left: hold(n, 0.045), ..i });
            assert!(o.events == [Event::Enter] && o.busy && o.loaded == n as i32);
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, left: hold(n, 0.0), ..i }).events, [Event::Seat]);
            assert_eq!(s.loaded, n as i32 + 1);
            // The same squeeze takes no second round.
            assert!(next(&mut s, &|i| Input { trigger: 1.0, at_belt: true, ..i }).events.is_empty());
            next(&mut s, &|i| i);
        }
        // No more than there are.
        assert!(next(&mut s, &|i| Input { trigger: 1.0, at_belt: true, total: 2, ..i }).events.is_empty());
        next(&mut s, &|i| i);
        // Closed by the hand, with the two that are in.
        let push = Some((sub(drum.swung(seat, 1.0), LEFT_PALM), UNTURNED));
        assert!(next(&mut s, &|i| Input { trigger: 1.0, left: push, ..i }).busy);
        assert_eq!(next(&mut s, &|i| Input { left: push, ..i }).events, [Event::Rack, Event::Fill]);
        for _ in 0..10 {
            next(&mut s, &|i| Input { clip: 2, ..i });
        }
        let o = next(&mut s, &|i| Input { clip: 2, ..i });
        assert!(o.slide == 0.0 && o.loaded == 2 && !o.busy);
    }

    #[test]
    fn a_revolver_takes_all_its_rounds_together() {
        let seat = [0.05, 0.0, 0.02];
        let chambers = std::array::from_fn(|n| {
            let a = (n as f32 * 60.0).to_radians();
            [0.02, 0.013 * a.sin(), 0.02 + 0.013 * a.cos()]
        });
        let drum = Drum { way: ([1.0, 0.0, 0.0], -85.0), hinge: [0.02, 0.0, -0.01], chambers, count: 6 };
        near(drum.middle(), [0.02, 0.0, 0.02], 1e-5);
        let m = Mech { seat, up: [1.0, 0.0, 0.0], travel: 0.04, slide: Some(seat), pistol: true, drum: Some(drum), tube: false, pump: false, bolt: false, single: false };
        let (turn, off) = in_hand(&m, &USUAL_HOLDS);
        let off = add(off, scale(qrot(turn, m.up), 0.016));
        let q = qmul(drum.turn(1.0), conj(turn));
        // A full load, then the last four there are.
        for (total, some) in [(40, 6), (4, 4)] {
            let mut s = Reload::default();
            let t0 = Instant::now();
            let mut ms = 0;
            let mut next = |s: &mut Reload, i: &dyn Fn(Input) -> Input| {
                ms += 20;
                s.step(&m, &i(Input { clip: 0, max: 6, total, whole: true, ..input(t0 + Duration::from_millis(ms)) }))
            };
            next(&mut s, &|i| Input { button: true, ..i });
            for _ in 0..40 {
                next(&mut s, &|i| i);
            }
            let hold = |back: f32| Some((sub(sub(drum.swung(drum.middle(), 1.0), [back, 0.0, 0.0]), qrot(q, off)), q));
            let o = next(&mut s, &|i| Input { trigger: 1.0, at_belt: true, ..i });
            assert!(o.events == [Event::Take] && o.carry == some);
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, left: hold(0.045), ..i }).events, [Event::Enter]);
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, left: hold(0.0), ..i }).events, [Event::Seat]);
            assert_eq!(s.loaded, some);
            next(&mut s, &|i| i);
            assert!(next(&mut s, &|i| Input { trigger: 1.0, at_belt: true, ..i }).events.is_empty());
            next(&mut s, &|i| i);
            assert_eq!(next(&mut s, &|i| Input { button: true, ..i }).events, [Event::Rack, Event::Fill]);
        }
    }

    #[test]
    fn a_shotgun_that_tips_takes_two_shells_along_its_barrels() {
        let points = [Point { part: 0, first: true, name: "wpn_root".into(), at: [0.0; 3] }, Point { part: 0, first: false, name: "wpn_vfx_eject".into(), at: [0.07, -0.02, 0.05] }];
        let m = mech(&points, spec(0x6ee1_85ac).unwrap()).unwrap();
        let drum = m.drum.unwrap();
        assert!(m.tips() && drum.count == 2);
        // Open, the muzzle is down and the breech up.
        let down = qrot(drum.turn(1.0), [1.0, 0.0, 0.0]);
        assert!(down[2] < -0.4 && drum.swung(drum.chambers[0], 1.0)[2] > 0.05);
        let mut s = Reload::default();
        let t0 = Instant::now();
        let mut ms = 0;
        let mut next = |s: &mut Reload, i: &dyn Fn(Input) -> Input| {
            ms += 20;
            s.step(&m, &i(Input { clip: 0, max: 2, ..input(t0 + Duration::from_millis(ms)) }))
        };
        next(&mut s, &|i| Input { button: true, ..i });
        for _ in 0..40 {
            next(&mut s, &|i| i);
        }
        let (turn, off) = in_hand(&m, &USUAL_HOLDS);
        let q = qmul(drum.turn(1.0), conj(turn));
        let hold = |n: usize, back: f32| Some((sub(sub(drum.swung(drum.chambers[n], 1.0), scale(down, back)), qrot(q, off)), q));
        for n in 0..2 {
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, at_belt: true, ..i }).events, [Event::Take]);
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, left: hold(n, 0.05), ..i }).events, [Event::Enter]);
            assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, left: hold(n, 0.0), ..i }).events, [Event::Seat]);
            next(&mut s, &|i| i);
        }
        // The left hand takes the barrels ahead and lifts them shut.
        let ahead = |open: f32| Some((sub(drum.swung(add(m.seat, [0.15, 0.0, 0.0]), open), LEFT_PALM), UNTURNED));
        assert!(next(&mut s, &|i| Input { trigger: 1.0, left: ahead(1.0), ..i }).busy);
        let o = next(&mut s, &|i| Input { trigger: 1.0, left: ahead(0.6), ..i });
        assert!(o.events.is_empty() && (0.3..0.7).contains(&o.slide), "{o:?}");
        assert_eq!(next(&mut s, &|i| Input { trigger: 1.0, left: ahead(0.0), ..i }).events, [Event::Rack, Event::Fill]);
        assert_eq!(s.loaded, 2);
    }

    #[test]
    fn a_flick_throws_it_shut_once_something_is_in_it() {
        let turn = turn_about([1.0, 0.0, 0.0], 20.0);
        near(turned_by(qmul(turn_about([0.0, 0.0, 1.0], 70.0), UNTURNED), qmul(turn_about([0.0, 0.0, 1.0], 70.0), turn), 0.05), [400.0, 0.0, 0.0], 0.5);
        let points = [
            Point { part: 0, first: true, name: "wpn_root".into(), at: [0.0; 3] },
            Point { part: 0, first: false, name: "wpn_loc_ammo_01".into(), at: [0.07, 0.0, 0.05] },
        ];
        let m = mech(&points, spec(0x9a60_5b86).unwrap()).unwrap();
        assert_eq!(m.drum.unwrap().count, 1, "the launcher takes one");
        for (loaded, turning, shut) in [(1, [0.0, 400.0, 0.0], true), (1, [0.0, -400.0, 0.0], true), (1, [400.0, 0.0, 0.0], false), (0, [0.0, 400.0, 0.0], false)] {
            let t0 = Instant::now();
            let mut s = Reload { out: true, open: 1.0, loaded, mag: Mag::Out, ..Reload::default() };
            let all: Vec<_> = (0..6u64).flat_map(|n| s.step(&m, &Input { clip: 0, max: 1, turning, ..input(t0 + Duration::from_millis(20 * n)) }).events).collect();
            assert_eq!(all == [Event::Rack, Event::Fill], shut, "{loaded} {turning:?} {all:?}");
        }
    }

    #[test]
    fn a_tube_takes_shells_and_its_pump_loads_the_first() {
        let points = [Point { part: 0, first: true, name: "wpn_root".into(), at: [0.0; 3] }, Point { part: 0, first: false, name: "wpn_vfx_eject".into(), at: [0.07, -0.02, 0.05] }];
        let m = mech(&points, spec(0xf238_661c).unwrap()).unwrap();
        assert!(m.tube && m.seat[2] < 0.02 && m.slide.unwrap()[0] > 0.2);
        let mut s = Reload::default();
        let t0 = Instant::now();
        let mut ms = 0;
        let mut next = |s: &mut Reload, clip: i32, i: &dyn Fn(Input) -> Input| {
            ms += 20;
            s.step(&m, &i(Input { clip, max: 5, ..input(t0 + Duration::from_millis(ms)) }))
        };
        let (turn, off) = in_hand(&m, &USUAL_HOLDS);
        let q = conj(turn);
        let hold = |back: f32| Some((sub(sub(m.seat, [back, 0.0, 0.0]), qrot(q, off)), q));
        // Untouched, the shell is the title's.
        assert!(next(&mut s, 0, &|i| i).mag.is_none());
        for n in 1..=2 {
            assert_eq!(next(&mut s, 0, &|i| Input { trigger: 1.0, at_belt: true, ..i }).events, [Event::Take]);
            assert_eq!(next(&mut s, 0, &|i| Input { trigger: 1.0, left: hold(0.045), ..i }).events, [Event::Enter]);
            assert_eq!(next(&mut s, 0, &|i| Input { trigger: 1.0, left: hold(0.0), ..i }).events, [Event::Seat]);
            assert!(s.loaded == n && s.rack);
            next(&mut s, 0, &|i| i);
        }
        // Back and ahead again with the left hand.
        let pump = |back: f32| Some((sub(sub(m.slide.unwrap(), LEFT_PALM), [back, 0.0, 0.0]), UNTURNED));
        assert!(!next(&mut s, 0, &|i| Input { trigger: 1.0, left: pump(0.0), ..i }).busy && s.on_slide.is_some());
        let o = next(&mut s, 0, &|i| Input { trigger: 1.0, left: pump(0.08), ..i });
        assert!(o.slide > 0.9 && o.events == [Event::Rack]);
        assert_eq!(next(&mut s, 0, &|i| Input { trigger: 1.0, left: pump(0.0), ..i }).events, [Event::Shut, Event::Fill]);
        next(&mut s, 2, &|i| i);
        // With shells in it another goes in without the pump, until it is full.
        next(&mut s, 2, &|i| Input { trigger: 1.0, at_belt: true, ..i });
        next(&mut s, 2, &|i| Input { trigger: 1.0, left: hold(0.045), ..i });
        assert_eq!(next(&mut s, 2, &|i| Input { trigger: 1.0, left: hold(0.0), ..i }).events, [Event::Seat, Event::Fill]);
        assert_eq!(s.loaded, 3);
        next(&mut s, 5, &|i| i);
        assert!(next(&mut s, 5, &|i| Input { trigger: 1.0, at_belt: true, ..i }).events.is_empty());
        next(&mut s, 5, &|i| i);
        // A pump gun has nothing to fire after a shot until it is pumped, with both hands on it.
        let m = Mech { pump: true, ..m };
        let mut next = |s: &mut Reload, clip: i32, left: Option<(V, Q)>| {
            ms += 20;
            s.step(&m, &Input { clip, max: 5, trigger: 1.0, left, ..input(t0 + Duration::from_millis(ms)) }).events
        };
        assert!(next(&mut s, 5, pump(0.0)).is_empty());
        assert_eq!(next(&mut s, 4, pump(0.0)), [Event::Hold]);
        assert!(s.loaded == 4 && next(&mut s, 0, pump(0.0)).is_empty());
        assert_eq!(next(&mut s, 0, pump(0.07)), [Event::Rack]);
        assert_eq!(next(&mut s, 0, pump(0.0)), [Event::Shut, Event::Fill]);
        assert!(s.loaded == 4 && next(&mut s, 4, pump(0.0)).is_empty() && !s.rack);
        assert_eq!(next(&mut s, 3, pump(0.0)), [Event::Hold]);
    }

    #[test]
    fn every_step_of_a_reload_is_heard() {
        for works in [Works::Slide, Works::Bolt, Works::Pump, Works::Cylinder, Works::Breaks] {
            for event in [Event::Eject, Event::Take, Event::Seat, Event::Rack, Event::Shut] {
                assert!(!sounds(event, &[event], works).is_empty(), "{works:?} {event:?}");
            }
            assert!(sounds(Event::Fill, &[Event::Fill], works).is_empty());
        }
        // Let go of by the button it only goes forward.
        for works in [Works::Slide, Works::Bolt, Works::Pump] {
            assert_eq!(sounds(Event::Rack, &[Event::Rack, Event::Fill], works), sounds(Event::Shut, &[Event::Shut], works));
        }
    }

    #[test]
    fn rounds_go_into_an_inner_magazine_past_the_open_bolt() {
        for eager in [false, true] {
            let m = Mech { seat: [-0.158, 0.0, -0.005], up: PORT, travel: 0.060, slide: Some([-0.225, 0.0, 0.007]), pistol: false, bolt: true, single: true, ..pistol() };
            let t0 = Instant::now();
            let mut ms = 0;
            let at = |palm: V, turn: Q| Some((sub(palm, qrot(turn, LEFT_PALM)), turn));
            let mut next = |s: &mut Reload, clip: i32, trigger: f32, at_belt: bool, left: Option<(V, Q)>| {
                ms += 20;
                s.step(&m, &Input { clip, max: 5, trigger, left, at_belt, bolted: 2, guided: true, eager, ..input(t0 + Duration::from_millis(ms)) })
            };
            let mut s = Reload::default();
            let (bolt, away) = (m.slide.unwrap(), at([0.0, 0.6, -0.5], UNTURNED));
            next(&mut s, 1, 0.0, false, away);
            // Empty: nothing opens by itself, and the belt gives nothing before the bolt is drawn.
            for _ in 0..40 {
                let o = next(&mut s, 0, 0.0, false, away);
                assert!(o.events.is_empty() && o.slide == 0.0);
            }
            assert!(next(&mut s, 0, 1.0, true, away).events.is_empty());
            next(&mut s, 0, 0.0, false, at(bolt, UNTURNED));
            next(&mut s, 0, 1.0, false, at(bolt, UNTURNED));
            assert_eq!(next(&mut s, 0, 1.0, false, at(add(bolt, [-0.10, 0.0, 0.0]), UNTURNED)).events, [Event::Rack, Event::Eject]);
            // It stays open when the hand goes for a round.
            for _ in 0..40 {
                let o = next(&mut s, 0, 0.0, false, away);
                assert!(o.events.is_empty() && o.slide == 1.0);
            }
            // The palm looks down over the breech, the fingers ahead.
            let over = qfrom_columns([1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, -1.0]);
            let (_, off) = in_hand(&m, &USUAL_HOLDS);
            let above = |h: f32| Some((sub(sub(m.seat, scale(m.up, h)), qrot(over, off)), over));
            next(&mut s, 0, 0.0, true, above(0.20));
            assert_eq!(next(&mut s, 0, 1.0, true, above(0.20)).events, [Event::Take]);
            let mut events = Vec::new();
            for step in 0..10 {
                let o = next(&mut s, 0, 1.0, false, above(0.20 - 0.02 * step as f32));
                assert!(o.slide == 1.0);
                events.extend(o.events);
            }
            assert!(events.contains(&Event::Seat) && !events.contains(&Event::Fill), "{events:?}");
            // Loaded once the hand shuts it.
            let back = add(bolt, [-0.10, 0.0, 0.0]);
            let o = next(&mut s, 0, 0.0, false, at(back, UNTURNED));
            assert!(o.slide == 1.0);
            assert_eq!(next(&mut s, 0, 1.0, false, at(back, UNTURNED)).events, [Event::Rack]);
            assert_eq!(next(&mut s, 0, 1.0, false, at(bolt, UNTURNED)).events, [Event::Shut, Event::Fill]);
            let o = next(&mut s, 5, 0.0, false, away);
            assert!(o.events.is_empty() && o.slide == 0.0);
        }
    }

    #[test]
    fn a_bolt_is_worked_after_each_shot() {
        let m = Mech { pistol: false, bolt: true, ..pistol() };
        let t0 = Instant::now();
        let mut ms = 0;
        let mut next = |s: &mut Reload, clip: i32, trigger: f32, back: f32| {
            ms += 20;
            let left = Some((sub(sub(m.slide.unwrap(), LEFT_PALM), [back, 0.0, 0.0]), UNTURNED));
            s.step(&m, &Input { clip, max: 5, trigger, left, ..input(t0 + Duration::from_millis(ms)) })
        };
        let mut s = Reload::default();
        assert!(next(&mut s, 5, 0.0, 0.0).events.is_empty());
        assert_eq!(next(&mut s, 4, 0.0, 0.0).events, [Event::Hold]);
        // Shut until the hand takes it. A little is not enough.
        let o = next(&mut s, 0, 0.0, 0.0);
        assert!(o.events.is_empty() && o.slide == 0.0 && !o.busy);
        assert!(next(&mut s, 0, 1.0, 0.0).busy && next(&mut s, 0, 1.0, 0.05).slide > 0.4);
        assert!(next(&mut s, 0, 0.0, 0.05).events.is_empty() && s.rack);
        // Back, and home with the hand still on it.
        next(&mut s, 0, 1.0, 0.0);
        let o = next(&mut s, 0, 1.0, 0.10);
        assert!(o.events == [Event::Rack] && o.slide == 1.0);
        assert_eq!(next(&mut s, 0, 1.0, 0.0).events, [Event::Shut, Event::Fill]);
        assert!(s.loaded == 4 && !s.rack && next(&mut s, 4, 1.0, 0.0).events.is_empty() && s.loaded == 0);
        next(&mut s, 4, 0.0, 0.0);
        // Back, and let go of.
        assert_eq!(next(&mut s, 3, 0.0, 0.0).events, [Event::Hold]);
        next(&mut s, 0, 1.0, 0.0);
        next(&mut s, 0, 1.0, 0.10);
        assert_eq!(next(&mut s, 0, 0.0, 0.10).events, [Event::Shut, Event::Fill]);
        assert!(s.loaded == 3 && next(&mut s, 3, 0.0, 0.0).slide == 0.0);
        // Loaded by the title in between there is nothing left to do.
        assert_eq!(next(&mut s, 2, 0.0, 0.0).events, [Event::Hold]);
        assert!(next(&mut s, 5, 0.0, 0.0).events.is_empty() && !s.rack && s.loaded == 0);
        // Nothing is held back where the title works it, nor after the last round.
        let mut s = Reload::default();
        for clip in [5, 4] {
            assert!(s.step(&m, &Input { clip, bolted: 1, ..input(t0) }).events.is_empty());
        }
        let mut s = Reload::default();
        for clip in [1, 0] {
            assert!(next(&mut s, clip, 0.0, 0.0).events.is_empty() && !s.rack);
        }
    }

    #[test]
    fn a_new_magazine_comes_from_the_pocket_and_the_bolt_goes_before_and_after() {
        for bolt in [true, false] {
            let m = Mech { pistol: false, travel: 0.12, bolt, ..pistol() };
            let t0 = Instant::now();
            let mut ms = 0;
            let mut next = |s: &mut Reload, clip: i32, trigger: f32, palm: V| {
                ms += 20;
                let left = Some((sub(palm, LEFT_PALM), UNTURNED));
                s.step(&m, &Input { clip, max: 5, trigger, left, at_belt: palm[2] < -0.4, guided: true, eager: true, bolted: 1, ..input(t0 + Duration::from_millis(ms)) })
            };
            let away = [0.4, 0.2, -0.3];
            let on = |back: f32| sub(m.slide.unwrap(), [back, 0.0, 0.0]);
            let mut s = Reload::default();
            // With rounds in it there is nothing to do.
            let o = next(&mut s, 1, 0.0, away);
            assert!(o.mag.is_none() && o.events.is_empty());
            if bolt {
                // Empty, its bolt has to be drawn.
                for _ in 0..40 {
                    assert!(next(&mut s, 0, 0.0, away).events.is_empty());
                }
                assert!(next(&mut s, 0, 1.0, on(0.0)).busy);
                assert_eq!(next(&mut s, 0, 1.0, on(0.09)).events, [Event::Rack, Event::Eject]);
                assert_eq!(next(&mut s, 0, 0.0, on(0.09)).events, [Event::Shut]);
            } else {
                // Others let it go by themselves.
                let events: Vec<_> = (0..20).flat_map(|_| next(&mut s, 0, 0.0, away).events).collect();
                assert_eq!(events, [Event::Eject]);
            }
            for _ in 0..40 {
                next(&mut s, 0, 0.0, away);
            }
            // Nothing hangs under the weapon, and a hand there takes nothing.
            let o = next(&mut s, 0, 0.0, away);
            assert!(o.mag.is_some_and(|m| m.2 == 0.0));
            let at = |up: f32| add(add(m.below(), [0.05, 0.10, -0.05]), scale(m.up, up));
            assert!(next(&mut s, 0, 1.0, at(0.0)).events.is_empty());
            next(&mut s, 0, 0.0, away);
            let pocket = [0.1, 0.1, -0.5];
            next(&mut s, 0, 0.0, pocket);
            let o = next(&mut s, 0, 1.0, pocket);
            assert!(o.events == [Event::Take] && o.busy);
            assert!(!next(&mut s, 0, 1.0, at(-0.15)).events.contains(&Event::Seat));
            let o = next(&mut s, 0, 1.0, at(0.07));
            assert!(o.events.contains(&Event::Seat) && s.rack);
            // It flies in, and is home soon.
            assert!(length(sub(o.mag.unwrap().1, m.seat)) > 0.02);
            for _ in 0..8 {
                assert!(next(&mut s, 0, 0.0, at(0.07)).events.is_empty());
            }
            let o = next(&mut s, 0, 0.0, away);
            near(o.mag.unwrap().1, m.seat, 1e-4);
            // The bolt or the slide loads it.
            next(&mut s, 0, 1.0, on(0.0));
            let back = next(&mut s, 0, 1.0, on(0.09)).events;
            let home = next(&mut s, 0, 0.0, on(0.09)).events;
            assert_eq!([back, home].concat(), if bolt { [Event::Rack, Event::Shut, Event::Fill].to_vec() } else { [Event::Shut, Event::Fill].to_vec() });
            next(&mut s, 5, 0.0, away);
            assert!(!s.rack);
            // Changed before it was empty, only a bolt has to be worked again.
            let mut s = Reload { mag: Mag::Hand, was_trigger: true, took: Some(at(0.0)), seen: 1, ..Reload::default() };
            let o = next(&mut s, 1, 1.0, at(0.07));
            assert_eq!(o.events, if bolt { [Event::Seat, Event::Hold] } else { [Event::Seat, Event::Fill] });
            assert_eq!(s.rack, bolt);
            // Loaded by the title in between there is nothing left to do.
            next(&mut s, 0, 0.0, away);
            next(&mut s, 5, 0.0, away);
            assert!(!s.rack);
        }
    }

    #[test]
    fn a_shot_kicks_as_far_as_meant_and_comes_back() {
        let peak = |both: bool, shots: usize| {
            let mut r = Recoil { both, ..Recoil::default() };
            let t0 = Instant::now();
            r.step(t0);
            let (mut up, mut back) = (0f32, 0f32);
            for ms in 1..1500u64 {
                if ms % 80 == 1 && (ms / 80) < shots as u64 {
                    r.shot([10.0, 0.02], false);
                }
                r.step(t0 + Duration::from_millis(ms));
                (up, back) = (up.max(r.at[0]), back.max(r.at[2]));
            }
            assert!(r.at[0].abs() < 0.1);
            (up, back)
        };
        let (up, back) = peak(false, 1);
        assert!((up - 10.0).abs() < 0.6 && (back - 0.02).abs() < 0.0015, "{up} {back}");
        assert!((5.0..6.8).contains(&peak(true, 1).0));
        let (many, _) = peak(false, 10);
        assert!(many > 10.0 && many < 38.1, "{many}");
    }

    #[test]
    fn a_shot_leaves_the_barrel_as_far_as_the_title_meant() {
        let b = Barrel { player: 1, entity: 2, at: [100.3, 50.2, 11.4], ahead: [0.0, 1.0, 0.0], axes: [[0.0; 3]; 3], rear: None, zoom: [3.2, 6.8], pellets: false, when: Instant::now() };
        let (from, to) = along_barrel(&b, [100.0, 50.0, 11.7], [100.0, 150.0, 11.7]).unwrap();
        near(from, b.at, 1e-6);
        near(to, [100.3, 150.2, 11.4], 1e-3);
        assert!(along_barrel(&b, [0.0; 3], [0.0, 100.0, 0.0]).is_none());
        // A pellet keeps its own way, so the spread stays.
        let (_, to) = along_barrel(&Barrel { pellets: true, ..b }, [100.0, 50.0, 11.7], [110.0, 150.0, 11.7]).unwrap();
        assert!((to[0] - b.at[0] - 10.0).abs() < 0.01);
        // The farthest of the points that mark a barrel's end.
        let p = |part, first, name: &str, at| Point { part, first, name: name.into(), at };
        let points = [
            p(0, true, "wpn_root", [0.0; 3]), p(0, false, "wap_barrel", [0.1, 0.0, 0.05]),
            p(1, true, "aap_barrel", [0.0; 3]), p(1, false, "wap_muzzle", [0.3, 0.0, 0.0]), p(1, false, "wpn_vfx_barrel", [0.05, 0.0, 0.0]),
        ];
        near(muzzle(&points).unwrap(), [0.4, 0.0, 0.05], 1e-6);
    }

    #[test]
    fn a_scope_s_rear_lens_is_over_its_rail() {
        let p = |part, first, name: &str, at| Point { part, first, name: name.into(), at };
        let mut points = vec![
            p(0, true, "wpn_root", [0.0; 3]), p(0, false, "wap_receiver", [-0.212, 0.0, 0.0]),
            p(1, true, "aap_receiver", [0.0; 3]), p(1, false, "wap_railmount", [0.024, 0.0, 0.072]),
            p(2, true, "aap_railmount", [0.0; 3]), p(2, false, "wap_rail_optics", [0.090, 0.0, 0.008]),
        ];
        assert!(rear_lens(&points, false).is_none());
        near(rear_lens(&points, true).unwrap(), [-0.218, 0.0, 0.115], 1e-5);
        points.push(p(3, true, "aap_scope", [0.0; 3]));
        near(rear_lens(&points, false).unwrap(), [-0.218, 0.0, 0.115], 1e-5);
        // Without a rail that is known it is where most have it.
        near(rear_lens(&points[..1], true).unwrap(), [-0.22, 0.0, 0.115], 1e-5);
    }

    #[test]
    fn a_hand_is_measured_by_its_own_bones() {
        // A left hand of ordinary size, flat: knuckles from the index to the little finger.
        let finger = |x: f32, y: f32, l: [f32; 3]| {
            let mut at = [x, y, 0.0];
            let mut c = vec![([0.03, y * 0.6, 0.0], UNTURNED), (at, UNTURNED)];
            for d in &l[..2] {
                at[0] += d;
                c.push((at, UNTURNED));
            }
            c
        };
        let thumb = vec![([0.025, 0.030, 0.012], UNTURNED), ([0.060, 0.052, 0.020], UNTURNED), ([0.090, 0.062, 0.024], UNTURNED)];
        let chains = [
            thumb,
            finger(0.092, 0.026, [0.042, 0.025, 0.02]),
            finger(0.094, 0.004, [0.046, 0.028, 0.02]),
            finger(0.088, -0.016, [0.042, 0.026, 0.02]),
            finger(0.078, -0.034, [0.033, 0.020, 0.02]),
        ];
        let (h, pose) = measure(false, &chains).unwrap();
        println!("{h:.3?} {:.0?}", &pose[..2]);
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let tip = |f: usize| {
            let mut c = chains[f].clone();
            bend(false, f == 0, axes, &mut c, pose[f], |_, _, _| {});
            pad(&c).unwrap()
        };
        // The round is clear of all three tips, close to each, with the thumb on the far side.
        let off = [0, 1, 2].map(|f| sub(tip(f), h.pinch));
        println!("{off:.4?}");
        for d in off {
            let gap = d[1].hypot(d[2]);
            assert!((0.010..0.019).contains(&gap), "{gap}");
        }
        assert!(off[1][1] > off[2][1]);
        assert!(off[0][1] * (off[1][1] + off[2][1]) + off[0][2] * (off[1][2] + off[2][2]) < 0.0);
        assert!(h.pinch[2] > 0.02);
        // The fist holds things between the middle fingers and the palm.
        assert!((-0.03..0.01).contains(&h.fist[1]) && (0.02..0.05).contains(&h.fist[2]));
    }

    #[test]
    fn the_fingers_change_hands_as_a_mirror_shows_them() {
        // Both hands at rest are mirror images; the left one's bones have other axes of their own.
        let own = [qnorm([0.2, -0.1, 0.4, 0.9]), UNTURNED];
        let (mut names, mut parents, mut rest) = (vec!["root".to_owned()], vec![-1i16], vec![(UNTURNED, [0.0; 3])]);
        let mut hands = [0; 2];
        for (side, sign) in [(0usize, 1.0f32), (1, -1.0)] {
            let letter = ["l", "r"][side];
            hands[side] = names.len();
            names.push(format!("skel_{letter}_hand"));
            parents.push(0);
            rest.push((UNTURNED, [0.0; 3]));
            for f in 0..5 {
                for j in 0..3 {
                    parents.push(if j == 0 { hands[side] as i16 } else { names.len() as i16 - 1 });
                    names.push(format!("skel_{letter}_finger{f}{j}"));
                    rest.push((own[side], [0.03 * (j + 1) as f32, 0.03 - 0.015 * f as f32, 0.01 * sign]));
                }
            }
        }
        let rigs = [0, 1].map(|side| finger_rig(side, &names, &parents, &rest));
        assert_eq!(rigs.each_ref().map(|r| r.as_ref().unwrap().pairs.len()), [15, 15]);
        // The right index finger bends 40 degrees to its palm, both wrists somewhere else.
        let wrists = [([1.0, 2.0, 3.0], qnorm([0.3, -0.2, 0.5, 0.8])), ([0.4, 1.0, 2.0], qnorm([-0.1, 0.6, 0.2, 0.7]))];
        let bone = |(at, q): (V, Q)| {
            let mut b: Bone = Default::default();
            b[..4].copy_from_slice(&q);
            b[4..7].copy_from_slice(&at);
            b
        };
        let bent = |side: usize, bends: bool, i: usize| {
            let ((q, at), wrist) = (rest[i], wrists[side]);
            let (s, c) = 20f32.to_radians().sin_cos();
            let turn = if bends && names[i].contains("finger1") { [0.0, [-s, s][side], 0.0, c] } else { UNTURNED };
            (add(wrist.0, qrot(wrist.1, qrot(turn, at))), qnorm(qmul(wrist.1, qmul(turn, q))))
        };
        let all = |right_bends: bool| -> Vec<(usize, Bone)> {
            (1..names.len()).map(|i| {
                let side = usize::from(i >= hands[1]);
                (i, bone(bent(side, (side == 1) == right_bends, i)))
            }).collect()
        };
        let mut changes = all(true);
        for _ in 0..8 {
            changes = all(true);
            change_over(&rigs, hands, true, Some, &mut changes);
        }
        for ((i, is), (_, wanted)) in changes.iter().zip(all(false)) {
            near(position(*is), position(wanted), 1e-3);
            let same = orientation(*is).iter().zip(orientation(wanted)).map(|(a, b)| a * b).sum::<f32>().abs();
            assert!(same > 0.9999, "{} {same}", names[*i]);
        }
    }

    #[test]
    fn fingers_bend_to_their_angles_on_both_hands() {
        for (side, sign) in [(0usize, 1.0f32), (1, -1.0)] {
            let letter = ["l", "r"][side];
            let mut names = vec!["hand".to_owned()];
            let mut parents = vec![-1i16];
            let mut rest = vec![(UNTURNED, [0.0; 3])];
            for f in 0..5 {
                for j in 0..if f == 0 { 3 } else { 4 } {
                    parents.push(if j == 0 { 0 } else { names.len() as i16 - 1 });
                    names.push(format!("skel_{letter}_finger{f}{j}"));
                    rest.push((UNTURNED, [0.03 * (j + 1) as f32, 0.03 - 0.015 * f as f32, 0.0]));
                }
            }
            // A nail on the index finger's last bone.
            parents.push(names.iter().position(|n| n.ends_with("finger13")).unwrap() as i16);
            names.push("nail".into());
            rest.push((UNTURNED, [0.13, 0.015, 0.0]));
            let rig = finger_rig(side, &names, &parents, &rest).unwrap();
            let wrist = ([1.0, 2.0, 3.0], qnorm([0.3, -0.2, 0.5, 0.8]));
            let pose = [[20.0, 0.0, 0.0, 0.0], [0.0, 30.0, 40.0, 20.0], [0.0; 4], [0.0; 4], [0.0; 4]];
            let at = fingers(&rig, side == 1, wrist, |b| (b == 0).then_some(wrist), &pose);
            let local = |n: &str| {
                let b = names.iter().position(|x| x == n).unwrap();
                qrot(conj(wrist.1), sub(at[&b].0, wrist.0))
            };
            let bone = |j: usize| local(&format!("skel_{letter}_finger1{j}"));
            // Toward the palm: +Z on the left hand, -Z on the right.
            for (a, b, deg) in [(1, 2, 30.0f32), (2, 3, 70.0)] {
                let d = unit(sub(bone(b), bone(a))).unwrap();
                near(d, [deg.to_radians().cos(), 0.0, sign * deg.to_radians().sin()], 1e-3);
            }
            let tip = unit(sub(local("nail"), bone(3))).unwrap();
            near(tip, [0.0, 0.0, sign], 1e-2);
            let straight = local(&format!("skel_{letter}_finger23"));
            near(straight, [0.12, 0.0, 0.0], 1e-3);
        }
    }
}
