//! The headset's first page: what most players look for as large buttons, and below them every
//! setting of the other pages under headings. Each setting is changed by the page it has always
//! been on, so both show the same. The page about the controls is drawn and moved the same way.

use larp_gpu::overlay::{self, Band, Icon, MenuHit, PADS_ROWS, Panel, Row, TILES_ROWS, Tone};

use super::{
    BACK, COLUMNS, CONFIRM, CONTROLS_PAGE, ControlRow, DOWN, EDIT_HINTS, HDR_FX_PAGE, LABEL_AT, LEARN_PAGE, LEFT, NEXT_PAGE, PICTURE_PAGE,
    PREV_PAGE, RIGHT, State, UNTESTED_PAGE, UP, VALUE_AT, VISIBLE, VR_ADV_PAGE, VR_PAGE, VrRow, WHEN_AT, about_rows,
    act_on, choice, close, control_choice_text, control_row_view, control_rows, header, learn, left_out, limiter_row, on_page, pick,
    pointer, row, rule, span, turn_page, vr_choices, vr_current_idx, vr_row_meta, vr_rows_for, vr_value_at, vr_when, when_text,
};

use crate::arm_ik::testing;
use crate::settings::{NATIVE_SIZE, When};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Item {
    /// To the page about the controls.
    Learn,
    /// Down to the test tools, in a build that has them.
    Tools,
    /// Down to the two lines below, which lead to every setting.
    Find,
    /// The settings from A to Z, at that letter.
    Letter(char),
    /// Those about one thing: its place in [`headings`].
    Group(usize),
    /// Starts or stops the practice.
    Practice,
    /// The same with a part of it.
    Course(super::learn::Course),
    /// The practice's next step.
    Skip,
    /// What a button does, by its place in [`learn::KEYS`].
    Key(usize),
    Vr(VrRow),
    Opt(usize),
    Control(ControlRow),
}

/// A large button: its name and what it is for, in two short lines.
pub(super) struct Big {
    pub item: Item,
    pub name: &'static str,
    pub about: [&'static str; 2],
}

pub(super) enum Line {
    Big(Vec<Big>),
    Head(&'static str),
    One(Item),
    /// Several short ones beside each other.
    Row(Vec<Item>),
}

impl Line {
    fn height(&self) -> usize {
        if matches!(self, Line::Big(_)) { TILES_ROWS as usize } else { 1 }
    }

    fn items(&self) -> Vec<Item> {
        match self {
            Line::Big(tiles) => tiles.iter().map(|b| b.item).collect(),
            Line::One(item) => vec![*item],
            Line::Row(items) => items.clone(),
            Line::Head(_) => Vec::new(),
        }
    }

