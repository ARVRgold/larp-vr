//! Panels of text the layer draws over the frame it presents: the settings
//! menu (`larp_hle::settings`) in the middle, the performance panel
//! ([`perf`]) in the top left corner, and the pipelines' progress
//! (`crate::pipeline`) in the middle of the top, each shown and hidden on
//! its own.
//! Drawn on the host side, at the output size, after the title's frame is
//! copied into the swap chain's buffer.
//!
//! A panel is opaque. It is drawn into pixels on the processor once per
//! change of its content, into an upload buffer of its own, and each
//! present while it shows copies that buffer into the back buffer
//! (`CopyTextureRegion`), on either path a picture reaches the swap chain
//! by (`Host::present`, and frame generation's own presents). With none
//! shown, the present reads one flag and nothing else is done; nothing runs
//! on the recording threads.

pub mod advisor;
mod font;
mod settings_skin;
pub mod perf;
mod painted;
pub mod panels;

use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// The colour of a span of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Heading,
    Text,
    Dim,
    /// A value as it stands.
    Value,
    /// A value fixed elsewhere (by the environment).
    Fixed,
    /// "Takes effect at once".
    Now,
    /// "Takes effect at the next start".
    Later,
    /// A colour of its own (the performance panel's memory pools).
    Rgb([u8; 3]),
}

/// What a row is, which sets its height and its background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Band {
    Plain,
    /// The panel's title row.
    Title,
    /// The row the cursor is on.
    Selected,
    /// A menu row with an inline track between two grid columns. The mark
    /// is in 65,535ths of the track.
    Slider { selected: bool, start: u16, end: u16, mark: u16 },
    /// A thin row with a line across.
    Rule,
    /// A bar graph across the row, oldest bar first, the newest against
    /// the right margin: each bar's height (255 the row's) and colour.
    /// Its spans are not drawn.
    Bars(Vec<(u8, Tone)>),
    /// A row of two lines' height whose first span is drawn at twice the
    /// size (each of its characters takes two columns); the other spans
    /// stand on its baseline.
    Head,
    /// A thin bar across the row, `thick` pixels high before scaling, a
    /// pixel below the row's top: a dim track, the parts laid on it from
    /// the left (each's length in 65,535ths of the track, and its colour),
    /// and a light mark across the row's height at `mark` (the same
    /// scale). The row is three pixels higher than the bar. Its spans are
    /// not drawn.
    Meter { parts: Vec<(u16, [u8; 3])>, mark: Option<u16>, thick: u8 },
    /// The menu's pages under its title, the one shown with [`Tone::Value`].
    Tabs,
    /// `count` large buttons side by side, each with an equal share of the columns, the cursor on
    /// one of them. The spans in a button's share are its name, its value and lines about it.
    Tiles { count: u8, on: Option<u8>, icons: Vec<Icon> },
    /// A heading over the rows below it.
    Section,
    /// Both controllers with the parts in `lit` ([`pad`]) marked, and the spans as lines between
    /// them, the first larger.
    Pads { lit: u32 },
    /// A gun and what a hand does to it. Its spans are not drawn.
    Gun { gun: Gun, touch: Touch },
}

/// The small pictures on the large buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Controllers,
    Target,
    Screen,
    Speed,
    Glasses,
    Camera,
    Map,
    Person,
    Play,
    Button,
    Cross,
    Phone,
}

/// The parts of the controllers a [`Band::Pads`] can mark.
pub mod pad {
    pub const LEFT_STICK: u32 = 1;
    pub const RIGHT_STICK: u32 = 1 << 1;
    pub const LEFT_CLICK: u32 = 1 << 2;
    pub const RIGHT_CLICK: u32 = 1 << 3;
    pub const LEFT_TRIGGER: u32 = 1 << 4;
    pub const RIGHT_TRIGGER: u32 = 1 << 5;
    pub const LEFT_GRIP: u32 = 1 << 6;
    pub const RIGHT_GRIP: u32 = 1 << 7;
    pub const A: u32 = 1 << 8;
    pub const B: u32 = 1 << 9;
    pub const X: u32 = 1 << 10;
    pub const Y: u32 = 1 << 11;
    pub const MENU: u32 = 1 << 12;
    pub const THUMBREST: u32 = 1 << 13;
    /// Places on the player's body, which then stands where a controller has nothing to mark.
    pub const RIGHT_HIP: u32 = 1 << 14;
    pub const LEFT_HIP: u32 = 1 << 15;
    pub const RIGHT_SHOULDER: u32 = 1 << 16;
    pub const LEFT_SHOULDER: u32 = 1 << 17;
    pub const CHEST: u32 = 1 << 18;
    pub const BELT: u32 = 1 << 19;
    pub const FACE: u32 = 1 << 20;
    pub const BODY: u32 = RIGHT_HIP | LEFT_HIP | RIGHT_SHOULDER | LEFT_SHOULDER | CHEST | BELT | FACE;
    pub const LEFT: u32 = LEFT_STICK | LEFT_CLICK | LEFT_TRIGGER | LEFT_GRIP | X | Y | MENU;
}

/// Plain rows' heights that a row of large buttons, one of controllers and one with a gun take.
pub const TILES_ROWS: u32 = 3;
pub const PADS_ROWS: u32 = 5;
pub const GUN_ROWS: u32 = 5;

/// What a [`Band::Gun`] shows from its right side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gun {
    Pistol,
    Revolver,
    Shotgun,
    Rifle,
    Sniper,
    Launcher,
}

/// What a hand does to it there, marked on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// The right hand closes round its grip.
    Takes,
    /// The trigger.
    Shoots,
    /// What is empty falls out.
    Drops,
    /// A magazine, shells or a round go in.
    Loads,
    /// The slide or the bolt is pulled back.
    Racks,
    /// The fore-end goes back and forth.
    Pumps,
    /// The left hand holds it there.
    Holds,
    /// A flick of the wrist shuts it.
    Shuts,
    Looks,
}

/// Text at a column of the panel's grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub column: u16,
    pub text: String,
    pub tone: Tone,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub band: Band,
    pub spans: Vec<Span>,
}

/// A panel: rows of spans on a grid `columns` characters wide (what is
/// past the edge is cut).
#[derive(Debug, Clone, PartialEq)]
pub struct Panel {
    pub columns: u16,
    pub rows: Vec<Row>,
}

/// The columns kept clear between a row's left text and a value held
/// against its right edge, by [`Panel::fit`].
const FIT_GAP: u16 = 2;

impl Panel {
    /// Widens the panel to what its rows need, at least `least` columns, and
    /// moves every span held against the right edge (its last column the
    /// edge's) out with it. A row needs a span that ends past the edge, and
    /// a value at the edge [`FIT_GAP`] columns clear of the text before it.
    /// The panels lay their values against a width their English labels fit
    /// in; translated labels run longer ("não nomeada por nenhum pool" is 27
    /// columns of a 30-column panel), and a fixed width drew them under their
    /// values. A head row's first span takes two columns a character.
    pub fn fit(mut self, least: u16) -> Self {
        let edge = self.columns;
        let width = |row: &Row, i: usize| {
            let big = if row.band == Band::Head && i == 0 { 2 } else { 1 };
            row.spans[i].text.chars().count() as u16 * big
        };
        let mut wanted = edge.max(least);
        for row in &self.rows {
            if matches!(row.band, Band::Bars(_) | Band::Meter { .. } | Band::Rule) {
                continue;
            }
            let mut spans: Vec<(u16, u16)> =
                (0..row.spans.len()).map(|i| (row.spans[i].column, row.spans[i].column + width(row, i))).collect();
            spans.sort_unstable();
            let mut reach = 0u16;
            for (start, end) in spans {
                if end == edge && start > 0 && reach > 0 {
                    // Moved out by what it lacks, it ends that far past the edge.
                    wanted = wanted.max(edge + (reach + FIT_GAP).saturating_sub(start));
                } else {
                    wanted = wanted.max(end);
                }
                reach = reach.max(end);
            }
        }
        let moved = wanted - edge;
        if moved > 0 {
            for row in &mut self.rows {
                for i in 0..row.spans.len() {
                    if row.spans[i].column + width(row, i) == edge && row.spans[i].column > 0 {
                        row.spans[i].column += moved;
                    }
                }
            }
        }
        self.columns = wanted;
        self
    }
}

/// A place a panel is drawn at, each with a panel of its own: the middle
/// of the output (the menu's, [`show`]), its top left corner
/// ([`show_in_corner`]) and the middle of its top ([`show_at_top`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Middle = 0,
    Corner = 1,
    Top = 2,
    /// Over the live 3D view in the headset only ([`show_in_view`]).
    View = 3,
    /// Over the title's flat screens in the headset only: the panel at the
    /// top once more, at a size to read there ([`show_at_top`]).
    Screen = 4,
}

const PLACES: [Place; 3] = [Place::Middle, Place::Corner, Place::Top];

/// A place's panel: whether it shows, and the panel with its number (one
/// more at each show, over all places).
struct Slot {
    shown: AtomicBool,
    panel: Mutex<Option<(u64, Content)>>,
}

/// Paints a picture for an output `width` x `height`: its size and its
/// pixels (RGBA in display values, rows top to bottom; the alpha is how
/// solid each pixel is over the frame), or none if it does not fit.
pub type Painter = std::sync::Arc<dyn Fn(u32, u32) -> Option<(u32, u32, Vec<[u8; 4]>)> + Send + Sync>;

