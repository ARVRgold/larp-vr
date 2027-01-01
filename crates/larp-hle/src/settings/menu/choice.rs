//! Choosing a value: every step counts and is saved, nothing has to be confirmed. What makes the
//! title or its pictures stop for a moment follows once the choice stands still. What a setting
//! was when the menu opened stands below it, with a way back.

use std::time::{Duration, Instant};

use larp_gpu::vr;

use super::start::{self, Item};
use crate::arm_ik::testing::{self, Tool};
use super::{
    BACK, CONFIRM, CONTROLS_PAGE, ControlRow, DOWN, LEARN_PAGE, LEFT, Pick, RIGHT, START_PAGE, State, Target, Tone, UP, VR_ADV_PAGE,
    VR_PAGE, VrRow, When, apply_control_choice, change, control_choice_count, control_choice_text, control_current_idx, control_row_view,
    control_rows, hidden, index, on_page, pick, pointer, step_choice, vr_apply, vr_choices, vr_current_idx, vr_rows_shown, vr_when, weapon_field,
};

/// Steps this close together come from a held direction. The file is then written after the last.
const HELD: Duration = Duration::from_millis(200);
/// How long a choice stands still before something heavy follows it.
const RESTS: Duration = Duration::from_millis(700);

#[derive(Default)]
pub(super) struct Choices {
    /// A chosen value that is not in use yet, and when it will be.
    waits: Option<(Item, usize, Instant)>,
    /// The last step since the setting was opened.
    stepped: Option<Instant>,
    was: Vec<Was>,
}

impl Choices {
    pub(super) fn waiting(&self) -> bool {
        self.waits.is_some()
    }
}

/// A setting as it was when the menu opened.
struct Was {
    item: Item,
    /// The weapon it is for, on the rows of Weapon Calibration.
    weapon: u32,
    at: usize,
    text: String,
    /// The settings that changed along with it, and whether the hands aimed.
    others: Vec<(usize, Pick)>,
    aim: bool,
}

/// The setting the cursor is on.
fn under(s: &State) -> Option<Item> {
    let page = s.menu.page;
    let at = |len: usize| s.menu.cursor[page].min(len.saturating_sub(1));
    match page {
        START_PAGE | LEARN_PAGE => start::current(s),
        CONTROLS_PAGE => {
            let rows = control_rows(s);
            rows.get(at(rows.len())).map(|&row| if let ControlRow::PadSetting(o) = row { Item::Opt(o) } else { Item::Control(row) })
        }
        VR_PAGE | VR_ADV_PAGE => {
            let rows = vr_rows_shown(s, page);
            rows.get(at(rows.len())).map(|&row| Item::Vr(row))
        }
        _ => {
            let list = on_page(s, page);
            list.get(at(list.len())).map(|&o| Item::Opt(o))
        }
    }
}

fn weapon(s: &State, item: Item) -> u32 {
    match item {
        Item::Vr(row) if weapon_field(row).is_some() => s.menu.weapon_edit.unwrap_or_else(vr::current_weapon),
        _ => 0,
    }
}

fn count(s: &State, item: Item) -> usize {
    match item {
        Item::Vr(row) => vr_choices(s, row).len(),
        Item::Opt(o) => s.opts[o].def.choices.len() + 1,
        Item::Control(row) => control_choice_count(row),
        _ => 0,
    }
}

fn current(s: &State, item: Item) -> usize {
    match item {
        Item::Vr(row) => vr_current_idx(s, row),
        Item::Opt(o) => index(s.opts[o].wanted),
        Item::Control(row) => control_current_idx(row),
        _ => 0,
    }
}

fn text(s: &State, item: Item, at: usize) -> String {
    match item {
        Item::Vr(row) => vr_choices(s, row).into_iter().nth(at).unwrap_or_default(),
        Item::Opt(o) => s.opts[o].text(pick(at)),
        Item::Control(row) => control_choice_text(row, at),
        _ => String::new(),
    }
}

