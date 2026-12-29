//! F10 only. The panel grid remains the authority for slider input and text bounds.
use super::{
    Band, CELL_W, Look, Panel, Picture, Row, Span, Tone, pad, painted::canvas::menu_mask, row_height, size, top,
};

/// The title's span that is drawn as the button closing the menu.
pub(super) const CLOSE: &str = "X";

type Color = [u8; 3];
const AQUA: Color = [89, 229, 214];
const WHITE: Color = [245, 249, 255];
const MUTED: Color = [172, 190, 213];
const GREEN: Color = [122, 238, 182];
const GOLD: Color = [255, 203, 128];

struct Surface {
    image: Picture,
    k: u32,
}

impl Surface {
    fn rect(&mut self, x: u32, y: u32, right: u32, bottom: u32, radius: u32, color: Color) {
        let k = self.k;
        let w = self.image.width;
        let r = radius
            .min(right.saturating_sub(x) / 2)
            .min(bottom.saturating_sub(y) / 2)
            * k;
        for j in y * k..(bottom * k).min(self.image.height) {
            let d = r.saturating_sub((j - y * k).min(bottom * k - 1 - j));
            let inset = r - (r * r - d * d).isqrt();
            let a = x * k + inset;
            let b = (right * k - inset).min(w);
            if a < b {
                self.image.pixels[(j * w + a) as usize..(j * w + b) as usize].fill(color);
            }
        }
    }

    fn label(
        &mut self,
        text: &str,
        x: u32,
        middle: u32,
        space: u32,
        em: u32,
        bold: bool,
        color: Color,
    ) -> Option<()> {
        if text.is_empty() || space == 0 {
            return Some(());
        }
        let k = self.k;
        let mask = menu_mask((em * k) as f32, if bold { 600 } else { 400 }, text)?;
        let (w, h, data) = &*mask;
        let width = (*w).min(space * k);
        let y = (middle * k + 1).saturating_sub(h / 2);
        for j in 0..(*h).min(self.image.height.saturating_sub(y)) {
            let base = (y + j) * self.image.width + x * k;
            for i in 0..width {
                let a = u32::from(data[(j * w + i * w / width) as usize]);
                if a == 0 {
                    continue;
                }
                let dest = &mut self.image.pixels[(base + i) as usize];
                for (d, c) in dest.iter_mut().zip(color) {
                    *d = ((u32::from(*d) * (255 - a) + u32::from(c) * a + 127) / 255) as u8;
                }
            }
        }
        Some(())
    }

    fn disc(&mut self, x: u32, y: u32, r: u32, color: Color) {
        self.rect(x - r, y - r, x + r, y + r, r, color);
    }

    /// [`Self::label`] with its middle at `x`.
    fn centred(&mut self, text: &str, x: u32, middle: u32, space: u32, em: u32, bold: bool, color: Color) -> Option<()> {
        let wide = long(self.k, text, em, bold)?.min(space);
        self.label(text, x.saturating_sub(wide / 2), middle, space, em, bold, color)
    }

    /// A cross for closing, `r` from its middle to its ends.
    fn cross(&mut self, x: u32, y: u32, r: u32, color: Color) {
        let (k, w) = (self.k, self.image.width);
        let (x, y, r, thick) = ((x * k) as i32, (y * k) as i32, (r * k) as i32, k as i32);
        for j in -r..=r {
            for i in -r..=r {
                if (i - j).abs() <= thick || (i + j).abs() <= thick {
                    self.image.pixels[((y + j) as u32 * w + (x + i) as u32) as usize] = color;
                }
            }
        }
    }
}

/// How wide `text` is drawn, before scaling.
fn long(k: u32, text: &str, em: u32, bold: bool) -> Option<u32> {
    if text.is_empty() {
        return Some(0);
    }
    menu_mask((em * k) as f32, if bold { 600 } else { 400 }, text).map(|mask| mask.0.div_ceil(k))
}