/// What a place shows: a panel of text, or a picture painted by its owner.
#[derive(Clone)]
enum Content {
    Panel(Panel),
    Painted(Painter),
}

static SLOTS: [Slot; 5] = [const { Slot { shown: AtomicBool::new(false), panel: Mutex::new(None) } }; 5];
/// Whether any panel shows: the one thing the present reads while none does.
static SHOWN: AtomicBool = AtomicBool::new(false);
/// Held while a place's flag and [`SHOWN`] change together, so that one
/// place hiding does not clear [`SHOWN`] while the other is being shown.
static CHANGING: Mutex<()> = Mutex::new(());
static NUMBER: AtomicU64 = AtomicU64::new(0);

fn put(place: Place, panel: Panel) {
    put_content(place, Content::Panel(panel));
}

fn put_content(place: Place, panel: Content) {
    let slot = &SLOTS[place as usize];
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *slot.panel.lock().unwrap_or_else(|e| e.into_inner()) = Some((number, panel));
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    slot.shown.store(true, Ordering::Release);
    SHOWN.store(true, Ordering::Release);
}

fn take_away(place: Place) {
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    SLOTS[place as usize].shown.store(false, Ordering::Release);
    SHOWN.store(SLOTS.iter().any(|s| s.shown.load(Ordering::Acquire)), Ordering::Release);
}

/// Shows `panel` in the middle from the next present on, in place of the
/// one shown there.
pub fn show(panel: Panel) {
    put(Place::Middle, panel);
}

/// Shows in the middle, from the next present on, the picture `painter`
/// paints for the output (called again on each show and output change).
pub fn show_painted(painter: Painter) {
    put_content(Place::Middle, Content::Painted(painter));
}

/// Shows no panel in the middle from the next present on.
pub fn hide() {
    take_away(Place::Middle);
}

static VIEW_AT: AtomicU32 = AtomicU32::new(28);

/// Shows `panel` over the live 3D view in the headset. Unlike [`show`] it
/// is not a menu to the VR path (`menu_shown` stays false), so head and hands stay tracked:
/// weapon calibration needs to see the weapon move while a value is chosen.
/// `at`: where its top is, in hundredths of the view's height.
pub fn show_in_view(panel: Panel, at: u32) {
    VIEW_AT.store(at, Ordering::Relaxed);
    put(Place::View, panel);
}

/// Shows no panel over the live view from the next present on.
pub fn hide_in_view() {
    take_away(Place::View);
}

/// Shows in the corner, from the next present on, the picture `painter` paints.
pub(crate) fn show_painted_in_corner(painter: Painter) {
    put_content(Place::Corner, Content::Painted(painter));
}

/// Shows `panel` in the top left corner from the next present on, in place
/// of the one shown there.
pub(crate) fn show_in_corner(panel: Panel) {
    put(Place::Corner, panel);
}

/// Shows no panel in the corner from the next present on.
pub(crate) fn hide_corner() {
    take_away(Place::Corner);
}

/// F9 size relative to the monitor's text scale. At 96 DPI, 50% of the
/// normal 0.75 scale would be below the renderer's 0.5 glyph scale floor.
static PANEL_PERCENT: AtomicU32 = AtomicU32::new(100);

/// Resize the F9 panel on its next drawing, within 75% to 200%.
pub fn ask_panel_scale(percent: u32) {
    PANEL_PERCENT.store(percent.clamp(75, 200), Ordering::Relaxed);
}

/// The requested F9 size before fitting the panel to the output.
pub fn panel_scale() -> u32 {
    PANEL_PERCENT.load(Ordering::Relaxed)
}

/// Shows `panel` in the middle of the top from the next present on, in
/// place of the one shown there; with `headset` also over the title's flat
/// screens in the headset.
pub(crate) fn show_at_top(panel: Panel, headset: bool) {
    if headset {
        put(Place::Screen, panel.clone());
    } else {
        take_away(Place::Screen);
    }
    put(Place::Top, panel);
}

/// Shows no panel at the top from the next present on.
pub(crate) fn hide_top() {
    take_away(Place::Screen);
    take_away(Place::Top);
}

/// Shows the advisor's `panel` at the top from the next present on.
pub(crate) fn show_alert(panel: Panel) {
    put(Place::Top, panel);
}

/// Shows no advisor alert from the next present on.
pub(crate) fn hide_alert() {
    take_away(Place::Top);
}

pub(super) fn ok_rgb() -> [u8; 3] {
    [0x6e, 0xe7, 0xb7]
}

pub(super) fn warn_rgb() -> [u8; 3] {
    [0xfb, 0xbf, 0x24]
}

pub(super) fn danger_rgb() -> [u8; 3] {
    [0xf8, 0x71, 0x71]
}

/// Accent colour for progress meters (`pipeline::make`).
pub(crate) fn accent_rgb() -> [u8; 3] {
    [0x38, 0xbd, 0xf8]
}

/// Whether any panel is to be drawn.
pub(crate) fn shown() -> bool {
    SHOWN.load(Ordering::Acquire)
}

/// Whether the interactive center settings menu (`F10`, `Place::Middle`) is open.
/// In VR, only `menu_flat()` switches to the floating menu screen; the performance overlay
/// (`Place::Corner`) and pipeline progress (`Place::Top`) stay in full head-tracked 3D VR!
pub fn menu_shown() -> bool {
    SLOTS[Place::Middle as usize].shown.load(Ordering::Acquire)
}

/// Whether the menu has the headset's picture for itself, on a flat screen, instead of hanging in
/// the live world.
pub(crate) fn menu_flat() -> bool {
    menu_shown() && !crate::vr::menu_hangs()
}

/// Whether a non-menu HUD overlay (Performance Overlay or Pipeline Progress) is shown.
pub(crate) fn hud_only_shown() -> bool {
    shown() && !menu_shown()
}

/// Whether a panel is to be drawn over the title's flat screens in the headset.
pub(crate) fn screen_shown() -> bool {
    SLOTS[Place::Screen as usize].shown.load(Ordering::Acquire)
}

/// A cell of the grid before scaling: the smoothed glyph (10 x 18) and a
/// pixel of space on either side and below it.
const CELL_W: u32 = 12;
const GLYPH_H: u32 = 18;
/// Rows' heights before scaling, and the panel's margin.
const ROW_H: u32 = 26;
const TITLE_H: u32 = 34;
/// The menu's, with the mod's sign on it.
const SIGN_H: u32 = 58;
const RULE_H: u32 = 12;
const MARGIN: u32 = 20;

/// How a panel is drawn: the scale of its pixels, and its spacing before
/// scaling.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    /// Pixels of the picture for one before scaling; need not be whole.
    scale: f32,
    /// Around the rows, and between the panel's sides and its text.
    margin: u32,
    /// A plain row's height.
    row: u32,
    /// A line around the panel.
    border: bool,
}

impl Look {
    /// The settings menu's, at a whole scale.
    fn menu(scale: u32) -> Look {
        Look { scale: scale as f32, margin: MARGIN, row: ROW_H, border: true }
    }

    /// The corner panel's: closer set, with no line around it.
    fn corner(scale: f32) -> Look {
        Look { scale, margin: 12, row: 22, border: false }
    }

    /// A length before scaling, in the picture's pixels.
    fn px(&self, v: u32) -> u32 {
        (v as f32 * self.scale).round() as u32
    }
}

const BACKGROUND: [u8; 3] = [16, 18, 24];
const BORDER: [u8; 3] = [58, 74, 102];
const TITLE_BAND: [u8; 3] = [26, 32, 46];
const SELECTED_BAND: [u8; 3] = [36, 54, 86];
const RULE: [u8; 3] = [46, 54, 70];
const MARK: [u8; 3] = [238, 241, 246];

fn tone(tone: Tone) -> [u8; 3] {
    match tone {
        Tone::Heading => [238, 241, 246],
        Tone::Text => [214, 220, 230],
        Tone::Dim => [128, 138, 152],
        Tone::Value => [146, 210, 255],
        Tone::Fixed => [228, 182, 100],
        Tone::Now => [132, 204, 148],
        Tone::Later => [212, 170, 112],
        Tone::Rgb(colour) => colour,
    }
}

fn row_height(band: &Band, look: &Look) -> u32 {
    match band {
        Band::Title if look.border => SIGN_H,
        Band::Title => TITLE_H,
        Band::Rule => RULE_H,
        Band::Bars(_) | Band::Head => 2 * look.row,
        Band::Meter { thick, .. } => u32::from(*thick) + 3,
        Band::Tiles { .. } => TILES_ROWS * look.row,
        Band::Pads { .. } => PADS_ROWS * look.row,
        Band::Gun { .. } => GUN_ROWS * look.row,
        Band::Tabs => look.row + 4,
        Band::Plain | Band::Selected | Band::Slider { .. } | Band::Section => look.row,
    }
}

/// Where the first row starts before scaling: a title row against the
/// border, any other a margin below it.
fn top(panel: &Panel, look: &Look) -> u32 {
    if panel.rows.first().is_some_and(|r| r.band == Band::Title) { 1 } else { look.margin }
}