/// Whether a change of it makes the title or its pictures stop, sets a number of things, or moves
/// the screen the menu is on.
fn heavy(s: &State, item: Item) -> bool {
    match item {
        Item::Opt(o) => {
            let opt = &s.opts[o];
            let slow = matches!(
                opt.def.target,
                Target::FrameGeneration | Target::FrameGenerator | Target::RayReconstruction | Target::NeuralRendering
                    | Target::NeuralRenderingScale | Target::TextureDetail | Target::DisplayMode
            );
            match opt.when(s.live) {
                When::Now => slow,
                When::Reset => true,
                When::Start(_) => false,
            }
        }
        Item::Vr(row) => {
            use VrRow::*;
            matches!(
                row,
                FirstPerson | DisplayMode | ConsoleProfile | StereoMode | StereoModeAdv | ReconstructionFramework | AlternateOutput
                    | NativeOutput | OfxrMode | FgBackend | FgHalfLock | OfaResolution | FoveatedDlss | CheekyPeriphDlaa | DlssNr
                    | DlssNrStyle | Vrs | RayTracing | TimeOfDay | TrackedHands | MenuScreen | MenuInWorld
            )
        }
        _ => false,
    }
}

/// Whether its choices are things to be had, one of which is asked for.
fn asks(item: Item) -> bool {
    matches!(item, Item::Vr(VrRow::Test(tool)) if !tool.stays())
}

/// Whether the running game keeps the value it started with.
pub(super) fn restarts(s: &State, item: Item) -> bool {
    match item {
        Item::Vr(row) => vr_when(row).0 == "restart",
        Item::Opt(o) => matches!(s.opts[o].when(s.live), When::Start(_)),
        Item::Control(row) => control_row_view(s, row).2 == "restart",
        _ => false,
    }
}

/// The value of the setting the cursor is on is being chosen, from `at`.
pub(super) fn open(s: &mut State, at: usize) {
    s.menu.edit = Some(at);
    s.menu.choices.stepped = None;
}

/// A press while the value of `item` is being chosen.
pub(super) fn act(s: &mut State, item: Item, act: u32) {
    let Some(at) = s.menu.edit else { return };
    let n = count(s, item).max(1);
    let step = if act & (UP | LEFT) != 0 {
        n - 1
    } else if act & (DOWN | RIGHT) != 0 {
        1
    } else {
        if act & CONFIRM != 0 && s.menu.choices.stepped.is_none() && !s.menu.choices.waiting() {
            if at == current(s, item) {
                // The same again: the time of day may have gone on.
                apply(s, item, at);
            } else {
                give(s, item, at);
            }
        }
        if act & BACK != 0 && asks(item) {
            s.menu.choices.waits = None;
        }
        if act & (CONFIRM | BACK) != 0 {
            finish(s);
        }
        return;
    };
    let to = if let Item::Opt(o) = item { step_choice(s.opts[o].def, at, step, n) } else { (at + step) % n };
    choose(s, item, to);
}

/// `item` gets the value `to`: at once, or when the choice stands still.
pub(super) fn choose(s: &mut State, item: Item, to: usize) {
    let now = Instant::now();
    let held = s.menu.choices.stepped.replace(now).is_some_and(|last| now.saturating_duration_since(last) < HELD);
    // The headset's own light settings are to be seen while they change.
    let wait = if asks(item) {
        // Looked at is not taken: that is given with the choosing's end.
        Duration::from_secs(86_400)
    } else if heavy(s, item) {
        RESTS
    } else if held && !matches!(item, Item::Vr(_)) {
        HELD
    } else {
        s.menu.choices.waits = None;
        s.menu.edit = Some(to);
        give(s, item, to);
        return;
    };
    later(s, item, to, wait);
}

/// `item` gets the value `to` unless another one is chosen within `wait`.
fn later(s: &mut State, item: Item, to: usize, wait: Duration) {
    s.menu.edit = Some(to);
    s.menu.choices.waits = Some((item, to, Instant::now() + wait));
}

/// As [`choose`], for a slider that is being dragged.
pub(super) fn drag(s: &mut State, item: Item, to: usize) {
    later(s, item, to, HELD);
}