const DARK: Color = [12, 19, 32];
const TILE: Color = [27, 42, 64];
const CHOSEN: Color = [26, 74, 88];

/// The value being chosen in `< value >`.
fn choosing(text: &str) -> Option<&str> {
    text.strip_prefix("< ")?.strip_suffix(" >")
}

fn tiles(s: &mut Surface, columns: u16, row: &Row, (y, rh, w): (u32, u32, u32), count: u8, on: Option<u8>) -> Option<()> {
    const SIDE: u32 = 14;
    const GAP: u32 = 10;
    let n = u32::from(count.max(1));
    let each = (w - 2 * SIDE - (n - 1) * GAP) / n;
    for tile in 0..n {
        let spans: Vec<&Span> = row.spans.iter().filter(|v| u32::from(v.column) * n / u32::from(columns) == tile).collect();
        let Some((name, rest)) = spans.split_first() else { continue };
        let (x, right) = (SIDE + tile * (each + GAP), SIDE + tile * (each + GAP) + each);
        let (y0, y1) = (y + 4, y + rh - 4);
        let chosen = on.map(u32::from) == Some(tile);
        if chosen {
            s.rect(x - 2, y0 - 2, right + 2, y1 + 2, 11, AQUA);
        }
        s.rect(x, y0, right, y1, 9, if chosen { CHOSEN } else { TILE });
        let value = rest.first().map_or("", |v| v.text.as_str());
        let wide = long(s.k, &name.text, 20, true)?;
        s.label(&name.text, x + 16, y0 + 19, each - 32, 20, true, if name.tone == Tone::Later { GOLD } else { WHITE })?;
        if let Some(value) = choosing(value) {
            for (at, next) in [(x + 12, false), (right - 72, true)] {
                s.rect(at, y0 + 36, at + 60, y1 - 6, 7, AQUA);
                s.centred(if next { ">" } else { "<" }, at + 30, y0 + 48, 60, 20, true, DARK)?;
            }
            s.centred(value, (x + right) / 2, y0 + 48, each - 160, 19, true, AQUA)?;
            continue;
        }
        let space = (each - 32).saturating_sub(wide + 14);
        let at = right - 16 - long(s.k, value, 17, true)?.min(space);
        s.label(value, at, y0 + 19, space, 17, true, AQUA)?;
        for (i, about) in rest.iter().skip(1).take(2).enumerate() {
            s.label(&about.text, x + 16, y0 + 40 + 17 * i as u32, each - 32, 15, false, if chosen { WHITE } else { MUTED })?;
        }
    }
    Some(())
}