/// The panel's size in pixels before scaling.
fn size(panel: &Panel, look: &Look) -> (u32, u32) {
    let width = 2 * look.margin + u32::from(panel.columns) * CELL_W;
    let height = top(panel, look) + look.margin + panel.rows.iter().map(|r| row_height(&r.band, look)).sum::<u32>();
    (width, height)
}

/// The largest whole scale at which the menu's panel fits the output, from
/// one for each 1080 rows of it (720 in a headset, whose pixels are spread
/// over a far wider view); 0 if it does not fit at 1.
fn scale(panel: &Panel, width: u32, height: u32) -> u32 {
    scale_from(panel, width, height, if crate::vr::active() { 720 } else { 1080 })
}

fn scale_from(panel: &Panel, width: u32, height: u32, rows: u32) -> u32 {
    let (w, h) = size(panel, &Look::menu(1));
    let mut s = (height / rows).max(1);
    while s > 0 && (w * s > width || h * s > height) {
        s -= 1;
    }
    s
}

/// The pointer's fractional column on the settings slider row. During a
/// drag keep tracking horizontally even if the pointer leaves the row.
/// The cursor is normalized to the client area, which may stretch the output.
pub fn menu_slider_column(output: (u32, u32), cursor: [f32; 2], dragging: bool) -> Option<f32> {
    let slot = &SLOTS[Place::Middle as usize];
    if !slot.shown.load(Ordering::Acquire) {
        return None;
    }
    let guard = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
    match &guard.as_ref()?.1 {
        Content::Panel(panel) => slider_column(panel, output, cursor, dragging),
        Content::Painted(_) => None,
    }
}

fn slider_column(panel: &Panel, (width, height): (u32, u32), [x, y]: [f32; 2], dragging: bool) -> Option<f32> {
    let s = scale(panel, width, height);
    if s == 0 {
        return None;
    }
    let look = Look::menu(s);
    let (w, h) = size(panel, &look);
    let local = |v: f32, output, extent| (v * output as f32 - ((output - extent * s) / 2) as f32) / s as f32;
    let y = local(y, height, h);
    let mut at = top(panel, &look);
    for row in &panel.rows {
        let bottom = at + row_height(&row.band, &look);
        if matches!(row.band, Band::Slider { .. }) && (dragging || (at as f32..bottom as f32).contains(&y)) {
            return Some((local(x, width, w) - look.margin as f32) / CELL_W as f32);
        }
        at = bottom;
    }
    None
}

/// What a point of the picture is on in the menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuHit {
    /// Lines across the panel above it, and rows since the last of them.
    pub part: usize,
    pub row: usize,
    pub column: f32,
    /// How far below that line, in the height of a row: a large button is several.
    pub deep: f32,
    pub slider: bool,
    /// On a value being chosen (`< value >`): whether on its right half.
    pub next: Option<bool>,
}

/// What `point` (0 to 1 from the top left of the `output`) is on in the menu.
pub fn menu_hit(output: (u32, u32), point: [f32; 2]) -> Option<MenuHit> {
    let slot = &SLOTS[Place::Middle as usize];
    if !slot.shown.load(Ordering::Acquire) {
        return None;
    }
    let guard = slot.panel.lock().unwrap_or_else(|e| e.into_inner());
    match &guard.as_ref()?.1 {
        Content::Panel(panel) => hit(panel, output, point),
        Content::Painted(_) => None,
    }
}

fn hit(panel: &Panel, (width, height): (u32, u32), [x, y]: [f32; 2]) -> Option<MenuHit> {
    let s = scale(panel, width, height);
    if s == 0 {
        return None;
    }
    let look = Look::menu(s);
    let (w, h) = size(panel, &look);
    let local = |v: f32, output, extent| (v * output as f32 - ((output - extent * s) / 2) as f32) / s as f32;
    let (x, y) = (local(x, width, w), local(y, height, h));
    let column = (x - look.margin as f32) / CELL_W as f32;
    let (mut bottom, mut part, mut row) = (top(panel, &look) as f32, 0, 0);
    let mut line = bottom;
    if y < bottom || !(0.0..w as f32).contains(&x) {
        return None;
    }
    for r in &panel.rows {
        bottom += row_height(&r.band, &look) as f32;
        if y < bottom {
            let next = r.spans.iter().find(|s| s.text.starts_with("< ") && s.text.ends_with(" >")).and_then(|s| {
                if let Band::Tiles { count, .. } = r.band {
                    // A large button's arrows are its outer quarters.
                    let each = f32::from(panel.columns) / f32::from(count.max(1));
                    let across = column / each - (f32::from(s.column) / each).floor();
                    return (0.0..1.0).contains(&across).then_some(across > 0.5).filter(|_| (across - 0.5).abs() > 0.25);
                }
                let (from, long) = (f32::from(s.column), s.text.chars().count() as f32);
                (from - 1.0..from + long + 1.0).contains(&column).then_some(column > from + 0.5 * long)
            });
            return (r.band != Band::Rule).then_some(MenuHit { part, row, column, deep: (y - line) / look.row as f32, slider: matches!(r.band, Band::Slider { .. }), next });
        }
        (part, row, line) = if r.band == Band::Rule { (part + 1, 0, bottom) } else { (part, row + 1, line) };
    }
    None
}

/// A panel drawn: `width` x `height` pixels, RGB, rows top to bottom.
pub(crate) struct Picture {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) pixels: Vec<[u8; 3]>,
    /// A painted picture's own pixels with their alpha: blended over the
    /// frame where the pass for it can be made (`blend`).
    pub(crate) rgba: Option<Vec<[u8; 4]>>,
}

/// The menu's `panel` as it is drawn at an `output`: its size and pixels. For tests of what is on it.
#[doc(hidden)]
pub fn menu_picture(panel: &Panel, (width, height): (u32, u32)) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    let s = scale(panel, width, height);
    (s > 0).then(|| raster(panel, Look::menu(s))).map(|p| (p.width, p.height, p.pixels))
}

/// The columns a line of small text may take on the menu: its own font is narrower than the grid's.
pub fn menu_text_columns(columns: u16) -> usize {
    let own = painted::canvas::menu_mask(16.0, 400, "x").is_some();
    usize::from(columns) * if own { 7 } else { 5 } / 5
}