/// Gives what has stood still for long enough. Whether there was something.
pub(super) fn settle(s: &mut State, now: Instant) -> bool {
    let due = s.menu.choices.waits.take_if(|waits| now >= waits.2);
    if let Some((item, to, _)) = due {
        s.menu.note = None;
        give_other(s, item, to);
    }
    due.is_some()
}

/// Ends the choosing. The value stands.
pub(super) fn finish(s: &mut State) {
    if let Some((item, to, _)) = s.menu.choices.waits.take() {
        give_other(s, item, to);
    }
    s.menu.edit = None;
    if s.menu.weapon_edit.take().is_some() {
        super::keep_weapons(s);
    }
}

/// Round and back to the value it has is no change.
fn give_other(s: &mut State, item: Item, to: usize) {
    if current(s, item) != to {
        give(s, item, to);
    }
}

fn apply(s: &mut State, item: Item, to: usize) {
    match item {
        Item::Vr(row) => vr_apply(s, row, to),
        Item::Opt(o) => change(s, o, pick(to)),
        Item::Control(row) => apply_control_choice(s, row, to),
        _ => {}
    }
}

fn give(s: &mut State, item: Item, to: usize) {
    if matches!(item, Item::Opt(o) if hidden(s.opts[o].def, to)) {
        return;
    }
    let (page, weapon) = (s.menu.page, weapon(s, item));
    let place = matches!(page, START_PAGE | LEARN_PAGE).then(|| start::place(s)).flatten();
    let entry = s.menu.choices.was.iter().position(|w| (w.item, w.weapon) == (item, weapon)).unwrap_or_else(|| {
        let at = current(s, item);
        let was = Was { item, weapon, at, text: text(s, item, at), others: Vec::new(), aim: vr::motion_controls() };
        s.menu.choices.was.push(was);
        s.menu.choices.was.len() - 1
    });
    let aims = matches!(item, Item::Vr(VrRow::TrackedHands | VrRow::FirstPerson));
    if aims && vr::motion_controls() != s.menu.choices.was[entry].aim {
        // An external body mod turned it off, which only that one needs.
        vr::set_motion_controls(s.menu.choices.was[entry].aim);
    }
    let before: Vec<Pick> = s.opts.iter().map(|o| o.wanted).collect();
    apply(s, item, to);
    let was = &mut s.menu.choices.was[entry];
    for (o, (&before, opt)) in before.iter().zip(&s.opts).enumerate() {
        if opt.wanted != before && item != Item::Opt(o) && !was.others.iter().any(|other| other.0 == o) {
            was.others.push((o, before));
        }
    }
    let now = current(s, item);
    if now == s.menu.choices.was[entry].at {
        for (o, before) in s.menu.choices.was.swap_remove(entry).others {
            super::change_at(s, o, before, item == Item::Vr(VrRow::ConsoleProfile));
        }
    }
    // What could not be set or saved shows the value it still has.
    if s.menu.edit.is_some() {
        s.menu.edit = Some(now);
    }
    // A changed setting may show or hide others: stay on this one.
    if let Some(place) = place {
        start::stay(s, place);
    } else if let (VR_PAGE | VR_ADV_PAGE, Item::Vr(row)) = (page, item)
        && let Some(at) = vr_rows_shown(s, page).iter().position(|&r| r == row)
    {
        s.menu.cursor[page] = at;
    }
}

fn was(s: &State, item: Item) -> Option<&Was> {
    let weapon = weapon(s, item);
    s.menu.choices.was.iter().find(|w| (w.item, w.weapon) == (item, weapon))
}

/// The setting the cursor is on gets the value it had when the menu opened. Whether it had another.
pub(super) fn back(s: &mut State) -> bool {
    let Some(item) = under(s) else { return false };
    let waited = s.menu.choices.waits.take().is_some();
    // Its choices may be others by now, so by name.
    let to = was(s, item).map(|w| (0..count(s, item)).find(|&at| text(s, item, at) == w.text).unwrap_or(w.at));
    if to.is_none() && !waited {
        return false;
    }
    s.menu.note = None;
    s.menu.edit = None;
    if let Some(to) = to {
        give(s, item, to);
    }
    finish(s);
    true
}

