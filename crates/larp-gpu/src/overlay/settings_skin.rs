//! F10 only. The panel grid remains the authority for slider input and text bounds. It looks like
//! the title's own pages: an evening's purple and pink, slanted capitals, a white bar on what is
//! chosen.
use super::{pad, Band, CELL_W, GUN_ROWS, Look, Panel, Picture, Row, Span, Tone, painted::canvas::Face, row_height, size, top};

mod art;
mod paint;

use art::{INK, PINK, WHITE, centred};
use paint::{Color, Font, Surface, line, long, mix, rounded, slanted};

/// The title's span that is drawn as the button closing the menu.
pub(super) const CLOSE: &str = "X";

const TEXT: Color = [247, 241, 252];
const MUTED: Color = [214, 196, 230];
const VALUE: Color = [255, 186, 220];
const GREEN: Color = [160, 242, 214];
const GOLD: Color = [255, 210, 130];
/// A value on the white bar.
const DEEP: Color = [150, 18, 92];
/// Slanted sides, and slanted letters by their height.
const LEAN: f32 = 7.0;
const SLOPE: f32 = 0.17;

const fn plain(em: f32) -> Font {
    (Face::Menu, em, 400)
}
const fn strong(em: f32) -> Font {
    (Face::Menu, em, 600)
}
const fn heading(em: f32) -> Font {
    (Face::Names, em, 600)
}

/// `label` in the title's slanted capitals.
fn capitals(s: &mut Surface, text: &str, at: (f32, f32), space: f32, em: f32, ink: Color) -> Option<()> {
    s.letters(&text.to_uppercase(), at, space, heading(em), SLOPE, |_| ink)
}

fn label(s: &mut Surface, text: &str, at: (f32, f32), space: f32, font: Font, ink: Color) -> Option<()> {
    s.letters(text, at, space, font, 0.0, |_| ink)
}

/// The bar on what is chosen: white, going over into pink on the right.
fn chosen_bar(s: &mut Surface, (x0, y0, x1, y1): (f32, f32, f32, f32), lean: f32) {
    let shape = slanted(x0, y0, x1, y1, lean);
    s.paint(&shape, |p| (mix(WHITE, [255, 158, 204], ((p.0 - x0) / (x1 - x0) - 0.35) / 0.65), 1.0));
}

/// A line across that ends in nothing on both sides.
fn rule(s: &mut Surface, x0: f32, x1: f32, y: f32, solid: f32) {
    s.paint(&line(&[(x0, y), (x1, y)], 1.0, 1.0), |p| {
        let t = (p.0 - x0) / (x1 - x0);
        (WHITE, solid * (t * 12.0).min((1.0 - t) * 3.0).clamp(0.0, 1.0))
    });
}

/// The value being chosen in `< value >`.
fn choosing(text: &str) -> Option<&str> {
    text.strip_prefix("< ")?.strip_suffix(" >")
}