/// Draws `panel` as `look` has it. An edge is its place before scaling
/// times the look's scale, rounded to a pixel. A glyph's pixels are laid
/// over the picture by how much of each of the picture's they cover, so
/// text keeps its shape at a scale that is not whole; at a whole scale
/// every pixel is covered wholly or not at all.
fn raster(panel: &Panel, look: Look) -> Picture {
    if look.border && panel.rows.first().is_some_and(|r| r.band == Band::Title)
        && let Some(picture) = settings_skin::draw(panel, &look)
    {
        return picture;
    }
    let (w, h) = size(panel, &look);
    let px = |v: u32| look.px(v);
    let (width, height) = (px(w).max(1), px(h).max(1));
    let one = px(1).max(1);
    let mut pixels = vec![BACKGROUND; (width * height) as usize];
    let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32, colour: [u8; 3]| {
        let (x0, x1) = (x0.min(width), x1.min(width));
        for y in y0..y1.min(height) {
            let row = (y * width) as usize;
            if x0 < x1 {
                pixels[row + x0 as usize..row + x1 as usize].fill(colour);
            }
        }
    };
    if look.border {
        fill(0, 0, width, one, BORDER);
        fill(0, height - one, width, height, BORDER);
        fill(0, 0, one, height, BORDER);
        fill(width - one, 0, width, height, BORDER);
    }
    let mut y = top(panel, &look);
    // Text, drawn once the bands are down: column, top before scaling, the
    // glyphs' size (1, or 2 for a head row's first span), text, colour.
    let mut texts: Vec<(u32, u32, u32, &str, [u8; 3])> = Vec::new();
    for row in &panel.rows {
        let rh = row_height(&row.band, &look);
        let (y0, y1) = (px(y), px(y + rh));
        match &row.band {
            Band::Title => fill(one, y0, width - one, y1, TITLE_BAND),
            Band::Selected | Band::Slider { selected: true, .. } => {
                fill(px(look.margin / 2), y0, width - px(look.margin / 2), y1, SELECTED_BAND)
            }
            Band::Rule => {
                let line = px(y + rh / 2);
                fill(px(look.margin), line, width - px(look.margin), line + one, RULE);
            }
            Band::Bars(bars) => {
                // A baseline, and the bars standing on it in slots of three
                // (two of bar, one of gap) before scaling.
                let (left, right) = (look.margin, w - look.margin);
                let base = y + rh - 1;
                fill(px(left), px(base), px(right), y1, RULE);
                let shown = bars.len().min(((right - left) / 3) as usize);
                let mut x = right - shown as u32 * 3;
                for &(tall, tone_of) in &bars[bars.len() - shown..] {
                    let bar = (u32::from(tall) * (rh - 2) / 255).max(u32::from(tall > 0));
                    fill(px(x), px(base - bar), px(x + 2), px(base), tone(tone_of));
                    x += 3;
                }
                y += rh;
                continue;
            }
            Band::Meter { parts, mark, thick } => {
                let (left, right) = (px(look.margin), px(w - look.margin));
                let (top, bottom) = (px(y + 1), px(y + 1 + u32::from(*thick)));
                let bottom = bottom.max(top + 1);
                fill(left, top, right, bottom, RULE);
                let along = |at: u64| left + (at * u64::from(right - left) / u64::from(u16::MAX)) as u32;
                let mut at = 0u64;
                for &(len, colour) in parts {
                    let next = (at + u64::from(len)).min(u64::from(u16::MAX));
                    fill(along(at), top, along(next), bottom, colour);
                    at = next;
                }
                if let Some(mark) = mark {
                    let x = along(u64::from(*mark)).min(right - one);
                    fill(x, y0, x + one, y1, MARK);
                }
                y += rh;
                continue;
            }
            Band::Tiles { count, on, .. } => {
                if let Some(on) = on {
                    let each = (width - 2 * one) / u32::from((*count).max(1));
                    let left = one + u32::from(*on) * each;
                    fill(left, y0, left + each, y1, SELECTED_BAND);
                }
            }
            Band::Plain | Band::Head | Band::Tabs | Band::Section | Band::Pads { .. } | Band::Gun { .. } | Band::Slider { selected: false, .. } => {}
        }
        if let Band::Slider { start, end, mark, .. } = row.band {
            let edge = |col| px(look.margin + u32::from(col) * CELL_W);
            let (left, right) = (edge(start), edge(end));
            let mid = y + rh / 2;
            fill(left, px(mid - 2), right, px(mid + 2), RULE);
            let x = left + (u64::from(right.saturating_sub(left)) * u64::from(mark) / u64::from(u16::MAX)) as u32;
            fill(left, px(mid - 2), x, px(mid + 2), tone(Tone::Value));
            fill(x.saturating_sub(px(3)), px(mid - 8), x + px(3), px(mid + 8), tone(Tone::Text));
        }
        // Glyphs sit in the middle of their row. In a head row the first
        // span's are twice the size and the others stand on its baseline (a
        // glyph's is 14 of its 18 rows down).
        let head = row.band == Band::Head;
        let first = y + rh.saturating_sub(GLYPH_H * if head { 2 } else { 1 }) / 2;
        let mut line = 0;
        for (n, span) in row.spans.iter().enumerate() {
            if matches!(row.band, Band::Tiles { .. } | Band::Pads { .. }) && n > 0 {
                line = if row.spans[n - 1].column == span.column { line + 1 } else { 0 };
            }
            let (big, at) = match (head, n) {
                (true, 0) => (2, first),
                (true, _) => (1, first + 14),
                (false, _) if matches!(row.band, Band::Tiles { .. } | Band::Pads { .. }) => (1, y + 4 + line * GLYPH_H),
                (false, _) => (1, first),
            };
            texts.push((u32::from(span.column), at, big, span.text.as_str(), tone(span.tone)));
        }
        y += rh;
    }
    for (column, top, big, text, colour) in texts {
        let mut col = column;
        for c in text.chars() {
            let cw = big;
            if col + cw > u32::from(panel.columns) {
                break;
            }
            if c == ' ' {
                col += cw;
                continue;
            }
            let glyph = font::glyph(c);
            let left = look.margin + col * CELL_W + big;
            // The picture's pixels for one of the glyph's.
            let k = look.scale * big as f32;
            let (x0, y0) = (px(left), px(top));
            // Sampling below uses the rounded origin. Rounding the far
            // edge separately can lose the final partial column or row.
            let x1 = (x0 + (glyph[0].len() as f32 * k).ceil() as u32).min(width);
            let y1 = (y0 + (GLYPH_H as f32 * k).ceil() as u32).min(height);
            for y in y0..y1 {
                let (v0, v1) = ((y - y0) as f32 / k, (y + 1 - y0) as f32 / k);
                for x in x0..x1 {
                    let (u0, u1) = ((x - x0) as f32 / k, (x + 1 - x0) as f32 / k);
                    let mut cover = 0.0f32;
                    for gy in (v0 as usize)..glyph.len().min(v1.ceil() as usize) {
                        let tall = v1.min(gy as f32 + 1.0) - v0.max(gy as f32);
                        for gx in (u0 as usize)..glyph[gy].len().min(u1.ceil() as usize) {
                            if glyph[gy][gx] {
                                cover += tall * (u1.min(gx as f32 + 1.0) - u0.max(gx as f32));
                            }
                        }
                    }
                    let cover = (cover / ((u1 - u0) * (v1 - v0))).clamp(0.0, 1.0);
                    if cover > 0.0 {
                        let at = (y * width + x) as usize;
                        let under = pixels[at];
                        pixels[at] = std::array::from_fn(|n| {
                            (f32::from(under[n]) + (f32::from(colour[n]) - f32::from(under[n])) * cover).round() as u8
                        });
                    }
                }
            }
            col += cw;
        }
    }
    Picture {
        width,
        height,
        pixels,
        rgba: None,
    }
}

/// How a back buffer's texel is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Texel {
    Rgba8,
    Bgra8,
    Rgb10a2,
    /// Four half floats; the colours are made linear.
    Rgba16f,
}

impl Texel {
    pub(crate) fn bytes(self) -> usize {
        if self == Texel::Rgba16f { 8 } else { 4 }
    }
}

/// An f32 in [0, 1] as an IEEE half (normal values and zero only).
fn half(v: f32) -> u16 {
    if v <= 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    if exp <= 0 {
        return 0;
    }
    ((exp as u16) << 10) | ((bits >> 13) & 0x3FF) as u16
}

/// Writes `picture` into `to`, rows `pitch` bytes apart, as `texel`s.
/// The colours are display values: stored as they are in the eight- and
/// ten-bit formats (which the title's frame fills with display values),
/// made linear for the float one.
///
/// # Safety
/// `to` must be writable for `pitch * picture.height` bytes, and `pitch`
/// at least `picture.width * texel.bytes()`.
pub(crate) unsafe fn encode(picture: &Picture, texel: Texel, to: *mut u8, pitch: usize) {
    let linear = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    for y in 0..picture.height as usize {
        let row = &picture.pixels[y * picture.width as usize..(y + 1) * picture.width as usize];
        // SAFETY: inside the caller's rows.
        let out = unsafe { to.add(y * pitch) };
        for (x, &[r, g, b]) in row.iter().enumerate() {
            // SAFETY: as above; `x` is below the width.
            unsafe {
                match texel {
                    Texel::Rgba8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([r, g, b, 255]),
                    Texel::Bgra8 => out
                        .add(4 * x)
                        .cast::<[u8; 4]>()
                        .write_unaligned([b, g, r, 255]),
                    Texel::Rgb10a2 => {
                        let ten = |v: u8| u32::from(v) * 1023 / 255;
                        let v = ten(r) | ten(g) << 10 | ten(b) << 20 | 3 << 30;
                        out.add(4 * x).cast::<u32>().write_unaligned(v);
                    }
                    Texel::Rgba16f => {
                        let v = [half(linear(r)), half(linear(g)), half(linear(b)), half(1.0)];
                        out.add(8 * x).cast::<[u16; 4]>().write_unaligned(v);
                    }
                }
            }
        }
    }
}

/// The panel to draw at `place`: its number, its picture and the look it
/// was drawn with (`look_of` gives it, or none if the panel does not fit),
/// unless it is the one numbered `drawn`. Drawn outside the place's lock,
/// which [`show`] takes.
fn picture(
    place: Place,
    drawn: u64,
    output: (u32, u32),
    squeeze_by: (f32, f32),
    draw: impl FnOnce(&Panel) -> Option<(Picture, u32)>,
) -> Option<(u64, Picture, u32)> {
    let (number, panel) = {
        let panel = SLOTS[place as usize].panel.lock().unwrap_or_else(|e| e.into_inner());
        let (number, panel) = panel.as_ref()?;
        if *number == drawn {
            return None;
        }
        (*number, panel.clone())
    };
    match panel {
        Content::Panel(panel) => {
            let (picture, inset) = draw(&panel)?;
            Some((number, picture, inset))
        }
        Content::Painted(paint) => {
            let (width, height, pixels) = paint(output.0, output.1)?;
            if width == 0 || height == 0 || pixels.len() != (width * height) as usize {
                return None;
            }
            let rgb = pixels.iter().map(|&[r, g, b, _]| [r, g, b]).collect();
            let picture = Picture { width, height, pixels: rgb, rgba: Some(pixels) };
            Some((number, squeeze(picture, squeeze_by.0, squeeze_by.1), 0))
        }
    }
}