/// What stands below a setting that was changed: what it was, and how to go back.
pub(super) fn said(s: &State) -> Option<(String, Tone)> {
    let item = under(s)?;
    let waits = s.menu.choices.waits.is_some_and(|w| w.0 == item);
    let was = match was(s, item) {
        Some(was) => was.text.clone(),
        None if waits => text(s, item, current(s, item)),
        None => return None,
    };
    if waits && asks(item) {
        return Some(("Confirm to get it.".into(), Tone::Later));
    }
    let (what, tone) = if waits {
        ("In a moment.", Tone::Later)
    } else if restarts(s, item) {
        ("Saved, needs a restart.", Tone::Later)
    } else if item == Item::Vr(VrRow::Test(Tool::Fireworks)) {
        (if testing::is_on(Tool::Fireworks) { "Look up!" } else { "Over." }, Tone::Now)
    } else if matches!(item, Item::Vr(VrRow::Test(_))) {
        ("Until you quit the game.", Tone::Now)
    } else {
        ("Saved.", Tone::Now)
    };
    let back = if pointer::there() && s.menu.weapon_menu.is_none() { " Trigger here: go back." } else { "" };
    Some((format!("{what} Was: {was}.{back}"), tone))
}

#[cfg(test)]
mod tests {
    use super::start::tests::{in_headset, saving};
    use super::*;
    use crate::settings::menu::{COLUMNS, HDR_FX_PAGE, LABEL_AT, PICTURE_PAGE, act_on, close, overlay, vr_rows_for};
    use crate::settings::{file, options};

    fn option(s: &State, key: &str) -> usize {
        s.opts.iter().position(|o| o.def.key == key).unwrap()
    }

    /// Puts the cursor of a page's own list on the option.
    fn on(s: &mut State, page: usize, key: &str) -> usize {
        let o = option(s, key);
        s.menu.page = page;
        s.menu.cursor[page] = on_page(s, page).iter().position(|&x| x == o).unwrap();
        o
    }

    fn on_row(s: &mut State, row: VrRow) {
        s.menu.page = if vr_rows_for(VR_PAGE).contains(&row) { VR_PAGE } else { VR_ADV_PAGE };
        s.menu.cursor[s.menu.page] = vr_rows_for(s.menu.page).iter().position(|&r| r == row).unwrap();
    }

    fn saved(s: &State, o: usize) -> Pick {
        options(&s.path, &file::File::parse(&std::fs::read_to_string(&s.path).unwrap()))[o].wanted
    }

    #[test]
    fn a_step_counts_and_is_saved_and_what_it_was_stays_known() {
        if !in_headset() {
            return;
        }
        let mut s = saving(PICTURE_PAGE, "at-once");
        let o = on(&mut s, PICTURE_PAGE, "upscaler_sharpening");
        assert_eq!(said(&s), None);
        act_on(&mut s, CONFIRM);
        assert_eq!((s.menu.edit, said(&s)), (Some(0), None));
        act_on(&mut s, RIGHT);
        assert_eq!((s.menu.edit, s.opts[o].wanted, s.opts[o].running, saved(&s, o)), (Some(1), Some(0), Some(0), Some(0)));
        let line = said(&s).unwrap().0;
        assert!(line.starts_with("Saved. Was: default") && line.contains("go back"), "{line}");
        // Steps of a held direction are written once, after the last.
        act_on(&mut s, RIGHT);
        act_on(&mut s, RIGHT);
        assert_eq!((s.menu.edit, saved(&s, o)), (Some(3), Some(0)));
        let now = Instant::now();
        assert!(!settle(&mut s, now) && settle(&mut s, now + HELD) && !settle(&mut s, now + HELD));
        assert_eq!((s.menu.edit, saved(&s, o)), (Some(3), Some(2)));
        act_on(&mut s, BACK);
        assert_eq!((s.menu.open, s.menu.edit, s.opts[o].wanted), (true, None, Some(2)));
        // Still known after the row was left, until it is as it was.
        act_on(&mut s, DOWN);
        assert_eq!(said(&s), None);
        assert!(!back(&mut s));
        act_on(&mut s, UP);
        assert!(said(&s).unwrap().0.starts_with("Saved. Was: default"));
        assert!(back(&mut s));
        assert_eq!((said(&s), s.opts[o].wanted, saved(&s, o)), (None, None, None));
        std::fs::remove_file(&s.path).unwrap();
    }

