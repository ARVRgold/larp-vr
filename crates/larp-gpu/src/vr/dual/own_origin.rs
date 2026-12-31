//! The water in depth.
//!
//! The programs that put the water into the picture rebuild each point from its depth: the camera's
//! position plus the way along the ray. The position they read is the origin the global constants are
//! relative to, and native stereo keeps that in the middle between the eyes for both of them, with
//! the eye's place in the view instead. So foam, waves and the ground under water landed in the same
//! spot of both pictures: far away and flat, right beside sand with its proper depth.
//!
//! The marks on things (blood, dirt, bullet holes) are placed the same way and floated a little above
//! what they are on.
//!
//! For the lists in question the constants move to the eye itself here, as the title has them for a
//! camera that stands there. The picture they describe stays the same. Skinned and moving things
//! can't be drawn with it: the title has worked out their places relative to the middle.
use super::detour::install_call_site_hook;
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::*};

type Mat = [[f32; 4]; 4];

/// The lists drawn that way: 11 is the title's water, sky and transmission, 1 the water's surface,
/// what is under water and the light on the scene, 81 the marks.
static LISTS: [AtomicU64; 2] = [AtomicU64::new(1 << 11 | 1 << 1), AtomicU64::new(1 << (81 - 64))];

/// Where list 81 draws the people and things that carry marks, before it places the marks: they stay
/// with the origin in the middle.
const BODIES_CALL: usize = 0x329_6522;
const BODIES_BYTES: [u8; 5] = [0xE8, 0x09, 0xF1, 0x0B, 0];
static BODIES: AtomicUsize = AtomicUsize::new(0);
thread_local!(static IN_BODIES: Cell<bool> = const { Cell::new(false) });

unsafe extern "system" fn bodies() {
    IN_BODIES.set(true);
    unsafe { core::mem::transmute::<usize, unsafe extern "system" fn()>(BODIES.load(Acquire))() };
    IN_BODIES.set(false);
}

pub(super) fn wanted(list: Option<u32>) -> bool {
    list.is_some_and(|l| l < 128 && LISTS[l as usize / 64].load(Relaxed) >> (l % 64) & 1 == 1)
        && crate::vr::water_depth() == 1
        && !IN_BODIES.get()
}

/// The world matrix, the block of 384 bytes and the origin the title makes its global constants of.
#[repr(C, align(32))]
pub(super) struct Constants {
    pub world: [u8; 64],
    pub block: [u8; 384],
    pub origin: [u8; 16],
}

const VIEW: usize = 0;
const VIEW_BACK: usize = 0x80;
const VIEW_BEFORE: usize = 0x100;

fn get(from: &[u8], at: usize) -> Mat {
    std::array::from_fn(|r| std::array::from_fn(|c| {
        let i = at + r * 16 + c * 4;
        f32::from_le_bytes(from[i..i + 4].try_into().unwrap())
    }))
}