/// `picture` made `fx` as wide and `fy` as high, each pixel the mean of what it covers:
/// the window stretches the swap chain's buffer to another shape (a monitor wider than
/// 16:9), and the title's picture is drawn narrower to make up for it
/// (`planes::aspect_viewport`); so is a panel, or the window would stretch it.
fn squeeze(picture: Picture, fx: f32, fy: f32) -> Picture {
    let (w, h) = (picture.width as usize, picture.height as usize);
    let nw = ((w as f32 * fx).round() as usize).clamp(1, w.max(1));
    let nh = ((h as f32 * fy).round() as usize).clamp(1, h.max(1));
    if nw == w && nh == h {
        return picture;
    }
    // Each of `to` taking the mean of the `from` it covers, along one axis.
    fn weights(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
        let step = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (a, b) = (i as f32 * step, (i + 1) as f32 * step);
                (a.floor() as usize..(b.ceil() as usize).min(from))
                    .map(|j| (j, ((j + 1) as f32).min(b) - (j as f32).max(a)))
                    .filter(|&(_, wt)| wt > 0.0)
                    .map(|(j, wt)| (j, wt / step))
                    .collect()
            })
            .collect()
    }
    // The pixels of `N` channels, `w` x `h`, made `nw` x `nh`.
    fn resample<const N: usize>(from: &[[u8; N]], (w, h): (usize, usize), (nw, nh): (usize, usize)) -> Vec<[u8; N]> {
        let (wx, wy) = (weights(w, nw), weights(h, nh));
        let mut across = vec![[0f32; N]; nw * h];
        for y in 0..h {
            for (x, taps) in wx.iter().enumerate() {
                let mut sum = [0f32; N];
                for &(j, wt) in taps {
                    let p = from[y * w + j];
                    for n in 0..N {
                        sum[n] += f32::from(p[n]) * wt;
                    }
                }
                across[y * nw + x] = sum;
            }
        }
        let mut pixels = vec![[0u8; N]; nw * nh];
        for (y, taps) in wy.iter().enumerate() {
            for x in 0..nw {
                let mut sum = [0f32; N];
                for &(j, wt) in taps {
                    let p = across[j * nw + x];
                    for n in 0..N {
                        sum[n] += p[n] * wt;
                    }
                }
                pixels[y * nw + x] = sum.map(|v| v.round().clamp(0.0, 255.0) as u8);
            }
        }
        pixels
    }
    let rgba = picture.rgba.as_deref().map(|p| resample(p, (w, h), (nw, nh)));
    let pixels = match &rgba {
        Some(rgba) => rgba.iter().map(|&[r, g, b, _]| [r, g, b]).collect(),
        None => resample(&picture.pixels, (w, h), (nw, nh)),
    };
    Picture { width: nw as u32, height: nh as u32, pixels, rgba }
}

/// How much narrower (or lower) a panel is drawn on an output `width` x `height`, so that
/// the window's stretch gives it back its shape, in 4096ths: `(4096, 4096)` when the
/// window has the buffer's shape.
fn squeeze_of(_width: u32, _height: u32) -> (u32, u32) {
    (4096, 4096)
}

pub(crate) use copy::{HeadSheet, SheetNow, menu_button, record, record_vr_hud, record_vr_screen, sheet_shows};

/// A painted picture blended over the back buffer by each pixel's alpha:
/// one triangle whose pixel shader reads the picture from an upload
/// buffer (after Darner's see-through pass, host/overlay.rs).
mod blend {
    use std::sync::{Mutex, OnceLock};

    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::core::s;

    use crate::host::{Host, transition};

    const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=8, b0), SRV(t0)"
cbuffer Set : register(b0) { uint left; uint top; uint pitch; uint linear_light; uint wide; uint high; uint pq; float paper_white; };
ByteAddressBuffer picture : register(t0);
static const float PQ_M1 = 0.1593017578125, PQ_M2 = 78.84375;
static const float PQ_C1 = 0.8359375, PQ_C2 = 18.8515625, PQ_C3 = 18.6875;
static const float3x3 BT709_TO_BT2020 = {
    0.6274039, 0.3292830, 0.0433131,
    0.0690973, 0.9195404, 0.0113623,
    0.0163914, 0.0880133, 0.8955953,
};
[RootSignature(RS)]
float4 corner(uint i : SV_VertexID) : SV_Position {
    return float4(float(i & 1) * 4.0 - 1.0, float(i >> 1) * 4.0 - 1.0, 0.0, 1.0);
}
[RootSignature(RS)]
float4 shade(float4 at : SV_Position) : SV_Target {
    // Kept inside the picture: helper lanes past its edge must not read
    // outside the buffer (a root view has no bounds check).
    uint2 p = uint2(clamp(int2(at.xy) - int2(left, top), int2(0, 0), int2(wide, high) - 1));
    uint word = picture.Load(p.y * pitch + p.x * 4);
    float4 c = float4(word & 255, (word >> 8) & 255, (word >> 16) & 255, word >> 24) / 255.0;
    if (linear_light != 0) {
        float3 lo = c.rgb / 12.92;
        float3 hi = pow((c.rgb + 0.055) / 1.055, 2.4);
        c.rgb = lerp(hi, lo, step(c.rgb, 0.04045));
    }
    if (pq != 0) {
        c.rgb = mul(BT709_TO_BT2020, pow(c.rgb, 2.2)) * (paper_white / 10000.0);
        float3 q = pow(saturate(c.rgb), PQ_M1);
        c.rgb = pow((PQ_C1 + PQ_C2 * q) / (1 + PQ_C3 * q), PQ_M2);
    }
    return c;
}
"#;

    struct Pass {
        root: ID3D12RootSignature,
        vs: Vec<u8>,
        ps: Vec<u8>,
        made: Mutex<Vec<(i32, Option<ID3D12PipelineState>)>>,
    }
    // SAFETY: D3D12 objects are free-threaded.
    unsafe impl Send for Pass {}
    // SAFETY: as above.
    unsafe impl Sync for Pass {}

    fn pass(host: &Host) -> Option<&'static Pass> {
        static PASS: OnceLock<Option<Pass>> = OnceLock::new();
        PASS.get_or_init(|| {
            let made = || -> windows::core::Result<Pass> {
                let vs = crate::host::compile(SOURCE, s!("corner"), s!("vs_5_1"))?;
                let ps = crate::host::compile(SOURCE, s!("shade"), s!("ps_5_1"))?;
                // SAFETY: the root signature is inside the pixel shader.
                let root: ID3D12RootSignature = unsafe { host.device.CreateRootSignature(0, &ps[..])? };
                Ok(Pass { root, vs, ps, made: Mutex::default() })
            };
            made().inspect_err(|e| tracing::warn!(error = %e, "overlay: no blend pass, the menu is drawn solid")).ok()
        })
        .as_ref()
    }

    fn pipeline(host: &Host, pass: &Pass, format: DXGI_FORMAT) -> Option<ID3D12PipelineState> {
        let mut made = pass.made.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = made.iter().find(|m| m.0 == format.0) {
            return p.clone();
        }
        let code = |bytes: &[u8]| D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() };
        let mut blend = D3D12_BLEND_DESC::default();
        blend.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D12_BLEND_SRC_ALPHA,
            DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ZERO,
            DestBlendAlpha: D3D12_BLEND_ONE,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            RenderTargetWriteMask: 0x7,
            ..Default::default()
        };
        let mut formats = [DXGI_FORMAT(0); 8];
        formats[0] = format;
        // SAFETY: the description points at live data and never releases its pointer.
        let p = unsafe {
            let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&pass.root),
                VS: code(&pass.vs[..]),
                PS: code(&pass.ps[..]),
                BlendState: blend,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    DepthClipEnable: true.into(),
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                RTVFormats: formats,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            host.device.CreateGraphicsPipelineState::<ID3D12PipelineState>(&desc)
        }
        .inspect_err(|e| tracing::warn!(error = %e, format = format.0, "overlay: no blend pipeline for this format"))
        .ok();
        made.push((format.0, p.clone()));
        p
    }

    fn takes(format: DXGI_FORMAT) -> bool {
        [DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT]
            .contains(&format)
    }

    /// Whether a picture can be blended over a back buffer of `format`.
    pub(super) fn ready(host: &Host, format: DXGI_FORMAT) -> bool {
        takes(format) && pass(host).is_some_and(|p| pipeline(host, p, format).is_some())
    }

    /// Records `picture` (RGBA rows `pitch` bytes apart, `size` pixels)
    /// blended over `back` (a copy destination, left so) at `at`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        (width, height): (u32, u32),
        picture: &ID3D12Resource,
        pitch: u32,
        at: (u32, u32),
        size: (u32, u32),
    ) -> bool {
        if !takes(format) || at.0 >= width || at.1 >= height {
            return false;
        }
        let Some(pass) = pass(host) else { return false };
        let Some(pipeline) = pipeline(host, pass, format) else { return false };
        let rtv = host.rtv(0, Some(back), None);
        let linear = u32::from(format == DXGI_FORMAT_R16G16B16A16_FLOAT);
        let pq = u32::from(format == DXGI_FORMAT_R10G10B10A2_UNORM && crate::hdr::hdr_active());
        let words = [at.0, at.1, pitch, linear, size.0.max(1), size.1.max(1), pq, crate::hdr::paper_white().to_bits()];
        let rect = RECT {
            left: at.0 as i32,
            top: at.1 as i32,
            right: (at.0 + size.0).min(width) as i32,
            bottom: (at.1 + size.1).min(height) as i32,
        };
        // SAFETY: an open list; live resources; the pass lives as long as the process.
        unsafe {
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            list.SetGraphicsRootSignature(&pass.root);
            list.SetPipelineState(&pipeline);
            list.SetGraphicsRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetGraphicsRootShaderResourceView(1, picture.GetGPUVirtualAddress());
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: width as f32,
                Height: height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]);
            list.RSSetScissorRects(&[rect]);
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY(4));
            list.DrawInstanced(3, 1, 0, 0);
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
        }
        true
    }
}

use copy::{Output as CornerOutput, Prepared, prepare_corner};

/// The copy of the drawn panel into the back buffer (D3D12).
mod copy {
    use std::sync::Mutex;

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::{Look, PLACES, Panel, Picture, Place, SLOTS, Texel, encode, picture, raster, scale, size, squeeze, squeeze_of};

