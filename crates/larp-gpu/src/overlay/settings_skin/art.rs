//! What the menu is dressed in: an evening sky with palms, the mod's own sign, the small pictures
//! on its buttons and the controllers. All of it is drawn here; nothing is taken from the title.
use super::super::{Gun, Icon, Picture, Touch, painted::canvas::Face, pad};
use super::paint::{Color, Font, P, Surface, along, arc, circle, ellipse, line, long, mix, rounded, slanted};

pub(super) const INK: Color = [36, 16, 50];
pub(super) const PINK: Color = [255, 92, 156];
pub(super) const WHITE: Color = [255, 255, 255];
/// The palms' and everything that is to lie back.
const SHADE: Color = [52, 30, 70];
const SUNSET: [(f32, Color); 4] = [(0.0, [255, 214, 116]), (0.42, [255, 128, 110]), (0.72, [246, 74, 150]), (1.0, [150, 60, 190])];

pub(super) const SIGN: Font = (Face::Names, 44.0, 600);

/// The panel before anything is on it. `sign`: the height of the band with the mod's sign.
pub(super) fn background(w: u32, h: u32, k: u32, sign: f32) -> Picture {
    thread_local! {
        static KEPT: std::cell::RefCell<Option<((u32, u32, u32), Vec<Color>)>> = const { std::cell::RefCell::new(None) };
    }
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.as_ref().is_none_or(|kept| kept.0 != (w, h, k)) {
            *kept = Some(((w, h, k), sky(w, h, k, sign).pixels));
        }
        let pixels = kept.as_ref().map(|kept| kept.1.clone()).unwrap_or_default();
        Picture { width: w * k, height: h * k, pixels, rgba: None }
    })
}

fn sky(w: u32, h: u32, k: u32, sign: f32) -> Picture {
    let (width, height) = (w * k, h * k);
    let mut pixels = Vec::with_capacity((width * height) as usize);
    let mut noise = 0x2545_f491u32;
    for j in 0..height {
        for i in 0..width {
            let (x, y) = (i as f32 / width as f32, j as f32 / height as f32);
            // Light from the upper right.
            let t = (0.62 * x + 0.38 * (1.0 - y)).clamp(0.0, 1.0);
            let color = [(0.0, [50.0, 32.0, 66.0]), (0.55, [78.0, 46.0, 94.0]), (1.0, [140.0, 66.0, 126.0])];
            let next = if t > 0.55 { 2 } else { 1 };
            let (a, b): ((f32, [f32; 3]), (f32, [f32; 3])) = (color[next - 1], color[next]);
            let part = (t - a.0) / (b.0 - a.0);
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            // Against steps in the slow change of colour.
            let grain = (noise & 0xff) as f32 / 255.0;
            pixels.push(std::array::from_fn(|c| (a.1[c] + (b.1[c] - a.1[c]) * part + grain) as u8));
        }
    }
    let mut s = Surface { image: Picture { width, height, pixels, rgba: None }, k };
    let (w, h) = (w as f32, h as f32);
    if h > 400.0 {
        palm(&mut s, (w - 96.0, h + 34.0), 214.0, -34.0, 128.0, 0.5);
        palm(&mut s, (w - 236.0, h + 30.0), 112.0, 22.0, 92.0, 0.38);
    }
    // The band of the sign: the sun going down on the right.
    let band = [(0.0, 0.0), (w, 0.0), (w, sign), (0.0, sign)];
    s.paint(&band, |(x, y)| {
        let t = x / w;
        let color = along(&[(0.0, [60, 26, 84]), (0.45, [122, 40, 118]), (0.78, [206, 62, 128]), (1.0, [255, 132, 104])], t);
        (mix(color, [255, 176, 120], 0.22 * t * y / sign), 1.0)
    });
    // The sea's haze under it.
    for (i, wide) in [(0.0, 1.6), (6.0, 1.2), (11.0, 0.8)] {
        let y = sign - 5.0 - i;
        s.paint(&line(&[(w * 0.42, y), (w, y)], wide, wide), |(x, _)| ([255, 214, 170], 0.30 * ((x / w - 0.42) / 0.58)));
    }
    s.paint(&line(&[(0.0, sign), (w, sign)], 2.0, 2.0), |(x, _)| (along(&[(0.0, [150, 60, 190]), (0.5, PINK), (1.0, [255, 200, 120])], x / w), 1.0));
    s.image
}

/// A palm that stands at `foot`, its top `tall` above it and `over` to the side.
fn palm(s: &mut Surface, foot: P, tall: f32, over: f32, crown: f32, solid: f32) {
    // Drawn on its own and laid on once, or it would show where its leaves cross.
    let (width, height) = (s.image.width, s.image.height);
    let blank = Picture { width, height, pixels: vec![[0; 3]; (width * height) as usize], rgba: None };
    let mut own = Surface { image: blank, k: s.k };
    let ink = [255; 3];
    let top = (foot.0 + over, foot.1 - tall);
    let trunk: Vec<P> = (0..=12).map(|i| i as f32 / 12.0).map(|t| (foot.0 + over * t * t, foot.1 - tall * t)).collect();
    own.fill(&line(&trunk, crown * 0.085, crown * 0.05), ink);
    for (i, turn) in [-0.03f32, 0.06, 0.13, 0.19, 0.31, 0.37, 0.44, 0.53, 0.60, -0.10].into_iter().enumerate() {
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        let reach = crown * (0.82 + 0.18 * ((i * 7 % 5) as f32 / 4.0));
        let at = |t: f32| (top.0 + cos * reach * t, top.1 - sin * reach * t * 0.72 + reach * 0.62 * t * t);
        let rib: Vec<P> = (0..=14).map(|i| at(i as f32 / 14.0)).collect();
        own.fill(&line(&rib, crown * 0.035, 0.5), ink);
        for leaf in 1..=26 {
            let t = leaf as f32 / 27.0;
            let (p, q) = (at(t), at(t + 0.02));
            let along = ((q.0 - p.0), (q.1 - p.1));
            let n = along.0.hypot(along.1).max(1e-6);
            let (ax, ay) = (along.0 / n, along.1 / n);
            let long = crown * 0.36 * (t * std::f32::consts::PI).sin() * (1.15 - 0.45 * t);
            for side in [-1.0f32, 1.0] {
                // Out to the side, on along the rib, and hanging.
                let tip = (p.0 + long * (ax * 0.72 - ay * side * 0.62), p.1 + long * (ay * 0.72 + ax * side * 0.62) + long * 0.32);
                let wide = crown * 0.020;
                own.fill(&[(p.0 - ax * wide, p.1 - ay * wide), (p.0 + ax * wide, p.1 + ay * wide), tip], ink);
            }
        }
    }
    for (to, from) in s.image.pixels.iter_mut().zip(&own.image.pixels) {
        if from[0] > 0 {
            *to = mix(*to, SHADE, f32::from(from[0]) / 255.0 * solid);
        }
    }
}

