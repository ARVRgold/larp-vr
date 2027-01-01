//! What the title puts into a hand that is no weapon. Food and drinks are brought to the mouth: the
//! character bites or drinks, by the title's own button. All of it is thrown as a loose thing is:
//! pull the trigger, swing, let go of the trigger; without a swing it flies to where the hand points.
//! The free hand takes one out of a pack, and turns the pages of a magazine.

use super::*;
use std::collections::VecDeque;
use std::sync::atomic::AtomicU8;

/// The title's task of somebody with food or a drink in the hand.
const FOOD: u64 = 354;
/// The mouth from the eyes: ahead and down.
const MOUTH: [f32; 2] = [0.05, -0.09];
/// How near the hand has to come, and how far it has to go before the next bite.
const AT: f32 = 0.17;
const AWAY: f32 = 0.26;
/// A hand that stays there goes on eating.
const AGAIN: Duration = Duration::from_millis(1600);

/// The longest side and the second one of what fills a hand: no ring or watch (m).
const LONG: f32 = 0.09;
const WIDE: f32 = 0.04;
/// How near the other hand comes to a pack to take one out of it (m).
const REACH: f32 = 0.10;
/// The trigger holds it from here on, and lets go of it here. A shorter pull is none.
const PULLED: f32 = 0.5;
const LET_GO: f32 = 0.2;
const PULL: Duration = Duration::from_millis(30);
/// How fast it leaves a hand that only points (m/s).
const THROWN: f32 = 15.0;
/// What is to be read: at least this wide, and no thicker than that (m).
const PAPER: [f32; 2] = [0.12, 0.035];
/// How near the other hand comes to turn a page, and how far it then goes to the side (m).
const AT_PAGE: f32 = 0.16;
const LEAF: f32 = 0.06;

/// What the title drew on each hand: the thing, its use, where, and when.
#[derive(Clone, Copy)]
struct Thing {
    entity: usize,
    handle: u32,
    rows: Matrix,
    size: f32,
    when: Instant,
}
static THINGS: Mutex<[Option<Thing>; 2]> = Mutex::new([None; 2]);
/// A bit for each hand that is full, then one for food, then one for a trigger that holds on to it.
static FULL: AtomicU8 = AtomicU8::new(0);
const FOOD_BIT: u8 = 4;
const TRIGGER_BIT: u8 = 8;
const PAPER_BIT: u8 = 16;

/// The title drew this on that hand.
pub(super) fn drawn(hand: usize, entity: usize, handle: u32, rows: &Matrix) {
    let Some((_, lo, hi)) = grab::model_of(entity) else { return };
    let mut sides = sub(hi, lo);
    sides.sort_by(|a, b| b.total_cmp(a));
    if !(sides[0] >= LONG && sides[1] >= WIDE && sides[0] < 1.5) {
        return;
    }
    let size = sides[0] * sides[1];
    let mut things = THINGS.lock().unwrap_or_else(|e| e.into_inner());
    // The largest, if there are several.
    if things[hand].is_none_or(|t| t.entity == entity || t.size <= size || t.when.elapsed() > Duration::from_millis(100)) {
        things[hand] = Some(Thing { entity, handle, rows: *rows, size, when: Instant::now() });
    }
}

/// Whether the title has something in that hand (0 left, 1 right) that is no weapon.
pub fn full(hand: usize) -> bool {
    FULL.load(Acquire) & 1 << hand != 0
}
/// Whether that is food or a drink.
pub fn eats() -> bool {
    FULL.load(Acquire) & FOOD_BIT != 0
}
/// Whether the triggers belong to what is in the hand, not to the title.
pub fn holds_triggers() -> bool {
    FULL.load(Acquire) & TRIGGER_BIT != 0
}

/// Whether a magazine is in the hand.
pub fn reads() -> bool {
    FULL.load(Acquire) & PAPER_BIT != 0
}

/// Whether a thing with these sides is a magazine.
fn is_paper(size: V) -> bool {
    let mut s = size;
    s.sort_by(|a, b| b.total_cmp(a));
    s[0] < 0.5 && s[1] >= PAPER[0] && s[2] <= PAPER[1]
}

/// A hand that closed beside a page: where, which way is to the right, and whether it turned one.
#[derive(Clone, Copy, Debug)]
struct Leaf {
    from: V,
    right: V,
    done: bool,
}
impl Leaf {
    /// Takes the hand along: a page on (to the left) or back, once.
    fn step(&mut self, palm: V) -> Option<bool> {
        let way = dot(sub(palm, self.from), self.right);
        (!self.done && way.abs() >= LEAF).then(|| {
            self.done = true;
            way < 0.0
        })
    }
}

pub(super) struct Food {
    asked: Option<Instant>,
    has: bool,
    there: bool,
    bite: Option<Instant>,
    /// Which hand can take one out of the pack in the other.
    pub(super) reaches: [bool; 2],
    /// Which hand is at the pages of the magazine in the other, and the one it has hold of.
    pub(super) pages: [bool; 2],
    leaf: Option<Leaf>,
    /// The way of the hand that holds something, since when the trigger does, since when no more.
    path: VecDeque<(Instant, V)>,
    pulled: Option<Instant>,
    let_go: Option<Instant>,
}