    /// A place's drawn panel: an upload buffer laid out as a texture of the
    /// back buffer's format, for one output, and the number of the panel in
    /// it. A changed panel is drawn into a new buffer; the one before lives
    /// on with the lists that copy from it.
    struct Drawn {
        output: (u32, u32, i32, (u32, u32)),
        buffer: Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
        number: u64,
        /// How far the picture stands in from the output's edges (the
        /// corner's panel).
        inset: u32,
        /// The buffer holds RGBA blended over the frame, not a texture copied.
        blend: bool,
    }

    /// Both drawing paths key their uploads by the same snapshot. A size
    /// change also prevents the worker from publishing an old F9 upload.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Output {
        width: u32,
        height: u32,
        format: DXGI_FORMAT,
        panel_percent: Option<u32>,
    }

    impl Output {
        #[allow(dead_code)]
        fn new(place: Place, width: u32, height: u32, format: DXGI_FORMAT) -> Self {
            Self { width, height, format, panel_percent: (place == Place::Corner).then(super::panel_scale) }
        }
    }

    #[derive(Clone)]
    pub(super) struct Prepared {
        #[allow(dead_code)]
        buffer: ID3D12Resource,
        #[allow(dead_code)]
        footprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
        #[allow(dead_code)]
        inset: u32,
    }

    /// Between the corner's panel and the output's edges, before scaling.
    const CORNER_INSET: u32 = 16;

    /// Account for monitor DPI and stretching the back buffer into the
    /// window. Keep the original eighths at 100%. Sixteenths give exact
    /// 75% and 125% steps at 96 DPI.
    fn scale_for(dpi: u32, client_height: u32, back_height: u32, percent: u32) -> f32 {
        const AT_96_DPI: f32 = 0.75;
        let stretch = if client_height > 0 { back_height as f32 / client_height as f32 } else { 1.0 };
        let asked = percent as f32 / 100.0;
        let steps = if percent == 100 { 8.0 } else { 16.0 };
        ((dpi as f32 / 96.0 * AT_96_DPI * stretch * asked * steps).round() / steps).clamp(0.5, 4.0)
    }

    static DRAWN: [Mutex<Option<Drawn>>; 5] = [const { Mutex::new(None) }; 5];

    fn texel(format: DXGI_FORMAT) -> Option<Texel> {
        Some(match format {
            DXGI_FORMAT_R8G8B8A8_UNORM => Texel::Rgba8,
            DXGI_FORMAT_B8G8R8A8_UNORM => Texel::Bgra8,
            DXGI_FORMAT_R10G10B10A2_UNORM => Texel::Rgb10a2,
            DXGI_FORMAT_R16G16B16A16_FLOAT => Texel::Rgba16f,
            _ => return None,
        })
    }

    fn corner_look(panel: &Panel, output: Output) -> Option<Look> {
        let (dpi, client_height) = crate::host::shown_dpi().unwrap_or((96, output.height));
        fit_corner(panel, output, dpi, client_height)
    }

    fn fit_corner(panel: &Panel, output: Output, dpi: u32, client_height: u32) -> Option<Look> {
        let Output { width, height, panel_percent, .. } = output;
        let at = |percent| scale_for(dpi, client_height, height, percent);
        let mut look = Look::corner(at(panel_percent.unwrap_or(100)));
        let (w, h) = size(panel, &look);
        let fits = |look: Look| {
            look.px(w + 2 * CORNER_INSET) <= width && look.px(h + 2 * CORNER_INSET) <= height
        };
        if fits(look) {
            return Some(look);
        }

        // Only F9 can shrink. Try smaller presets first, then take smaller
        // steps for tall panels on small outputs at high desktop DPI.
        let requested = panel_percent?;
        for percent in [150, 125, 100, 75] {
            if percent < requested {
                look = Look::corner(at(percent));
                if fits(look) {
                    return Some(look);
                }
            }
        }
        while look.scale > 0.5 {
            look.scale -= 1.0 / 16.0;
            if fits(look) {
                return Some(look);
            }
        }
        None
    }

    fn prepare(
        host: &crate::host::Host,
        picture: &Picture,
        format: DXGI_FORMAT,
        texel: Texel,
        inset: u32,
    ) -> Option<Prepared> {
        let pitch = (u64::from(picture.width) * texel.bytes() as u64)
            .next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
        let (buffer, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: format,
                Width: picture.width,
                Height: picture.height,
                Depth: 1,
                RowPitch: pitch as u32,
            },
        };
        // SAFETY: the new mapped buffer holds pitch bytes for each row.
        unsafe { encode(picture, texel, data, pitch as usize) };
        Some(Prepared { buffer, footprint, inset })
    }

    pub(super) fn prepare_corner(panel: &Panel, output: Output) -> Option<Prepared> {
        let host = crate::host::host()?;
        let format = output.format;
        let look = corner_look(panel, output)?;
        let picture = raster(panel, look);
        prepare(host, &picture, format, texel(format)?, look.px(CORNER_INSET))
    }

    /// Records into `list` the copies of the panels shown into `back` (in
    /// the copy-destination state, `width` x `height` of `format`), drawing
    /// a panel first if it changed. Returns the buffers copied from, which
    /// the caller keeps until the list has run; `None` if nothing was
    /// recorded.
    pub(crate) fn record(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<Vec<ID3D12Resource>> {
        let texel = texel(format)?;
        let buffers: Vec<ID3D12Resource> = PLACES
            .iter()
            .filter(|&&place| SLOTS[place as usize].shown.load(std::sync::atomic::Ordering::Acquire))
            .filter_map(|&place| record_one(host, list, back, format, texel, width, height, place, false))
            .collect();
        (!buffers.is_empty()).then_some(buffers)
    }

    /// Records ONLY the non-menu HUD overlays (`Place::Corner` performance overlay & `Place::Top`
    /// pipeline banner) directly into a VR frame copy texture (`back`, in `COPY_DEST` state),
    /// inset inward by `vr::hud_scale()` so the FPS/GPU/CPU overlay sits comfortably inside the
    /// VR headset's FOV sweet spot while keeping full head-tracked 3D VR active!
    /// `on_screen`: [`record_vr_screen`] draws the banner for this frame instead.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_vr_hud(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        on_screen: bool,
    ) -> Option<Vec<ID3D12Resource>> {
        let texel = texel(format)?;
        let buffers: Vec<ID3D12Resource> = [Place::Corner, Place::Top, Place::View]
            .iter()
            .filter(|&&place| !(on_screen && place == Place::Top) && !(place != Place::Top && SHEET.load(std::sync::atomic::Ordering::Acquire)))
            .filter(|&&place| SLOTS[place as usize].shown.load(std::sync::atomic::Ordering::Acquire))
            .filter_map(|&place| record_one(host, list, back, format, texel, width, height, place, true))
            .collect();
        (!buffers.is_empty()).then_some(buffers)
    }

    /// Records the panel at [`Place::Screen`] into `back`, the plane the headset shows on top
    /// of a flat screen (in `COPY_DEST` state). The buffer is kept as [`record`]'s are.
    pub(crate) fn record_vr_screen(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
    ) -> Option<ID3D12Resource> {
        record_one(host, list, back, format, texel(format)?, width, height, Place::Screen, true)
    }

    /// The panels over the live view hang on a sheet of their own ([`HeadSheet`]) and are not drawn
    /// into the title's picture.
    static SHEET: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    pub(crate) fn sheet_shows(on: bool) {
        SHEET.store(on, std::sync::atomic::Ordering::Release);
    }

    /// The performance panel and the one in the view, together on one clear picture for a layer that
    /// keeps still before the eyes: in the title's picture the in-between frames tear them.
    #[derive(Default)]
    pub(crate) struct HeadSheet {
        kept: [Option<(u64, Picture, u32)>; 2],
        key: Option<([u64; 2], (u32, u32), u32, u32)>,
        /// Where the sheet is in the title's picture, in its pixels: left, top, width, height.
        pub at: [u32; 4],
    }

    #[derive(Debug, PartialEq)]
    pub(crate) enum SheetNow {
        /// No panel is shown.
        Empty,
        /// As it was.
        Same,
        /// To be shown from now on: BGRA, each colour already times its alpha.
        New(Vec<u8>),
    }

    impl HeadSheet {
        /// `size`: the title's picture, in which the panels keep the places they had. `menu`: the
        /// settings menu instead.
        pub(crate) fn step(&mut self, size: (u32, u32), format: DXGI_FORMAT, menu: bool) -> SheetNow {
            let places: &[Place] = if menu { &[Place::Middle] } else { &[Place::Corner, Place::View] };
            let mut numbers = [0; 2];
            for (number, &place) in numbers.iter_mut().zip(places) {
                let slot = &SLOTS[place as usize];
                if slot.shown.load(std::sync::atomic::Ordering::Acquire) {
                    *number = slot.panel.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or(0, |p| p.0);
                }
            }
            if numbers == [0; 2] {
                self.key = None;
                return SheetNow::Empty;
            }
            let key = (numbers, size, super::VIEW_AT.load(super::Ordering::Relaxed), (crate::vr::hud_scale() * 100.0) as u32);
            if self.key == Some(key) {
                return SheetNow::Same;
            }
            let same_size = self.key.is_some_and(|k| k.1 == size);
            self.key = Some(key);
            for (i, &place) in places.iter().enumerate() {
                if numbers[i] == 0 {
                    self.kept[i] = None;
                    continue;
                }
                let was = self.kept[i].as_ref().filter(|_| same_size).map_or(0, |k| k.0);
                if let Some(new) = picture(place, was, size, (1.0, 1.0), |panel| draw_panel(panel, place, size, format)) {
                    self.kept[i] = Some(new);
                }
            }
            let placed: Vec<([u32; 2], &Picture)> = places.iter().zip(&self.kept)
                .filter_map(|(&place, kept)| {
                    let (_, p, inset) = kept.as_ref()?;
                    let inset = if p.rgba.is_some() { (14 * size.1).div_ceil(941) } else { *inset };
                    let at = vr_place(place, (p.width, p.height), size, inset);
                    (p.width <= size.0 && p.height <= size.1).then_some(([at.0, at.1], p))
                })
                .collect();
            let Some((at, pixels)) = sheet(&placed, self.at) else {
                self.key = None;
                return SheetNow::Empty;
            };
            self.at = at;
            SheetNow::New(pixels)
        }
    }

    /// The button under the title's own menu as [`HeadSheet`] has its pixels.
    pub(crate) fn menu_button(size: (u32, u32), lit: bool) -> Option<Vec<u8>> {
        let picture = super::settings_skin::button(size, "VR Menu", lit)?;
        sheet(&[([0, 0], &picture)], [0, 0, size.0, size.1]).map(|(_, pixels)| pixels)
    }

    /// `panels` with their left top corners on one sheet that holds them all: where it is, and its
    /// pixels. It keeps the size it `was` while that is enough: another one means new images.
    fn sheet(panels: &[([u32; 2], &Picture)], was: [u32; 4]) -> Option<([u32; 4], Vec<u8>)> {
        let least = |k: usize| panels.iter().map(|p| p.0[k]).min();
        let most = |k: usize| panels.iter().map(|p| p.0[k] + [p.1.width, p.1.height][k]).max();
        let (left, top, right, bottom) = (least(0)?, least(1)?, most(0)?, most(1)?);
        let fit = |need: u32, was: u32| if (need..need * 2).contains(&was) { was } else { need.next_multiple_of(64) };
        let (w, h) = (fit(right - left, was[2]), fit(bottom - top, was[3]));
        let mut out = vec![0u8; (w * h * 4) as usize];
        // The layer is blended in linear light: what is stored is the colour times its alpha there.
        let part: [f32; 256] = std::array::from_fn(|a| (a as f32 / 255.0).powf(1.0 / 2.2));
        for ([x, y], p) in panels {
            for row in 0..p.height {
                let to = (((y - top + row) * w + x - left) * 4) as usize;
                let from = (row * p.width) as usize;
                for i in 0..p.width as usize {
                    let ([r, g, b], a) = match &p.rgba {
                        Some(rgba) => { let [r, g, b, a] = rgba[from + i]; ([r, g, b], a) }
                        None => (p.pixels[from + i], 255),
                    };
                    let k = part[usize::from(a)];
                    let c = [b, g, r].map(|v| (f32::from(v) * k).round() as u8);
                    out[to + i * 4..to + i * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], a]);
                }
            }
        }
        Some(([left, top, w, h], out))
    }

    #[test]
    fn a_sheet_holds_its_panels_where_they_were() {
        let solid = Picture { width: 3, height: 2, pixels: vec![[10, 20, 30]; 6], rgba: None };
        let clear = Picture { width: 1, height: 1, pixels: vec![[200; 3]], rgba: Some(vec![[200, 200, 200, 0]]) };
        let (at, px) = sheet(&[([100, 50], &solid), ([110, 90], &clear)], [0; 4]).unwrap();
        assert_eq!(at, [100, 50, 64, 64]);
        let pixel = |x: usize, y: usize| &px[(y * 64 + x) * 4..][..4];
        assert_eq!([pixel(0, 0), pixel(2, 1), pixel(3, 0), pixel(10, 40)], [&[30, 20, 10, 255][..], &[30, 20, 10, 255], &[0; 4], &[0; 4]]);
        // Room enough: the size stays. Far too much, or too little: another one.
        assert_eq!(sheet(&[([0, 0], &solid)], [0, 0, 5, 3]).unwrap().0, [0, 0, 5, 3]);
        assert_eq!(sheet(&[([0, 0], &solid)], [0, 0, 128, 1]).unwrap().0, [0, 0, 64, 64]);
        assert!(sheet(&[], [0; 4]).is_none());
    }

    /// A panel of text as it is drawn at `place` in a picture of that size, and its distance from the
    /// edges.
    fn draw_panel(panel: &Panel, place: Place, (width, height): (u32, u32), format: DXGI_FORMAT) -> Option<(Picture, u32)> {
        Some(match place {
            Place::Middle => {
                let s = scale(panel, width, height);
                (s > 0).then_some(())?;
                (raster(panel, Look::menu(s)), 0)
            }
            Place::View => {
                let s = view_scale(size(panel, &Look::menu(1)), (width, height));
                // The menu's skin draws at whole scales only: draw larger and shrink.
                let whole = s.ceil();
                let shrink = s / whole;
                (squeeze(raster(panel, Look::menu(whole as u32)), shrink, shrink), 0)
            }
            Place::Screen => {
                let s = view_scale(size(panel, &Look::corner(1.0)), (width, height));
                (raster(panel, Look::corner(s)), 0)
            }
            Place::Corner | Place::Top => {
                let look = corner_look(panel, Output::new(place, width, height, format))?;
                (raster(panel, look), look.px(CORNER_INSET))
            }
        })
    }

    /// The scale at which a panel of `size` takes 45% of the width of the headset's picture:
    /// readable, and what is below it stays in sight.
    pub(super) fn view_scale((w, h): (u32, u32), (width, height): (u32, u32)) -> f32 {
        (0.45 * width as f32 / w as f32).min(0.6 * height as f32 / h as f32).max(0.5)
    }

    /// [`record`] for the panel at `place`.
    #[allow(clippy::too_many_arguments)]
    fn record_one(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        texel: Texel,
        width: u32,
        height: u32,
        place: Place,
        vr_inset: bool,
    ) -> Option<ID3D12Resource> {
        let mut drawn = DRAWN[place as usize].lock().unwrap_or_else(|e| e.into_inner());
        let sq = squeeze_of(width, height);
        let output = (width, height, format.0, sq);
        if drawn.as_ref().is_some_and(|d| d.output != output) {
            *drawn = None;
        }
        let d = drawn.get_or_insert_with(|| Drawn { output, buffer: None, number: 0, inset: 0, blend: false });
        let (fx, fy) = (sq.0 as f32 / 4096.0, sq.1 as f32 / 4096.0);
        let draw = |panel: &Panel| {
            let (picture, inset) = draw_panel(panel, place, (width, height), format)?;
            Some((squeeze(picture, fx, fy), inset))
        };
        if let Some((number, picture, inset)) = picture(place, d.number, (width, height), (fx, fy), draw) {
            if let Some(rgba) = picture.rgba.as_ref().filter(|_| super::blend::ready(host, format)) {
                let pitch = u64::from(picture.width) * 4;
                let (resource, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
                // SAFETY: the new buffer, mapped, holds the picture's rows; nothing reads it yet.
                unsafe { std::ptr::copy_nonoverlapping(rgba.as_ptr().cast::<u8>(), data, rgba.len() * 4) };
                let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                        Width: picture.width,
                        Height: picture.height,
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                };
                d.buffer = Some((resource, footprint));
                d.number = number;
                d.inset = 0;
                d.blend = true;
                return blended(host, list, back, format, width, height, d, place, vr_inset);
            }
            d.blend = false;
            let pitch = (picture.width as u64 * texel.bytes() as u64)
                .next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
            let (resource, data) = host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(picture.height))?;
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                    Format: format,
                    Width: picture.width,
                    Height: picture.height,
                    Depth: 1,
                    RowPitch: pitch as u32,
                },
            };
            // SAFETY: the new buffer, mapped, is `pitch` bytes a row for the
            // picture's rows, and nothing reads it yet.
            unsafe { encode(&picture, texel, data, pitch as usize) };
            d.buffer = Some((resource, footprint));
            d.number = number;
            d.inset = inset;
        }
        if d.blend {
            return blended(host, list, back, format, width, height, d, place, vr_inset);
        }
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        let inset = d.inset;
        if f.Width + inset > width || f.Height + inset > height {
            return None;
        }
        let (x, y) = if vr_inset {
            vr_place(place, (f.Width, f.Height), (width, height), inset)
        } else {
            match place {
                Place::Middle => ((width - f.Width) / 2, (height - f.Height) / 2),
                Place::Corner => super::panels::place((f.Width, f.Height), (width, height), inset),
                Place::Top | Place::View | Place::Screen => ((width - f.Width) / 2, inset),
            }
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: *footprint },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(back) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
        };
        // SAFETY: an open list; the back buffer is a copy destination and
        // holds the footprint at (x, y); the caller keeps the buffer until
        // the list has run.
        unsafe { list.CopyTextureRegion(&to, x, y, 0, &from, None) };
        Some(buffer.clone())
    }

    /// Positions a HUD panel (`Corner` performance overlay or `Top` banner) inside the VR FOV
    /// sweet spot using `vr::hud_scale()` so it is easily readable inside the headset.
    pub(super) fn vr_place(place: Place, panel: (u32, u32), output: (u32, u32), inset: u32) -> (u32, u32) {
        let s = crate::vr::hud_scale().clamp(0.30, 1.0);
        let _pad_x = ((output.0 as f32) * (1.0 - s) * 0.5).round() as u32;
        let pad_y = ((output.1 as f32) * (1.0 - s) * 0.5).round() as u32;
        let max_x = output.0.saturating_sub(panel.0);
        let max_y = output.1.saturating_sub(panel.1);
        match place {
            Place::Corner => {
                // Place the in-VR painted performance pill in the comfortable upper-center FOV sweet spot.
                let cx = output.0.saturating_sub(panel.0) / 2;
                let cy = ((output.1 as f32) * 0.26).round() as u32;
                (cx.min(max_x), cy.max(inset + pad_y).min(max_y))
            }
            Place::Top => ((output.0.saturating_sub(panel.0)) / 2, (inset + pad_y).min(max_y)),
            Place::Middle => ((output.0.saturating_sub(panel.0)) / 2, (output.1.saturating_sub(panel.1)) / 2),
            // Over the title's own marks, and no further up than the eyes go with ease.
            Place::View => (max_x / 2, ((output.1 as f32 * super::VIEW_AT.load(super::Ordering::Relaxed) as f32 * 0.01) as u32).min(max_y)),
            Place::Screen => (max_x / 2, ((output.1 as f32 * 0.25) as u32).min(max_y)),
        }
    }

    /// The painted picture in `d`, blended over the middle of the output.
    #[allow(clippy::too_many_arguments)]
    fn blended(
        host: &crate::host::Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        width: u32,
        height: u32,
        d: &Drawn,
        place: Place,
        vr_inset: bool,
    ) -> Option<ID3D12Resource> {
        let (buffer, footprint) = d.buffer.as_ref()?;
        let f = footprint.Footprint;
        if f.Width > width || f.Height > height {
            return None;
        }
        let at = if vr_inset {
            vr_place(place, (f.Width, f.Height), (width, height), (14 * height).div_ceil(941))
        } else {
            match place {
                Place::Corner => super::panels::place((f.Width, f.Height), (width, height), (14 * height).div_ceil(941)),
                _ => ((width - f.Width) / 2, (height - f.Height) / 2),
            }
        };
        super::blend::draw(host, list, back, format, (width, height), buffer, f.RowPitch, at, (f.Width, f.Height))
            .then(|| buffer.clone())
    }

}