    #[test]
    fn what_stops_the_picture_waits_until_the_choice_stands() {
        if !in_headset() {
            return;
        }
        let mut s = saving(HDR_FX_PAGE, "rests");
        s.live = true;
        let o = on(&mut s, HDR_FX_PAGE, "taa");
        assert_eq!(s.opts[o].when(true), When::Reset);
        act_on(&mut s, CONFIRM);
        act_on(&mut s, RIGHT);
        assert_eq!((s.menu.edit, s.opts[o].wanted, s.opts[o].queued), (Some(1), None, None));
        assert!(said(&s).unwrap().0.starts_with("In a moment. Was: title"));
        let now = Instant::now();
        assert!(!settle(&mut s, now + HELD) && settle(&mut s, now + RESTS));
        assert_eq!((s.menu.edit, s.opts[o].wanted, s.opts[o].queued, saved(&s, o)), (Some(1), Some(0), Some(Some(0)), Some(0)));
        // There and back in time is no change.
        s.opts[o].queued = None;
        act_on(&mut s, RIGHT);
        act_on(&mut s, LEFT);
        assert!(settle(&mut s, now + 2 * RESTS));
        assert_eq!((s.menu.edit, s.opts[o].queued), (Some(1), None));
        // The button gives it without the wait, and so does closing.
        act_on(&mut s, RIGHT);
        act_on(&mut s, CONFIRM);
        assert_eq!((s.menu.edit, s.opts[o].wanted), (None, Some(1)));
        act_on(&mut s, CONFIRM);
        act_on(&mut s, RIGHT);
        close(&mut s);
        assert_eq!((s.menu.edit, s.opts[o].wanted, saved(&s, o)), (None, Some(2), Some(2)));
        std::fs::remove_file(&s.path).unwrap();
    }

    #[test]
    fn going_back_takes_the_settings_along_that_changed_with_it() {
        if !in_headset() {
            return;
        }
        let mut s = saving(VR_ADV_PAGE, "along");
        let shadows = option(&s, "rt_local_shadows");
        change(&mut s, shadows, Some(2));
        on_row(&mut s, VrRow::RayTracing);
        let was = vr::rt_mode();
        for (steps, mode) in [(1, 1), (3, 3)] {
            act_on(&mut s, CONFIRM);
            for _ in 0..(steps + 4 - was) % 4 {
                act_on(&mut s, RIGHT);
            }
            assert_eq!(vr::rt_mode(), was);
            act_on(&mut s, CONFIRM);
            assert_eq!((vr::rt_mode(), s.opts[shadows].wanted), (mode, Some(0)));
            assert!(back(&mut s));
            assert_eq!((vr::rt_mode(), s.opts[shadows].wanted, saved(&s, shadows)), (was, Some(2), Some(2)));
        }
        // The hands aim again once an external body mod is passed by.
        vr::set_motion_controls(true);
        on_row(&mut s, VrRow::TrackedHands);
        let was = vr::tracked_hands();
        for to in [2, was] {
            act_on(&mut s, CONFIRM);
            for _ in 0..(to + 3 - vr::tracked_hands()) % 3 {
                act_on(&mut s, RIGHT);
            }
            assert_eq!(s.menu.edit, Some(to as usize));
            act_on(&mut s, CONFIRM);
            assert_eq!((vr::tracked_hands(), vr::motion_controls()), (to, to != 2));
        }
        assert_eq!(said(&s), None);
        std::fs::remove_file(&s.path).unwrap();
    }