impl Food {
    pub(super) const NONE: Self = Self { asked: None, has: false, there: false, bite: None, reaches: [false; 2], pages: [false; 2], leaf: None, path: VecDeque::new(), pulled: None, let_go: None };

    /// Whether it bites now, with a hand this far from the mouth.
    fn step(&mut self, now: Instant, far: Option<f32>) -> bool {
        self.there = far.is_some_and(|d| d < if self.there { AWAY } else { AT });
        if !self.there {
            self.bite = None;
            return false;
        }
        let bites = self.bite.is_none_or(|at| now.saturating_duration_since(at) >= AGAIN);
        if bites {
            self.bite = Some(now);
        }
        bites
    }

    /// On the title's own thread. `palms` in the world, `closed` their grips, `view` the camera and when
    /// that was.
    pub(super) fn tick(&mut self, base: usize, player: usize, palms: [Option<V>; 2], closed: [bool; 2], view: Option<(Instant, Matrix)>, now: Instant) {
        let things = (*THINGS.lock().unwrap_or_else(|e| e.into_inner())).map(|t| {
            t.filter(|t| view.is_some() && now.saturating_duration_since(t.when) < Duration::from_millis(300) && read::<u32>(t.entity + 0x9c) == Some(t.handle))
        });
        let empty = vr::current_weapon() == 0;
        // The title does the same with a magazine as with food.
        let paper = (0..2).find(|&k| things[k].is_some_and(|t| grab::model_of(t.entity).is_some_and(|(_, lo, hi)| is_paper(sub(hi, lo)))));
        let throws = vr::hand_throws() != 0 && empty && paper.is_none() && things.iter().any(Option::is_some);
        let eats = self.has && paper.is_none();
        let bits = things.iter().enumerate().map(|(k, t)| u8::from(t.is_some()) << k).sum::<u8>() | if eats { FOOD_BIT } else { 0 }
            | if throws { TRIGGER_BIT } else { 0 } | if paper.is_some() { PAPER_BIT } else { 0 };
        if FULL.swap(bits, Release) != bits {
            vr::log_msg(&format!("vr: hands full={:?} food={} models={:x?}", things.map(|t| t.is_some()), self.has, things.map(|t| t.and_then(|t| grab::model_of(t.entity)).map(|m| m.0))));
        }
        vr::set_hands_full(things.iter().any(Option::is_some));
        // Out of a pack in one hand with the other.
        self.reaches = std::array::from_fn(|k| {
            let pack = things[1 - k].filter(|_| !self.has && things[k].is_none() && (k == 0 || empty));
            pack.zip(palms[k]).and_then(|(t, palm)| apart(&t, palm)).is_some_and(|far| far < if self.reaches[k] { REACH * 1.4 } else { REACH })
        });
        self.turn(paper.and_then(|k| Some((1 - k, things[k]?))).filter(|p| things[p.0].is_none()), palms, closed, view.map(|v| v.1));
        let hand = if things[1].is_some() { 1 } else { 0 };
        match things[hand].filter(|_| throws) {
            Some(thing) => self.toss(base, &thing, hand, palms[hand].zip(view).map(|(p, v)| (v.0, p)), view.map(|v| v.1), now),
            None => {
                self.path.clear();
                (self.pulled, self.let_go) = (None, None);
            }
        }
        if vr::hand_food() != 0 {
            let palms = if paper.is_some() { [None; 2] } else { palms };
            self.eat(base, player, palms, view.map(|v| v.1), now);
        } else {
            self.has = false;
        }
        larp_game::prompts::to_the_mouth(self.has && paper.is_none() && vr::hand_food() != 0);
    }

    /// The hand that is free closes beside a magazine and turns a page: to the left on, to the right
    /// back. Only closed and opened, it is on as well.
    fn turn(&mut self, paper: Option<(usize, Thing)>, palms: [Option<V>; 2], closed: [bool; 2], view: Option<Matrix>) {
        let was = std::mem::replace(&mut self.pages, [false; 2]);
        let Some((k, palm, right)) = paper.and_then(|(k, t)| {
            let palm = palms[k]?;
            let near = self.leaf.is_some() || apart(&t, palm).is_some_and(|far| far < if was[k] { AT_PAGE * 1.3 } else { AT_PAGE });
            near.then_some((k, palm, basis(view?)?[0]))
        }) else {
            self.leaf = None;
            return;
        };
        self.pages[k] = true;
        if !was[k] {
            vr::pulse(k, 0.25, 30);
        }
        let on = match (&mut self.leaf, closed[k]) {
            (Some(leaf), true) => leaf.step(palm),
            (None, true) => {
                self.leaf = Some(Leaf { from: palm, right, done: false });
                None
            }
            (leaf, false) => leaf.take().filter(|l| !l.done).map(|_| true),
        };
        if let Some(on) = on {
            vr::log_msg(&format!("vr: food: hand {k} turns a page, on={on}"));
            vr::press(if on { vr::Presses::Eats } else { vr::Presses::Leafs }, 120);
            vr::pulse(k, 0.5, 40);
        }
    }