/// The mod's sign: a headset with an evening on its glass.
pub(super) fn headset(s: &mut Surface, (x, y): P, size: f32) {
    let at = |u: f32, v: f32| (x + u * size, y + v * size);
    let box_ = |a: f32, b: f32, c: f32, d: f32, r: f32| {
        let (p, q) = (at(a, b), at(c, d));
        rounded(p.0, p.1, q.0, q.1, r * size)
    };
    // The strap behind, the shell, its glass.
    let strap: Vec<P> = (0..=24).map(|i| (0.5 + i as f32 / 48.0) * std::f32::consts::TAU).map(|v| at(v.cos() * 0.57, 0.0 + v.sin() * 0.39)).collect();
    s.fill(&line(&strap, 0.135 * size, 0.135 * size), INK);
    s.fill(&line(&strap, 0.062 * size, 0.062 * size), [226, 214, 240]);
    s.fill(&box_(-0.66, -0.235, 0.66, 0.385, 0.24), INK);
    let shell = box_(-0.62, -0.20, 0.62, 0.35, 0.21);
    s.paint(&shell, |p| (mix(WHITE, [206, 188, 230], (p.1 - y) / size * 1.6 + 0.3), 1.0));
    s.fill(&box_(-0.55, -0.14, 0.55, 0.29, 0.16), INK);
    let glass = box_(-0.52, -0.115, 0.52, 0.265, 0.14);
    let (top, bottom) = (y - 0.115 * size, y + 0.265 * size);
    s.paint(&glass, |p| (along(&[(0.0, [92, 40, 140]), (0.55, [236, 70, 146]), (1.0, [255, 150, 104])], (p.1 - top) / (bottom - top)), 1.0));
    // The sun, cut by the haze, and the sea.
    let sun = at(0.14, 0.09);
    s.paint(&circle(sun, 0.150 * size), |p| {
        let v = (p.1 - sun.1) / size;
        let cut = v > 0.02 && ((v - 0.02) * 26.0).fract() > 0.62;
        (along(&[(0.0, [255, 236, 150]), (1.0, [255, 170, 96])], v / 0.30 + 0.5), if cut || v > 0.115 { 0.0 } else { 1.0 })
    });
    let (l, r) = (at(-0.47, 0.215), at(0.47, 0.215));
    s.tint(&line(&[l, r], 0.022 * size, 0.022 * size), [255, 224, 180], 0.8);
    // A palm on the glass.
    let trunk = [at(-0.30, 0.262), at(-0.285, 0.12), at(-0.24, 0.015)];
    s.fill(&line(&trunk, 0.045 * size, 0.028 * size), INK);
    let crown = trunk[2];
    for (dx, dy) in [(-0.20, 0.06), (-0.17, -0.055), (-0.05, -0.105), (0.09, -0.095), (0.19, -0.02), (0.17, 0.09)] {
        let (tip, bend) = ((crown.0 + dx * size, crown.1 + dy * size), (crown.0 + dx * 0.55 * size, crown.1 + (dy * 0.5 - 0.055) * size));
        s.fill(&line(&[crown, bend, tip], 0.050 * size, 0.006 * size), INK);
    }
    // Light on the glass.
    let shine = [at(0.30, -0.115), at(0.42, -0.115), at(0.30, 0.10), at(0.18, 0.10)];
    s.tint(&shine, WHITE, 0.20);
}

/// The mod's name. Returns where it ends.
pub(super) fn name(s: &mut Surface, x: f32, middle: f32) -> Option<f32> {
    const LEAN: f32 = 0.20;
    let mut at = x;
    for (word, evening) in [("LARP", false), ("VR", true)] {
        let wide = long(s.k, word, SIGN)?;
        for (dx, dy) in [(3.0, 3.0), (-1.6, 0.0), (1.6, 0.0), (0.0, -1.6), (0.0, 1.6), (-1.1, -1.1), (1.1, 1.1), (-1.1, 1.1), (1.1, -1.1)] {
            s.letters(word, (at + dx, middle + dy), wide, SIGN, LEAN, |_| INK)?;
        }
        // The capitals stand between a fifth and four fifths of a line's height.
        let ink = |v: f32| if evening { along(&SUNSET, (v - 0.2) / 0.6) } else { mix(WHITE, [232, 208, 246], (v - 0.4) * 2.0) };
        s.letters(word, (at, middle), wide, SIGN, LEAN, ink)?;
        at += wide + 6.0;
    }
    Some(at + 2.0)
}