/// Both controllers from the front, `lit` parts in gold, and the row's lines between them.
fn pads(s: &mut Surface, row: &Row, (y, w): (u32, u32), lit: u32) -> Option<()> {
    const WIDE: u32 = 150;
    const SIDE: u32 = 26;
    let shade = |part: u32| if lit & part != 0 { (GOLD, DARK) } else { ([74, 93, 120], WHITE) };
    for right in [false, true] {
        let x = |v: u32| if right { w - SIDE - v } else { SIDE + v };
        let part = |left: u32, other: u32| shade(if right { other } else { left });
        let block = |s: &mut Surface, a: u32, b: u32, top: u32, bottom: u32, r: u32, c: Color| {
            s.rect(x(a).min(x(b)), y + top, x(a).max(x(b)), y + bottom, r, c);
        };
        block(s, 40, 86, 74, 126, 16, [40, 56, 80]);
        s.disc(x(64), y + 62, 42, [40, 56, 80]);
        let (fill, ink) = part(pad::LEFT_TRIGGER, pad::RIGHT_TRIGGER);
        block(s, 38, 90, 3, 23, 7, fill);
        s.centred(if right { "RT" } else { "LT" }, x(64), y + 13, 50, 13, true, ink)?;
        let (fill, ink) = part(pad::LEFT_GRIP, pad::RIGHT_GRIP);
        block(s, 90, WIDE, 92, 114, 7, fill);
        s.centred("Grip", x(120), y + 103, 56, 13, true, ink)?;
        let (move_, click) = (part(pad::LEFT_STICK, pad::RIGHT_STICK), part(pad::LEFT_CLICK, pad::RIGHT_CLICK));
        let pressed = click.0 == GOLD;
        s.disc(x(48), y + 58, 17, [24, 36, 54]);
        s.disc(x(48), y + 58, 14, if pressed { GOLD } else { move_.0 });
        if pressed {
            s.disc(x(48), y + 58, 5, DARK);
        }
        for (name, at, part) in if right { [("B", (84, 46), pad::B), ("A", (77, 72), pad::A)] } else { [("Y", (84, 46), pad::Y), ("X", (77, 72), pad::X)] } {
            let (fill, ink) = shade(part);
            s.disc(x(at.0), y + at.1, 11, fill);
            s.centred(name, x(at.0), y + at.1, 20, 13, true, ink)?;
        }
        if right {
            block(s, 50, 72, 84, 94, 5, shade(pad::THUMBREST).0);
        } else {
            s.disc(x(58), y + 88, 5, shade(pad::MENU).0);
        }
    }
    let (left, space) = (SIDE + WIDE + 16, w - 2 * (SIDE + WIDE + 16));
    let tall = 26 + 21 * (row.spans.len() as u32).saturating_sub(1);
    let mut at = y + 65 - (tall / 2).min(60) + 13;
    for (i, line) in row.spans.iter().enumerate() {
        let (em, ink) = if i == 0 { (20, WHITE) } else { (16, if line.tone == Tone::Now { GREEN } else if line.tone == Tone::Later { GOLD } else { [221, 231, 245] }) };
        s.centred(&line.text, left + space / 2, at, space, em, i == 0, ink)?;
        at += if i == 0 { 25 } else { 21 };
    }
    Some(())
}