fn tiles(s: &mut Surface, columns: u16, row: &Row, (y, rh, w): (u32, u32, u32), band: &Band) -> Option<()> {
    const SIDE: f32 = 14.0;
    const GAP: f32 = 8.0;
    let Band::Tiles { count, on, icons } = band else { return Some(()) };
    let n = u32::from((*count).max(1));
    let each = (w as f32 - 2.0 * SIDE - (n - 1) as f32 * GAP) / n as f32;
    for tile in 0..n {
        let spans: Vec<&Span> = row.spans.iter().filter(|v| u32::from(v.column) * n / u32::from(columns) == tile).collect();
        let Some((name, rest)) = spans.split_first() else { continue };
        let x = SIDE + tile as f32 * (each + GAP);
        let right = x + each;
        let (y0, y1) = (y as f32 + 4.0, (y + rh) as f32 - 4.0);
        let chosen = on.map(u32::from) == Some(tile);
        let shape = slanted(x, y0, right, y1, LEAN);
        if chosen {
            chosen_bar(s, (x, y0, right, y1), LEAN);
            s.fill(&slanted(x - 1.0, y0, x + 4.0 + LEAN, y1, LEAN), PINK);
        } else {
            s.tint(&shape, [34, 18, 48], 0.46);
            s.edge(&shape, 1.0, WHITE, 0.16);
        }
        let (ink, back) = if chosen { (INK, [255, 246, 251]) } else { (TEXT, [58, 36, 76]) };
        let mut from = x + 20.0;
        if let Some(icon) = icons.get(tile as usize) {
            art::icon(s, *icon, (x + 34.0, (y0 + y1) / 2.0), ink, back);
            from = x + 64.0;
        }
        let space = right - LEAN - 12.0 - from;
        let value = rest.first().map_or("", |v| v.text.as_str());
        let wide = long(s.k, &name.text.to_uppercase(), heading(25.0))?;
        let title = if chosen { INK } else if name.tone == Tone::Later { GOLD } else { WHITE };
        capitals(s, &name.text, (from, y0 + 17.0), space, 25.0, title)?;
        if let Some(value) = choosing(value) {
            for (at, next) in [(x + 62.0, false), (right - 72.0, true)] {
                s.fill(&slanted(at, y0 + 35.0, at + 58.0, y1 - 5.0, LEAN * 0.5), PINK);
                arrow(s, (at + 29.0, (y0 + 35.0 + y1 - 5.0) / 2.0), next);
            }
            let (a, b) = (x + 128.0, right - 80.0);
            centred(s, value, ((a + b) / 2.0, y0 + 49.0), b - a, strong(19.0), if chosen { DEEP } else { VALUE })?;
            continue;
        }
        let room = (space - wide - 14.0).max(0.0);
        let at = right - LEAN - 12.0 - long(s.k, value, strong(17.0))?.min(room);
        label(s, value, (at, y0 + 18.0), room, strong(17.0), if chosen { DEEP } else { VALUE })?;
        for (i, about) in rest.iter().skip(1).take(2).enumerate() {
            label(s, &about.text, (from, y0 + 39.0 + 17.0 * i as f32), space, plain(15.0), if chosen { [62, 40, 78] } else { MUTED })?;
        }
    }
    Some(())
}

fn arrow(s: &mut Surface, (x, y): (f32, f32), next: bool) {
    let d = if next { 4.0 } else { -4.0 };
    s.fill(&line(&[(x - d, y - 7.0), (x + d, y), (x - d, y + 7.0)], 3.2, 3.2), WHITE);
}

/// Both controllers from the front with the `lit` parts, and the row's lines between them.
fn pads(s: &mut Surface, row: &Row, (y, w): (u32, u32), lit: u32) -> Option<()> {
    const SIDE: f32 = 22.0;
    const WIDE: f32 = 158.0;
    let (y, w) = (y as f32, w as f32);
    // The player's body takes the place of the controller that has nothing to show.
    let body = lit & pad::BODY != 0;
    if body && lit & pad::LEFT == 0 {
        art::body(s, (SIDE + WIDE / 2.0, y), lit)?;
    } else {
        art::controller(s, (SIDE, y), 1.0, lit)?;
    }
    if body && lit & pad::LEFT != 0 {
        art::body(s, (w - SIDE - WIDE / 2.0, y), lit)?;
    } else {
        art::controller(s, (w - SIDE, y), -1.0, lit)?;
    }
    let space = w - 2.0 * (SIDE + WIDE + 12.0);
    let tall = 30.0 + 21.0 * (row.spans.len() as f32 - 1.0).max(0.0);
    let mut at = y + 65.0 - (tall / 2.0).min(60.0) + 14.0;
    for (i, text) in row.spans.iter().enumerate() {
        if i == 0 {
            let name = text.text.to_uppercase();
            let wide = long(s.k, &name, heading(30.0))?.min(space);
            s.letters(&name, ((w - wide) / 2.0, at), space, heading(30.0), SLOPE, |_| WHITE)?;
            at += 28.0;
            continue;
        }
        let ink = match text.tone {
            Tone::Now => GREEN,
            Tone::Later => GOLD,
            _ => TEXT,
        };
        centred(s, &text.text, (w / 2.0, at), space, plain(17.0), ink)?;
        at += 21.0;
    }
    Some(())
}

