//! What the title offers a button for, taken with the grip (LarpCity VR, ini `hand_take`): money that
//! lies there, things on a shelf and whatever else says "hold Y". With a free hand next to a thing
//! the prompt shows that hand's grip in the place of Y, and closing it holds the button. Out of a
//! list ("A: a chocolate bar, B: back") the grip takes what is chosen. Y and A do so as ever.
//! A hand on a radio that can be turned on opens its stations, the title's left of the direction pad.
//! A machine as high as the player, such as one that sells drinks, is pressed: fingers pushed into its
//! front hold Y until they leave it.
//! And of the weapons on the ground the hand takes the one it reaches for: the title's own button only
//! takes the one that lies nearest to the player, so that is where it is put first.
use super::*;
use vr::Presses;

/// A palm this far from a thing's box, from one that lies about to be picked up, and from the
/// largest that counts as one (m): a room is a thing too.
pub(super) const NEXT_TO: f32 = 0.22;
pub(super) const LIES: f32 = 0.45;
pub(super) const LARGE: f32 = 2.5;
/// What a prompt next to furniture means: something no larger than this, this near to the palm (m).
pub(super) const SMALL: f32 = 0.45;
pub(super) const SMALL_AT: f32 = 0.16;
/// A radio is no flat thing like the magazine beside it, no furniture, and longer than it is wide
/// or high, by its box.
pub(super) fn like_a_radio(size: [f32; 3]) -> bool {
    let (least, most) = size.iter().fold((f32::MAX, 0.0f32), |(l, m), &s| (l.min(s), m.max(s)));
    (0.07..0.6).contains(&least) && most < 0.6 && most > 1.4 * least
}
pub(super) const RADIO_AT: f32 = 0.12;
/// A machine to press by its box: about as high as a person, neither a board nor as long as a shelf.
pub(super) fn like_a_machine(size: [f32; 3]) -> bool {
    (1.2..LARGE).contains(&size[2]) && size[0].min(size[1]) > 0.35 && size[0].max(size[1]) < 1.6
}
/// From the wrist to the fingertips, in lengths to the palm.
pub(super) const FINGERS: f32 = 1.9;
/// The fingertips are in the front of a machine, and away from it again (m). The hand came that much
/// further from the body for it: who walks up to one with a hand out does not press.
const PRESSED_IN: f32 = 0.01;
const AWAY: f32 = 0.05;
const REACHED: f32 = 0.015;
/// The title's buttons as [`larp_game::prompts`] numbers them.
pub(super) const LEFT: u8 = 3;
pub(super) const Y: u8 = 4;
const B: u8 = 5;
const A: u8 = 6;
const RB: u8 = 11;
/// The title's button is held for as long as the grip, at least and at most so long.
const LEAST: Duration = Duration::from_millis(250);
const MOST: Duration = Duration::from_millis(1800);
const CHOOSES_MS: u64 = 120;
const OPENS_MS: u64 = 200;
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
    /// Which hand is on a radio.
    pub plays: [bool; 2],
}

/// A hand at a machine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Touch {
    /// How far from the body it was before it got there.
    before: Option<f32>,
    pub on: bool,
    /// Only just.
    pub new: bool,
}
impl Touch {
    pub(super) const NONE: Self = Self { before: None, on: false, new: false };

    /// `far`: the fingertips from the machine's box, if there is one. `reach`: the hand from the body.
    pub(super) fn step(&mut self, far: Option<f32>, reach: f32) {
        let was = self.on;
        match far {
            None => *self = Self::default(),
            Some(far) if far > AWAY => (self.before, self.on) = (Some(reach), false),
            Some(far) => self.on |= far < PRESSED_IN && self.before.is_some_and(|b| reach > b + REACHED),
        }
        self.new = self.on && !was;
    }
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
    pub(super) const NONE: Self = Self { takes: None, asked: None, listed: None, reaches: [false; 2], plays: [false; 2] };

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

    /// After the title's tick, as [`Take::step`]. `doors`: whether each free hand is on a door it can
    /// move by itself. `radio`: how far each free hand is from one. `packs`: the hand that can take one
    /// out of a pack.
    pub(super) fn tick(&mut self, near: [Option<f32>; 2], doors: [bool; 2], radio: [Option<f32>; 2], pressed: [bool; 2], closed: [bool; 2], packs: Option<usize>, now: Instant) {
        let on = vr::hand_take() != 0;
        let was: [bool; 2] = std::array::from_fn(|k| self.reaches[k] || self.plays[k]);
        let turns = on && larp_game::prompts::shown(LEFT);
        self.plays = radio.map(|far| turns && far.is_some());
        let near = std::array::from_fn(|k| near[k].filter(|_| on && !self.plays[k]));
        let given = self.step(near, pressed, closed, [Y, B, A].map(larp_game::prompts::shown), now);
        let plays = (0..2).find(|&k| self.plays[k]);
        // The grip opens a door as well as the button the title shows there.
        let doors = (0..2).find(|&k| doors[k]).filter(|_| larp_game::prompts::shown(Y)).map(|k| (k, Y));
        larp_game::prompts::within_reach(given.shows.or(plays.map(|k| (k, LEFT))).or(packs.map(|k| (k, RB))).or(doors));
        if let Some(k) = (0..2).find(|&k| self.plays[k] && pressed[k]) {
            vr::log_msg(&format!("vr: take: hand {k} turns to the radio"));
            vr::press(Presses::Left, OPENS_MS);
            vr::pulse(k, 0.7, 60);
        }
        if given.y {
            vr::press(Presses::Y, KEEP_MS);
        }
        if given.a {
            vr::press(Presses::Blocks, CHOOSES_MS);
        }
        if let Some(k) = given.felt {
            food::takes(k);
            vr::log_msg(&format!("vr: take: hand {k} takes what the prompt says, near={near:.2?} list={}", given.a));
            vr::pulse(k, 0.7, 60);
        }
        for k in (0..2).filter(|&k| (self.reaches[k] || self.plays[k]) && !was[k]) {
            vr::pulse(k, 0.35, 50);
        }
    }
}