    /// The trigger holds on to it, and it leaves with the swing of the hand, or to where that points.
    fn toss(&mut self, base: usize, thing: &Thing, hand: usize, palm: Option<(Instant, V)>, view: Option<Matrix>, now: Instant) {
        if let Some(p) = palm.filter(|p| self.path.back().is_none_or(|last| p.0 > last.0)) {
            self.path.push_back(p);
            while self.path.len() > 40 {
                self.path.pop_front();
            }
        }
        // The title's own prompt says RT, whichever hand it is in.
        let pad = vr::playing_state();
        let pull = if hand == 1 { pad.right_trigger } else { pad.left_trigger.max(pad.right_trigger) };
        if pull > PULLED {
            self.pulled.get_or_insert(now);
        }
        if pull > LET_GO {
            self.let_go = None;
            return;
        }
        if self.pulled.take().is_some_and(|at| now.saturating_duration_since(at) >= PULL) {
            self.let_go = Some(now);
        }
        let Some(since) = self.let_go else { return };
        let speed = grab::rushed(grab::fastest(&self.path, now), vr::hand_rush(hand));
        if !hurl::leaves(length(speed), hurl::latest(&self.path), now.saturating_duration_since(since)) {
            return;
        }
        self.let_go = None;
        self.path.clear();
        let speed = if length(speed) >= hurl::SWING {
            hurl::flies(speed)
        } else {
            hurl::pointed(hand, view).map_or([0.0; 3], |way| hurl::aimed(way, THROWN))
        };
        let free = grab::release(base, thing.entity, speed);
        outing::did(outing::Did::Throws);
        vr::log_msg(&format!("vr: food: thrown at {:.1} m/s from hand {hand}, free={free}", length(speed)));
        vr::pulse(hand, 0.4, 40);
    }

    fn eat(&mut self, base: usize, player: usize, palms: [Option<V>; 2], view: Option<Matrix>, now: Instant) {
        if self.asked.is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_millis(250)) {
            let has = people::does(base, player, FOOD);
            if has != self.has {
                vr::log_msg(&format!("vr: food in the hand: {has}"));
            }
            (self.asked, self.has) = (Some(now), has);
        }
        let mouth = view.filter(|_| self.has).and_then(|v| {
            let [_, ahead, up] = basis(v)?;
            Some(add(world(v[3]), add(scale(ahead, MOUTH[0]), scale(up, MOUTH[1]))))
        });
        let far = mouth.and_then(|m| palms.iter().flatten().map(|p| length(sub(*p, m))).reduce(f32::min));
        let bites = self.step(now, far);
        if bites {
            vr::log_msg(&format!("vr: food at the mouth, {far:.2?} m"));
            vr::press(vr::Presses::Eats, 120);
            outing::did(outing::Did::Eats);
        }
    }
}

/// How far that point is from the thing's box.
fn apart(t: &Thing, p: V) -> Option<f32> {
    let (_, lo, hi) = grab::model_of(t.entity)?;
    let p = basis(t.rows)?.map(|a| dot(a, sub(p, world(t.rows[3]))));
    Some(length(sub(p, std::array::from_fn(|i| p[i].clamp(lo[i], hi[i].max(lo[i]))))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_turns_once_with_the_hand() {
        assert!(is_paper([0.21, 0.28, 0.008]) && !is_paper([0.07, 0.24, 0.07]) && !is_paper([0.14, 0.04, 0.02]));
        let mut leaf = Leaf { from: [0.0; 3], right: [1.0, 0.0, 0.0], done: false };
        assert_eq!([[-0.03, 0.1, 0.0], [-0.07, 0.1, 0.0], [-0.2, 0.0, 0.0], [0.2, 0.0, 0.0]].map(|p| leaf.step(p)), [None, Some(true), None, None]);
        let mut leaf = Leaf { done: false, ..leaf };
        assert_eq!(leaf.step([0.08, 0.0, 0.0]), Some(false));
    }

    #[test]
    fn one_bite_each_time_the_hand_comes_to_the_mouth() {
        let mut f = Food::NONE;
        let t0 = Instant::now();
        let mut bites = 0;
        let mut at = |f: &mut Food, ms: u64, far: f32| bites += i32::from(f.step(t0 + Duration::from_millis(ms), Some(far)));
        at(&mut f, 0, 0.5);
        for i in 0..40 {
            at(&mut f, 100 + i * 20, 0.16 + 0.03 * (i % 2) as f32);
        }
        at(&mut f, 1000, 0.4);
        at(&mut f, 1100, 0.1);
        assert_eq!(bites, 2);
        // It stays there.
        let mut more = 0;
        for i in 0..200 {
            more += i32::from(f.step(t0 + Duration::from_millis(1120 + i * 20), Some(0.1)));
        }
        assert_eq!(more, 2);
    }
}
