//! Shapes and letters with smooth edges, in the panel's pixels before scaling.
use super::super::{Picture, painted::canvas::{Face, mask}};

pub(super) type Color = [u8; 3];
pub(super) type P = (f32, f32);

pub(super) struct Surface {
    pub(super) image: Picture,
    pub(super) k: u32,
}

/// `a` to `b` by `t`.
pub(super) fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8)
}

/// The colour at `t` along `stops`.
pub(super) fn along(stops: &[(f32, Color)], t: f32) -> Color {
    let next = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len() - 1);
    let (a, b) = (stops[next.saturating_sub(1)], stops[next]);
    mix(a.1, b.1, (t - a.0) / (b.0 - a.0).max(1e-6))
}

pub(super) fn circle((x, y): P, r: f32) -> Vec<P> {
    ellipse((x, y), r, r)
}

pub(super) fn ellipse((x, y): P, across: f32, down: f32) -> Vec<P> {
    (0..48).map(|i| (i as f32 * std::f32::consts::TAU / 48.0).sin_cos()).map(|(s, c)| (x + c * across, y + s * down)).collect()
}

/// A box whose sides lean like the title's letters: the top stands `lean` further right.
pub(super) fn slanted(x0: f32, y0: f32, x1: f32, y1: f32, lean: f32) -> [P; 4] {
    [(x0 + lean, y0), (x1, y0), (x1 - lean, y1), (x0, y1)]
}