/// The band with the mod's sign and the button that closes the menu.
fn sign(s: &mut Surface, panel: &Panel, row: &Row, (y, rh, w): (u32, u32, u32), edge: impl Fn(u16) -> f32) -> Option<()> {
    let middle = y as f32 + rh as f32 / 2.0 - 1.0;
    art::headset(s, (54.0, middle), 50.0);
    let mut free = 100.0;
    for (i, span) in row.spans.iter().enumerate() {
        if span.text == CLOSE {
            // The way out, where every window has it.
            let on = span.tone == Tone::Value;
            let (x0, x1, y0, y1) = (w as f32 - 62.0, w as f32 - 14.0, middle - 17.0, middle + 17.0);
            let shape = slanted(x0, y0, x1, y1, LEAN);
            s.tint(&shape, if on { WHITE } else { [40, 16, 54] }, if on { 1.0 } else { 0.72 });
            s.edge(&shape, 1.4, WHITE, 0.8);
            let (x, r) = ((x0 + x1) / 2.0, 7.0);
            for way in [-1.0, 1.0] {
                s.fill(&line(&[(x - r, middle - r * way), (x + r, middle + r * way)], 3.0, 3.0), if on { PINK } else { WHITE });
            }
            continue;
        }
        if i == 0 {
            let mut text = span.text.as_str();
            let mut size = 32.0;
            if panel.rows.get(1).is_some_and(|r| r.band == Band::Tabs) || text == "Settings" {
                free = art::name(s, free, middle)? + 14.0;
                (text, size) = ("Settings", 24.0);
            }
            capitals(s, text, (free, middle + if size < 30.0 { 5.0 } else { 0.0 }), 400.0, size, WHITE)?;
            free += long(s.k, &text.to_uppercase(), heading(size))? + 18.0;
            continue;
        }
        let x = edge(span.column).max(free);
        let ink = match span.tone {
            Tone::Value => [255, 226, 160],
            _ => WHITE,
        };
        label(s, &span.text, (x, middle), w as f32 - 70.0 - x, strong(16.0), ink)?;
        free = x + long(s.k, &span.text, strong(16.0))? + 14.0;
    }
    Some(())
}

/// The button under the title's own menu, `lit` while it is pointed at.
pub(super) fn button((width, height): (u32, u32), text: &str, lit: bool) -> Option<Picture> {
    const K: u32 = 2;
    let image = Picture { width, height, pixels: vec![[58, 36, 76]; (width * height) as usize], rgba: None };
    let mut s = Surface { image, k: K };
    let (w, h) = ((width / K) as f32, (height / K) as f32);
    let whole = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
    if lit {
        s.paint(&whole, |p| (mix(WHITE, [255, 158, 204], (p.0 / w - 0.35) / 0.65), 1.0));
        s.fill(&[(0.0, 0.0), (6.0, 0.0), (6.0, h), (0.0, h)], PINK);
    } else {
        s.paint(&whole, |p| (mix([92, 44, 118], [34, 18, 48], p.1 / h), 1.0));
        s.edge(&[(1.0, 1.0), (w - 1.0, 1.0), (w - 1.0, h - 1.0), (1.0, h - 1.0)], 2.0, PINK, 0.8);
    }
    art::headset(&mut s, (52.0, h * 0.5 - 2.0), 46.0);
    capitals(&mut s, text, (98.0, h * 0.5), w - 108.0, 40.0, if lit { INK } else { WHITE })?;
    Some(s.image)
}