#[cfg(test)]
mod tests {
    use super::{Band, Look, Panel, Place, Row, Span, Tone, scale_from, size};

    fn row(spans: &[(u16, &str)]) -> Row {
        Row {
            band: Band::Plain,
            spans: spans.iter().map(|&(column, text)| Span { column, text: text.into(), tone: Tone::Text }).collect(),
        }
    }

    fn columns(row: &Row) -> Vec<u16> {
        row.spans.iter().map(|s| s.column).collect()
    }

    #[test]
    fn a_point_of_the_picture_finds_its_menu_row() {
        let band = |band, text: &str| Row { band, ..row(&[(2, "Name"), (34, text)]) };
        let rows = vec![
            band(Band::Title, ""),
            band(Band::Plain, ""),
            Row { band: Band::Rule, spans: Vec::new() },
            band(Band::Plain, "On"),
            band(Band::Selected, "< 110% >"),
            Row { band: Band::Rule, spans: Vec::new() },
            band(Band::Plain, ""),
        ];
        let panel = Panel { columns: 76, rows };
        let (w, h) = size(&panel, &Look::menu(1));
        for (width, height) in [(1000, 700), (3264, 3024)] {
            let s = super::scale(&panel, width, height);
            // `x`, `y` of the panel before scaling.
            let at = |x: f32, y: f32| {
                let to = |v: f32, output: u32, extent: u32| (v * s as f32 + ((output - extent * s) / 2) as f32) / output as f32;
                super::hit(&panel, (width, height), [to(x, width, w), to(y, height, h)])
            };
            let column = |c: f32| 20.0 + 12.0 * c;
            let found = |x, y| at(x, y).map(|h| (h.part, h.row, h.next));
            assert_eq!(found(column(5.0), 20.0), Some((0, 0, None)));
            // Title, a row, the line; then the list.
            let list = 1.0 + super::SIGN_H as f32 + 26.0 + 12.0;
            assert_eq!(found(column(5.0), list - 6.0), None);
            assert_eq!(found(column(5.0), list + 13.0), Some((1, 0, None)));
            assert_eq!(found(column(5.0), list + 39.0), Some((1, 1, None)));
            assert_eq!(found(column(34.5), list + 39.0), Some((1, 1, Some(false))));
            assert_eq!(found(column(41.5), list + 39.0), Some((1, 1, Some(true))));
            assert_eq!(found(column(5.0), list + 52.0 + 12.0 + 13.0), Some((2, 0, None)));
            assert!((at(column(34.5), list + 13.0).unwrap().column - 34.5).abs() < 0.01);
            assert_eq!(found(-3.0, 20.0), None);
            assert_eq!(found(column(5.0), h as f32 + 5.0), None);
        }
    }

