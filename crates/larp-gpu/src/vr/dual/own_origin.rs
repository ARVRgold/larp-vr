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

/// Most programs that draw the ground take their place in the world from the mesh. These, for ground
/// with beds of leaves and mud on it, rebuild it from the picture like the water: a point relative to
/// the eye, plus an origin that is the middle's. Their patterns lay in the same spot of both
/// pictures, far below the leaves. The mesh is right, so the list stays with the middle, and only
/// the pixel programs read the origin of their eye. (`PS_TexturedDeferred`, from a search through all
/// pixel programs of the title. Of the other families, `PS_DeferredTextured` rebuilds a place too,
/// but only to look up a coarse map.)
///
/// Most have a twin with the same sums for ground that is divided finely near the eye
/// (`MST_DS_TerrainTransform`, the second constant register 501 instead of 500): its mesh hands over
/// the place from the eye already, so there the origin is right as it is. With the eye's own the
/// shell sand of a beach lay twice as near as it is: 22 to 31 px between the eyes, where 11 to 16 are right.
const REBUILD: [u64; 12] = [
    0x492f_c9d3_3448_9efe, 0xa52d_d186_ce2c_6d4b, 0x0b52_8512_ac07_a87f, 0x0219_6e46_730f_685b,
    0x0f87_5cb8_2084_eaae, 0x6db3_3212_7667_280b, 0x6a95_a0dd_f9ce_7d21, 0xfa21_d6e5_49cd_7844,
    // The same ground's `PS_PuddleDetect`.
    0x8660_e982_2ebe_4b62, 0xdbe0_5c1e_82f1_0e1a, 0x7c29_df0d_7759_34be, 0xabc6_a80d_46ed_c294,
];

/// Where such a program has the global constants: the table and the entry of its register b0.
pub(crate) fn global_of(program: &str, used: &[larp_shader::UsedResource]) -> Option<(u8, u32)> {
    use larp_shader::{ResourceType, RootType};
    u64::from_str_radix(program, 16).ok().filter(|p| REBUILD.contains(p))?;
    used.iter()
        .find(|u| u.kind == ResourceType::Cbv && u.root == RootType::Table && u.lower_bound == 0)
        .map(|u| (u.slot, u.table_offset_dwords / 8))
}

/// For the lab: each of these programs can be left alone (`bits` 32, 64, 128), and the constants it
/// gets are told a few times.
#[cfg(feature = "lab")]
pub(crate) fn lab_skips(program: &str) -> bool {
    NOW.set(u64::from_str_radix(program, 16).unwrap_or(0));
    let bit = match NOW.get() {
        0xd4a2_6c61_d22b_c186 => 32,
        0x6a95_a0dd_f9ce_7d21 => 64,
        0x492f_c9d3_3448_9efe => 128,
        _ => return false,
    };
    crate::vr::lab_bits() & bit != 0
}
#[cfg(feature = "lab")]
thread_local! {
    static NOW: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
#[cfg(feature = "lab")]
pub(crate) fn lab_tells(global: &Global) {
    static LAST: std::sync::Mutex<Vec<(u64, std::time::Instant, u32)>> = std::sync::Mutex::new(Vec::new());
    let mut last = LAST.lock().unwrap();
    let program = NOW.get();
    if !last.iter().any(|l| l.0 == program) {
        last.push((program, std::time::Instant::now(), 0));
    }
    let Some(known) = last.iter_mut().find(|l| l.0 == program) else { return };
    // Two in a row, so that both eyes are seen, every five seconds.
    if known.1.elapsed().as_secs() >= 5 {
        (known.1, known.2) = (std::time::Instant::now(), 0);
    }
    if known.2 < 4 {
        known.2 += 1;
        let f: Vec<f32> = global.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        vlog!("[stereo] own origin {program:016x} list {:?}: {:?}", super::stereo_hooks::current_dl_type(), &f[..56]);
    }
}

/// The title's global constants as its programs get them.
pub(crate) const GLOBAL: usize = 480;
pub(crate) type Global = [u8; GLOBAL];
/// The camera's place relative to the origin, and the origin itself with the sign turned.
const CAMERA_AT: usize = 0xB0;
const ORIGIN_AT: usize = 0xC0;

/// The constants with the origin at the camera, for a program that adds it to a point relative to
/// the camera. None if it is there already, as in every mode but native stereo.
pub(crate) fn for_the_eye(mut global: Global) -> Option<Global> {
    let read = |g: &Global, at: usize| -> [f32; 3] {
        std::array::from_fn(|i| f32::from_le_bytes(g[at + i * 4..at + i * 4 + 4].try_into().unwrap()))
    };
    let (off, origin) = (read(&global, CAMERA_AT), read(&global, ORIGIN_AT));
    // Half the distance between two eyes. Anything else is no such pair.
    let far = off.iter().map(|v| v * v).sum::<f32>().sqrt();
    if !(1e-5..0.2).contains(&far) {
        return None;
    }
    for i in 0..3 {
        global[ORIGIN_AT + i * 4..ORIGIN_AT + i * 4 + 4].copy_from_slice(&(origin[i] - off[i]).to_le_bytes());
    }
    Some(global)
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
    fn a_rebuilt_place_is_the_same_from_both_eyes() {
        let middle = [-4149.86_f32, -4480.29, 12.5];
        let point = [-4148.0_f32, -4478.5, 11.0];
        for off in [[0.0283_f32, 0.0137, 0.0], [-0.0283, -0.0137, 0.0]] {
            let mut g = [7u8; GLOBAL];
            for i in 0..3 {
                g[0xB0 + i * 4..0xB4 + i * 4].copy_from_slice(&off[i].to_le_bytes());
                g[0xC0 + i * 4..0xC4 + i * 4].copy_from_slice(&(-middle[i]).to_le_bytes());
            }
            let own = for_the_eye(g).unwrap();
            for i in 0..3 {
                let seen = point[i] - (middle[i] + off[i]);
                let place = seen - f32::from_le_bytes(own[0xC0 + i * 4..0xC4 + i * 4].try_into().unwrap());
                assert!((place - point[i]).abs() < 2e-3, "{place} {}", point[i]);
            }
            assert!(own.iter().zip(&g).enumerate().all(|(i, (a, b))| a == b || (0xC0..0xCC).contains(&i)));
        }
        // The camera is the origin, or this is something else.
        for off in [0.0_f32, 3.0, f32::NAN] {
            let mut g = [0u8; GLOBAL];
            g[0xB0..0xB4].copy_from_slice(&off.to_le_bytes());
            assert!(for_the_eye(g).is_none());
        }
        assert!(global_of("6a95a0ddf9ce7d21", &[]).is_none() && global_of("", &[]).is_none());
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