fn put(to: &mut [u8], at: usize, m: &Mat) {
    for (i, v) in m.as_flattened().iter().enumerate() {
        to[at + i * 4..at + i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
}

impl Constants {
    /// Moves the origin by `by` to the eye. `before` is how far the eye of the picture before stood
    /// from the middle, if the block still has the middle's view.
    pub fn to_eye(&mut self, by: [f32; 3], before: Option<[f32; 3]>) {
        let mut world = get(&self.world, 0);
        for (at, by) in world[3].iter_mut().zip(by) {
            *at -= by;
        }
        put(&mut self.world, 0, &world);
        for at in [VIEW, VIEW_BACK] {
            let mut m = get(&self.block, at);
            m[3] = [0.0, 0.0, 0.0, 1.0];
            put(&mut self.block, at, &m);
        }
        // A point relative to the eye is `by` nearer to the old origin's zero.
        let on: [f32; 3] = std::array::from_fn(|i| by[i] - before.map_or(0.0, |b| b[i]));
        let mut m = get(&self.block, VIEW_BEFORE);
        for c in 0..3 {
            m[3][c] += (0..3).map(|r| on[r] * m[r][c]).sum::<f32>();
        }
        put(&mut self.block, VIEW_BEFORE, &m);
    }

    /// Whether the block has the eye's place in its view already.
    pub fn shifted(&self) -> bool {
        get(&self.block, VIEW_BACK)[3][..3].iter().map(|v| v.abs()).sum::<f32>() > 1e-4
    }
}

/// The corners of the picture's near plane in the world, from which the title draws the line where
/// the water meets the lens. It works them out once for the middle; each eye needs its own.
const LENS: usize = 0x291_8D60;
const LENS_BYTES: [u8; 12] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xE8, 0, 0, 0];
const WATER: usize = 0x76B_4600;
static LENS_AT: AtomicUsize = AtomicUsize::new(0);

/// The camera of the title's frame viewport has just become an eye's.
pub(super) unsafe fn lens(base: usize, camera: [f32; 4]) {
    #[repr(C, align(16))]
    struct Vector([f32; 4]);
    if crate::vr::water_depth() != 1 || LENS_AT.load(Acquire) != base {
        return;
    }
    let camera = Vector(camera);
    unsafe {
        let work_out: unsafe extern "system" fn(usize, *const Vector) = core::mem::transmute(base + LENS);
        work_out(base + WATER, &camera);
    }
}

pub(super) unsafe fn install(base: usize) {
    let found = unsafe { core::slice::from_raw_parts((base + LENS) as *const u8, LENS_BYTES.len()) };
    if found == LENS_BYTES {
        LENS_AT.store(base, Release);
        vlog!("[stereo] the water has each eye's own origin");
    } else {
        vlog!("[stereo] WARN the waterline at the lens stays in the middle: other code {found:02x?}");
    }
    match unsafe { install_call_site_hook(base + BODIES_CALL, &BODIES_BYTES, bodies as *const () as usize, &BODIES) } {
        Ok(()) => vlog!("[stereo] marks on things have each eye's own origin"),
        Err(e) => {
            LISTS[1].fetch_and(!(1 << (81 - 64)), Relaxed);
            vlog!("[stereo] WARN marks on things float a little: {e}");
        }
    }
    if let Ok(lists) = std::env::var("LARP_EYE_LISTS") {
        for word in &LISTS {
            word.store(0, Relaxed);
        }
        for l in lists.split(',').filter_map(|l| l.trim().parse::<usize>().ok()).filter(|l| *l < 128) {
            LISTS[l / 64].fetch_or(1 << (l % 64), Relaxed);
        }
        vlog!("[stereo] lists with each eye's own origin: {lists} (at {:p})", &LISTS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(p: [f32; 3], m: &Mat) -> [f32; 3] {
        std::array::from_fn(|c| (0..3).map(|r| p[r] * m[r][c]).sum::<f32>() + m[3][c])
    }

    /// A view turned by `a`, for points relative to an origin the camera stands `off` away from.
    fn view(a: f32, off: [f32; 3]) -> Mat {
        let (s, c) = a.sin_cos();
        let mut m = [[c, 0.0, s, 0.0], [s, 0.0, -c, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let at = times(off, &m);
        for (to, v) in m[3].iter_mut().zip(at) {
            *to = -v;
        }
        m
    }

    #[test]
    fn the_same_point_stays_where_it_is_in_the_picture() {
        let (eye, before) = ([0.03, -0.015, 0.002], [0.029, -0.014, 0.004]);
        let moved = [0.2, 0.1, 0.0]; // the camera's way since the picture before
        let way = |of: [f32; 3]| -> [f32; 3] { std::array::from_fn(|i| of[i] - moved[i]) };
        let p = [2.0, 5.0, -1.2];
        // Once with the eye's place in the views already, once with the middle's.
        for in_view in [true, false] {
            let mut c = Constants { world: [0; 64], block: [7; 384], origin: [0; 16] };
            put(&mut c.world, 0, &[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [2.0, 5.0, -1.2, 1.0]]);
            let none = [0.0; 3];
            put(&mut c.block, VIEW, &view(0.4, if in_view { eye } else { none }));
            put(&mut c.block, VIEW_BEFORE, &view(0.3, way(if in_view { before } else { none })));
            let mut back = [[0.0; 4]; 4];
            back[3][..3].copy_from_slice(if in_view { &eye } else { &none });
            put(&mut c.block, VIEW_BACK, &back);
            assert_eq!(c.shifted(), in_view);
            c.to_eye(eye, (!in_view).then_some(before));
            assert!(!c.shifted());
            let near = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
            let from_eye: [f32; 3] = std::array::from_fn(|i| p[i] - eye[i]);
            assert!(near(get(&c.world, 0)[3][..3].try_into().unwrap(), from_eye));
            assert!(near(times(from_eye, &get(&c.block, VIEW)), times(p, &view(0.4, eye))));
            assert!(near(times(from_eye, &get(&c.block, VIEW_BEFORE)), times(p, &view(0.3, way(before)))));
            // Nothing else in the block changes.
            assert!(c.block[0x40..0x80].iter().chain(&c.block[0xC0..0x100]).chain(&c.block[0x140..]).all(|b| *b == 7));
        }
    }

    #[test]
    fn only_the_water_and_the_marks_move() {
        let moved: Vec<u32> = (0..256).filter(|l| wanted(Some(*l))).collect();
        assert_eq!(moved, [1, 11, 81]);
        assert!(!wanted(None));
        IN_BODIES.set(true);
        assert!(!wanted(Some(81)), "what carries the marks stays");
        IN_BODIES.set(false);
    }
}
