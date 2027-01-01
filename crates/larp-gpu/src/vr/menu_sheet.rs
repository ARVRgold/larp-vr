//! The settings menu in the live world (*Menu in the World*): painted beside the headset's own
//! thread and hung in the room, where the player looked when it opened.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

use super::openxr::{XrPosef, XrQuaternionf, XrVector3f};
use super::{elapsed_ms, q_conj, q_mul, q_norm, q_rotate, quat_to_ypr};
use crate::overlay::{HeadSheet, SheetNow};

type V = [f32; 3];

/// The picture the menu is laid out in. Only its panel is shown.
pub(super) const WHOLE: (u32, u32) = (2560, 2048);
/// Rows under the panel with the spot the controller points at.
pub(super) const SPOT: u32 = 48;
/// How large that is, with its rim (m).
pub(super) const SPOT_SIZE: f32 = 0.030;
/// So far from the eyes it hangs (m).
const FAR: f32 = 1.5;
/// It comes after a player who turned away further than this, or went further (m), for so long.
const AWAY: f32 = 65.0;
const GONE: f32 = 1.0;
const WAITS: u64 = 700;

/// Where the panel is in the whole picture (left, top, width, height), and its pixels with the spot's.
pub(super) struct Drawn {
    pub at: [u32; 4],
    pub pixels: Vec<u8>,
}

static DRAWN: Mutex<Option<Drawn>> = Mutex::new(None);
/// The painter goes on until then.
static UNTIL: AtomicU64 = AtomicU64::new(0);
static RUNS: AtomicBool = AtomicBool::new(false);
static ANEW: AtomicBool = AtomicBool::new(false);