/// The small picture for a button, about 34 pixels wide with its middle at `(x, y)`.
pub(super) fn icon(s: &mut Surface, icon: Icon, (x, y): P, ink: Color, back: Color) {
    let at = |u: f32, v: f32| (x + u, y + v);
    let stroke = |s: &mut Surface, points: &[P], wide: f32| s.fill(&line(points, wide, wide), ink);
    match icon {
        Icon::Controllers => {
            for side in [-1.0f32, 1.0] {
                s.fill(&line(&[at(side * 9.0, -2.0), at(side * 7.0, 14.0)], 9.0, 6.0), ink);
                s.fill(&circle(at(side * 9.5, -5.0), 8.5), ink);
                s.fill(&circle(at(side * 11.5, -6.5), 3.0), back);
                s.fill(&circle(at(side * 5.5, -2.0), 1.6), back);
            }
        }
        Icon::Target => {
            stroke(s, &arc((x, y), 11.0, 0.0, 1.0), 2.4);
            s.fill(&circle((x, y), 3.6), ink);
            for (u, v) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                stroke(s, &[at(u * 9.0, v * 9.0), at(u * 16.0, v * 16.0)], 2.6);
            }
        }
        Icon::Screen => {
            s.fill(&rounded(x - 17.0, y - 13.0, x + 17.0, y + 10.0, 3.0), ink);
            s.fill(&rounded(x - 14.5, y - 10.5, x + 14.5, y + 7.5, 1.5), back);
            stroke(s, &[at(-7.0, 14.0), at(7.0, 14.0)], 2.6);
            for d in [-1.0f32, 1.0] {
                stroke(s, &[at(d * 2.5, d * -2.0 + -1.5), at(d * 9.0, d * -5.5 - 1.5)], 2.0);
                stroke(s, &[at(d * 4.0, d * -6.0 - 1.5), at(d * 9.6, d * -6.0 - 1.5), at(d * 9.6, d * -1.5 - 1.5)], 2.0);
            }
        }
        Icon::Speed => {
            stroke(s, &arc(at(0.0, 5.0), 14.0, 0.5, 1.0), 3.0);
            for i in 0..5 {
                let (sin, cos) = (std::f32::consts::PI * (1.0 + i as f32 / 4.0)).sin_cos();
                stroke(s, &[at(cos * 8.0, 5.0 + sin * 8.0), at(cos * 11.0, 5.0 + sin * 11.0)], 1.8);
            }
            s.fill(&line(&[at(-1.0, 6.0), at(7.5, -4.0)], 4.6, 1.0), ink);
            s.fill(&circle(at(0.0, 5.0), 3.6), ink);
        }
        Icon::Glasses => {
            for side in [-1.0f32, 1.0] {
                s.fill(&rounded(x + side * 9.0 - 7.8, y - 6.5, x + side * 9.0 + 7.8, y + 8.0, 4.5), ink);
                s.fill(&rounded(x + side * 9.0 - 5.2, y - 4.0, x + side * 9.0 + 5.2, y + 5.5, 2.8), back);
            }
            s.tint(&rounded(x - 14.2, y - 4.0, x - 3.8, y + 5.5, 2.8), PINK, 0.85);
            s.tint(&rounded(x + 3.8, y - 4.0, x + 14.2, y + 5.5, 2.8), [96, 210, 235], 0.85);
            stroke(s, &[at(-2.0, -2.0), at(2.0, -2.0)], 3.0);
        }
        Icon::Camera => {
            s.fill(&rounded(x - 17.0, y - 8.0, x + 17.0, y + 13.0, 4.0), ink);
            s.fill(&[at(-7.0, -7.0), at(-4.5, -13.0), at(4.5, -13.0), at(7.0, -7.0)], ink);
            s.fill(&circle(at(0.0, 2.5), 7.6), back);
            s.fill(&circle(at(0.0, 2.5), 4.4), ink);
            s.fill(&circle(at(12.5, -4.0), 1.7), back);
        }
        Icon::Map => {
            for (i, up) in [(0.0, 0.0), (1.0, 3.0), (2.0, 0.0)] {
                let l = x - 16.5 + i * 11.0;
                let (a, b) = (if up > 0.0 { 3.0 } else { 0.0 }, if up > 0.0 { 0.0 } else { 3.0 });
                s.fill(&[(l, y - 11.0 + a), (l + 10.0, y - 11.0 + b), (l + 10.0, y + 11.0 + b), (l, y + 11.0 + a)], ink);
            }
            s.fill(&line(&[at(3.0, 7.0), at(3.0, -4.0)], 1.0, 12.0), PINK);
            s.fill(&circle(at(3.0, -4.5), 6.2), PINK);
            s.fill(&circle(at(3.0, -4.5), 2.4), WHITE);
        }
        Icon::Person => {
            s.fill(&circle(at(0.0, -9.5), 6.0), ink);
            s.fill(&line(&[at(0.0, -2.0), at(0.0, 14.0)], 14.0, 9.0), ink);
            for side in [-1.0f32, 1.0] {
                s.fill(&line(&[at(side * 5.0, 0.0), at(side * 11.0, 5.0), at(side * 15.0, -3.0)], 5.0, 3.6), ink);
            }
        }
        Icon::Play => {
            stroke(s, &arc((x, y), 14.5, 0.0, 1.0), 2.8);
            s.fill(&[at(-4.5, -7.5), at(8.5, 0.0), at(-4.5, 7.5)], ink);
        }
        Icon::Button => {
            s.fill(&rounded(x - 17.0, y - 9.0, x + 17.0, y + 9.0, 6.0), ink);
            let _ = centred(s, "LG RG", (x, y), 30.0, (Face::Names, 14.0, 600), back);
        }
        Icon::Cross => {
            s.fill(&rounded(x - 5.2, y - 15.0, x + 5.2, y + 15.0, 2.0), ink);
            s.fill(&rounded(x - 15.0, y - 5.2, x + 15.0, y + 5.2, 2.0), ink);
            for (u, v) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let (cx, cy) = (u * 10.0, v * 10.0);
                s.fill(&[at(cx + u * 2.6, cy + v * 2.6), at(cx - u * 1.6 + v * 2.8, cy - v * 1.6 + u * 2.8), at(cx - u * 1.6 - v * 2.8, cy - v * 1.6 - u * 2.8)], back);
            }
        }
        Icon::Phone => {
            s.fill(&rounded(x - 9.5, y - 16.0, x + 9.5, y + 16.0, 3.6), ink);
            s.fill(&rounded(x - 7.2, y - 12.5, x + 7.2, y + 11.5, 1.2), back);
            s.fill(&circle(at(0.0, 13.8), 1.4), back);
            for i in 0..6 {
                let (u, v) = ((i % 2) as f32 * 7.0 - 3.5, (i / 2) as f32 * 7.0 - 7.5);
                s.tint(&rounded(x + u - 2.6, y + v - 2.6, x + u + 2.6, y + v + 2.6, 1.0), if i == 0 { PINK } else { ink }, if i == 0 { 1.0 } else { 0.8 });
            }
        }
    }
}