    #[test]
    fn another_console_waits_for_the_next_start() {
        if !in_headset() {
            return;
        }
        let mut s = saving(VR_ADV_PAGE, "console");
        let console = Item::Vr(VrRow::ConsoleProfile);
        let of = |s: &State, key: &str| s.opts.iter().position(|o| o.def.key == key).unwrap();
        let (water, blur) = (of(&s, "water_quality"), of(&s, "motion_blur"));
        // What the player has set is there again once the console is the old one.
        super::super::change(&mut s, water, Some(0));
        let was = s.opts.iter().map(|o| (o.wanted, o.running, o.queued)).collect::<Vec<_>>();
        give(&mut s, console, 2);
        assert!(s.opts[water].wanted != Some(0) && s.opts[blur].wanted.is_some());
        assert!(s.opts.iter().zip(&was).all(|(o, was)| (o.running, o.queued) == (was.1, was.2)));
        give(&mut s, console, 1);
        assert_eq!(s.opts[blur].wanted, None);
        give(&mut s, console, 0);
        assert_eq!(s.opts.iter().map(|o| (o.wanted, o.running, o.queued)).collect::<Vec<_>>(), was);
    }

    #[test]
    fn a_tab_or_closing_keeps_the_value() {
        if !in_headset() {
            return;
        }
        let mut s = saving(START_PAGE, "tab");
        let tile = (0..12).find(|&at| {
            s.menu.cursor[START_PAGE] = at;
            start::place(&s) == Some((Item::Vr(VrRow::HudScale), true))
        });
        assert!(tile.is_some());
        let was = current(&s, Item::Vr(VrRow::HudScale));
        act_on(&mut s, CONFIRM);
        act_on(&mut s, LEFT);
        act_on(&mut s, super::super::NEXT_PAGE);
        assert_eq!((s.menu.page, s.menu.edit), (LEARN_PAGE, None));
        assert_ne!(current(&s, Item::Vr(VrRow::HudScale)), was);
        act_on(&mut s, super::super::PREV_PAGE);
        assert!(back(&mut s));
        assert_eq!(current(&s, Item::Vr(VrRow::HudScale)), was);
        assert_eq!(start::place(&s), Some((Item::Vr(VrRow::HudScale), true)));
    }

    #[test]
    fn a_weapon_moves_while_it_is_calibrated() {
        if !in_headset() {
            return;
        }
        // Nothing here ends the choosing, which would write a file beside this test.
        let mut s = saving(VR_PAGE, "weapon");
        vr::note_weapon_in_hand(7, 1.0, true, true);
        super::super::open_weapon_menu(&mut s);
        act_on(&mut s, CONFIRM);
        act_on(&mut s, RIGHT);
        act_on(&mut s, RIGHT);
        assert_eq!((vr::weapon_calib(7)[0], s.menu.weapon_edit), (2, Some(7)));
        assert!(said(&s).unwrap().0.ends_with("Was: 0 mm."));
        // The one it began on keeps moving when another is drawn.
        vr::note_weapon_in_hand(8, 1.0, true, true);
        act_on(&mut s, LEFT);
        assert_eq!((vr::weapon_calib(7)[0], vr::weapon_calib(8)[0]), (1, 0));
    }

    /// One line on every page, whatever the value's name.
    #[test]
    fn what_it_was_fits() {
        if !in_headset() {
            return;
        }
        let mut s = saving(START_PAGE, "fits");
        let room = overlay::menu_text_columns(COLUMNS - LABEL_AT);
        for mode in 0..=10 {
            vr::set_stereo_mode(mode);
            for (at, _) in start::lines(&s, START_PAGE).iter().enumerate().skip(1) {
                s.menu.cursor[START_PAGE] = at;
                let Some(item) = under(&s) else { continue };
                for was in 0..count(&s, item) {
                    let entry = Was { item, weapon: 0, at: was, text: text(&s, item, was), others: Vec::new(), aim: false };
                    s.menu.choices.was = vec![entry];
                    let line = said(&s).unwrap().0;
                    assert!(line.len() <= room, "{room}: {line}");
                }
            }
        }
    }
}