/// The menu's picture, if it has changed. `anew`: as if nothing had been painted yet.
pub(super) fn ask(anew: bool) -> Option<Drawn> {
    if anew {
        ANEW.store(true, Ordering::Release);
        DRAWN.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
    UNTIL.store(elapsed_ms() + 500, Ordering::Release);
    if !RUNS.swap(true, Ordering::AcqRel)
        && std::thread::Builder::new().name("vr menu".into()).spawn(paint).is_err()
    {
        RUNS.store(false, Ordering::Release);
    }
    DRAWN.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn paint() {
    let mut sheet = HeadSheet::default();
    while elapsed_ms() < UNTIL.load(Ordering::Acquire) {
        if ANEW.swap(false, Ordering::AcqRel) {
            sheet = HeadSheet::default();
        }
        if let SheetNow::New(pixels) = sheet.step(WHOLE, DXGI_FORMAT_B8G8R8A8_UNORM, true) {
            *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Drawn { at: sheet.at, pixels: with_spot(sheet.at[2], pixels) });
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    RUNS.store(false, Ordering::Release);
}

/// A white disc with a dark rim in the first corner of the rows below.
pub(super) fn with_spot(width: u32, mut pixels: Vec<u8>) -> Vec<u8> {
    let (width, spot, start) = (width as usize, SPOT as usize, pixels.len());
    pixels.resize(start + width * spot * 4, 0);
    for y in 0..spot {
        for x in 0..spot.min(width) {
            let middle = spot as f32 * 0.5;
            let r = (x as f32 + 0.5 - middle).hypot(y as f32 + 0.5 - middle);
            let (disc, rim) = ((14.0 - r).clamp(0.0, 1.0), 0.75 * (22.0 - r).clamp(0.0, 1.0));
            let c = (255.0 * disc.powf(1.0 / 2.2)).round() as u8;
            let at = start + (y * width + x) * 4;
            pixels[at..at + 4].copy_from_slice(&[c, c, c, (255.0 * disc.max(rim)).round() as u8]);
        }
    }
    pixels
}

/// Half the height of the whole picture as a tangent, for the size chosen for the title's menus.
pub(super) fn half(menu_deg: u32) -> [f32; 2] {
    let high = if menu_deg == 0 { 0.75 } else { (menu_deg as f32 * 0.5).to_radians().tan().clamp(0.40, 0.84) };
    [high * WHOLE.0 as f32 / WHOLE.1 as f32, high]
}

/// The eyes it hangs before, in the room.
#[derive(Debug, Clone, Copy)]
pub(super) struct Hung {
    eyes: V,
    turn: XrQuaternionf,
    centred: u32,
    away: Option<u64>,
}

impl Hung {
    fn new(eyes: V, head: XrQuaternionf, centred: u32) -> Self {
        // Upright, and not on the ceiling.
        let (yaw, pitch, _) = quat_to_ypr(q_norm(head));
        let ((sy, cy), (sp, cp)) = ((yaw * 0.5).sin_cos(), (pitch.clamp(-0.6, 0.5) * 0.5).sin_cos());
        let turn = q_mul(XrQuaternionf { x: 0.0, y: sy, z: 0.0, w: cy }, XrQuaternionf { x: sp, y: 0.0, z: 0.0, w: cp });
        Self { eyes, turn, centred, away: None }
    }

    /// Where it was, or before these eyes: opened just now, the view recentered, or the player is
    /// no longer there.
    pub(super) fn follow(was: Option<Self>, eyes: V, head: XrQuaternionf, centred: u32, now: u64) -> Self {
        let Some(mut hung) = was.filter(|h| h.centred == centred) else { return Self::new(eyes, head, centred) };
        let middle = hung.room([0.0, 0.0, -FAR]);
        let to: V = std::array::from_fn(|i| middle[i] - eyes[i]);
        let looks = q_rotate(q_norm(head), [0.0, 0.0, -1.0]);
        let far = to.iter().map(|v| v * v).sum::<f32>().sqrt();
        let ahead = (0..3).map(|i| to[i] * looks[i]).sum::<f32>();
        let walked = (0..3).map(|i| (hung.eyes[i] - eyes[i]).powi(2)).sum::<f32>().sqrt();
        if ahead > far * AWAY.to_radians().cos() && walked < GONE {
            hung.away = None;
        } else if now.saturating_sub(*hung.away.get_or_insert(now)) > WAITS {
            return Self::new(eyes, head, centred);
        }
        hung
    }

    fn room(&self, v: V) -> V {
        let v = q_rotate(self.turn, v);
        std::array::from_fn(|i| self.eyes[i] + v[i])
    }

    fn pose(&self, at: V) -> XrPosef {
        let [x, y, z] = self.room(at);
        XrPosef { orientation: self.turn, position: XrVector3f { x, y, z } }
    }

    /// Where the panel at `part` of the whole picture hangs, and its size (m).
    pub(super) fn panel(&self, part: [u32; 4], half: [f32; 2]) -> (XrPosef, [f32; 2]) {
        let [x, y, w, h] = part.map(|v| v as f32);
        let pixel = [2.0 * half[0] * FAR / WHOLE.0 as f32, 2.0 * half[1] * FAR / WHOLE.1 as f32];
        let middle = [(x + w * 0.5 - WHOLE.0 as f32 * 0.5) * pixel[0], (WHOLE.1 as f32 * 0.5 - y - h * 0.5) * pixel[1], -FAR];
        (self.pose(middle), [w * pixel[0], h * pixel[1]])
    }

    /// Where on the whole picture (0 to 1 from its top left) the controller at `hand` points, and
    /// that place in the room.
    pub(super) fn pointed(&self, hand: V, aim: XrQuaternionf, half: [f32; 2]) -> Option<([f32; 2], V)> {
        let back = q_conj(self.turn);
        let from = q_rotate(back, std::array::from_fn(|i| hand[i] - self.eyes[i]));
        let way = q_rotate(back, q_rotate(q_norm(aim), [0.0, 0.0, -1.0]));
        if way[2] > -0.05 {
            return None;
        }
        let t = (-FAR - from[2]) / way[2];
        let at = [from[0] + t * way[0], from[1] + t * way[1]];
        let uv = [0.5 + 0.5 * at[0] / (FAR * half[0]), 0.5 - 0.5 * at[1] / (FAR * half[1])];
        (t > 0.0 && uv.iter().all(|v| (0.0..=1.0).contains(v))).then(|| (uv, self.room([at[0], at[1], -FAR])))
    }

    /// The spot there, a little before the panel, and its size (m).
    pub(super) fn spot(&self, uv: [f32; 2], half: [f32; 2]) -> (XrPosef, f32) {
        (self.pose([(2.0 * uv[0] - 1.0) * half[0] * FAR, (1.0 - 2.0 * uv[1]) * half[1] * FAR, 0.004 - FAR]), SPOT_SIZE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(yaw: f32, pitch: f32) -> XrQuaternionf {
        let ((sy, cy), (sp, cp)) = ((yaw.to_radians() * 0.5).sin_cos(), (pitch.to_radians() * 0.5).sin_cos());
        q_mul(XrQuaternionf { x: 0.0, y: sy, z: 0.0, w: cy }, XrQuaternionf { x: sp, y: 0.0, z: 0.0, w: cp })
    }
    fn near(a: V, b: V) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-3), "{a:?} != {b:?}");
    }

    #[test]
    fn it_stays_in_the_room_until_the_player_is_gone() {
        let eyes = [0.2, 1.6, 0.1];
        let hung = Hung::follow(None, eyes, turn(90.0, 0.0), 1, 0);
        // Ahead of eyes that look to the left is the room's left side.
        near(hung.room([0.0, 0.0, -FAR]), [0.2 - FAR, 1.6, 0.1]);
        // Looking around and leaning it stays.
        let same = Hung::follow(Some(hung), [0.3, 1.5, 0.0], turn(50.0, -20.0), 1, 10_000);
        assert!(same.eyes == eyes && same.away.is_none());
        // Turned away: it waits a moment, and is forgotten if the player looks back.
        let away = Hung::follow(Some(same), eyes, turn(-10.0, 0.0), 1, 20_000);
        assert!(away.eyes == eyes && away.away == Some(20_000));
        assert!(Hung::follow(Some(away), eyes, turn(80.0, 0.0), 1, 20_400).away.is_none());
        let new = Hung::follow(Some(away), eyes, turn(-10.0, 0.0), 1, 21_000);
        near(new.room([0.0, 0.0, -1.0]), hung_ahead(eyes, -10.0));
        // Recentered it comes at once.
        near(Hung::follow(Some(hung), eyes, turn(0.0, 0.0), 2, 1).room([0.0, 0.0, -1.0]), hung_ahead(eyes, 0.0));
        // It hangs upright, however the head is held.
        let tilted = q_mul(turn(0.0, 0.0), XrQuaternionf { x: 0.0, y: 0.0, z: 0.2588, w: 0.9659 });
        near(q_rotate(Hung::new(eyes, tilted, 1).turn, [1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    }
    fn hung_ahead(eyes: V, yaw: f32) -> V {
        let v = q_rotate(turn(yaw, 0.0), [0.0, 0.0, -1.0]);
        std::array::from_fn(|i| eyes[i] + v[i])
    }

    #[test]
    fn the_controller_points_at_what_it_seems_to() {
        let eyes = [0.0, 1.6, 0.0];
        let hung = Hung::follow(None, eyes, turn(30.0, -10.0), 1, 0);
        let half = half(60);
        // The panel's own middle and corner, from the hand.
        let part = [640, 512, 1280, 512];
        let (pose, [w, h]) = hung.panel(part, half);
        let middle = [pose.position.x, pose.position.y, pose.position.z];
        let corner: V = {
            let v = q_rotate(hung.turn, [-w * 0.5, h * 0.5, 0.0]);
            std::array::from_fn(|i| middle[i] + v[i])
        };
        for (to, uv) in [(middle, [0.5, 0.375]), (corner, [0.25, 0.25])] {
            let hand = [0.2, 1.2, -0.3];
            let d: V = std::array::from_fn(|i| to[i] - hand[i]);
            let aim = turn((-d[0]).atan2(-d[2]).to_degrees(), d[1].atan2(d[0].hypot(d[2])).to_degrees());
            let (at, place) = hung.pointed(hand, aim, half).unwrap();
            assert!((0..2).all(|i| (at[i] - uv[i]).abs() < 1e-3), "{at:?} {uv:?}");
            near(place, to);
            let spot = hung.spot(at, half).0.position;
            assert!((spot.x - to[0]).hypot(spot.z - to[2]) < 0.005 && (spot.y - to[1]).abs() < 0.005);
        }
        assert!(hung.pointed([0.0; 3], turn(200.0, 0.0), half).is_none());
        // As wide as it is high for its pixels.
        assert!((w / h - 2.5).abs() < 1e-3);
    }

    #[test]
    fn the_spot_is_under_the_panel() {
        let pixels = with_spot(64, vec![7; 64 * 10 * 4]);
        assert_eq!(pixels.len(), 64 * (10 + SPOT as usize) * 4);
        let pixel = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..][..4];
        assert_eq!([pixel(0, 9), pixel(24, 10 + 24), pixel(0, 10), pixel(24, 10 + 6)], [&[7; 4][..], &[255; 4], &[0; 4], &[0, 0, 0, 191]]);
    }
}