pub(super) fn draw(panel: &Panel, look: &Look) -> Option<Picture> {
    let (w, h) = size(panel, look);
    let k = look.scale as u32;
    let width = w * k;
    let height = h * k;
    let mut s = Surface {
        image: Picture {
            width,
            height,
            pixels: vec![[12, 19, 32]; (width * height) as usize],
            rgba: None,
        },
        k,
    };
    let mut y = top(panel, look);
    let edge = |c: u16| look.margin + u32::from(c) * CELL_W;
    let mut section = 0;
    for (index, row) in panel.rows.iter().enumerate() {
        let rh = row_height(&row.band, look);
        let mid = y + rh / 2;
        let selected = matches!(
            row.band,
            Band::Selected | Band::Slider { selected: true, .. }
        );
        let title = row.band == Band::Title;
        match row.band {
            Band::Title => {
                s.rect(0, 0, w, y + rh, 0, [24, 39, 61]);
                s.rect(0, 0, 5, y + rh, 0, AQUA);
            }
            Band::Rule => {
                s.rect(20, mid, w - 20, mid + 1, 0, [49, 67, 90]);
                section += 1;
            }
            Band::Plain | Band::Selected | Band::Slider { .. } => {
                if selected {
                    s.rect(12, y, w - 12, y + rh, 5, [26, 74, 88]);
                    s.rect(15, y + 3, 19, y + rh - 3, 2, AQUA);
                } else if section == 1 && index % 2 == 0 && !row.spans.is_empty() {
                    s.rect(12, y, w - 12, y + rh, 4, [18, 29, 46]);
                }
            }
            Band::Tabs => s.rect(0, y, w, y + rh, 0, [18, 29, 46]),
            Band::Section => s.rect(20, y + rh - 3, w - 20, y + rh - 2, 0, [64, 100, 118]),
            Band::Tiles { count, on } => {
                tiles(&mut s, panel.columns, row, (y, rh, w), count, on)?;
                y += rh;
                continue;
            }
            Band::Pads { lit } => {
                pads(&mut s, row, (y, w), lit)?;
                y += rh;
                continue;
            }
            _ => return None,
        }
        if let Band::Slider {
            start, end, mark, ..
        } = row.band
        {
            let (a, b) = (edge(start), edge(end));
            let x = a + (b.saturating_sub(a) * u32::from(mark)) / 65535;
            s.rect(a, mid - 2, b, mid + 2, 2, [70, 94, 119]);
            s.rect(a, mid - 2, x, mid + 2, 2, AQUA);
            s.rect(x - 6, mid - 6, x + 6, mid + 6, 6, WHITE);
        }
        for (i, span) in row.spans.iter().enumerate() {
            let mut x = edge(span.column);
            let mut end = row
                .spans
                .iter()
                .map(|v| edge(v.column))
                .filter(|&v| v > x)
                .min()
                .unwrap_or(w - look.margin);
            if let Band::Slider { start, .. } = row.band
                && x < edge(start)
            {
                end = end.min(edge(start));
            }
            let mut text = span.text.as_str();
            let mut ink = match span.tone {
                Tone::Heading => WHITE,
                Tone::Value => AQUA,
                Tone::Dim => MUTED,
                Tone::Now => GREEN,
                Tone::Fixed | Tone::Later => GOLD,
                Tone::Text => [221, 231, 245],
                Tone::Rgb(c) => c,
            };
            let mut em = if section >= 2 || index == 1 { 16 } else { 17 };
            if title && text == CLOSE {
                // The way out, where every window has it.
                let (left, middle) = (w - 48, y + rh / 2);
                let on = span.tone == Tone::Value;
                s.rect(left, y + 4, w - 14, y + rh - 3, 6, if on { AQUA } else { [52, 72, 100] });
                s.cross(left + 17, middle, 6, if on { DARK } else { WHITE });
                continue;
            }
            if title && i == 0 {
                if text == "Settings" {
                    text = "LARP VR   /   Settings";
                }
                em = 18;
            } else if row.band == Band::Section {
                (ink, em) = (AQUA, 18);
            } else if section == 1 && !selected && span.tone == Tone::Value && matches!(text, "On" | "Off" | "on" | "off") {
                let on = text.eq_ignore_ascii_case("on");
                s.rect(x, mid - 8, x + 32, mid + 8, 8, if on { [38, 140, 128] } else { [58, 74, 98] });
                s.disc(if on { x + 24 } else { x + 8 }, mid, 6, WHITE);
                x += 40;
            } else if row.band == Band::Tabs {
                text = text.trim_matches([' ', '[', ']']);
                if span.tone == Tone::Value {
                    s.rect(x - 4, y + rh - 3, end.saturating_sub(8), y + rh, 1, AQUA);
                }
            } else if section == 1 && matches!(text, "now" | "restart" | "later") {
                let live = text == "now";
                ink = if live { GREEN } else { GOLD };
                s.rect(
                    x - 5,
                    mid - 10,
                    (x + if live { 44 } else { 64 }).min(end),
                    mid + 10,
                    8,
                    if live { [20, 59, 55] } else { [60, 46, 34] },
                );
                em = 14;
                x += 4;
            }
            s.label(
                text,
                x,
                mid,
                end.saturating_sub(x + 5),
                em,
                title || selected || row.band == Band::Section || span.tone == Tone::Value,
                ink,
            )?;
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
            assert_eq!(pixel(17, 1 + 34 + 26 + 12 + 26 + 13), AQUA);
            assert_eq!(pixel(20 + 35 * 12, 1 + 34 + 26 + 12 + 4 * 26 + 13), AQUA);
            assert_eq!(
                pixel(20 + 55 * 12, 1 + 34 + 26 + 12 + 4 * 26 + 13),
                [70, 94, 119]
            );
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
