//! A button under the title's own menu, for the laser: it leads to the settings menu.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use super::openxr::{XrPosef, XrVector3f};
use super::{elapsed_ms, menu_sheet, q_norm, q_rotate, quad_ray_uv};

/// Its picture (pixels), and how high it is beside the title's panel.
pub(super) const SIZE: [u32; 2] = [576, 128];
const HIGH: f32 = 0.075;
/// Between the two (m).
const GAP: f32 = 0.025;

static OFFERED: AtomicU64 = AtomicU64::new(0);
static POINTED: AtomicU64 = AtomicU64::new(0);

/// The title shows a menu that may be left for ours. Forgotten soon when it is not said again.
pub fn offer_menu_button(yes: bool) {
    OFFERED.store(if yes { elapsed_ms() + 300 } else { 0 }, Ordering::Relaxed);
}
pub(super) fn offered() -> bool {
    OFFERED.load(Ordering::Relaxed) > elapsed_ms()
}
/// The right controller points at it.
pub fn menu_button_pointed() -> bool {
    POINTED.load(Ordering::Relaxed) > elapsed_ms()
}

/// A flat thing in the room: its middle, width and height.
pub(super) type Quad = (XrPosef, f32, f32);

fn on(quad: Quad, [x, y, z]: [f32; 3]) -> [f32; 3] {
    let v = q_rotate(q_norm(quad.0.orientation), [x, y, z]);
    let p = quad.0.position;
    [p.x + v[0], p.y + v[1], p.z + v[2]]
}

/// Under the title's `panel`.
pub(super) fn under(panel: Quad) -> Quad {
    let high = (panel.2 * HIGH).clamp(0.07, 0.16);
    let [x, y, z] = on(panel, [0.0, -(panel.2 + high) * 0.5 - GAP, 0.0]);
    (XrPosef { orientation: panel.0.orientation, position: XrVector3f { x, y, z } }, high * SIZE[0] as f32 / SIZE[1] as f32, high)
}

/// What the laser meets: the place on the title's panel, whether it is the button, and the spot in
/// the room a little before either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Meets {
    pub panel: Option<[f32; 2]>,
    pub button: bool,
    pub spot: Option<[f32; 3]>,
}

pub(super) fn meets(from: [f32; 3], way: [f32; 3], panel: Quad, button: Option<Quad>) -> Meets {
    let at = |quad: Quad| quad_ray_uv(from, way, quad.0, quad.1, quad.2);
    let spot = |quad: Quad, uv: [f32; 2]| on(quad, [(uv[0] - 0.5) * quad.1, (0.5 - uv[1]) * quad.2, 0.004]);
    let uv = at(panel);
    let pressed = button.filter(|_| uv.is_none()).and_then(|b| at(b).map(|uv| spot(b, uv)));
    Meets { panel: uv, button: pressed.is_some(), spot: uv.map(|uv| spot(panel, uv)).or(pressed) }
}

pub(super) fn publish(pointed: bool) {
    POINTED.store(if pointed { elapsed_ms() + 100 } else { 0 }, Ordering::Relaxed);
}

/// With the spot's rows under it; `lit` while the laser is on it.
pub(super) fn picture(lit: bool) -> Option<Vec<u8>> {
    static PICTURES: [OnceLock<Option<Vec<u8>>>; 2] = [const { OnceLock::new() }; 2];
    PICTURES[usize::from(lit)]
        .get_or_init(|| crate::overlay::menu_button((SIZE[0], SIZE[1]), lit).map(|p| menu_sheet::with_spot(SIZE[0], p)))
        .clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vr::openxr::XrQuaternionf;

    #[test]
    fn the_laser_finds_the_panel_and_the_button_under_it() {
        // Turned to the left by 90 degrees: ahead of it is the room's right side.
        let orientation = XrQuaternionf { x: 0.0, y: 0.70710677, z: 0.0, w: 0.70710677 };
        let panel = (XrPosef { orientation, position: XrVector3f { x: -2.0, y: 1.5, z: 0.0 } }, 2.4, 1.35);
        let button = under(panel);
        assert!(button.0.position.y < 1.5 - 0.675 && (button.0.position.x + 2.0).abs() < 1e-5);
        let hand = [0.0, 1.2, 0.1];
        let to = |p: [f32; 3]| [p[0] - hand[0], p[1] - hand[1], p[2] - hand[2]];
        let middle = meets(hand, to([-2.0, 1.5, 0.0]), panel, Some(button));
        assert!(middle.panel.is_some_and(|uv| uv.iter().all(|v| (v - 0.5).abs() < 1e-4)) && !middle.button);
        let b = button.0.position;
        let low = meets(hand, to([b.x, b.y, b.z]), panel, Some(button));
        assert!(low.panel.is_none() && low.button);
        let spot = low.spot.unwrap();
        assert!((spot[1] - b.y).abs() < 0.01 && spot[0] > b.x);
        assert_eq!(meets(hand, to([b.x, b.y, b.z]), panel, None), Meets { panel: None, button: false, spot: None });
    }

    #[test]
    fn it_is_drawn_and_lights_up() {
        let (Some(dark), Some(lit)) = (picture(false), picture(true)) else { return };
        assert_eq!(dark.len(), (SIZE[0] * (SIZE[1] + menu_sheet::SPOT) * 4) as usize);
        assert!(dark != lit);
        if let Some(dir) = std::env::var_os("LARP_TEST_IMAGES") {
            for (name, p) in [("dark", &dark), ("lit", &lit)] {
                let rgb: Vec<u8> = p.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
                let head = format!("P6 {} {} 255\n", SIZE[0], SIZE[1] + menu_sheet::SPOT);
                std::fs::write(std::path::Path::new(&dir).join(format!("menu-button-{name}.ppm")), [head.into_bytes(), rgb].concat()).unwrap();
            }
        }
    }
}