/// Text with its middle at the place given.
pub(super) fn centred(s: &mut Surface, text: &str, (x, y): P, space: f32, font: Font, ink: Color) -> Option<()> {
    let wide = long(s.k, text, font)?.min(space);
    s.letters(text, (x - wide / 2.0, y), space, font, 0.0, |_| ink)
}

/// One controller from the front: `(x, y)` its upper left corner, `turn` 1 for the left hand's
/// and -1 for the right one's, which is its picture in a mirror. Lit parts are pink.
pub(super) fn controller(s: &mut Surface, (x, y): P, turn: f32, lit: u32) -> Option<()> {
    let right = turn < 0.0;
    let at = |u: f32, v: f32| (x + turn * u, y + v);
    let is = |left: u32, other: u32| lit & if right { other } else { left } != 0;
    let small: Font = (Face::Names, 16.0, 600);
    const SHELL: Color = [246, 240, 252];
    const DARK: Color = [40, 26, 56];
    let glow = |s: &mut Surface, shape: &[P], wide: f32| {
        for (more, solid) in [(2.4, 0.16), (1.5, 0.28), (0.7, 0.45)] {
            s.edge(shape, wide * more, PINK, solid);
        }
    };
    let part = |s: &mut Surface, shape: &[P], on: bool| {
        if on {
            glow(s, shape, 6.0);
        }
        s.fill(shape, if on { PINK } else { [92, 70, 114] });
    };
    let mirrored = |a: P, b: P| (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
    // The trigger, behind the shell.
    let (x0, y0, x1, y1) = mirrored(at(34.0, 3.0), at(92.0, 25.0));
    part(s, &slanted(x0, y0, x1, y1, if right { -5.0 } else { 5.0 }), is(pad::LEFT_TRIGGER, pad::RIGHT_TRIGGER));
    centred(s, if right { "RT" } else { "LT" }, at(63.0, 12.5), 50.0, small, WHITE)?;
    // The handle and the shell round the stick and the buttons.
    let handle: Vec<P> = [(64.0, 70.0), (66.0, 86.0), (70.0, 101.0), (75.0, 113.0)].map(|(u, v)| at(u, v)).into();
    let end = at(75.0, 113.0);
    for (more, color) in [(2.4, INK), (0.0, [206, 190, 226])] {
        s.fill(&line(&handle, 50.0 + 2.0 * more, 30.0 + 2.0 * more), color);
        s.fill(&circle(end, 15.0 + more), color);
        if more > 0.0 {
            s.fill(&ellipse(at(64.0, 62.0), 45.0, 41.0), INK);
        }
    }
    let (cx, cy) = at(64.0, 62.0);
    s.paint(&ellipse((cx, cy), 42.6, 38.6), |p| (mix(SHELL, [204, 186, 226], ((p.1 - cy) + (p.0 - cx) * 0.3 * turn) / 60.0 + 0.2), 1.0));
    // The grip on the handle's inner side.
    let (x0, y0, x1, y1) = mirrored(at(96.0, 92.0), at(154.0, 114.0));
    let grip = rounded(x0, y0, x1, y1, 6.0);
    s.fill(&line(&[at(84.0, 103.0), at(100.0, 103.0)], 5.0, 5.0), INK);
    part(s, &grip, is(pad::LEFT_GRIP, pad::RIGHT_GRIP));
    centred(s, "GRIP", at(125.0, 103.0), 52.0, small, WHITE)?;
    // The stick: pink for pushing it, with a ring about it for pressing it.
    let (push, press) = (is(pad::LEFT_STICK, pad::RIGHT_STICK), is(pad::LEFT_CLICK, pad::RIGHT_CLICK));
    let stick = at(47.0, 57.0);
    s.fill(&circle(stick, 18.5), [150, 132, 172]);
    if push || press {
        glow(s, &circle(stick, 17.0), 5.0);
    }
    s.fill(&circle(stick, 16.5), DARK);
    s.fill(&circle(stick, 12.5), if push || press { PINK } else { [74, 56, 94] });
    if push {
        for (u, v) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
            let (a, b) = (stick.0 + u * 7.0, stick.1 + v * 7.0);
            s.fill(&[(a + u * 3.4, b + v * 3.4), (a + v * 3.2, b + u * 3.2), (a - v * 3.2, b - u * 3.2)], WHITE);
        }
    } else if press {
        s.fill(&circle(stick, 5.5), WHITE);
    }
    let buttons = if right { [("B", (86.0, 46.0), pad::B), ("A", (78.0, 72.0), pad::A)] } else { [("Y", (86.0, 46.0), pad::Y), ("X", (78.0, 72.0), pad::X)] };
    for (name, (u, v), which) in buttons {
        let on = lit & which != 0;
        if on {
            glow(s, &circle(at(u, v), 11.5), 5.0);
        }
        s.fill(&circle(at(u, v), 11.5), if on { PINK } else { DARK });
        centred(s, name, at(u, v), 20.0, (Face::Names, 17.0, 600), WHITE)?;
    }
    if right {
        let (x0, y0, x1, y1) = mirrored(at(46.0, 83.0), at(68.0, 92.0));
        let rest = rounded(x0, y0, x1, y1, 4.5);
        if lit & pad::THUMBREST != 0 {
            glow(s, &rest, 5.0);
        }
        s.fill(&rest, if lit & pad::THUMBREST != 0 { PINK } else { [172, 154, 194] });
    } else {
        let on = lit & pad::MENU != 0;
        if on {
            glow(s, &circle(at(57.0, 87.0), 5.0), 5.0);
        }
        s.fill(&circle(at(57.0, 87.0), 5.0), if on { PINK } else { DARK });
    }
    Some(())
}

