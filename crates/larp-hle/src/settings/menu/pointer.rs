//! The right controller on the menu in the headset: the row it points at is chosen, the trigger
//! presses it, the right stick scrolls. So does the trigger held while the pointer moves up or down.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use larp_gpu::overlay::MenuHit;

use super::{
    ABOUT_ROWS, BACK, CLOSE_AT, CONFIRM, CONTROLS_PAGE, DOWN, LEARN_PAGE, LEFT, REPEAT_AFTER, REPEAT_EVERY, RIGHT, START_PAGE, State, VISIBLE,
    VR_ADV_PAGE, VR_PAGE, act_on, choice, control_rows, fov, leave_weapon_menu, on_page, start, tab_columns, tabs, vr_choices, vr_rows_shown,
};

const PULL: f32 = 0.6;
const LET_GO: f32 = 0.35;
const PUSH: f32 = 0.5;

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
    /// What the trigger or stick holds, and when it does it again.
    again: Option<(u32, Instant)>,
}

/// A pull of the trigger on the list: a press once it is let go of, unless the list was dragged.
#[derive(Clone, Copy)]
struct Pull {
    /// The row the pointer has the list at.
    row: usize,
    /// On something to press.
    press: bool,
    dragged: bool,
    /// Rows it moved that the list has not yet: a large button goes by as a whole.
    rest: isize,
}

impl Pointer {
    /// A trigger held while the menu opens has not pressed anything in it.
    pub(super) fn opened() -> Self {
        Self { down: true, ..Self::default() }
    }

    pub(super) fn on_close(&self) -> bool {
        self.close
    }

    /// Whether what is held does something now.
    pub(super) fn repeats(&mut self, act: Option<u32>, now: Instant) -> bool {
        let due = match (act, self.again) {
            (None, _) => {
                self.again = None;
                return false;
            }
            (Some(act), Some((was, at))) if was == act => {
                if now < at {
                    return false;
                }
                REPEAT_EVERY
            }
            _ => REPEAT_AFTER,
        };
        self.again = act.map(|act| (act, now + due));
        true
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
        // The pointer trembles while a finger pulls: one row is no dragging yet.
        let row = hit.filter(|hit| hit.part == 1).map_or(pull.row, |hit| hit.row);
        let by = pull.row as isize - row as isize;
        if by == 0 || (!pull.dragged && by.abs() < 2) {
            return false;
        }
        (pull.row, pull.dragged) = (row, true);
        let moved = dragged(s, pull.rest + by);
        pull.rest = moved.1;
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
    if s.menu.edit.is_some() {
        let arrow = hit.filter(|_| down).and_then(|h| h.next).map(|next| if next { RIGHT } else { LEFT });
        let push = (stick[0].abs() > PUSH && stick[0].abs() > stick[1].abs()).then_some(if stick[0] > 0.0 { RIGHT } else { LEFT });
        if let Some(act) = arrow.or(push) {
            // Slid onto an arrow with the trigger held is no press.
            if (arrow.is_none() || pulled || s.menu.pointer.again.is_some()) && s.menu.pointer.repeats(Some(act), now) {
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
    let push = (stick[1].abs() > PUSH && stick[1].abs() >= stick[0].abs()).then_some(if stick[1] > 0.0 { super::UP } else { DOWN });
    if s.menu.pointer.repeats(push, now) {
        if front {
            start::scroll(s, push == Some(DOWN));
            return true;
        }
        let count = rows(s);
        // The list moves under the pointer; at its end the choice moves on.
        let (top, at) = (&mut s.menu.top[page], &mut s.menu.cursor[page]);
        if push == Some(super::UP) {
            (*top, *at) = (top.saturating_sub(1), at.saturating_sub(1));
        } else {
            (*top, *at) = ((*top + 1).min(count.saturating_sub(VISIBLE)), (*at + 1).min(count.saturating_sub(1)));
        }
        return true;
    }

    let Some(hit) = hit else {
        s.menu.pointer.on = None;
        return lit;
    };
    if hit.part == 0 {
        s.menu.pointer.on = None;
        let tab = tabs().iter().copied().find(|&i| hit.row == 1 && tab_columns(i).contains(&hit.column));
        return match tab {
            Some(tab) if pulled && tab != page => {
                leave_weapon_menu(s);
                (s.menu.page, s.menu.note) = (tab, None);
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

/// The trigger was pulled: on the list it is a press when it is let go of.
fn pull(s: &mut State, hit: MenuHit, on: bool, pulled: bool) -> bool {
    if pulled && hit.part == 1 {
        s.menu.pointer.pull = Some(Pull { row: hit.row, press: on, dragged: false, rest: 0 });
    }
    false
}

/// The list goes along with the pointer, by so many rows down (negative: up). Whether it moved, and
/// what is left over.
fn dragged(s: &mut State, mut by: isize) -> (bool, isize) {
    let page = s.menu.page;
    let was = s.menu.top[page];
    if matches!(page, START_PAGE | LEARN_PAGE) {
        let down = by > 0;
        while let Some(rows) = start::next_rows(s, down).filter(|&rows| by.unsigned_abs() >= rows) {
            by -= rows as isize * by.signum();
            start::scroll(s, down);
        }
        return (s.menu.top[page] != was, by);
    }
    let last = rows(s).saturating_sub(VISIBLE);
    s.menu.top[page] = (was as isize + by).clamp(0, last as isize) as usize;
    let top = s.menu.top[page];
    s.menu.cursor[page] = s.menu.cursor[page].clamp(top, top + VISIBLE - 1);
    (top != was, 0)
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
    use std::time::Duration;

    fn on(part: usize, row: usize, column: f32) -> Option<MenuHit> {
        Some(MenuHit { part, row, column, slider: false, next: None })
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