/// The title's button for a weapon on the ground, LB.
const LB: u8 = 8;
/// So long the title may take to pick up what lies at the player's feet by itself, and altogether.
const BY_ITSELF: Duration = Duration::from_millis(300);
const PICKS_WITHIN: Duration = Duration::from_millis(4000);

struct Pick {
    since: Instant,
    entity: usize,
    id: u32,
    /// What the player had before.
    had: Vec<u32>,
    asked: bool,
}

/// A weapon on the ground that a hand closed on.
pub(super) struct Picks(Option<Pick>);

impl Picks {
    pub(super) const NONE: Self = Self(None);

    /// The hand closed on that one.
    pub(super) fn take(&mut self, base: usize, player: usize, entity: usize, now: Instant) {
        if !arsenal::known(base) {
            return;
        }
        let (Some(me), Some(id), Some(at)) = (read::<u32>(player + 0x9c), read::<u32>(entity + 0x9c), read::<[f32; 4]>(player + 0x70).map(world)) else { return };
        let put = grab::fling(base, entity, add(at, [0.0, 0.0, 0.3]), [0.0; 3]);
        vr::log_msg(&format!("vr: take: the weapon {id:x} on the ground, put={put}"));
        self.0 = Some(Pick { since: now, entity, id, had: arsenal::carried(base, me), asked: false });
    }

    /// After the title's tick: it goes into the hand as soon as the player has it.
    pub(super) fn tick(&mut self, base: usize, player: usize, now: Instant) {
        let Some(p) = self.0.as_mut() else { return };
        let passed = now.saturating_duration_since(p.since);
        let Some(me) = read::<u32>(player + 0x9c).filter(|_| passed < PICKS_WITHIN) else {
            vr::log_msg(&format!("vr: take: the weapon stays there, asked={} offered={}", p.asked, larp_game::prompts::shown(LB)));
            self.0 = None;
            return;
        };
        if let Some(new) = arsenal::carried(base, me).into_iter().find(|h| !p.had.contains(h)) {
            let held = arsenal::in_hand(base, player) == new || arsenal::hold(base, me, new);
            vr::log_msg(&format!("vr: take: {new:08x} after {} ms, held={held}", passed.as_millis()));
            vr::pulse(1, 0.6, 50);
            self.0 = None;
        } else if passed > BY_ITSELF && !p.asked && read::<u32>(p.entity + 0x9c) == Some(p.id) && larp_game::prompts::shown(LB) {
            // There is no place for one more: its button takes this one for another.
            p.asked = true;
            vr::press(Presses::Leafs, 150);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_radio_is_told_from_what_stands_beside_it() {
        // The one on the table, and a small one.
        assert!(like_a_radio([0.49, 0.24, 0.27]) && like_a_radio([0.25, 0.1, 0.15]));
        // A chair, a magazine, a kettlebell.
        assert!(![[0.55, 0.61, 0.91], [0.23, 0.3, 0.02], [0.27, 0.23, 0.31]].into_iter().any(like_a_radio));
    }

    #[test]
    fn fingers_pushed_into_a_machine_press_it() {
        // One that sells drinks and one that gives money. No shelf, no chair, no door, no wall.
        assert!(like_a_machine([1.0, 0.85, 1.9]) && like_a_machine([0.6, 0.7, 1.5]));
        assert!(![[2.2, 0.5, 1.5], [0.55, 0.61, 0.91], [1.0, 0.08, 2.1], [4.0, 0.4, 2.4]].into_iter().any(like_a_machine));
        let mut t = Touch::default();
        let mut pressed = |far: Option<f32>, reach: f32| { t.step(far, reach); (t.on, t.new) };
        assert_eq!(pressed(Some(0.1), 0.40), (false, false));
        assert_eq!(pressed(Some(0.03), 0.46), (false, false));
        assert_eq!(pressed(Some(0.0), 0.49), (true, true));
        // Held until they are away from it.
        assert_eq!(pressed(Some(0.03), 0.46), (true, false));
        assert_eq!(pressed(Some(0.07), 0.42), (false, false));
        // Walked into it, or it was there from the start.
        assert_eq!(pressed(Some(0.0), 0.42), (false, false));
        assert_eq!(pressed(None, 0.4), (false, false));
        assert_eq!(pressed(Some(0.0), 0.6), (false, false));
    }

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
