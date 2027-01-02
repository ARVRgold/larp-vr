//! The right controller on the menu in the headset: the row it points at is chosen, the trigger
//! presses it, the right stick scrolls. So does the trigger held while the pointer moves up or down.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use larp_gpu::overlay::MenuHit;
use larp_gpu::vr;

use crate::arm_ik::testing::{self, Tool};
use super::{
    ABOUT_ROWS, BACK, CLOSE_AT, CONFIRM, CONTROLS_PAGE, DOWN, LEARN_PAGE, LEFT, REPEAT_AFTER, REPEAT_EVERY, RIGHT, START_PAGE, State, VISIBLE,
    VR_ADV_PAGE, VR_PAGE, act_on, choice, control_rows, fov, leave_weapon_menu, on_page, start, tab_columns, tabs, vr_choices, vr_rows_shown,
};

const PULL: f32 = 0.6;
const LET_GO: f32 = 0.35;
const PUSH: f32 = 0.5;
/// The menu's name ends before this column. So often, each so soon after the last, is no accident.
const NAME_ENDS: f32 = 18.0;
const TIMES: u32 = 5;
const IN_A_ROW: Duration = Duration::from_millis(1500);
/// The stick scrolls from here on, and goes on until it is back here.
const SCROLLS: f32 = 0.4;
const SCROLLED: f32 = 0.25;
/// A thumb pulls at a slant: only a push this much more to the side than up or down is none of those.
/// While a value is chosen, which goes sideways, it has to be this much more up or down.
const SLANT: f32 = 0.4;
const UPRIGHT: f32 = 1.2;
/// After this long the stick takes several lines at a time.
const LONG: Duration = Duration::from_millis(1200);
const FAST: usize = 3;
/// A pull of the trigger that moves the pointer so many rows is a drag: a finger that pulls trembles.
const DRAGS: f32 = 1.3;

/// The trigger was pulled in the menu and is not let go of yet.
static SPENT: AtomicBool = AtomicBool::new(false);

/// Whether the right trigger still belongs to the menu, also when its press closed that: the
/// weapon in the hand is not to go off.
pub(crate) fn trigger_spent(trigger: f32) -> bool {
    if trigger < 0.1 {
        SPENT.store(false, Ordering::Relaxed);
    }
    SPENT.load(Ordering::Relaxed)
}

#[derive(Default)]
pub(super) struct Pointer {
    /// The row last pointed at: the stick can move on from it.
    pub(super) on: Option<usize>,
    /// It is on the title's button for closing.
    close: bool,
    down: bool,
    /// The trigger drags the slider.
    drag: bool,
    /// It was pulled on the list and is still held.
    pull: Option<Pull>,
    /// What the trigger or stick holds, when it does it again, and since when it does.
    again: Option<(u32, Instant, Instant)>,
    /// How often the trigger was pulled on the menu's name, and when last.
    name: Option<(u32, Instant)>,
    /// For the log: how far the stick was pushed, how often the list moved by it, and how often by a drag.
    pub(super) seen: ([f32; 2], u32, u32),
}

/// A pull of the trigger on the list: a press once it is let go of, unless the list was dragged.
#[derive(Clone, Copy)]
struct Pull {
    /// Where the pointer has the list, in rows from its top.
    at: f32,
    /// On something to press.
    press: bool,
    dragged: bool,
}

impl Pointer {
    /// A trigger held while the menu opens has not pressed anything in it.
    pub(super) fn opened() -> Self {
        Self { down: true, ..Self::default() }
    }

    pub(super) fn on_close(&self) -> bool {
        self.close
    }

    /// How often what is held does something now.
    pub(super) fn repeats(&mut self, act: Option<u32>, now: Instant) -> usize {
        let (due, since) = match (act, self.again) {
            (None, _) => {
                self.again = None;
                return 0;
            }
            (Some(act), Some((was, at, since))) if was == act => {
                if now < at {
                    return 0;
                }
                (REPEAT_EVERY, since)
            }
            _ => (REPEAT_AFTER, now),
        };
        self.again = act.map(|act| (act, now + due, since));
        if now.saturating_duration_since(since) >= LONG { FAST } else { 1 }
    }