    #[test]
    fn a_panel_whose_labels_fit_keeps_its_width() {
        let panel = Panel { columns: 30, rows: vec![row(&[(0, "named by no pool"), (24, "504 MB")])] }.fit(0);
        assert_eq!(panel.columns, 30);
        assert_eq!(columns(&panel.rows[0]), [0, 24]);
    }

    #[test]
    fn a_long_label_widens_the_panel_and_moves_its_value_out() {
        let panel = Panel {
            columns: 30,
            rows: vec![row(&[(0, "não nomeada por nenhum pool"), (24, "504 MB")]), row(&[(0, "RAM"), (24, "6.3 GB")])],
        }
        .fit(0);
        // 27 columns of label, two clear, six of value.
        assert_eq!(panel.columns, 35);
        assert_eq!(columns(&panel.rows[0]), [0, 29]);
        assert_eq!(columns(&panel.rows[1]), [0, 29]);
    }

    #[test]
    fn a_title_past_the_edge_widens_the_panel() {
        let panel = Panel { columns: 40, rows: vec![row(&[(0, "Carregando cache de pipelines"), (27, "46016 / 84251")])] }
            .fit(0);
        assert_eq!(panel.columns, 44);
        assert_eq!(columns(&panel.rows[0]), [0, 31]);
    }

    #[test]
    fn the_menu_draws_larger_in_a_headset_where_it_fits() {
        let lines = |n: usize| Panel { columns: 60, rows: (0..n).map(|_| row(&[(0, "Head Latency")])).collect() }.fit(0);
        // A 16:9 output of 1440 rows: one whole scale on a monitor, two in a headset.
        assert_eq!(scale_from(&lines(12), 2560, 1440, 1080), 1);
        assert_eq!(scale_from(&lines(12), 2560, 1440, 720), 2);
        // A panel too tall for twice the size keeps the size that fits.
        let tall = lines(40);
        assert!(2 * size(&tall, &Look::menu(1)).1 > 1440);
        assert_eq!(scale_from(&tall, 2560, 1440, 720), 1);
    }

    #[test]
    fn the_width_does_not_fall_under_the_least_asked() {
        let panel = Panel { columns: 30, rows: vec![row(&[(0, "RAM"), (24, "6.3 GB")])] }.fit(33);
        assert_eq!(panel.columns, 33);
        assert_eq!(columns(&panel.rows[0]), [0, 27]);
    }

    #[test]
    fn a_head_rows_large_figure_counts_twice() {
        let head = Row {
            band: Band::Head,
            spans: vec![
                Span { column: 0, text: "144".into(), tone: Tone::Heading },
                Span { column: 7, text: "(288)".into(), tone: Tone::Text },
                Span { column: 13, text: "fps".into(), tone: Tone::Dim },
                Span { column: 23, text: "6.9 ms".into(), tone: Tone::Value },
            ],
        };
        let panel = Panel { columns: 29, rows: vec![head] }.fit(0);
        assert_eq!(panel.columns, 29);
    }

    #[test]
    fn the_headsets_progress_is_large_and_just_above_the_centre() {
        let panel = Panel { columns: 40, rows: vec![row(&[(0, "Compiling shaders...")]), row(&[(0, "Pipelines")])] };
        // The interface plane's size, and a scene's without one.
        for output in [(3840, 2160), (2304, 2144)] {
            let s = super::copy::view_scale(super::size(&panel, &Look::corner(1.0)), output);
            let picture = super::raster(&panel, Look::corner(s));
            assert!((picture.width as f32 / output.0 as f32 - 0.45).abs() < 0.001);
            let (x, y) = super::copy::vr_place(Place::Screen, (picture.width, picture.height), output, 0);
            assert!((2 * x + picture.width).abs_diff(output.0) <= 1);
            assert_eq!(y, output.1 / 4);
            assert!(y + picture.height < output.1 / 2);
        }
    }

    #[test]
    fn only_the_startups_progress_is_shown_on_the_headsets_screen() {
        let panel = Panel { columns: 40, rows: vec![row(&[(0, "Compiling shaders...")])] };
        super::show_at_top(panel.clone(), true);
        assert!(super::screen_shown());
        super::show_at_top(panel.clone(), false);
        assert!(!super::screen_shown());
        super::show_at_top(panel, true);
        super::hide_top();
        assert!(!super::screen_shown());
    }
}