/// The places on the player's body.
const SPOTS: [(u32, P); 7] = [
    (pad::LEFT_SHOULDER, (-19.0, 40.0)),
    (pad::RIGHT_SHOULDER, (19.0, 40.0)),
    (pad::CHEST, (0.0, 60.0)),
    (pad::FACE, (0.0, 16.0)),
    (pad::LEFT_HIP, (-25.0, 95.0)),
    (pad::RIGHT_HIP, (25.0, 95.0)),
    (pad::BELT, (-12.0, 103.0)),
];

/// The elbow and the hand of the arm on that side, if its grip is for a single place.
fn reaches(side: f32, lit: u32) -> Option<[P; 2]> {
    let grip = if side < 0.0 { pad::LEFT_GRIP } else { pad::RIGHT_GRIP };
    let mut lit = SPOTS.iter().filter(|s| lit & grip != 0 && lit & s.0 != 0);
    let (Some(&(place, hand)), None) = (lit.next(), lit.next()) else { return None };
    // Seen from the right arm; the left one is its mirror image.
    let across = hand.0 * side < 5.0;
    let elbow = match place {
        pad::LEFT_SHOULDER | pad::RIGHT_SHOULDER if !across => (50.0, 24.0),
        pad::LEFT_SHOULDER | pad::RIGHT_SHOULDER => (24.0, 66.0),
        pad::FACE => (46.0, 60.0),
        _ if across => (34.0, 84.0),
        _ => (50.0, 72.0),
    };
    Some([(elbow.0 * side, elbow.1), hand])
}

/// The player's body from behind, so that right is right, with the `lit` places on it. An arm reaches
/// for the place its grip is for.
pub(super) fn body(s: &mut Surface, (x, y): P, lit: u32) -> Option<()> {
    let at = |u: f32, v: f32| (x + u, y + v);
    for (more, color) in [(2.4, INK), (0.0, [214, 198, 232])] {
        for side in [-1.0f32, 1.0] {
            s.fill(&line(&[at(side * 12.0, 98.0), at(side * 14.0, 130.0)], 21.0 + 2.0 * more, 17.0 + 2.0 * more), color);
            if reaches(side, lit).is_none() {
                let arm = [at(side * 32.0, 45.0), at(side * 40.0, 70.0), at(side * 38.0, 98.0)];
                s.fill(&line(&arm, 13.0 + 2.0 * more, 9.0 + 2.0 * more), color);
                s.fill(&circle(at(side * 38.0, 100.0), 6.0 + more), color);
            }
            s.fill(&circle(at(side * 29.0, 42.0), 8.5 + more), color);
        }
        s.fill(&[at(-30.0 - more, 34.0 - more), at(30.0 + more, 34.0 - more), at(21.0 + more, 78.0), at(24.0 + more, 104.0 + more), at(-24.0 - more, 104.0 + more), at(-21.0 - more, 78.0)], color);
        s.fill(&line(&[at(0.0, 24.0), at(0.0, 38.0)], 13.0 + 2.0 * more, 15.0 + 2.0 * more), color);
        s.fill(&ellipse(at(0.0, 15.0), 11.5 + more, 13.5 + more), color);
    }
    s.fill(&line(&[at(-21.0, 91.0), at(21.0, 91.0)], 5.0, 5.0), [92, 70, 114]);
    for (side, [elbow, hand]) in [-1.0f32, 1.0].into_iter().filter_map(|side| Some((side, reaches(side, lit)?))) {
        for (more, color) in [(2.4, INK), (0.0, [236, 224, 248])] {
            let elbow = at(elbow.0, elbow.1);
            s.fill(&line(&[at(side * 31.0, 45.0), elbow], 13.0 + 2.0 * more, 11.0 + 2.0 * more), color);
            s.fill(&circle(elbow, 5.5 + more), color);
            s.fill(&line(&[elbow, at(hand.0, hand.1)], 11.0 + 2.0 * more, 9.0 + 2.0 * more), color);
        }
    }
    let small: Font = (Face::Names, 16.0, 600);
    centred(s, "L", at(-58.0, 66.0), 20.0, small, WHITE)?;
    centred(s, "R", at(58.0, 66.0), 20.0, small, WHITE)?;
    for (place, (u, v)) in SPOTS {
        if lit & place != 0 {
            let spot = circle(at(u, v), 8.0);
            for (more, solid) in [(12.0, 0.16), (7.5, 0.28), (3.5, 0.45)] {
                s.edge(&spot, more, PINK, solid);
            }
            s.fill(&spot, PINK);
            s.fill(&circle(at(u, v), 3.0), WHITE);
        }
    }
    Some(())
}