    /// Which way the stick scrolls.
    fn scrolls(&self, [x, y]: [f32; 2], chooses: bool) -> Option<u32> {
        let far = if self.again.is_some_and(|a| matches!(a.0, super::UP | DOWN)) { SCROLLED } else { SCROLLS };
        let way = if y > 0.0 { super::UP } else { DOWN };
        (y.abs() > far && y.abs() > if chooses { UPRIGHT } else { SLANT } * x.abs()).then_some(way)
    }
}

/// Whether the menu has a pointer now.
pub(super) fn there() -> bool {
    #[cfg(test)]
    if std::env::var_os("LARP_TEST_MENU").is_some() {
        return true;
    }
    larp_gpu::vr::active() && larp_gpu::vr::laser_menu() != 0 && larp_gpu::vr::controller_state().active
}

/// Keys the menu names at its foot.
pub(super) fn hints(keys: &'static str, edit: bool) -> &'static str {
    match (there(), edit) {
        (false, _) => keys,
        (true, false) => "Point and pull the trigger   Hold it and move to scroll   B or X at the top closes",
        (true, true) => "Pull on < or > to change it. It counts at once.   B: done",
    }
}

/// Whether the panel changed.
pub(super) fn poll(s: &mut State, now: Instant) -> bool {
    if larp_gpu::vr::laser_menu() == 0 || s.menu.weapon_menu.is_some() {
        return false;
    }
    let vr = larp_gpu::vr::controller_state();
    if !vr.active {
        return false;
    }
    let hit = larp_gpu::vr::menu_pointed().and_then(|(at, output)| larp_gpu::overlay::menu_hit(output, at));
    step(s, hit, vr.right_trigger, [vr.right_x, vr.right_y], now)
}

fn rows(s: &State) -> usize {
    match s.menu.page {
        CONTROLS_PAGE => control_rows(s).len(),
        page @ (VR_PAGE | VR_ADV_PAGE) => vr_rows_shown(s, page).len(),
        page => on_page(s, page).len(),
    }
}

/// Off, On and the like: one press changes it.
fn switches(s: &State) -> bool {
    let page = s.menu.page;
    if matches!(page, START_PAGE | LEARN_PAGE) {
        return start::switches(s);
    }
    matches!(page, VR_PAGE | VR_ADV_PAGE)
        && vr_rows_shown(s, page).get(s.menu.cursor[page]).is_some_and(|&row| vr_choices(s, row).len() == 2)
}

fn step(s: &mut State, hit: Option<MenuHit>, trigger: f32, stick: [f32; 2], now: Instant) -> bool {
    let down = trigger > if s.menu.pointer.down { LET_GO } else { PULL };
    let was = std::mem::replace(&mut s.menu.pointer.down, down);
    let pulled = down && !was;
    if pulled {
        SPENT.store(true, Ordering::Relaxed);
    }
    let page = s.menu.page;
    let most = &mut s.menu.pointer.seen.0;
    *most = std::array::from_fn(|i| if stick[i].abs() > most[i].abs() { stick[i] } else { most[i] });

    if s.menu.pointer.drag {
        s.menu.pointer.drag = down;
        // Off the panel it stays where it was.
        return match hit {
            Some(hit) => fov::drag(s, hit.column, down),
            None => {
                if !down {
                    act_on(s, CONFIRM);
                }
                !down
            }
        };
    }

    if let Some(mut pull) = s.menu.pointer.pull {
        if !down {
            s.menu.pointer.pull = None;
            return !pull.dragged && press(s, pull.press);
        }
        let at = hit.filter(|hit| hit.part == 1).map_or(pull.at, |hit| hit.deep);
        if !pull.dragged && (pull.at - at).abs() < DRAGS {
            return false;
        }
        let moved = dragged(s, pull.at - at);
        s.menu.pointer.seen.2 += u32::from(moved.0);
        (pull.at, pull.dragged) = (at + moved.1, true);
        s.menu.pointer.pull = Some(pull);
        return moved.0;
    }

    let close = hit.is_some_and(|hit| hit.part == 0 && hit.row == 0 && hit.column >= f32::from(CLOSE_AT));
    let lit = std::mem::replace(&mut s.menu.pointer.close, close) != close;
    if close && pulled {
        // The first Back only ends the choosing.
        for _ in 0..2 {
            if s.menu.open {
                act_on(s, BACK);
            }
        }
        return s.menu.open;
    }

    // What a setting was stands below its explanation.
    if pulled && hit.is_some_and(|hit| hit.part == 2 && hit.row >= ABOUT_ROWS) && choice::back(s) {
        return true;
    }

    // Choosing a value.
    let mut ended = None;
    if s.menu.edit.is_some() && !down && s.menu.pointer.scrolls(stick, true).is_some() {
        // The value stands, and the list moves on.
        choice::finish(s);
        ended = Some(s.menu.cursor[page]);
    }
    if s.menu.edit.is_some() {
        let arrow = hit.filter(|_| down).and_then(|h| h.next).map(|next| if next { RIGHT } else { LEFT });
        let push = (stick[0].abs() > PUSH && stick[0].abs() > stick[1].abs()).then_some(if stick[0] > 0.0 { RIGHT } else { LEFT });
        if let Some(act) = arrow.or(push) {
            // Slid onto an arrow with the trigger held is no press.
            if (arrow.is_none() || pulled || s.menu.pointer.again.is_some()) && s.menu.pointer.repeats(Some(act), now) > 0 {
                act_on(s, act);
                return true;
            }
            return lit;
        }
        s.menu.pointer.again = None;
        if !pulled || hit.is_none() {
            return lit;
        }
        // It ends anywhere else, and what the trigger was pulled on follows at once. A value
        // that is only given now may move the rows.
        let moves = s.menu.choices.waiting();
        choice::finish(s);
        if moves {
            return true;
        }
        ended = Some(s.menu.cursor[page]);
    }
    let lit = lit || ended.is_some();

    let front = matches!(page, START_PAGE | LEARN_PAGE);
    let push = s.menu.pointer.scrolls(stick, false);
    let by = s.menu.pointer.repeats(push, now);
    if by > 0 {
        s.menu.pointer.seen.1 += 1;
        if front {
            for _ in 0..by {
                start::scroll(s, push == Some(DOWN));
            }
            return true;
        }
        let count = rows(s);
        // The list moves under the pointer; at its end the choice moves on.
        let (top, at) = (&mut s.menu.top[page], &mut s.menu.cursor[page]);
        if push == Some(super::UP) {
            (*top, *at) = (top.saturating_sub(by), at.saturating_sub(by));
        } else {
            (*top, *at) = ((*top + by).min(count.saturating_sub(VISIBLE)), (*at + by).min(count.saturating_sub(1)));
        }
        return true;
    }

    let Some(hit) = hit else {
        s.menu.pointer.on = None;
        return lit;
    };
    if hit.part == 0 {
        s.menu.pointer.on = None;
        if pulled && hit.row == 0 && hit.column < NAME_ENDS {
            return named(s, now) || lit;
        }
        let tab = tabs().iter().copied().find(|&i| hit.row == 1 && tab_columns(i).contains(&hit.column));
        return match tab {
            // It begins at its top, also the one that is open already.
            Some(tab) if pulled => {
                leave_weapon_menu(s);
                (s.menu.page, s.menu.note) = (tab, None);
                (s.menu.top[tab], s.menu.cursor[tab]) = (0, 0);
                true
            }
            _ => lit,
        };
    }
    if front {
        let moved = start::pointed(s, hit, pulled);
        let other = ended != Some(s.menu.cursor[page]);
        return pull(s, hit, moved.1 && other, pulled) || moved.0 || lit;
    }
    let count = rows(s);
    let row = (hit.part == 1 && hit.row < VISIBLE).then(|| s.menu.top[page] + hit.row).filter(|&row| row < count);
    let moved = row.is_some() && s.menu.pointer.on != Some(hit.row) && s.menu.cursor[page] != row.unwrap();
    s.menu.pointer.on = row.map(|_| hit.row);
    if let Some(row) = row.filter(|_| moved || pulled) {
        s.menu.cursor[page] = row;
    }
    if row.is_some() && pulled && hit.slider && fov::drag(s, hit.column, true) {
        s.menu.pointer.drag = true;
        return true;
    }
    let other = ended != Some(s.menu.cursor[page]);
    pull(s, hit, row.is_some() && other, pulled) || moved || lit
}

/// The trigger was pulled on the menu's name: so often in a row, and the test tools are there or gone.
fn named(s: &mut State, now: Instant) -> bool {
    let times = s.menu.pointer.name.filter(|n| now.saturating_duration_since(n.1) < IN_A_ROW).map_or(1, |n| n.0 + 1);
    s.menu.pointer.name = (times < TIMES).then_some((times, now));
    if times < TIMES {
        return false;
    }
    let on = vr::test_tools() == 0;
    if !on {
        // What nobody can see any more does nothing either.
        Tool::ALL.into_iter().filter(|tool| tool.stays()).for_each(|tool| testing::set(tool, false));
    }
    vr::set_test_tools(u32::from(on));
    vr::save_settings();
    leave_weapon_menu(s);
    (s.menu.page, s.menu.edit) = (START_PAGE, None);
    (s.menu.top, s.menu.cursor) = Default::default();
    s.menu.note = Some(if on { "Test tools are on: a large button below leads to them." } else { "Test tools are hidden." }.to_owned());
    true
}

/// The trigger was pulled: on the list it is a press when it is let go of.
fn pull(s: &mut State, hit: MenuHit, on: bool, pulled: bool) -> bool {
    if pulled && hit.part == 1 {
        s.menu.pointer.pull = Some(Pull { at: hit.deep, press: on, dragged: false });
    }
    false
}

/// The list goes along with the pointer, by so many rows down (negative: up). Whether it moved, and
/// what it has not yet.
fn dragged(s: &mut State, mut by: f32) -> (bool, f32) {
    let page = s.menu.page;
    let was = s.menu.top[page];
    if matches!(page, START_PAGE | LEARN_PAGE) {
        let down = by > 0.0;
        // A large button goes by as a whole.
        while let Some(rows) = start::next_rows(s, down) {
            if by.abs() < rows as f32 {
                return (s.menu.top[page] != was, by);
            }
            by -= rows as f32 * by.signum();
            start::scroll(s, down);
        }
        return (s.menu.top[page] != was, 0.0);
    }
    let last = rows(s).saturating_sub(VISIBLE);
    let to = was as isize + by as isize;
    let top = to.clamp(0, last as isize) as usize;
    s.menu.top[page] = top;
    s.menu.cursor[page] = s.menu.cursor[page].clamp(top, top + VISIBLE - 1);
    // At its end it waits for the way back.
    (top != was, if to == top as isize { by.fract() } else { 0.0 })
}

/// The trigger on the row the cursor is on.
fn press(s: &mut State, on: bool) -> bool {
    if !on {
        return false;
    }
    let switch = switches(s);
    act_on(s, CONFIRM);
    if switch && s.menu.edit.is_some() {
        act_on(s, DOWN);
        act_on(s, CONFIRM);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::menu::{Menu, VrRow, tests::menu_with_options, vr_current_idx};
    fn on(part: usize, row: usize, column: f32) -> Option<MenuHit> {
        Some(MenuHit { part, row, column, deep: row as f32 + 0.5, slider: false, next: None })
    }

    #[test]
    fn the_pointer_chooses_and_the_trigger_presses() {
        let mut s = menu_with_options();
        s.menu = Menu { open: true, page: VR_PAGE, pointer: Pointer::opened(), ..Menu::default() };
        let t0 = Instant::now();
        let at = |s: &mut State, ms, hit, trigger, stick| step(s, hit, trigger, stick, t0 + Duration::from_millis(ms));
        let still = [0.0; 2];
        // The trigger was held as the menu opened: no press.
        assert!(at(&mut s, 0, on(1, 3, 5.0), 1.0, still) && s.menu.cursor[VR_PAGE] == 3 && s.menu.edit.is_none());
        assert!(!at(&mut s, 10, on(1, 3, 5.0), 0.0, still));
        // The left stick may choose another row while the pointer rests.
        act_on(&mut s, DOWN);
        assert!(!at(&mut s, 20, on(1, 3, 5.0), 0.0, still) && s.menu.cursor[VR_PAGE] == 4);
        // The right one moves the list under it.
        s.menu.cursor[VR_PAGE] = 3;
        assert!(at(&mut s, 30, on(1, 3, 5.0), 0.0, [0.0, -1.0]) && (s.menu.top[VR_PAGE], s.menu.cursor[VR_PAGE]) == (1, 4));
        assert!(!at(&mut s, 40, on(1, 3, 5.0), 0.0, [0.0, -1.0]));
        assert!(at(&mut s, 400, on(1, 3, 5.0), 0.0, [0.0, 1.0]) && (s.menu.top[VR_PAGE], s.menu.cursor[VR_PAGE]) == (0, 3));
        assert!(!at(&mut s, 410, None, 0.0, still));
        for _ in 0..200 {
            at(&mut s, 420, None, 0.0, [0.0, -1.0]);
            at(&mut s, 420, None, 0.0, still);
        }
        let count = rows(&s);
        assert_eq!((s.menu.top[VR_PAGE], s.menu.cursor[VR_PAGE]), (count - VISIBLE, count - 1));
        // Held, it takes the list along; let go of then, it presses nothing.
        (s.menu.top[VR_PAGE], s.menu.cursor[VR_PAGE]) = (0, 5);
        at(&mut s, 430, on(1, 5, 5.0), 0.0, still);
        assert!(!at(&mut s, 431, on(1, 5, 5.0), 1.0, still) && !at(&mut s, 432, on(1, 4, 5.0), 1.0, still) && s.menu.top[VR_PAGE] == 0);
        assert!(at(&mut s, 433, on(1, 2, 5.0), 1.0, still) && s.menu.top[VR_PAGE] == 3);
        assert!(at(&mut s, 434, on(1, 3, 5.0), 1.0, still) && s.menu.top[VR_PAGE] == 2);
        assert!(!at(&mut s, 435, on(1, 3, 5.0), 0.0, still) && s.menu.edit.is_none());
        // Another tab, in the row below the title, and nothing below the list.
        let tab = tab_columns(VR_ADV_PAGE);
        assert!(!at(&mut s, 490, on(0, 0, tab.start + 1.0), 1.0, still) && !at(&mut s, 495, None, 0.0, still));
        assert!(at(&mut s, 500, on(0, 1, tab.start + 1.0), 1.0, still) && s.menu.page == VR_ADV_PAGE);
        assert!(!at(&mut s, 510, on(2, 1, 5.0), 0.0, still) && !at(&mut s, 520, on(2, 1, 5.0), 1.0, still));
        at(&mut s, 530, None, 0.0, still);
        // The title's button closes, also while a value is being chosen.
        s.menu.edit = Some(0);
        assert!(at(&mut s, 540, on(0, 0, f32::from(CLOSE_AT) + 1.0), 0.0, still) && s.menu.open);
        at(&mut s, 550, on(0, 0, f32::from(CLOSE_AT) + 1.0), 1.0, still);
        assert!(!s.menu.open && s.menu.edit.is_none());
        // Until the trigger is let go of it does not shoot.
        assert!(trigger_spent(1.0) && trigger_spent(0.4) && !trigger_spent(0.0) && !trigger_spent(1.0));
    }

    #[test]
    fn five_pulls_on_the_name_show_the_test_tools_and_five_more_hide_them() {
        if !start::tests::in_headset() {
            return;
        }
        let mut s = start::tests::opened(START_PAGE);
        let there = |s: &State| {
            let big = start::lines(s, START_PAGE).iter().any(|l| matches!(l, start::Line::Big(b) if b.iter().any(|b| b.item == start::Item::Tools)));
            let row = vr_rows_shown(s, VR_ADV_PAGE).iter().any(|r| matches!(r, super::super::VrRow::Test(_)));
            assert_eq!(big, row);
            big
        };
        let t0 = Instant::now();
        let mut at = 0;
        let mut pulls = |s: &mut State, times: u32, each: u64| {
            for _ in 0..times {
                at += each;
                step(s, on(0, 0, 8.0), 1.0, [0.0; 2], t0 + Duration::from_millis(at));
                step(s, on(0, 0, 8.0), 0.0, [0.0; 2], t0 + Duration::from_millis(at + 50));
            }
        };
        assert!(!there(&s));
        pulls(&mut s, 4, 400);
        assert!(!there(&s) && s.menu.note.is_none());
        // Too late for the fifth, and slow ones never are five in a row.
        pulls(&mut s, 7, 2000);
        assert!(!there(&s));
        pulls(&mut s, 4, 400);
        assert!(there(&s) && s.menu.page == START_PAGE && s.menu.note.is_some());
        testing::set(Tool::Unhurt, true);
        pulls(&mut s, 5, 400);
        assert!(!there(&s) && !testing::is_on(Tool::Unhurt));
        // Nothing in the menu speaks of them.
        s.menu.note = None;
        for page in [START_PAGE, LEARN_PAGE] {
            s.menu.page = page;
            for top in 0..60 {
                (s.menu.top[page], s.menu.cursor[page]) = (top, top);
                let said = format!("{:?}", start::panel(&s)).to_lowercase();
                assert!(!said.contains("test tool"), "{page} {top}");
            }
        }
    }

    #[test]
    fn a_held_stick_goes_on_and_a_drag_takes_the_list_along() {
        if !start::tests::in_headset() {
            return;
        }
        let mut s = start::tests::opened(START_PAGE);
        let t0 = Instant::now();
        // Held for a second with the laser on a large button. A real thumb pulls at a slant and wavers.
        for i in 0..20u32 {
            let y = [-0.6, -0.5, -0.45, -0.38][i as usize % 4];
            step(&mut s, on(1, 3, 20.0 + (i % 3) as f32), 0.0, [0.7, y], t0 + Duration::from_millis(50 * u64::from(i)));
        }
        let held = s.menu.top[START_PAGE];
        assert!((5..=8).contains(&held), "{held}");
        // For longer it goes faster.
        for i in 20..40u32 {
            step(&mut s, on(1, 3, 20.0), 0.0, [0.0, -1.0], t0 + Duration::from_millis(50 * u64::from(i)));
        }
        assert!(s.menu.top[START_PAGE] >= held + 15);
        // Sideways it is nothing.
        let top = s.menu.top[START_PAGE];
        step(&mut s, None, 0.0, [1.0, 0.3], t0 + Duration::from_secs(3));
        assert_eq!(s.menu.top[START_PAGE], top);
        // The trigger takes the large buttons along with the pointer, one for each it goes by.
        (s.menu.top[START_PAGE], s.menu.cursor[START_PAGE]) = (0, 0);
        let deep = |deep: f32| Some(MenuHit { deep, ..on(1, (deep / 3.0) as usize, 10.0).unwrap() });
        step(&mut s, deep(10.0), 0.0, [0.0; 2], t0 + Duration::from_secs(4));
        for (i, (at, top)) in [(10.0, 0), (9.0, 0), (7.5, 0), (6.9, 1), (4.1, 1), (3.9, 2), (6.5, 2), (7.1, 1)].into_iter().enumerate() {
            step(&mut s, deep(at), 1.0, [0.0; 2], t0 + Duration::from_millis(4100 + 30 * i as u64));
            assert_eq!(s.menu.top[START_PAGE], top, "at {at}");
        }
        assert!(!step(&mut s, deep(7.1), 0.0, [0.0; 2], t0 + Duration::from_secs(5)) && s.menu.edit.is_none());
        // While a value is chosen the stick up or down ends that and goes on.
        s.menu.edit = Some(0);
        let top = s.menu.top[START_PAGE];
        assert!(step(&mut s, None, 0.0, [0.2, -0.9], t0 + Duration::from_secs(6)));
        assert!(s.menu.edit.is_none() && s.menu.top[START_PAGE] == top + 1);
        // The tab that is open goes back to its top.
        let tab = tab_columns(START_PAGE);
        step(&mut s, on(0, 1, tab.start + 1.0), 1.0, [0.0; 2], t0 + Duration::from_secs(7));
        assert_eq!((s.menu.page, s.menu.top[START_PAGE]), (START_PAGE, 0));
    }

    #[test]
    fn a_list_opens_and_its_arrows_choose() {
        if !start::tests::in_headset() {
            return;
        }
        assert!(larp_gpu::vr::active());
        let mut s = menu_with_options();
        s.menu = Menu { open: true, page: VR_PAGE, ..Menu::default() };
        let t0 = Instant::now();
        let row_of = |s: &mut State, want: fn(&VrRow) -> bool| {
            let row = vr_rows_shown(s, VR_PAGE).iter().position(want).unwrap();
            (s.menu.top[VR_PAGE], s.menu.cursor[VR_PAGE]) = (row, row);
            vr_current_idx(s, vr_rows_shown(s, VR_PAGE)[row])
        };
        row_of(&mut s, |r| matches!(r, VrRow::BarrelShots));
        assert!(switches(&s));
        let was = row_of(&mut s, |r| matches!(r, VrRow::PhoneSize));
        assert!(!switches(&s));
        let click = |s: &mut State, hit: Option<MenuHit>| {
            let pulled = step(s, hit, 1.0, [0.0; 2], t0);
            step(s, hit, 0.0, [0.0; 2], t0) || pulled
        };
        assert!(click(&mut s, on(1, 0, 5.0)) && s.menu.edit == Some(was));
        let arrow = |next| Some(MenuHit { next: Some(next), ..on(1, 0, 40.0).unwrap() });
        // Slid there with the trigger still down: nothing.
        step(&mut s, on(1, 3, 5.0), 1.0, [0.0; 2], t0);
        s.menu.pointer.pull = None;
        assert_eq!(row_of(&mut s, |r| matches!(r, VrRow::PhoneSize)), was);
        s.menu.edit = Some(was);
        assert!(!step(&mut s, arrow(true), 1.0, [0.0; 2], t0) && s.menu.edit == Some(was));
        step(&mut s, arrow(true), 0.0, [0.0; 2], t0);
        assert!(step(&mut s, arrow(true), 1.0, [0.0; 2], t0) && s.menu.edit == Some(was + 1));
        assert!(!step(&mut s, arrow(true), 1.0, [0.0; 2], t0 + Duration::from_millis(100)));
        assert!(step(&mut s, arrow(true), 1.0, [0.0; 2], t0 + Duration::from_millis(400)) && s.menu.edit == Some(was + 2));
        step(&mut s, None, 0.0, [0.0; 2], t0);
        assert!(step(&mut s, arrow(false), 1.0, [0.0; 2], t0) && s.menu.edit == Some(was + 1));
        // It counts without anything more.
        assert_eq!(larp_gpu::vr::phone_larger() as usize, was + 1);
        // On its name the trigger ends the choosing, on another line it goes on there.
        step(&mut s, None, 0.0, [0.0; 2], t0);
        assert!(click(&mut s, on(1, 0, 5.0)) && s.menu.edit.is_none());
        assert!(click(&mut s, on(1, 0, 5.0)) && s.menu.edit == Some(was + 1));
        let (page, first) = (VR_PAGE, s.menu.cursor[VR_PAGE]);
        s.menu.top[page] = first - 1;
        let held = larp_gpu::vr::phone_controls() as usize;
        assert!(click(&mut s, on(1, 0, 5.0)));
        assert_eq!((s.menu.cursor[page], s.menu.edit), (first - 1, Some(held)));
        // The line that says what it was takes it back there.
        act_on(&mut s, BACK);
        assert!(s.menu.edit.is_none());
        s.menu.cursor[page] = first;
        assert!(step(&mut s, on(2, ABOUT_ROWS, 5.0), 1.0, [0.0; 2], t0));
        assert_eq!(larp_gpu::vr::phone_larger() as usize, was);
        step(&mut s, None, 0.0, [0.0; 2], t0);
        assert!(!step(&mut s, on(2, ABOUT_ROWS, 5.0), 1.0, [0.0; 2], t0));
    }
}