    /// The one of them at that column.
    fn across(&self, column: f32) -> usize {
        let count = match self {
            Line::Big(_) => 2,
            Line::Row(items) => items.len().max(1),
            _ => return 0,
        };
        ((column.max(0.0) * count as f32 / f32::from(COLUMNS)) as usize).min(count - 1)
    }
}

/// The groups of the headset's settings, in their order below the large buttons.
const GROUPS: [&str; 8] = [
    "View and 3D",
    "Smoothness and delay",
    "Hands, body and weapons",
    "Controllers, phone and menu",
    "Screen, HUD and comfort",
    "Graphics detail and ray tracing",
    "World, content and diagnosis",
    if testing::MENU { "Test tools: weapons, vehicles, no danger" } else { "" },
];

fn group(row: VrRow) -> usize {
    use VrRow::*;
    match row {
        FirstPerson | DisplayMode | Resolution | AutoResScale | StereoMode | StereoModeAdv | AsymAer | Fov | Sharpening | WorldScale | ViewTilt
        | Recenter | NonlinearOuter | NonlinearGrid | NonlinearGaze => 0,
        ReconstructionFramework | AlternateOutput | NativeOutput | OfxrMode | FgBackend | FgHalfLock | OfaResolution | AerCabinSr
        | AerMotionRecovery | NativeDeferLists | LateTick | FreePairs | CameraPrediction | HeadLead | LateWarp | LateHands | HandBackground | HandLead | ExactFrames | CleanEdges | AfwNear | AfwNearVeh
        | HybridFill | HybridReflect | SharedMotion | WaterDepth => 1,
        TrackedHands | WristPitch | BodyModel | BodyTurn | HeldSize | PistolSize | WeaponSeat | WeaponCalibration | TwoHandGrab | LeftHandAims | VirtualStock | ManualReload
        | RevolverReload | WeaponRecoil | RifleScope | ScopeUpright | ScopeZoom | ScopeDamping | Scope3d | ScopeStab | ScopePitch | ScopeDof | ScopeDetail | WeaponDamping | ReloadArrows | ShotgunPump | RifleBolt | WeaponSync | WeaponFingers | HandFingers | PistolSpin | BarrelShots | AimDot | MotionControls | AimEye
        | VehicleHeadAim | Holsters | DrawAnywhere | HandGrab | HandGoods | HandMarks | HandDoors | HandPeople | HandFists | HandBlades | HandThrows | HandFishing | KnifeGrip | GunThreat | PeopleStagger | HandClimb | HandSwim | HandChute | HandGestures | HandFood | WeaponForward | WeaponUp | WeaponRight | WeaponPitch | WeaponYaw | WeaponRoll | SupportForward
        | SupportUp | SupportRight | SupportPitch | SupportYaw | SupportRoll | WeaponReset | WeaponSave => 2,
        ButtonLayout | HandSteering | HandThrottle | HandPaddle | HandFlying | FlightHands | PhoneHand | DpadMod | PhoneControls | PhoneSize | PhoneTouch | LaserMenu | WheelLaser | HandMarkers | VehicleForward | VehicleHands | StickDrives | BikeLean | PlaneLean | VehicleLean => 3,
        SnapTurn | Tunnel | HudScale | HudFollow | AimHud3d | MenuScreen | MenuInWorld | CutsceneView | EdgeFade => 4,
        ConsoleProfile | AdaptiveLod | AdaptiveCrowd | RayTracing | RtPerEye | RtHistoryFix | RtReflHistory | HairSync | FoveatedDlss
        | CheekyPeriphDlaa | DlssNr | DlssNrStyle | Vrs | CarMirrors => 5,
        TimeOfDay | NoNudity | PerfOverlay | ThrottleMirror | PacingTrace | HybridDebug => 6,
        Test(_) => 7,
    }
}

fn big(item: Item, name: &'static str, about: [&'static str; 2]) -> Big {
    Big { item, name, about }
}

pub(super) const BUTTON_LAYOUT: [&str; 2] = ["One Job Per Hand: right for weapons, left for", "steering and phone. Classic: as it was before."];

/// The large buttons, two in a row.
fn large(s: &State) -> Vec<Big> {
    let setting = |key: &str| s.opts.iter().position(|o| o.def.key == key).map(Item::Opt);
    let when = |item: Item| if choice::restarts(s, item) { "Changes when you restart the game." } else { "Changes at once." };
    let mut all = vec![
        big(Item::Learn, "Learn the controls", ["New here? Practise every button step by step,", "or look up what each one does."]),
        big(Item::Vr(VrRow::Recenter), "Recenter the view", ["Look ahead the way you play, then press here.", "In the game: hold both grips and press Y."]),
        big(Item::Vr(VrRow::Resolution), "Resolution", ["Higher is sharper, lower is smoother.", "Changes when you restart the game."]),
    ];
    if let Some(item) = setting("upscaler_mode") {
        all.push(big(item, "Detail or speed (DLSS)", ["Quality looks best, Performance runs fastest.", when(item)]));
    }
    all.extend([
        big(Item::Vr(VrRow::StereoMode), "3D mode", ["Native Stereo draws both eyes for every picture.", "Alternate AER draws them in turn and asks for less."]),
        big(Item::Vr(VrRow::PerfOverlay), "Frame rate counter", ["Shows in the headset how many pictures", "you get in a second. Changes at once."]),
        big(Item::Vr(VrRow::FirstPerson), "Camera", ["First person: through the character's eyes.", "Third person: from behind."]),
        big(Item::Vr(VrRow::HudScale), "Map and HUD position", ["Smaller brings the map and messages closer to", "the middle, where they are easier to read."]),
        big(Item::Vr(VrRow::BodyModel), "Arms and body", ["Whether you see arms only, or arms", "and a body when you look down."]),
        big(Item::Vr(VrRow::ButtonLayout), "Button layout", BUTTON_LAYOUT),
    ]);
    if testing::MENU {
        all.push(big(Item::Tools, "Test tools", ["Every gun, a plane, endless ammunition", "and more, to try things out."]));
    }
    all.push(big(Item::Find, "Find a setting", ["By its first letter, or by what it", "is about."]));
    all
}

pub(super) fn lines(s: &State, page: usize) -> Vec<Line> {
    if page == LEARN_PAGE {
        return learn::lines(s);
    }
    let mut lines = Vec::new();
    let mut tiles = large(s).into_iter();
    loop {
        let pair: Vec<Big> = tiles.by_ref().take(2).collect();
        if pair.is_empty() {
            break;
        }
        lines.push(Line::Big(pair));
    }
    let groups = listed(s);
    let mut named: Vec<(String, Item)> = groups.iter().filter(|g| g.0 != GROUPS[TOOLS]).flat_map(|g| &g.1).map(|&i| (label(s, i).to_uppercase(), i)).collect();
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let first = |name: &str| name.chars().next().map_or(' ', |c| if c.is_ascii_digit() { '0' } else { c });
    let mut letters: Vec<char> = named.iter().map(|n| first(&n.0)).collect();
    letters.dedup();
    lines.push(Line::Head(FIND));
    lines.extend(letters.chunks(letters.len().div_ceil(2).max(1)).map(|half| Line::Row(half.iter().map(|&c| Item::Letter(c)).collect())));
    let two: Vec<Item> = (0..groups.len()).map(Item::Group).collect();
    lines.extend(two.chunks(2).map(|pair| Line::Row(pair.to_vec())));
    if s.menu.by_name {
        for &letter in &letters {
            lines.push(Line::Head(LETTERS.iter().find(|l| l.starts_with(letter)).copied().unwrap_or("Others")));
            lines.extend(named.iter().filter(|n| first(&n.0) == letter).map(|n| Line::One(n.1)));
        }
    }
    for (name, items) in groups.into_iter().filter(|g| !s.menu.by_name || g.0 == GROUPS[TOOLS]) {
        lines.push(Line::Head(name));
        lines.extend(items.into_iter().map(Line::One));
    }
    lines
}

const FIND: &str = "Find a setting: by its first letter, or by what it is about";
const TOOLS: usize = 7;
const LETTERS: [&str; 27] = [
    "0 to 9", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
];

/// Every setting under its heading.
fn listed(s: &State) -> Vec<(&'static str, Vec<Item>)> {
    let vr: Vec<VrRow> = [VR_PAGE, VR_ADV_PAGE].into_iter().flat_map(vr_rows_for).collect();
    let mut out: Vec<(&'static str, Vec<Item>)> =
        GROUPS.iter().enumerate().map(|(at, name)| (*name, vr.iter().filter(|&&row| group(row) == at).map(|&row| Item::Vr(row)).collect())).collect();
    for (name, page) in [("Picture and performance", PICTURE_PAGE), ("Colours and effects", HDR_FX_PAGE)] {
        out.push((name, on_page(s, page).into_iter().map(Item::Opt).collect()));
    }
    let controls = control_rows(s).into_iter().map(|c| match c {
        ControlRow::PadSetting(o) => Item::Opt(o),
        c => Item::Control(c),
    });
    out.push(("Sticks, buttons, mouse and keyboard", controls.collect()));
    out.push(("Untested: what these do here is not known", on_page(s, UNTESTED_PAGE).into_iter().map(Item::Opt).collect()));
    out.retain(|g| !g.1.is_empty());
    out
}

fn label(s: &State, item: Item) -> &'static str {
    match item {
        Item::Vr(row) => vr_row_meta(row).0,
        Item::Opt(o) => s.opts[o].def.label,
        Item::Control(c) => control_row_view(s, c).0,
        _ => "",
    }
}

/// Puts the line with that heading at the top, and the cursor on the first thing below it.
fn go_to(s: &mut State, head: &str) {
    let page = s.menu.page;
    let lines = lines(s, page);
    let Some(at) = lines.iter().position(|l| matches!(l, Line::Head(name) if *name == head)) else { return };
    let Some(cursor) = stops(&lines).iter().position(|stop| stop.0 > at) else { return };
    (s.menu.cursor[page], s.menu.top[page]) = (cursor, at.min(last_top(&lines, space(page))));
}

/// How many rows the next line takes that goes out of sight above, or comes back there.
pub(super) fn next_rows(s: &State, down: bool) -> Option<usize> {
    let page = s.menu.page;
    let (lines, top) = (lines(s, page), s.menu.top[page]);
    if down { (top < last_top(&lines, space(page))).then(|| lines[top].height()) } else { top.checked_sub(1).map(|at| lines[at].height()) }
}

/// The page that changes `item`, and its row there.
fn home(s: &State, item: Item) -> Option<(usize, usize)> {
    match item {
        Item::Vr(r) => [VR_PAGE, VR_ADV_PAGE].into_iter().find_map(|p| Some((p, vr_rows_for(p).iter().position(|&x| x == r)?))),
        // The pad's settings are the first rows of their page.
        Item::Opt(o) => [PICTURE_PAGE, HDR_FX_PAGE, CONTROLS_PAGE, UNTESTED_PAGE]
            .into_iter()
            .find_map(|p| Some((p, on_page(s, p).iter().position(|&x| x == o)?))),
        Item::Control(c) => Some((CONTROLS_PAGE, control_rows(s).iter().position(|&x| x == c)?)),
        Item::Learn | Item::Tools | Item::Find | Item::Letter(_) | Item::Group(_) | Item::Practice | Item::Course(_) | Item::Skip | Item::Key(_) => None,
    }
}

/// Every place the cursor can be: its line, its place in it, and what is there.
fn stops(lines: &[Line]) -> Vec<(usize, usize, Item)> {
    lines.iter().enumerate().flat_map(|(at, line)| line.items().into_iter().enumerate().map(move |(i, item)| (at, i, item))).collect()
}

/// The rows of the page's list: the controllers stand above that of the controls.
fn space(page: usize) -> usize {
    if page == LEARN_PAGE { VISIBLE - PADS_ROWS as usize } else { VISIBLE }
}

/// The lines from `top` on that show whole.
fn shown(lines: &[Line], top: usize, space: usize) -> usize {
    let mut left = space;
    lines[top.min(lines.len())..].iter().take_while(|l| { let fits = l.height() <= left; left = left.saturating_sub(l.height()); fits }).count()
}

/// The last `top` that fills the page.
fn last_top(lines: &[Line], space: usize) -> usize {
    (0..lines.len()).find(|&top| top + shown(lines, top, space) >= lines.len()).unwrap_or(0)
}

fn keep_in_sight(s: &mut State, page: usize, lines: &[Line], line: usize) {
    let space = space(page);
    let mut top = s.menu.top[page].min(last_top(lines, space));
    // With the heading above it.
    let first = if line > 0 && matches!(lines[line - 1], Line::Head(_)) { line - 1 } else { line };
    top = top.min(first);
    while line >= top + shown(lines, top, space) {
        top += 1;
    }
    s.menu.top[page] = top;
}

/// What the cursor is on, and whether that is a large button.
pub(super) fn place(s: &State) -> Option<(Item, bool)> {
    let page = s.menu.page;
    let lines = lines(s, page);
    let stops = stops(&lines);
    stops.get(s.menu.cursor[page].min(stops.len().saturating_sub(1))).map(|stop| (stop.2, matches!(lines[stop.0], Line::Big(_))))
}

/// Puts the cursor there again: a changed setting may show or hide others.
pub(super) fn stay(s: &mut State, place: (Item, bool)) {
    let page = s.menu.page;
    let lines = lines(s, page);
    let stops = stops(&lines);
    let same = |stop: &(usize, usize, Item)| (stop.2, matches!(lines[stop.0], Line::Big(_))) == place;
    let to = stops.iter().position(same).unwrap_or(s.menu.cursor[page].min(stops.len().saturating_sub(1)));
    s.menu.cursor[page] = to;
    keep_in_sight(s, page, &lines, stops[to].0);
}

pub(super) fn current(s: &State) -> Option<Item> {
    place(s).map(|place| place.0)
}

pub(super) fn switches(s: &State) -> bool {
    matches!(current(s), Some(Item::Vr(row)) if vr_choices(s, row).len() == 2)
}

pub(super) fn act(s: &mut State, act: u32) {
    let page = s.menu.page;
    let lines_now = lines(s, page);
    let stops_now = stops(&lines_now);
    let at = s.menu.cursor[page].min(stops_now.len().saturating_sub(1));
    let Some(&(line, tile, item)) = stops_now.get(at) else { return };
    if s.menu.edit.is_some() || act & CONFIRM != 0 {
        press(s, item, act);
        if s.menu.open && s.menu.page == page && !matches!(item, Item::Tools | Item::Find | Item::Letter(_) | Item::Group(_)) {
            stay(s, (item, matches!(lines_now[line], Line::Big(_))));
        }
        return;
    }
    s.menu.note = None;
    let beside = |line: usize| stops_now.iter().rposition(|stop| stop.0 == line && stop.1 <= tile);
    let to = if act & UP != 0 {
        (0..line).rev().find_map(beside).or(Some(stops_now.len() - 1))
    } else if act & DOWN != 0 {
        (line + 1..lines_now.len()).find_map(beside).or(Some(0))
    } else if act & LEFT != 0 && tile > 0 {
        Some(at - 1)
    } else if act & RIGHT != 0 && stops_now.get(at + 1).is_some_and(|next| next.0 == line) {
        Some(at + 1)
    } else if act & (LEFT | PREV_PAGE) != 0 {
        turn_page(s, -1);
        None
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        turn_page(s, 1);
        None
    } else {
        if act & BACK != 0 {
            close(s);
        }
        None
    };
    if let Some(to) = to {
        s.menu.cursor[page] = to;
        keep_in_sight(s, page, &lines_now, stops_now[to].0);
    }
}

/// Gives `act` to the page `item` belongs to.
fn press(s: &mut State, item: Item, act: u32) {
    match item {
        Item::Learn => (s.menu.page, s.menu.note) = (LEARN_PAGE, None),
        Item::Tools => go_to(s, GROUPS[TOOLS]),
        Item::Find => go_to(s, FIND),
        Item::Letter(c) => {
            s.menu.by_name = true;
            go_to(s, LETTERS.iter().find(|l| l.starts_with(c)).copied().unwrap_or("Others"));
        }
        Item::Group(at) => {
            s.menu.by_name = false;
            if let Some(name) = listed(s).get(at).map(|g| g.0) {
                go_to(s, name);
            }
        }
        Item::Practice | Item::Course(_) | Item::Skip | Item::Key(_) => learn::press(s, item),
        Item::Vr(_) | Item::Opt(_) | Item::Control(_) => {
            let Some((page, row)) = home(s, item) else { return };
            let from = s.menu.page;
            let kept = (s.menu.cursor[page], s.menu.top[page]);
            (s.menu.page, s.menu.cursor[page]) = (page, row);
            act_on(s, act);
            if s.menu.weapon_menu.is_some() {
                // It stays open there, with the weapon in sight.
                (s.menu.weapon_menu, s.menu.weapon_from_start) = (Some(kept), true);
                return;
            }
            (s.menu.cursor[page], s.menu.top[page]) = kept;
            if s.menu.open && s.menu.page == page {
                s.menu.page = from;
            }
        }
    }
}

/// The right stick moves the page by a line, and the cursor only to stay on it.
pub(super) fn scroll(s: &mut State, down: bool) {
    let page = s.menu.page;
    let lines = lines(s, page);
    let space = space(page);
    let top = s.menu.top[page];
    let top = if down { (top + 1).min(last_top(&lines, space)) } else { top.saturating_sub(1) };
    s.menu.top[page] = top;
    let seen = top..top + shown(&lines, top, space);
    let stops = stops(&lines);
    let at = s.menu.cursor[page].min(stops.len().saturating_sub(1));
    if !seen.contains(&stops[at].0) {
        let on = |stop: &(usize, usize, Item)| seen.contains(&stop.0);
        s.menu.cursor[page] = if stops[at].0 < seen.start { stops.iter().position(on) } else { stops.iter().rposition(on) }.unwrap_or(at);
        s.menu.note = None;
    }
}

/// The pointer is at `hit`: whether the cursor moved, and whether it is on something to press.
pub(super) fn pointed(s: &mut State, hit: MenuHit, pulled: bool) -> (bool, bool) {
    let page = s.menu.page;
    let above = usize::from(page == LEARN_PAGE);
    let lines = lines(s, page);
    let line = (hit.part == 1 && hit.row >= above).then(|| s.menu.top[page] + hit.row - above);
    let line = line.filter(|&line| line < lines.len() && line < s.menu.top[page] + shown(&lines, s.menu.top[page], space(page)));
    let across = line.map_or(0, |line| lines[line].across(hit.column));
    let to = line.and_then(|line| {
        let tile = across;
        stops(&lines).iter().position(|stop| (stop.0, stop.1) == (line, tile))
    });
    let on = to.map(|_| 32 * hit.row + across);
    let moved = to.is_some() && s.menu.pointer.on != on && s.menu.cursor[page] != to.unwrap();
    s.menu.pointer.on = on;
    if let Some(to) = to.filter(|_| moved || pulled) {
        if moved {
            s.menu.note = None;
        }
        s.menu.cursor[page] = to;
    }
    (moved, to.is_some())
}

/// What a line of the list shows.
struct View {
    label: &'static str,
    value: String,
    value_at: u16,
    when: (&'static str, Tone),
    about: String,
    /// When a change takes effect, in words.
    effect: (String, Tone),
}

fn found(label: &'static str, about: &str) -> View {
    View { label, value: String::new(), value_at: VALUE_AT, when: ("", Tone::Dim), about: about.to_owned(), effect: (String::new(), Tone::Dim) }
}

fn takes_effect(s: &State, item: Item) -> (String, Tone) {
    let native = matches!(item, Item::Opt(o) if s.opts[o].when(s.live) == When::Start(NATIVE_SIZE));
    let (text, tone) = if item == Item::Vr(VrRow::DpadMod) && left_out(VrRow::DpadMod) {
        ("The buttons you have chosen now use this only in aircraft.", Tone::Fixed)
    } else if matches!(item, Item::Vr(row) if left_out(row)) {
        ("The buttons you have chosen now do not use this.", Tone::Fixed)
    } else if native {
        ("Every change is saved. In Native Stereo you see it when you restart the game.", Tone::Later)
    } else if choice::restarts(s, item) {
        ("Every change is saved. You see it when you restart the game.", Tone::Later)
    } else {
        ("Every change counts at once and is saved.", Tone::Now)
    };
    (text.to_owned(), tone)
}

fn view(s: &State, item: Item, selected: bool) -> View {
    let edit = s.menu.edit.filter(|_| selected);
    let chosen = |text: String| if edit.is_some() { format!("< {text} >") } else { text };
    match item {
        Item::Vr(r) => {
            let (label, about) = vr_row_meta(r);
            let choices = vr_choices(s, r);
            let at = edit.unwrap_or_else(|| vr_current_idx(s, r)).min(choices.len().saturating_sub(1));
            let when = vr_when(r);
            View {
                label,
                value: chosen(choices.get(at).cloned().unwrap_or_default()),
                value_at: vr_value_at(r),
                when,
                about: about.to_owned(),
                effect: takes_effect(s, item),
            }
        }
        Item::Opt(o) => {
            let opt = &s.opts[o];
            let mut view = View {
                label: opt.def.label,
                value: chosen(opt.text(edit.map_or(opt.wanted, pick))),
                value_at: VALUE_AT,
                when: when_text(opt.when(s.live)),
                about: opt.def.about.to_owned(),
                effect: takes_effect(s, item),
            };
            if let (Some((text, _)), Some(var)) = (&opt.env, opt.def.env) {
                (view.value, view.when) = (text.clone(), ("environment", Tone::Fixed));
                view.effect = (format!("Fixed by {var}={text} in the environment: not changed here."), Tone::Fixed);
            }
            view
        }
        Item::Control(c) => {
            let (label, value, when, about) = control_row_view(s, c);
            let listening = selected && s.menu.rebind.is_some();
            View {
                label,
                value: match edit {
                    _ if listening => "[ Press key... ]".to_owned(),
                    Some(e) => format!("< {} >", control_choice_text(c, e)),
                    None => value,
                },
                value_at: VALUE_AT,
                when: match when {
                    _ if listening => ("listening", Tone::Later),
                    "restart" => (when, Tone::Later),
                    "rebind" => (when, Tone::Dim),
                    _ => (when, Tone::Now),
                },
                about: about.to_owned(),
                effect: if listening {
                    ("Press a key or mouse button. Esc cancels, Delete clears.".to_owned(), Tone::Later)
                } else if choice::restarts(s, item) {
                    takes_effect(s, item)
                } else if matches!(c, ControlRow::Bind(_)) {
                    ("First the button on your controllers, then the key. Only the key can be changed here.".to_owned(), Tone::Now)
                } else {
                    ("For playing with mouse and keyboard. A change counts at once and is saved.".to_owned(), Tone::Now)
                },
            }
        }
        Item::Letter(c) => found(LETTERS.iter().find(|l| l.starts_with(c)).copied().unwrap_or("Others"), "The settings from A to Z, from that letter on."),
        Item::Group(at) => found(listed(s).get(at).map_or("", |g| g.0), "The settings about this."),
        Item::Learn | Item::Tools | Item::Find | Item::Practice | Item::Course(_) | Item::Skip | Item::Key(_) => {
            let (label, value, about) = learn::view(s, item);
            View { label, value, value_at: learn::DOES_AT, when: ("", Tone::Dim), about, effect: (String::new(), Tone::Dim) }
        }
    }
}

fn icon(item: Item) -> Icon {
    match item {
        Item::Learn => Icon::Controllers,
        Item::Practice | Item::Course(_) => Icon::Play,
        Item::Vr(VrRow::Recenter) | Item::Tools | Item::Find => Icon::Target,
        Item::Vr(VrRow::Resolution) => Icon::Screen,
        Item::Vr(VrRow::StereoMode) => Icon::Glasses,
        Item::Vr(VrRow::FirstPerson) => Icon::Camera,
        Item::Vr(VrRow::HudScale) => Icon::Map,
        Item::Vr(VrRow::BodyModel) => Icon::Person,
        Item::Vr(VrRow::DpadMod) => Icon::Cross,
        Item::Vr(VrRow::ButtonLayout | VrRow::HandSteering) => Icon::Controllers,
        Item::Vr(VrRow::PerfOverlay) => Icon::Speed,
        Item::Vr(VrRow::PhoneHand | VrRow::PhoneControls | VrRow::PhoneSize | VrRow::PhoneTouch) => Icon::Phone,
        Item::Opt(_) => Icon::Speed,
        _ => Icon::Button,
    }
}

fn draw(s: &State, line: &Line, top: bool, on: Option<(usize, Item)>) -> Row {
    match line {
        Line::Head(name) => row(Band::Section, vec![span(1, *name, Tone::Heading)]),
        Line::One(item) => {
            let selected = on.is_some();
            let view = view(s, *item, selected);
            let mut spans = vec![span(LABEL_AT, view.label, if selected { Tone::Heading } else { Tone::Text }), span(view.value_at, view.value, Tone::Value)];
            if !view.when.0.is_empty() {
                spans.push(span(WHEN_AT, view.when.0, view.when.1));
            }
            row(if selected { Band::Selected } else { Band::Plain }, spans)
        }
        Line::Row(items) => {
            let wide = COLUMNS / items.len().max(1) as u16;
            let spans = items.iter().enumerate().map(|(i, item)| {
                let chosen = on.is_some_and(|on| on.0 == i);
                let name = match item {
                    Item::Letter(c) => c.to_string(),
                    item => view(s, *item, false).label.split(':').next().unwrap_or_default().to_owned(),
                };
                let name: String = if chosen { format!("[{name}]") } else { format!(" {name}") };
                span(1 + wide * i as u16, name, if chosen { Tone::Heading } else { Tone::Text })
            });
            row(Band::Plain, spans.collect())
        }
        Line::Big(tiles) => {
            let mut spans = Vec::new();
            for (i, tile) in tiles.iter().enumerate() {
                let at = 1 + COLUMNS / 2 * i as u16;
                let chosen = on.is_some_and(|on| on.0 == i);
                let value = if matches!(tile.item, Item::Vr(VrRow::Recenter)) { String::new() } else { view(s, tile.item, chosen).value };
                // The first thing for someone new stands out.
                spans.push(span(at, tile.name, if top && i == 0 { Tone::Later } else { Tone::Heading }));
                spans.push(span(at, value, Tone::Value));
                spans.extend(tile.about.iter().map(|text| span(at, *text, Tone::Text)));
            }
            let icons = tiles.iter().map(|tile| icon(tile.item)).collect();
            row(Band::Tiles { count: 2, on: on.map(|on| on.0 as u8), icons }, spans)
        }
    }
}

pub(super) fn panel(s: &State) -> Panel {
    let page = s.menu.page;
    let lines = lines(s, page);
    let stops = stops(&lines);
    let at = s.menu.cursor[page].min(stops.len().saturating_sub(1));
    let current = stops.get(at).copied();
    let mut rows: Vec<Row> = header(s, page).into();
    rows.push(if page == LEARN_PAGE {
        row(Band::Plain, vec![span(1, "Point at a line to see its button on the controllers.", Tone::Dim)])
    } else {
        limiter_row()
    });
    rows.push(rule());
    if page == LEARN_PAGE {
        rows.push(learn::controllers(current.map(|stop| stop.2)));
    }
    let (top, mut left) = (s.menu.top[page], space(page));
    for (i, line) in lines.iter().enumerate().skip(top).take(shown(&lines, top, space(page))) {
        left -= line.height();
        rows.push(draw(s, line, i == 0, current.filter(|stop| stop.0 == i).map(|stop| (stop.1, stop.2))));
    }
    rows.extend((0..left).map(|_| row(Band::Plain, Vec::new())));
    rows.push(rule());
    let about = current.map(|stop| view(s, stop.2, true));
    rows.extend(about_rows(about.as_ref().map_or("", |v| v.about.as_str())));
    let note = s.menu.note.clone().or_else(|| s.menu.lesson.welcome()).map(|note| (note, Tone::Later)).or_else(|| choice::said(s));
    let (note, tone) = note.or(about.map(|view| view.effect)).unwrap_or((String::new(), Tone::Dim));
    rows.push(row(Band::Plain, vec![span(1, note, tone)]));
    rows.push(rule());
    let edit = s.menu.edit.is_some();
    let hints = if edit { EDIT_HINTS } else { "Up/Down move   A/Enter select   LB/RB tab   B/Esc close   F10 hide" };
    let mut foot = vec![span(1, pointer::hints(hints, edit), Tone::Dim)];
    if top + shown(&lines, top, space(page)) < lines.len() {
        foot.push(span(58, "More below", Tone::Later));
    }
    rows.push(row(Band::Plain, foot));
    Panel { columns: COLUMNS, rows }
}

pub(super) fn show(s: &State) {
    overlay::show(panel(s));
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::settings::menu::{DUAL_PASS_MODE, Menu, START_PAGE, change, tests::menu_with_options, wrap};
    use crate::settings::native_stereo_runs;

    /// Runs the calling test again as a process of its own with the headset on.
    pub(in crate::settings::menu) fn in_headset() -> bool {
        const CHILD: &str = "LARP_TEST_MENU";
        if std::env::var_os(CHILD).is_some() {
            return true;
        }
        let root = std::env::temp_dir().join(format!("larp-start-menu-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(root.join("larp")).unwrap();
        std::fs::write(root.join("larp/vr_settings.ini"), "stereo_mode = 10\n").unwrap();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", std::thread::current().name().unwrap(), "--nocapture"])
            .env(CHILD, "1").env("LOCALAPPDATA", &root).env("LARP_VR", "1")
            .output().unwrap();
        std::fs::remove_dir_all(root).unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && stdout.contains("1 passed;"), "{stdout}{}", String::from_utf8_lossy(&out.stderr));
        false
    }

    pub(in crate::settings::menu) fn opened(page: usize) -> State {
        // Reads the saved settings, which would undo what a test sets.
        assert!(larp_gpu::vr::active());
        let mut s = menu_with_options();
        s.menu = Menu { open: true, page, ..Menu::default() };
        s
    }

    /// `LARP_TEST_MENU_PICTURES`: a folder for pictures of the pages.
    fn picture(s: &State, name: &str) {
        draw_panel(&panel(s), name);
    }

    pub(in crate::settings::menu) fn draw_panel(panel: &Panel, name: &str) {
        let (w, h, pixels) = overlay::menu_picture(panel, (2304, 1848)).expect("the panel fits the headset's picture");
        if let Some(to) = std::env::var_os("LARP_TEST_MENU_PICTURES") {
            let mut ppm = format!("P6\n{w} {h}\n255\n").into_bytes();
            ppm.extend_from_slice(pixels.as_flattened());
            std::fs::write(std::path::Path::new(&to).join(format!("{name}.ppm")), ppm).unwrap();
        }
    }

    #[test]
    fn every_page_is_drawn() {
        if !in_headset() {
            return;
        }
        let mut s = opened(START_PAGE);
        picture(&s, "start");
        act(&mut s, DOWN);
        act(&mut s, CONFIRM);
        picture(&s, "start-edit");
        act(&mut s, BACK);
        for _ in 0..6 {
            act(&mut s, DOWN);
        }
        picture(&s, "start-list");
        for _ in 0..40 {
            act(&mut s, DOWN);
        }
        picture(&s, "start-list2");
        let bind = stops(&lines(&s, START_PAGE)).iter().position(|stop| matches!(stop.2, Item::Control(ControlRow::Bind(12)))).unwrap();
        s.menu.cursor[START_PAGE] = bind;
        act(&mut s, DOWN);
        picture(&s, "start-keys");
        s.menu.page = LEARN_PAGE;
        for (layout, first, list) in [(0, "learn-classic", "learn-classic-list"), (1, "learn", "learn-list")] {
            larp_gpu::vr::set_button_layout(layout);
            (s.menu.cursor[LEARN_PAGE], s.menu.top[LEARN_PAGE]) = (0, 0);
            picture(&s, first);
            for _ in 0..8 {
                act(&mut s, DOWN);
            }
            picture(&s, list);
        }
    }

    /// Nothing of the other pages may be missing below the large buttons, whatever is drawn.
    #[test]
    fn every_setting_is_listed_once_and_explained() {
        if !in_headset() {
            return;
        }
        let s = opened(START_PAGE);
        let most = |text: &str| wrap(text, overlay::menu_text_columns(COLUMNS - 2)).len();
        for mode in 0..=10 {
            larp_gpu::vr::set_stereo_mode(mode);
            let lines = lines(&s, START_PAGE);
            let listed: Vec<Item> = lines.iter().filter(|l| matches!(l, Line::One(_))).flat_map(Line::items).collect();
            let mut want: Vec<Item> = [VR_PAGE, VR_ADV_PAGE].into_iter().flat_map(vr_rows_for).map(Item::Vr).collect();
            want.extend([PICTURE_PAGE, HDR_FX_PAGE, CONTROLS_PAGE, UNTESTED_PAGE].into_iter().flat_map(|p| on_page(&s, p)).map(Item::Opt));
            want.extend(control_rows(&s).into_iter().filter(|c| !matches!(c, ControlRow::PadSetting(_))).map(Item::Control));
            assert_eq!(listed.len(), want.len(), "mode {mode}: {listed:?} {want:?}");
            for item in want {
                assert_eq!(listed.iter().filter(|&&x| x == item).count(), 1, "mode {mode}: {item:?}");
            }
            for (_, _, item) in stops(&lines) {
                let view = view(&s, item, false);
                assert!(!view.about.is_empty(), "mode {mode}: {item:?} is not explained");
                if !matches!(item, Item::Opt(_) | Item::Control(_)) {
                    assert!(most(&view.about) <= super::super::ABOUT_ROWS, "mode {mode}: {item:?} is explained at length");
                }
                assert!(matches!(item, Item::Learn | Item::Tools | Item::Find | Item::Letter(_) | Item::Group(_)) || home(&s, item).is_some(), "mode {mode}: {item:?} cannot be changed");
            }
        }
    }

    fn at(row: usize, column: f32) -> MenuHit {
        MenuHit { part: 1, row, column, deep: row as f32 + 0.5, next: None, slider: false }
    }

    #[test]
    fn the_laser_chooses_a_large_button_or_a_line() {
        if !in_headset() {
            return;
        }
        let mut s = opened(START_PAGE);
        // The two sides of the first row, and the second row.
        assert_eq!(pointed(&mut s, at(0, 60.0), false), (true, true));
        assert_eq!(current(&s), Some(Item::Vr(VrRow::Recenter)));
        assert_eq!(pointed(&mut s, at(0, 10.0), false), (true, true));
        assert_eq!(current(&s), Some(Item::Learn));
        assert_eq!(pointed(&mut s, at(1, 10.0), false), (true, true));
        assert_eq!(current(&s), Some(Item::Vr(VrRow::Resolution)));
        // Scrolled down to the lists, a heading is nothing to press.
        for _ in 0..6 {
            scroll(&mut s, true);
        }
        assert!(matches!(lines(&s, START_PAGE)[s.menu.top[START_PAGE]], Line::Head(_)));
        assert_eq!(pointed(&mut s, at(0, 10.0), false), (false, false));
        assert_eq!(pointed(&mut s, at(1, 60.0), false).1, true);
        assert!(matches!(current(&s), Some(Item::Letter(_))));
        assert!(pointed(&mut s, at(3, 60.0), false).1 && current(&s) == Some(Item::Group(1)));
        // It ends with the last line at the foot of the page.
        for _ in 0..500 {
            scroll(&mut s, true);
        }
        let all = lines(&s, START_PAGE);
        assert_eq!(s.menu.top[START_PAGE] + shown(&all, s.menu.top[START_PAGE], VISIBLE), all.len());
        for _ in 0..500 {
            scroll(&mut s, false);
        }
        assert_eq!(s.menu.top[START_PAGE], 0);
    }

    #[test]
    fn one_large_button_goes_down_to_the_test_tools() {
        if !in_headset() || !testing::MENU {
            return;
        }
        let mut s = opened(START_PAGE);
        let button = stops(&lines(&s, START_PAGE)).iter().position(|stop| stop.2 == Item::Tools).unwrap();
        s.menu.cursor[START_PAGE] = button;
        act(&mut s, CONFIRM);
        assert_eq!(s.menu.page, START_PAGE);
        assert!(matches!(current(&s), Some(Item::Vr(VrRow::Test(_)))));
        assert!(matches!(lines(&s, START_PAGE)[s.menu.top[START_PAGE]], Line::Head(name) if name.starts_with("Test tools")));
    }

    #[test]
    fn a_letter_or_a_subject_leads_to_a_setting() {
        if !in_headset() {
            return;
        }
        let mut s = opened(START_PAGE);
        let choose = |s: &mut State, item: Item| {
            s.menu.cursor[START_PAGE] = stops(&lines(s, START_PAGE)).iter().position(|stop| stop.2 == item).unwrap();
            act(s, CONFIRM);
            matches!(lines(s, START_PAGE)[s.menu.top[START_PAGE]], Line::Head(_))
        };
        assert!(choose(&mut s, Item::Find) && matches!(current(&s), Some(Item::Letter(_))));
        picture(&s, "find");
        // From A to Z, each once.
        assert!(choose(&mut s, Item::Letter('L')));
        assert!(label(&s, current(&s).unwrap()).starts_with('L'));
        picture(&s, "find-letter");
        let all = lines(&s, START_PAGE);
        let ones = |all: &[Line]| all.iter().filter(|l| matches!(l, Line::One(_))).count();
        assert!(all.iter().filter(|l| matches!(l, Line::One(Item::Vr(VrRow::LateHands)))).count() == 1);
        let by_subject = Item::Group(1);
        assert!(choose(&mut s, by_subject) && !s.menu.by_name);
        assert_eq!(group(match current(&s) { Some(Item::Vr(row)) => row, other => panic!("{other:?}") }), 1);
        assert_eq!(ones(&all), ones(&lines(&s, START_PAGE)));
    }

    /// A state that saves to a file of its own.
    pub(in crate::settings::menu) fn saving(page: usize, name: &str) -> State {
        let mut s = opened(page);
        s.path = std::env::temp_dir().join(format!("larp-menu-{name}-{}.ini", std::process::id()));
        let _ = std::fs::remove_file(&s.path);
        s
    }

    #[test]
    fn what_resizes_the_picture_waits_for_a_restart_in_native_stereo() {
        assert!(std::env::var_os("LARP_TEST_MENU").is_some() || !native_stereo_runs());
        if !in_headset() {
            return;
        }
        let mut s = saving(START_PAGE, "native-size");
        let at = |s: &State, key: &str| s.opts.iter().position(|o| o.def.key == key).unwrap();
        let waits = |s: &State, key: &str| s.opts[at(s, key)].when(true) == When::Start(NATIVE_SIZE);
        // The mode the headset's settings start with here.
        assert!(native_stereo_runs());
        for key in ["upscaler", "upscaler_mode", "scaling_mode"] {
            assert!(waits(&s, key), "{key}");
            // Saved, and nothing of it reaches the running title.
            let o = at(&s, key);
            change(&mut s, o, Some(1));
            assert_eq!((s.opts[o].wanted, s.opts[o].running, s.opts[o].queued), (Some(1), None, None), "{key}");
        }
        let saved = std::fs::read_to_string(&s.path).unwrap();
        assert!(saved.contains("upscaler_mode = ultra quality"), "{saved}");
        assert!(!waits(&s, "motion_blur") && !waits(&s, "taa"));
        for mode in 0..DUAL_PASS_MODE {
            larp_gpu::vr::set_stereo_mode(mode);
            assert!(!waits(&s, "upscaler") && !waits(&s, "upscaler_mode") && !waits(&s, "scaling_mode"), "mode {mode}");
        }
        std::fs::remove_file(&s.path).unwrap();
    }

    #[test]
    fn the_button_layout_says_which_settings_it_leaves_out() {
        if !in_headset() {
            return;
        }
        let mut s = saving(LEARN_PAGE, "layout");
        let row = |s: &State, r| { let v = view(s, Item::Vr(r), false); (v.when.0, v.effect.0) };
        let of = |s: &State| lines(s, LEARN_PAGE).iter().take(2).flat_map(Line::items).collect::<Vec<_>>();
        larp_gpu::vr::set_button_layout(1);
        assert_eq!(of(&s), [Item::Practice, Item::Vr(VrRow::ButtonLayout), Item::Vr(VrRow::HandSteering), Item::Vr(VrRow::PhoneHand)]);
        assert_eq!([VrRow::DpadMod, VrRow::PhoneControls, VrRow::HandSteering].map(|r| row(&s, r).0), ["Classic only", "Classic only", "now"]);
        assert!(row(&s, VrRow::DpadMod).1.ends_with("only in aircraft.") && row(&s, VrRow::PhoneControls).1.ends_with("do not use this."));
        // The large button of the page changes it, and the page follows.
        act(&mut s, RIGHT);
        assert_eq!(current(&s), Some(Item::Vr(VrRow::ButtonLayout)));
        act(&mut s, CONFIRM);
        act(&mut s, LEFT);
        assert_eq!(larp_gpu::vr::button_layout(), 0);
        act(&mut s, BACK);
        assert_eq!((current(&s), larp_gpu::vr::button_layout()), (Some(Item::Vr(VrRow::ButtonLayout)), 0));
        assert_eq!(of(&s)[2..], [Item::Vr(VrRow::DpadMod), Item::Vr(VrRow::PhoneControls)]);
        assert_eq!([VrRow::DpadMod, VrRow::PhoneControls, VrRow::HandSteering].map(|r| row(&s, r).0), ["now", "now", "not in Classic"]);
    }

    #[test]
    fn a_setting_changed_here_is_changed_on_its_page() {
        if !in_headset() {
            return;
        }
        let mut s = opened(START_PAGE);
        let was = larp_gpu::vr::laser_menu();
        let stop = stops(&lines(&s, START_PAGE)).iter().position(|stop| stop.2 == Item::Vr(VrRow::LaserMenu)).unwrap();
        s.menu.cursor[START_PAGE] = stop;
        act(&mut s, CONFIRM);
        assert!(s.menu.edit.is_some() && s.menu.page == START_PAGE);
        act(&mut s, LEFT);
        act(&mut s, CONFIRM);
        assert_eq!((s.menu.edit, s.menu.page, s.menu.cursor[START_PAGE]), (None, START_PAGE, stop));
        assert_ne!(larp_gpu::vr::laser_menu(), was);
        // Back only closes.
        act(&mut s, BACK);
        assert!(!s.menu.open);
    }
}