const METAL: Color = [226, 214, 240];
const SHADOW: Color = [158, 138, 182];
const WOOD: Color = [196, 152, 148];
const DARKER: Color = [96, 74, 120];

/// A part of a gun: where its corners are and its colour.
type Part = (Vec<P>, Color);
/// Where hands are on a gun: its trigger, its magazine or where rounds go in, its slide or bolt, its
/// fore-end, its scope. And which way a round goes in.
struct Places {
    trigger: P,
    grip: P,
    well: P,
    slide: P,
    fore: P,
    scope: P,
    into: P,
}

/// The trigger in its guard, from `x`, hanging from `y`.
fn guarded(x: f32, y: f32) -> [Part; 2] {
    [
        (line(&[(x, y), (x + 1.0, y + 14.0), (x + 7.0, y + 19.0), (x + 17.0, y + 19.0), (x + 23.0, y + 13.0), (x + 24.0, y)], 3.4, 3.4), SHADOW),
        (line(&[(x + 13.0, y), (x + 11.0, y + 6.0), (x + 12.0, y + 12.0)], 4.0, 3.0), SHADOW),
    ]
}

/// The parts of one from the back to the front, its size, and where hands are on it. Seen from its
/// right side, the muzzle to the right.
fn parts(gun: Gun) -> (Vec<Part>, P, Places) {
    let poly = |points: &[P], color: Color| (points.to_vec(), color);
    let cut = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32, color: Color| (rounded(x0, y0, x1, y1, r), color);
    match gun {
        Gun::Pistol => {
            let mut all: Vec<Part> = guarded(50.0, 32.0).into();
            all.extend([
                poly(&[(8.0, 30.0), (46.0, 30.0), (43.0, 50.0), (34.0, 86.0), (0.0, 86.0), (-2.0, 80.0), (10.0, 46.0)], SHADOW),
                poly(&[(2.0, 20.0), (136.0, 20.0), (136.0, 32.0), (72.0, 35.0), (6.0, 35.0)], SHADOW),
                cut(0.0, 2.0, 142.0, 24.0, 3.0, METAL),
                poly(&[(130.0, -2.0), (136.0, -2.0), (137.0, 2.0), (128.0, 2.0)], METAL),
                cut(62.0, 6.0, 88.0, 13.0, 2.0, DARKER),
            ]);
            all.extend((0..5).map(|i| cut(8.0 + 5.0 * i as f32, 6.0, 10.4 + 5.0 * i as f32, 21.0, 0.5, DARKER)));
            (all, (142.0, 88.0), Places { trigger: (62.0, 42.0), grip: (22.0, 58.0), well: (17.0, 88.0), slide: (18.0, 0.0), fore: (100.0, 30.0), scope: (70.0, 0.0), into: (0.28, -1.0) })
        }
        Gun::Revolver => {
            let mut all: Vec<Part> = guarded(48.0, 40.0).into();
            all.extend([
                poly(&[(8.0, 22.0), (30.0, 28.0), (36.0, 44.0), (26.0, 60.0), (20.0, 88.0), (-8.0, 86.0), (-4.0, 60.0), (6.0, 40.0)], WOOD),
                poly(&[(4.0, 6.0), (86.0, 4.0), (90.0, 30.0), (80.0, 42.0), (34.0, 42.0), (8.0, 28.0)], METAL),
                poly(&[(6.0, 12.0), (-4.0, 0.0), (2.0, -3.0), (14.0, 8.0)], SHADOW),
                cut(84.0, 4.0, 166.0, 15.0, 2.0, METAL),
                cut(86.0, 17.0, 152.0, 25.0, 3.0, SHADOW),
                poly(&[(154.0, -2.0), (162.0, 4.0), (148.0, 4.0)], SHADOW),
                cut(40.0, 7.0, 80.0, 35.0, 5.0, DARKER),
            ]);
            all.extend([13.0, 21.0, 29.0].map(|y| cut(45.0, y - 1.6, 68.0, y + 1.6, 1.6, SHADOW)));
            (all, (166.0, 88.0), Places { trigger: (60.0, 50.0), grip: (12.0, 58.0), well: (60.0, 21.0), slide: (0.0, 0.0), fore: (120.0, 20.0), scope: (70.0, 0.0), into: (1.0, 0.0) })
        }
        Gun::Shotgun => {
            let mut all: Vec<Part> = guarded(92.0, 32.0).into();
            all.extend([
                poly(&[(0.0, 24.0), (66.0, 12.0), (98.0, 14.0), (98.0, 32.0), (78.0, 38.0), (8.0, 60.0), (0.0, 58.0)], WOOD),
                poly(&[(-4.0, 23.0), (1.0, 23.0), (1.0, 60.0), (-4.0, 60.0)], DARKER),
                cut(154.0, 10.0, 318.0, 17.0, 1.0, METAL),
                cut(154.0, 20.0, 296.0, 28.0, 3.0, SHADOW),
                cut(92.0, 9.0, 160.0, 34.0, 3.0, METAL),
                cut(112.0, 13.0, 138.0, 20.0, 2.0, DARKER),
                cut(178.0, 16.0, 242.0, 33.0, 4.0, WOOD),
                poly(&[(308.0, 7.0), (313.0, 7.0), (313.0, 10.0), (308.0, 10.0)], METAL),
            ]);
            all.extend((0..7).map(|i| cut(184.0 + 8.0 * i as f32, 18.0, 186.6 + 8.0 * i as f32, 31.0, 0.5, DARKER)));
            (all, (318.0, 60.0), Places { trigger: (104.0, 42.0), grip: (76.0, 28.0), well: (134.0, 35.0), slide: (125.0, 16.0), fore: (210.0, 25.0), scope: (120.0, 8.0), into: (0.35, -1.0) })
        }
        Gun::Rifle => {
            let mut all: Vec<Part> = guarded(112.0, 38.0).into();
            all.extend([
                poly(&[(0.0, 14.0), (60.0, 14.0), (80.0, 18.0), (80.0, 30.0), (54.0, 32.0), (18.0, 50.0), (0.0, 50.0)], DARKER),
                poly(&[(92.0, 36.0), (110.0, 36.0), (102.0, 66.0), (84.0, 64.0)], DARKER),
                poly(&[(144.0, 34.0), (168.0, 34.0), (172.0, 54.0), (182.0, 72.0), (158.0, 78.0), (148.0, 58.0)], SHADOW),
                poly(&[(76.0, 10.0), (176.0, 10.0), (176.0, 38.0), (84.0, 38.0), (76.0, 30.0)], METAL),
                cut(174.0, 12.0, 256.0, 32.0, 3.0, DARKER),
                cut(254.0, 19.0, 312.0, 25.0, 1.0, METAL),
                cut(296.0, 16.0, 314.0, 28.0, 2.0, SHADOW),
                poly(&[(262.0, 2.0), (267.0, 2.0), (272.0, 19.0), (257.0, 19.0)], SHADOW),
                cut(96.0, 4.0, 158.0, 10.0, 1.0, SHADOW),
                cut(128.0, 16.0, 156.0, 23.0, 2.0, DARKER),
            ]);
            all.extend((0..5).map(|i| cut(184.0 + 14.0 * i as f32, 18.0, 192.0 + 14.0 * i as f32, 21.0, 1.0, SHADOW)));
            (all, (314.0, 78.0), Places { trigger: (124.0, 48.0), grip: (97.0, 50.0), well: (166.0, 78.0), slide: (110.0, 8.0), fore: (214.0, 24.0), scope: (126.0, 2.0), into: (-0.3, -1.0) })
        }
        Gun::Sniper => {
            let mut all: Vec<Part> = guarded(104.0, 44.0).into();
            all.extend([
                poly(&[(0.0, 28.0), (74.0, 26.0), (84.0, 32.0), (212.0, 32.0), (214.0, 40.0), (150.0, 46.0), (104.0, 46.0), (94.0, 70.0), (76.0, 68.0), (78.0, 46.0), (12.0, 62.0), (0.0, 62.0)], WOOD),
                cut(132.0, 42.0, 158.0, 56.0, 2.0, SHADOW),
                cut(92.0, 24.0, 176.0, 34.0, 2.0, METAL),
                cut(174.0, 25.0, 320.0, 31.0, 1.0, METAL),
                cut(112.0, 14.0, 118.0, 25.0, 0.5, SHADOW),
                cut(152.0, 14.0, 158.0, 25.0, 0.5, SHADOW),
                cut(88.0, 6.0, 184.0, 14.0, 2.0, DARKER),
                poly(&[(84.0, 3.0), (98.0, 3.0), (104.0, 6.0), (104.0, 14.0), (98.0, 17.0), (84.0, 17.0)], DARKER),
                poly(&[(168.0, 6.0), (176.0, 1.0), (194.0, 1.0), (194.0, 19.0), (176.0, 19.0), (168.0, 14.0)], DARKER),
                cut(128.0, 1.0, 138.0, 6.0, 1.0, SHADOW),
                (line(&[(102.0, 30.0), (100.0, 42.0)], 4.5, 4.5), SHADOW),
                (circle((100.0, 44.0), 5.0), SHADOW),
            ]);
            (all, (320.0, 70.0), Places { trigger: (116.0, 54.0), grip: (88.0, 54.0), well: (145.0, 58.0), slide: (100.0, 44.0), fore: (200.0, 37.0), scope: (91.0, 10.0), into: (0.0, -1.0) })
        }
        Gun::Launcher => {
            let mut all: Vec<Part> = guarded(104.0, 36.0).into();
            all.extend([
                poly(&[(0.0, 18.0), (76.0, 12.0), (112.0, 14.0), (108.0, 34.0), (84.0, 40.0), (12.0, 60.0), (0.0, 60.0)], WOOD),
                poly(&[(-4.0, 17.0), (1.0, 17.0), (1.0, 61.0), (-4.0, 61.0)], DARKER),
                poly(&[(100.0, 8.0), (134.0, 8.0), (134.0, 36.0), (104.0, 36.0)], METAL),
                cut(132.0, 4.0, 262.0, 30.0, 4.0, METAL),
                cut(252.0, 2.0, 264.0, 32.0, 3.0, SHADOW),
                cut(140.0, 28.0, 204.0, 42.0, 5.0, WOOD),
                poly(&[(176.0, -8.0), (182.0, -8.0), (186.0, 4.0), (172.0, 4.0)], SHADOW),
            ]);
            (all, (264.0, 62.0), Places { trigger: (116.0, 46.0), grip: (84.0, 28.0), well: (128.0, 17.0), slide: (112.0, 10.0), fore: (172.0, 35.0), scope: (179.0, -6.0), into: (1.0, 0.0) })
        }
    }
}