pub(super) fn rounded(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<P> {
    let r = r.min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
    let mut out = Vec::with_capacity(36);
    for (quarter, (x, y)) in [(x1 - r, y1 - r), (x0 + r, y1 - r), (x0 + r, y0 + r), (x1 - r, y0 + r)].into_iter().enumerate() {
        for i in 0..=8 {
            let (s, c) = ((quarter as f32 + i as f32 / 8.0) * std::f32::consts::FRAC_PI_2).sin_cos();
            out.push((x + c * r, y + s * r));
        }
    }
    out
}

/// A line through `points` as a shape, `from` wide where it starts and `to` where it ends.
pub(super) fn line(points: &[P], from: f32, to: f32) -> Vec<P> {
    let n = points.len();
    let side = |sign: f32| {
        move |i: usize| {
            let (a, b) = (points[i.saturating_sub(1)], points[(i + 1).min(n - 1)]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let half = sign * (from + (to - from) * i as f32 / (n - 1).max(1) as f32) / 2.0 / dx.hypot(dy).max(1e-6);
            (points[i].0 - dy * half, points[i].1 + dx * half)
        }
    };
    (0..n).map(side(1.0)).chain((0..n).rev().map(side(-1.0))).collect()
}

/// A closed line round the middle `(x, y)`, or a part of one: from `a` to `b` in turns.
pub(super) fn arc((x, y): P, r: f32, a: f32, b: f32) -> Vec<P> {
    (0..=40).map(|i| (a + (b - a) * i as f32 / 40.0) * std::f32::consts::TAU).map(|v| (x + v.cos() * r, y + v.sin() * r)).collect()
}

impl Surface {
    fn blend(&mut self, at: usize, color: Color, cover: f32) {
        let a = (cover.clamp(0.0, 1.0) * 256.0) as u32;
        for (d, c) in self.image.pixels[at].iter_mut().zip(color) {
            *d = ((u32::from(*d) * (256 - a) + u32::from(c) * a + 128) >> 8) as u8;
        }
    }

    /// Fills `shape` with what `ink` has at each place: a colour and how solid it is.
    pub(super) fn paint(&mut self, shape: &[P], ink: impl Fn(P) -> (Color, f32)) {
        const LINES: usize = 4;
        let k = self.k as f32;
        let (w, h) = (self.image.width as usize, self.image.height as usize);
        let at = |i: usize| (shape[i % shape.len()].0 * k, shape[i % shape.len()].1 * k);
        let ys = || shape.iter().map(|p| p.1 * k);
        let from = ys().fold(f32::MAX, f32::min).floor().clamp(0.0, h as f32) as usize;
        let to = ys().fold(f32::MIN, f32::max).ceil().clamp(0.0, h as f32) as usize;
        let mut cover = vec![0.0f32; w + 1];
        let mut cross: Vec<(f32, i32)> = Vec::new();
        for j in from..to {
            let (mut first, mut last) = (w, 0);
            for sub in 0..LINES {
                let y = j as f32 + (sub as f32 + 0.5) / LINES as f32;
                cross.clear();
                for i in 0..shape.len() {
                    let (a, b) = (at(i), at(i + 1));
                    if (a.1 <= y) != (b.1 <= y) {
                        cross.push((a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1), if a.1 < b.1 { 1 } else { -1 }));
                    }
                }
                cross.sort_by(|a, b| a.0.total_cmp(&b.0));
                let (mut wind, mut start) = (0, 0.0);
                for &(x, way) in &cross {
                    if wind == 0 {
                        start = x;
                    }
                    wind += way;
                    let (a, b) = (start.clamp(0.0, w as f32), x.clamp(0.0, w as f32));
                    if wind != 0 || a >= b {
                        continue;
                    }
                    let (i, e) = (a as usize, b as usize);
                    if i == e {
                        cover[i] += b - a;
                    } else {
                        cover[i] += (i + 1) as f32 - a;
                        cover[i + 1..e].iter_mut().for_each(|c| *c += 1.0);
                        cover[e] += b - e as f32;
                    }
                    (first, last) = (first.min(i), last.max(e + 1));
                }
            }
            for (i, c) in cover.iter_mut().enumerate().take(last).skip(first) {
                if *c > 0.0 && i < w {
                    let (color, solid) = ink(((i as f32 + 0.5) / k, (j as f32 + 0.5) / k));
                    let a = (*c / LINES as f32 * solid * 256.0).clamp(0.0, 256.0) as u32;
                    for (d, c) in self.image.pixels[j * w + i].iter_mut().zip(color) {
                        *d = ((u32::from(*d) * (256 - a) + u32::from(c) * a + 128) >> 8) as u8;
                    }
                }
                *c = 0.0;
            }
        }
    }

    pub(super) fn fill(&mut self, shape: &[P], color: Color) {
        self.paint(shape, |_| (color, 1.0));
    }

    /// The same, `solid` of it.
    pub(super) fn tint(&mut self, shape: &[P], color: Color, solid: f32) {
        self.paint(shape, |_| (color, solid));
    }

    /// A line round `shape`.
    pub(super) fn edge(&mut self, shape: &[P], wide: f32, color: Color, solid: f32) {
        // Out along one side of the line and back along the other, as one shape.
        let n = shape.len();
        let side = |sign: f32| {
            move |i: usize| {
                let (was, at, next) = (shape[(i + n - 1) % n], shape[i % n], shape[(i + 1) % n]);
                let unit = |a: P, b: P| {
                    let long = (b.0 - a.0).hypot(b.1 - a.1).max(1e-6);
                    ((b.0 - a.0) / long, (b.1 - a.1) / long)
                };
                let (a, b) = (unit(was, at), unit(at, next));
                let out = (-(a.1 + b.1), a.0 + b.0);
                // Longer at a corner, so that the line keeps its width.
                let by = sign * wide / (out.0 * out.0 + out.1 * out.1).max(0.5);
                (at.0 + out.0 * by, at.1 + out.1 * by)
            }
        };
        let ring: Vec<P> = (0..=n).map(side(1.0)).chain((0..=n).rev().map(side(-1.0))).collect();
        self.tint(&ring, color, solid);
    }

    /// Letters of `face` with their middle at `middle`, squeezed into `space`. `lean`: how far a
    /// letter's top stands to the right, by its height. `ink` is asked with the place in the
    /// letters' height, 0 at the top.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn letters(&mut self, text: &str, (x, middle): P, space: f32, (face, em, weight): Font, lean: f32, ink: impl Fn(f32) -> Color) -> Option<()> {
        if text.is_empty() || space <= 0.0 {
            return Some(());
        }
        let k = self.k as f32;
        let mask = mask(face, em * k, weight, text)?;
        let (w, h, data) = (mask.0 as usize, mask.1 as usize, &mask.2);
        let wide = (w as f32).min(space * k);
        let step = w as f32 / wide;
        let (left, top) = (x * k, (middle * k - h as f32 / 2.0).round() as i32);
        let slope = lean * h as f32;
        for j in 0..h {
            let y = top + j as i32;
            if y < 0 || y >= self.image.height as i32 {
                continue;
            }
            // It turns about a letter's middle, so that it stays where it was.
            let from = left + (0.5 - j as f32 / h as f32) * slope;
            let color = ink(j as f32 / h as f32);
            let row = &data[j * w..(j + 1) * w];
            for i in from.floor().max(0.0) as usize..((from + wide).ceil().max(0.0) as usize).min(self.image.width as usize) {
                let at = (i as f32 - from) * step;
                let near = |i: i32| if (0..w as i32).contains(&i) { f32::from(row[i as usize]) } else { 0.0 };
                let (cell, part) = (at.floor() as i32, at - at.floor());
                let a = near(cell) * (1.0 - part) + near(cell + 1) * part;
                if a > 0.5 {
                    self.blend(y as usize * self.image.width as usize + i, color, a / 255.0);
                }
            }
        }
        Some(())
    }
}

/// A face, its size before scaling and its weight.
pub(super) type Font = (Face, f32, i32);

/// How wide `text` is drawn, before scaling.
pub(super) fn long(k: u32, text: &str, (face, em, weight): Font) -> Option<f32> {
    if text.is_empty() {
        return Some(0.0);
    }
    mask(face, em * k as f32, weight, text).map(|mask| mask.0 as f32 / k as f32)
}