pub(super) fn draw(panel: &Panel, look: &Look) -> Option<Picture> {
    let (w, h) = size(panel, look);
    let k = look.scale as u32;
    let first = top(panel, look);
    let band = first + panel.rows.first().map_or(0, |r| row_height(&r.band, look));
    let mut s = Surface { image: art::background(w, h, k, band as f32), k };
    let mut y = first;
    let edge = |c: u16| (look.margin + u32::from(c) * CELL_W) as f32;
    let wide = w as f32;
    let mut section = 0;
    for (index, row) in panel.rows.iter().enumerate() {
        let rh = row_height(&row.band, look);
        let (y0, y1) = (y as f32, (y + rh) as f32);
        let mid = (y0 + y1) / 2.0;
        let selected = matches!(row.band, Band::Selected | Band::Slider { selected: true, .. });
        match &row.band {
            Band::Title => {
                sign(&mut s, panel, row, (y, rh, w), edge)?;
                y += rh;
                continue;
            }
            Band::Rule => {
                rule(&mut s, 16.0, wide - 16.0, mid, 0.45);
                section += 1;
            }
            Band::Plain | Band::Selected | Band::Slider { .. } => {
                if selected {
                    chosen_bar(&mut s, (12.0, y0, wide - 12.0, y1), 3.0);
                    s.fill(&slanted(11.0, y0, 18.0, y1, 3.0), PINK);
                } else if section == 1 && !row.spans.is_empty() && panel.rows.len() > 6 {
                    rule(&mut s, 16.0, wide - 16.0, y1 - 0.5, 0.16);
                }
            }
            Band::Tabs => s.tint(&[(0.0, y0), (wide, y0), (wide, y1), (0.0, y1)], [30, 14, 44], 0.42),
            Band::Section => {
                let shape = line(&[(20.0, y1 - 2.0), (wide - 20.0, y1 - 2.0)], 2.0, 2.0);
                s.paint(&shape, |p| (PINK, 1.0 - (p.0 / wide).powf(0.7)));
            }
            Band::Tiles { .. } => {
                tiles(&mut s, panel.columns, row, (y, rh, w), &row.band)?;
                y += rh;
                continue;
            }
            Band::Pads { lit } => {
                pads(&mut s, row, (y, w), *lit)?;
                y += rh;
                continue;
            }
            Band::Gun { gun, touch } => {
                art::gun(&mut s, (wide / 2.0, y0, (GUN_ROWS * look.row) as f32), *gun, *touch);
                y += rh;
                continue;
            }
            _ => return None,
        }
        if let Band::Slider { start, end, mark, .. } = row.band {
            let (a, b) = (edge(start), edge(end));
            let x = a + (b - a) * f32::from(mark) / 65535.0;
            s.tint(&rounded(a, mid - 2.0, b, mid + 2.0, 2.0), if selected { INK } else { WHITE }, 0.30);
            s.fill(&rounded(a, mid - 2.0, x.max(a + 1.0), mid + 2.0, 2.0), PINK);
            s.fill(&paint::circle((x, mid), 7.5), if selected { INK } else { WHITE });
            s.fill(&paint::circle((x, mid), 4.5), PINK);
        }
        for span in &row.spans {
            let mut x = edge(span.column);
            let mut end = row.spans.iter().map(|v| edge(v.column)).filter(|&v| v > x).fold(f32::MAX, f32::min).min(wide - look.margin as f32);
            if let Band::Slider { start, .. } = row.band
                && x < edge(start)
            {
                end = end.min(edge(start));
            }
            let mut text = span.text.as_str();
            let mut ink = match span.tone {
                Tone::Heading => WHITE,
                Tone::Value => VALUE,
                Tone::Dim => MUTED,
                Tone::Now => GREEN,
                Tone::Fixed | Tone::Later => GOLD,
                Tone::Text => TEXT,
                Tone::Rgb(c) => c,
            };
            if selected {
                ink = if span.tone == Tone::Value { DEEP } else { INK };
            }
            if row.band == Band::Section {
                capitals(&mut s, text, (x, mid - 1.0), end - x, 22.0, WHITE)?;
                continue;
            }
            if row.band == Band::Tabs {
                let on = span.tone == Tone::Value;
                text = text.trim_matches([' ', '[', ']']);
                let shape = slanted(x - 8.0, y0 + 3.0, end - 6.0, y1 - 3.0, LEAN);
                s.tint(&shape, WHITE, if on { 1.0 } else { 0.10 });
                if !on {
                    s.edge(&shape, 1.0, WHITE, 0.22);
                }
                let (room, name) = (end - x - 10.0, text.to_uppercase());
                let long = long(s.k, &name, heading(19.0))?.min(room);
                s.letters(&name, ((x + end) / 2.0 - 7.0 - long / 2.0, mid), room, heading(19.0), SLOPE, |_| if on { INK } else { WHITE })?;
                continue;
            }
            let mut em = if section >= 2 || index == 1 { 16.0 } else { 17.0 };
            if section == 1 && matches!(text, "On" | "Off" | "on" | "off") && matches!(span.tone, Tone::Value) {
                let on = text.eq_ignore_ascii_case("on");
                let track = if on { PINK } else if selected { [150, 124, 168] } else { [104, 80, 124] };
                s.fill(&rounded(x, mid - 8.0, x + 32.0, mid + 8.0, 8.0), track);
                s.fill(&paint::circle((if on { x + 24.0 } else { x + 8.0 }, mid), 6.0), WHITE);
                x += 40.0;
            } else if section == 1 && matches!(text, "now" | "restart" | "later") {
                let live = text == "now";
                let long = if live { 44.0 } else { 64.0 };
                let shape = slanted(x - 6.0, mid - 9.0, (x + long).min(end), mid + 9.0, 4.0);
                if selected {
                    s.tint(&shape, INK, 0.86);
                } else {
                    s.tint(&shape, [30, 14, 44], 0.55);
                }
                ink = if live { GREEN } else { GOLD };
                (em, x) = (14.0, x + 4.0);
            }
            let font = if selected || span.tone == Tone::Value { strong(em) } else { plain(em) };
            label(&mut s, text, (x, mid), end - x - 5.0, font, ink)?;
        }
        y += rh;
    }
    Some(s.image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::{Row, Span};

    #[test]
    fn f10_tabs_slider_and_long_values_fit_existing_grid() {
        let span = |column, text: &str, tone| Span {
            column,
            text: text.into(),
            tone,
        };
        let mut rows = vec![
            Row {
                band: Band::Title,
                spans: vec![
                    span(1, "Settings", Tone::Heading),
                    span(19, " Picture ", Tone::Dim),
                    span(29, " HDR & FX ", Tone::Dim),
                    span(40, " Untested ", Tone::Dim),
                    span(51, " Controls ", Tone::Dim),
                    span(62, "[VR]", Tone::Value),
                    span(67, " VR Adv ", Tone::Dim),
                ],
            },
            Row {
                band: Band::Plain,
                spans: vec![
                    span(
                        1,
                        "Live PCVR settings (auto-saved to vr_settings.ini).",
                        Tone::Dim,
                    ),
                    span(66, "2/28", Tone::Dim),
                ],
            },
            Row {
                band: Band::Rule,
                spans: vec![],
            },
        ];
        for (i, (label, value, status)) in [
            ("Resolution", "3264 x 3024", "restart"),
            (
                "Stereo Projection Mode",
                "< AER + Reconstruction + FrameGen >",
                "now",
            ),
            ("Reconstruction Framework", "AFW", "now"),
            ("Frame Generation", "DLSS FrameGen", "now"),
            ("First-person FOV", "90°", "now"),
            ("Performance Overlay", "Small", "now"),
        ]
        .iter()
        .enumerate()
        {
            let band = match i {
                1 => Band::Selected,
                4 => Band::Slider {
                    start: 34,
                    end: 57,
                    mark: 32768,
                    selected: false,
                },
                _ => Band::Plain,
            };
            rows.push(Row {
                band,
                spans: vec![
                    span(2, label, Tone::Text),
                    span(if i == 1 || i == 4 { 22 } else { 34 }, value, Tone::Value),
                    span(60, status, Tone::Now),
                ],
            });
        }
        rows.push(Row {
            band: Band::Rule,
            spans: vec![],
        });
        rows.push(Row {
            band: Band::Plain,
            spans: vec![span(
                1,
                "Up/Down move  Left/Right tab  A/Enter edit  B/Esc close  F10 hide",
                Tone::Dim,
            )],
        });
        let panel = Panel { columns: 76, rows };
        for scale in 1..=3 {
            let look = Look::menu(scale);
            let (w, h) = size(&panel, &look);
            let p = draw(&panel, &look).unwrap();
            assert_eq!((p.width, p.height), (w * scale, h * scale));
            let pixel = |x: u32, y: u32| p.pixels[((y * p.width + x) * scale) as usize];
            let first = 1 + super::super::SIGN_H + 26 + 12;
            // The mark at the row chosen, and the track up to the slider's knob and past it.
            assert_eq!(pixel(15, first + 26 + 13), PINK);
            assert_eq!(pixel(20 + 35 * 12, first + 4 * 26 + 13), PINK);
            assert_ne!(pixel(20 + 55 * 12, first + 4 * 26 + 13), PINK);
            if scale == 1
                && let Ok(path) = std::env::var("LARP_TEST_SKIN_PREVIEW")
            {
                let mut ppm = format!("P6\n{} {}\n255\n", p.width, p.height).into_bytes();
                ppm.extend_from_slice(p.pixels.as_flattened());
                std::fs::write(path, ppm).unwrap();
            }
        }
    }
}