/// An arrow that points at `to`.
fn points(s: &mut Surface, from: P, to: P) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let n = dx.hypot(dy).max(1e-3);
    let (dx, dy) = (dx / n, dy / n);
    let neck = (to.0 - dx * 11.0, to.1 - dy * 11.0);
    for (more, color) in [(2.2, INK), (0.0, PINK)] {
        s.fill(&line(&[(from.0 - dx * more, from.1 - dy * more), (neck.0 + dx, neck.1 + dy)], 6.0 + 2.0 * more, 6.0 + 2.0 * more), color);
        let wide = 9.0 + 1.7 * more;
        s.fill(&[(to.0 + dx * 2.0 * more, to.1 + dy * 2.0 * more), (neck.0 - dx * more - dy * wide, neck.1 - dy * more + dx * wide), (neck.0 - dx * more + dy * wide, neck.1 - dy * more - dx * wide)], color);
    }
}

/// A gun from its right side in the middle of `(x, y)`, `tall` high, and what a hand does to it.
pub(super) fn gun(s: &mut Surface, (x, y, tall): (f32, f32, f32), gun: Gun, touch: Touch) {
    let (parts, (w, h), places) = parts(gun);
    // Room for what goes in from below, and for the arrows above.
    let k = ((tall - 34.0) / h).min(1.0);
    let corner = (x - w * k / 2.0, y + 15.0 + (tall - 34.0 - h * k) / 2.0);
    let at = |p: P| (corner.0 + p.0 * k, corner.1 + p.1 * k);
    let shape = |points: &[P]| points.iter().map(|p| at(*p)).collect::<Vec<P>>();
    let all: Vec<Part> = parts.iter().map(|(points, color)| (shape(points), *color)).collect();
    for (points, _) in &all {
        s.edge(points, 4.0, INK, 1.0);
    }
    for (points, color) in &all {
        s.fill(points, *color);
    }
    let spot = |s: &mut Surface, p: P, r: f32| {
        let around = circle(p, r);
        for (more, solid) in [(11.0, 0.16), (7.0, 0.28), (3.5, 0.45)] {
            s.edge(&around, more, PINK, solid);
        }
        s.fill(&around, PINK);
        s.fill(&circle(p, r * 0.38), WHITE);
    };
    // Past its outline, along that way.
    let off = |p: P, way: P, by: f32| (p.0 + way.0 * by, p.1 + way.1 * by);
    let well = at(places.well);
    // Half out of its well.
    let mag = |s: &mut Surface, well: P, down: P| {
        let wide = 23.0 * k.max(0.8);
        let shape = line(&[off(well, down, -3.0), off(well, down, 15.0)], wide, wide);
        s.edge(&shape, 3.0, INK, 1.0);
        s.fill(&shape, PINK);
    };
    match touch {
        Touch::Takes => {
            let p = at(places.grip);
            spot(s, p, 8.0);
            points(s, off(p, (-0.9, -0.5), 56.0), off(p, (-0.9, -0.5), 15.0));
        }
        Touch::Shoots => {
            spot(s, at(places.trigger), 6.5);
            points(s, off(at(places.trigger), (1.0, 0.25), 46.0), off(at(places.trigger), (1.0, 0.25), 13.0));
        }
        Touch::Drops if matches!(gun, Gun::Pistol | Gun::Rifle | Gun::Sniper) => {
            let down = (-places.into.0, 1.0);
            mag(s, well, down);
            points(s, (well.0 + 40.0, well.1 - 14.0), (well.0 + 40.0, well.1 + 18.0));
        }
        Touch::Loads if matches!(gun, Gun::Pistol | Gun::Rifle | Gun::Sniper) => {
            let down = (-places.into.0, 1.0);
            mag(s, well, down);
            points(s, (well.0 + 40.0, well.1 + 18.0), (well.0 + 40.0, well.1 - 14.0));
        }
        Touch::Drops | Touch::Loads | Touch::Shuts => {
            let opens = touch == Touch::Drops;
            if gun == Gun::Shotgun {
                let from = off(well, (0.0, 1.0), 20.0);
                let shell = line(&[off(from, (-1.0, 0.0), 13.0), off(from, (1.0, 0.0), 13.0)], 11.0, 11.0);
                s.edge(&shell, 3.0, INK, 1.0);
                s.fill(&shell, PINK);
                points(s, (from.0 + 32.0, from.1 + 10.0), (from.0 + 32.0, from.1 - 18.0));
            } else if touch == Touch::Shuts {
                spot(s, well, 7.0);
                points(s, (well.0 + 8.0, y + tall - 6.0), (well.0 + 8.0, well.1 + 16.0));
            } else {
                spot(s, well, 7.0);
                let way: P = if opens { (0.0, 1.0) } else { (1.0, 0.0) };
                if opens {
                    points(s, off(well, way, 12.0), off(well, way, 46.0));
                } else {
                    points(s, (well.0 - 50.0, y + 8.0), off(well, (-0.6, -0.8), 11.0));
                }
            }
        }
        Touch::Racks => {
            let p = at(places.slide);
            spot(s, p, 6.5);
            points(s, (p.0 - 12.0, p.1), (p.0 - 48.0, p.1));
        }
        Touch::Pumps => {
            let p = at(places.fore);
            spot(s, p, 7.0);
            points(s, (p.0 - 6.0, p.1 + 22.0), (p.0 - 44.0, p.1 + 22.0));
            points(s, (p.0 + 6.0, p.1 + 22.0), (p.0 + 44.0, p.1 + 22.0));
        }
        Touch::Holds => {
            let p = at(places.fore);
            spot(s, p, 7.0);
            points(s, off(p, (0.0, 1.0), 46.0), off(p, (0.0, 1.0), 13.0));
        }
        Touch::Looks => {
            let p = at(places.scope);
            spot(s, p, 6.0);
            points(s, off(p, (-1.0, 0.0), 52.0), off(p, (-1.0, 0.0), 12.0));
        }
    }
}
