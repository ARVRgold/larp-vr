//! Late Head Warp against the picture it stands in for: a scene drawn from one head pose and warped
//! to another has to look like the scene drawn from the other.
use super::*;
use crate::host::transition;
use crate::vr::{backdrop, late_hands, q_nlerp};

use stereo::{StereoConstants, StereoResources};
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

const SRC: [u32; 2] = [1152, 1072];
const RENDER: [u32; 2] = [668, 622];
const EYE: [u32; 2] = [1068, 1152];
const NEAR: f32 = 0.05;
const T: [f32; 2] = [1.4791, 1.3764];
/// Left, right, up, down tangents of a Quest 3's left eye. The right eye mirrors them.
const VIEW: [f32; 4] = [1.376, 0.839, 0.966, 1.428];
const IPD: f32 = 0.064;

struct Gpu {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    alloc: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    value: std::cell::Cell<u64>,
}
impl Gpu {
    fn new() -> Self {
        unsafe {
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
            let device = device.unwrap();
            let queue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())
                .unwrap();
            let alloc = device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .unwrap();
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
                .unwrap();
            list.Close().unwrap();
            let fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            Self { device, queue, alloc, list, fence, value: Default::default() }
        }
    }
    fn run<R>(&self, record: impl FnOnce(&ID3D12GraphicsCommandList) -> R) -> R {
        unsafe {
            self.alloc.Reset().unwrap();
            self.list.Reset(&self.alloc, None).unwrap();
            let out = record(&self.list);
            self.list.Close().unwrap();
            self.queue.ExecuteCommandLists(&[Some(self.list.cast().unwrap())]);
            let v = self.value.get() + 1;
            self.value.set(v);
            self.queue.Signal(&self.fence, v).unwrap();
            self.fence.SetEventOnCompletion(v, Default::default()).unwrap();
            out
        }
    }
    fn resource(&self, kind: D3D12_HEAP_TYPE, desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let mut out = None;
        unsafe {
            self.device
                .CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() }, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut out)
                .unwrap()
        };
        out.unwrap()
    }
    fn texture(&self, [w, h]: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        self.resource(
            D3D12_HEAP_TYPE_DEFAULT,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: w.into(),
                Height: h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: if state == D3D12_RESOURCE_STATE_RENDER_TARGET {
                    D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET
                } else {
                    D3D12_RESOURCE_FLAG_NONE
                },
                ..Default::default()
            },
            state,
        )
    }
    /// Four bytes a texel.
    fn upload(&self, size: [u32; 2], format: DXGI_FORMAT, texels: &[u32]) -> Arc<ID3D12Resource> {
        let tex = self.texture(size, format, D3D12_RESOURCE_STATE_COPY_DEST);
        self.fill(&tex, 0, texels);
        self.run(|list| unsafe {
            list.ResourceBarrier(&[transition(&tex, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        });
        Arc::new(tex)
    }
    /// A depth with the title's classes beside it, as the title keeps them.
    fn upload_classes(&self, size: [u32; 2], depth: &[u32], classes: &[u8]) -> Arc<ID3D12Resource> {
        let tex = self.texture(size, DXGI_FORMAT_R32G8X24_TYPELESS, D3D12_RESOURCE_STATE_COPY_DEST);
        self.fill(&tex, 0, depth);
        self.fill(&tex, 1, classes);
        self.run(|list| unsafe {
            list.ResourceBarrier(&[transition(&tex, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
        });
        Arc::new(tex)
    }
    fn fill<T: Copy>(&self, tex: &ID3D12Resource, plane: u32, texels: &[T]) {
        let desc = unsafe { tex.GetDesc() };
        let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut bytes = 0;
        unsafe { self.device.GetCopyableFootprints(&desc, plane, 1, 0, Some(&mut fp), None, None, Some(&mut bytes)) };
        let up = self.resource(
            D3D12_HEAP_TYPE_UPLOAD,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: bytes,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_GENERIC_READ,
        );
        unsafe {
            let mut p = std::ptr::null_mut();
            up.Map(0, None, Some(&mut p)).unwrap();
            for (j, row) in texels.chunks_exact(desc.Width as usize).enumerate() {
                let at = p.cast::<u8>().add(j * fp.Footprint.RowPitch as usize).cast::<T>();
                std::ptr::copy_nonoverlapping(row.as_ptr(), at, row.len());
            }
            up.Unmap(0, None);
        }
        self.run(|list| unsafe {
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(tex.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: plane },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::ManuallyDrop::new(Some(up.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: fp },
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        });
    }
    fn read(&self, tex: &ID3D12Resource, [w, h]: [u32; 2]) -> Vec<u32> {
        let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
        let (buf, fp) = self.run(|list| unsafe {
            list.ResourceBarrier(&[transition(tex, rt, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            let out = crate::capture::read_back(&self.device, list, tex).unwrap();
            list.ResourceBarrier(&[transition(tex, D3D12_RESOURCE_STATE_COPY_SOURCE, rt)]);
            out
        });
        let mut out = Vec::with_capacity((w * h) as usize);
        unsafe {
            let mut p = std::ptr::null_mut();
            buf.Map(0, None, Some(&mut p)).unwrap();
            for j in 0..h as usize {
                let at = p.cast::<u8>().add(fp.Offset as usize + j * fp.Footprint.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(at.cast::<u32>(), w as usize));
            }
            buf.Unmap(0, None);
        }
        out
    }
}

#[derive(Clone, Copy)]
struct Head {
    q: XrQuaternionf,
    p: [f32; 3],
}
impl Head {
    fn eye(&self, e: usize) -> [f32; 3] {
        let o = q_rotate(self.q, [if e == 0 { -0.5 } else { 0.5 } * IPD, 0.0, 0.0]);
        std::array::from_fn(|i| self.p[i] + o[i])
    }
    /// A camera at this head, looking `deg` further down.
    fn down(&self, deg: f32) -> Self {
        Self { q: q_mul(self.q, head(0.0, -deg, [0.0; 3]).q), ..*self }
    }
}
fn head(yaw: f32, pitch: f32, p: [f32; 3]) -> Head {
    let (y, w) = (yaw.to_radians() * 0.5).sin_cos();
    let (x, u) = (pitch.to_radians() * 0.5).sin_cos();
    Head {
        q: q_mul(XrQuaternionf { x: 0.0, y, z: 0.0, w }, XrQuaternionf { x, y: 0.0, z: 0.0, w: u }),
        p,
    }
}

/// A room, a post at arm's length and a hand in front of the face: the distance along `dir` and
/// what is there. The pattern is smooth, so an error shows as a shift, not as aliasing.
fn scene(o: [f32; 3], dir: [f32; 3]) -> (f32, [f32; 3], u8) {
    let mut best = (1e9f32, 0u8);
    let mut hit = |t: f32, id: u8| if t > 0.02 && t < best.0 { best = (t, id) };
    let mut slab = |axis: usize, at: f32, id: u8| if dir[axis].abs() > 1e-6 { hit((at - o[axis]) / dir[axis], id) };
    slab(1, -1.6, 1);
    slab(1, 1.4, 2);
    slab(2, -6.0, 3);
    slab(0, -3.0, 4);
    slab(0, 3.0, 5);
    slab(2, 4.0, 6);
    // Upright post, 12 cm across, 0.9 m ahead.
    let (cx, cz, r) = (0.25, -0.9, 0.06);
    let (ox, oz) = (o[0] - cx, o[2] - cz);
    let a = dir[0] * dir[0] + dir[2] * dir[2];
    let b = ox * dir[0] + oz * dir[2];
    let d = b * b - a * (ox * ox + oz * oz - r * r);
    if d > 0.0 { hit((-b - d.sqrt()) / a, 7) }
    // A fist, 40 cm away.
    let c = [o[0] + 0.15, o[1] + 0.2, o[2] + 0.4];
    let a = dir.iter().map(|v| v * v).sum::<f32>();
    let b = c[0] * dir[0] + c[1] * dir[1] + c[2] * dir[2];
    let d = b * b - a * (c.iter().map(|v| v * v).sum::<f32>() - 0.05 * 0.05);
    if d > 0.0 { hit((-b - d.sqrt()) / a, 8) }
    let (t, id) = best;
    let p: [f32; 3] = std::array::from_fn(|i| o[i] + dir[i] * t);
    let k = if id >= 7 { 60.0 } else { 6.0 };
    let base = [[0.45, 0.5, 0.55], [0.55, 0.45, 0.4], [0.75, 0.35, 0.3], [0.2, 0.7, 0.35]][match id { 7 => 2, 8 => 3, i => usize::from(i % 2) }];
    let wave = 0.18 * ((p[0] * k).sin() + (p[1] * k).sin() * 0.7 + (p[2] * k).cos());
    (t, base.map(|v: f32| (v + wave * 0.5).clamp(0.02, 0.98)), id)
}

fn pack(c: [f32; 3]) -> u32 {
    let [r, g, b] = c.map(|v| (v * 255.0 + 0.5) as u32);
    r | g << 8 | b << 16 | 0xff << 24
}
/// `view`: left, right, up, down tangents. Calls back with the pixel's color, view depth and id.
fn draw(h: &Head, e: usize, size: [u32; 2], view: [f32; 4]) -> Vec<(u32, f32, u8)> {
    draw_of(h, e, size, view, scene)
}
fn draw_of(h: &Head, e: usize, size: [u32; 2], view: [f32; 4], scene: impl Fn([f32; 3], [f32; 3]) -> (f32, [f32; 3], u8) + Sync) -> Vec<(u32, f32, u8)> {
    let scene = &scene;
    let o = h.eye(e);
    let mut out = vec![(0, 0.0, 0); (size[0] * size[1]) as usize];
    let rows = size[1].div_ceil(8);
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut((rows * size[0]) as usize).enumerate() {
            s.spawn(move || {
                for (n, px) in part.iter_mut().enumerate() {
                    let (i, j) = (n as u32 % size[0], k as u32 * rows + n as u32 / size[0]);
                    let x = -view[0] + (i as f32 + 0.5) / size[0] as f32 * (view[0] + view[1]);
                    let y = view[2] - (j as f32 + 0.5) / size[1] as f32 * (view[2] + view[3]);
                    // dir.z is -1 in view space, so the hit distance is the view depth.
                    let (t, c, id) = scene(o, q_rotate(h.q, [x, y, -1.0]));
                    *px = (pack(c), t, id);
                }
            });
        }
    });
    out
}
fn eye_view(e: usize) -> [f32; 4] {
    let [l, r, u, d] = VIEW;
    if e == 0 { [l, r, u, d] } else { [r, l, u, d] }
}

struct Pair {
    color: [Arc<ID3D12Resource>; 2],
    guides: Guides,
}
fn drawn(gpu: &Gpu, h: &Head) -> Pair {
    drawn_of(gpu, h, scene)
}
fn drawn_of(gpu: &Gpu, h: &Head, scene: impl Fn([f32; 3], [f32; 3]) -> (f32, [f32; 3], u8) + Sync + Copy) -> Pair {
    let full = [T[0], T[0], T[1], T[1]];
    let color = [0, 1].map(|e| {
        let px: Vec<u32> = draw_of(h, e, SRC, full, scene).iter().map(|p| p.0).collect();
        gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)
    });
    let depth = [0, 1].map(|e| {
        let px: Vec<u32> = draw_of(h, e, RENDER, full, scene).iter().map(|p| (NEAR / p.1).to_bits()).collect();
        gpu.upload(RENDER, DXGI_FORMAT_R32_FLOAT, &px)
    });
    Pair { color, guides: Guides { depth, render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] } }
}
fn constants() -> StereoConstants {
    let ([out_l, in_l, top, bot], [in_r, out_r, ..]) = (eye_view(0), eye_view(1));
    StereoConstants {
        src_w: SRC[0], src_h: SRC[1], rw: RENDER[0], rh: RENDER[1], eye_w: EYE[0], eye_h: EYE[1],
        sx: SRC[0] as f32 / RENDER[0] as f32, sy: SRC[1] as f32 / RENDER[1] as f32,
        near_z: NEAR, far_z: 10_000.0, tw: T[0], th: T[1], clamp_tw: T[0], clamp_th: T[1],
        out_l, in_l, top_l: top, bot_l: bot, in_r, out_r, top_r: top, bot_r: bot,
        rot: [1., 0., 0., 0., 1., 0., 0., 0., 1.], ui_scale: 1.0, gamma_lift: 1.0,
        asw_stale_eye: 2, asw_qr: [0., 0., 0., 1.],
        flags: stereo::F_AER | stereo::F_CATMULL_ROM | stereo::F_DEPTH_INVERTED,
        ..Default::default()
    }
}

/// Mean error and the share of clearly wrong pixels, over what lies inside the drawn picture.
fn compare(got: &[u32], want: &[(u32, f32, u8)], e: usize, from: &Head, now: &Head) -> (f64, f64) {
    let (mut sum, mut bad, mut n) = (0f64, 0u32, 0u32);
    let (view, back) = (eye_view(e), q_conj(from.q));
    for (i, (g, (w, depth, _))) in got.iter().zip(want).enumerate() {
        let (px, py) = ((i as u32 % EYE[0]) as f32 + 0.5, (i as u32 / EYE[0]) as f32 + 0.5);
        let seen = [
            (px / EYE[0] as f32 * (view[0] + view[1]) - view[0]) * depth,
            (view[2] - py / EYE[1] as f32 * (view[2] + view[3])) * depth,
            -depth,
        ];
        let (world, at, eye) = (q_rotate(now.q, seen), now.eye(e), from.eye(e));
        let p = q_rotate(back, [0, 1, 2].map(|k| world[k] + at[k] - eye[k]));
        if (p[0] / p[2]).abs() > T[0] * 0.99 || (p[1] / p[2]).abs() > T[1] * 0.99 {
            continue;
        }
        let d = (0..3).map(|k| ((g >> (8 * k) & 255) as i32 - (w >> (8 * k) & 255) as i32).unsigned_abs()).max().unwrap();
        sum += f64::from(d);
        bad += u32::from(d > 24);
        n += 1;
    }
    (sum / f64::from(n), 100.0 * f64::from(bad) / f64::from(n))
}
fn save(name: &str, px: impl Iterator<Item = u32>) {
    save_of(name, EYE, px);
}
fn save_of(name: &str, [w, h]: [u32; 2], px: impl Iterator<Item = u32>) {
    let Some(dir) = std::env::var_os("LARP_TEST_IMAGES") else { return };
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    px.for_each(|p| out.extend_from_slice(&p.to_le_bytes()[..3]));
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).unwrap();
}

#[test]
#[ignore = "requires D3D12"]
fn the_warped_picture_matches_the_scene_from_the_new_head_pose() {
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let from = head(4.0, -3.0, [0.0; 3]);
    // An in-between picture comes with the depth of a pair drawn a little later.
    let later = head(5.0, -3.5, [-0.012, 0.004, 0.006]);
    let cases = [
        ("still", from),
        ("step", head(4.0, -3.0, [0.03, 0.0, 0.0])),
        ("lean", head(4.0, -3.0, [-0.02, -0.02, -0.05])),
        ("turn", head(-2.0, -1.0, [0.0; 3])),
        ("turn_and_step", head(9.0, -6.0, [0.03, 0.01, -0.02])),
        ("between", head(7.0, -4.0, [-0.04, 0.01, 0.01])),
    ];
    // The same with a camera that looked further down than the head (View Tilt).
    for tilt in [0.0f32, 5.5] {
        let (camera, camera_later) = (from.down(tilt), later.down(tilt));
        let (pair, later_guides) = (drawn(&gpu, &camera), drawn(&gpu, &camera_later).guides);
        let mut base = constants();
        view_tilt::mark(&mut base, tilt.to_radians());
        for (name, now) in cases {
            let (ahead, guides) = if name == "between" { (later, &later_guides) } else { (from, &pair.guides) };
            let want = [0, 1].map(|e| draw(&now, e, EYE, eye_view(e)));
            let mut errors = [[(0.0, 0.0); 2]; 2];
            // Turned only is what a runtime does with a picture that has no depth.
            for (k, moved) in [false, true].into_iter().enumerate() {
                let shift = Shift::new((from.q, moved.then_some(from.p)), (now.q, now.p), IPD, 1.0);
                let mut c = base;
                let (drew, depth) = (moved.then_some(from.p), moved.then_some(ahead.p));
                shift.apply(&mut c, guides, (from.q, drew), (ahead.q, depth), name == "between", IPD, 1.0);
                gpu.run(|list| {
                    warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&guides.depth[0]), None,
                        Some(&guides.depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
                });
                for e in 0..2 {
                    let got = gpu.read(&targets[e], EYE);
                    errors[k][e] = compare(&got, &want[e], e, &camera, &now);
                    save(&format!("{name}-{tilt}-{}-{}", ["turned", "warped"][k], ["L", "R"][e]), got.into_iter());
                }
            }
            for e in 0..2 {
                save(&format!("{name}-truth-{}", ["L", "R"][e]), want[e].iter().map(|p| p.0));
                println!("{name:<14} tilt {tilt} eye {e}: turned only mean {:.2} wrong {:.2}%   warped mean {:.2} wrong {:.2}%",
                    errors[0][e].0, errors[0][e].1, errors[1][e].0, errors[1][e].1);
                let (mean, wrong) = errors[1][e];
                assert!(mean < 1.5 && wrong < 1.2, "{name} tilt {tilt} eye {e}");
                if now.p != from.p {
                    assert!(mean < errors[0][e].0 * 0.4, "{name} tilt {tilt} eye {e} barely moved");
                }
            }
        }
        // Without Late Head Warp the tilt alone has to be undone.
        gpu.run(|list| {
            warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&pair.guides.depth[0]), None,
                Some(&pair.guides.depth[1]), None, None, [&targets[0], &targets[1]], base, 0, 0).unwrap()
        });
        for e in 0..2 {
            let (mean, wrong) = compare(&gpu.read(&targets[e], EYE), &draw(&from, e, EYE, eye_view(e)), e, &camera, &from);
            println!("no late warp   tilt {tilt} eye {e}: mean {mean:.2} wrong {wrong:.2}%");
            assert!(mean < 1.5 && wrong < 1.2, "no late warp, tilt {tilt} eye {e}");
        }
    }
}

/// A fence at half a metre, its posts not quite upright, with a rail that rises; bright sky and a far
/// wall behind it, and a thick post nearer than all.
fn fence(o: [f32; 3], dir: [f32; 3]) -> (f32, [f32; 3], u8) {
    let at = |z: f32| {
        let t = (z - o[2]) / dir[2];
        (t, o[0] + t * dir[0], o[1] + t * dir[1])
    };
    let (t, x, _) = at(-0.4);
    if t > 0.0 && (x - 0.31).abs() < 0.035 {
        return (t, [0.45, 0.4, 0.33], 1);
    }
    let (t, x, y) = at(-0.55);
    let post = (x + 0.06 * y + 10.0).rem_euclid(0.14) < 0.035;
    if t > 0.0 && ((y - 0.18 - 0.1 * x).abs() < 0.03 || (post && y < 0.18 + 0.1 * x)) {
        return (t, [0.2, 0.13, 0.08], 2);
    }
    let (t, x, y) = at(-12.0);
    if t > 0.0 && y < -1.0 {
        return (t, [0.5 + 0.1 * (x * 0.8).sin(), 0.6, 0.45], 3);
    }
    let high = dir[1] / -dir[2];
    (1e3, [0.62 - 0.2 * high, 0.75 - 0.15 * high, 0.9], 4)
}

/// Pixels that show what is nowhere near there, within `by` pixels, nor a mixture of it: torn, not
/// just a soft edge.
fn torn(got: &[u32], want: &[(u32, f32, u8)], by: usize) -> usize {
    let (w, h) = (EYE[0] as usize, EYE[1] as usize);
    let part = |p: u32, k: usize| (p >> (8 * k) & 255) as i32;
    (h / 20..h * 4 / 5)
        .flat_map(|y| (w / 6..w * 5 / 6).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (g, t) = (got[y * w + x], want[y * w + x].0);
            (0..3).any(|k| (part(g, k) - part(t, k)).abs() > 24) && (0..3).any(|k| {
                let near = (y - by..=y + by).flat_map(|j| (x - by..=x + by).map(move |i| part(want[j * w + i].0, k)));
                let (low, high) = near.fold((255, 0), |(a, b), v| (a.min(v), b.max(v)));
                part(g, k) < low - 24 || part(g, k) > high + 24
            })
        })
        .count()
}

/// The search for what the head sees now has to find thin things close by, however fast it moves.
#[test]
#[ignore = "requires D3D12"]
fn a_fence_close_by_stays_whole_when_the_head_moves() {
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let from = head(0.0, 0.0, [0.0; 3]);
    let pair = drawn_of(&gpu, &from, fence);
    let mut wrong = Vec::new();
    for (name, now) in [
        ("still", from),
        ("1 cm", head(0.0, 0.0, [0.01, 0.0, 0.0])),
        ("3 cm", head(0.0, 0.0, [0.03, 0.0, 0.0])),
        ("-6 cm", head(0.0, 0.0, [-0.06, 0.0, 0.0])),
        ("10 cm", head(0.0, 0.0, [0.10, 0.0, 0.0])),
        ("turned", head(4.0, -2.0, [0.05, -0.02, 0.01])),
    ] {
        let mut c = constants();
        Shift::new((from.q, Some(from.p)), (now.q, now.p), IPD, 1.0).apply(&mut c, &pair.guides, (from.q, Some(from.p)), (from.q, Some(from.p)), false, IPD, 1.0);
        gpu.run(|list| {
            warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&pair.guides.depth[0]), None,
                Some(&pair.guides.depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
        });
        for e in 0..2 {
            let (got, want) = (gpu.read(&targets[e], EYE), draw_of(&now, e, EYE, eye_view(e), fence));
            let (mean, share) = compare(&got, &want, e, &from, &now);
            let holes = torn(&got, &want, 3);
            println!("fence {name:<7} eye {e}: mean {mean:.2} wrong {share:.2}% torn {holes}");
            save(&format!("fence-{name}-{}", ["L", "R"][e]), got.into_iter());
            save(&format!("fence-{name}-truth-{}", ["L", "R"][e]), want.iter().map(|p| p.0));
            wrong.push((name, e, holes));
        }
    }
    // Steps too far apart took half of each post away at 10 cm: 33,000. What is left, nobody has seen.
    for (name, e, holes) in wrong {
        assert!(holes < 2000, "{name} eye {e}: torn {holes}");
    }
}

/// A thick post at 45 cm and a railing a metre away behind it, before the sky.
fn railing(o: [f32; 3], dir: [f32; 3]) -> (f32, [f32; 3], u8) {
    let at = |z: f32| {
        let t = (z - o[2]) / dir[2];
        (t, o[0] + t * dir[0], o[1] + t * dir[1])
    };
    let (t, x, y) = at(-0.45);
    if t > 0.0 && (x - 0.02 - 0.05 * y).abs() < 0.09 {
        return (t, [0.45, 0.4, 0.33], 1);
    }
    let (t, x, y) = at(-1.0);
    let post = (x + 0.04 * y + 10.0).rem_euclid(0.16) < 0.05;
    if t > 0.0 && ((y - 0.3 - 0.12 * x).abs() < 0.05 || (post && y < 0.3 + 0.12 * x)) {
        return (t, [0.2 + 0.03 * (x * 90.0).sin(), 0.13, 0.08], 2);
    }
    let high = dir[1] / -dir[2];
    (1e3, [0.62 - 0.2 * high, 0.75 - 0.15 * high, 0.9], 4)
}

/// What comes out from behind a thick post and no eye has seen is a guess, but never the post again.
#[test]
#[ignore = "requires D3D12"]
fn a_guess_beside_a_thick_post_does_not_show_it_again() {
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let from = head(0.0, 0.0, [0.0; 3]);
    let mut pair = drawn_of(&gpu, &from, railing);
    // As soft as the title's pictures are, whose depth is not.
    pair.color = [0, 1].map(|e| {
        let px = draw_of(&from, e, SRC, [T[0], T[0], T[1], T[1]], railing);
        let (w, h) = (SRC[0] as usize, SRC[1] as usize);
        let soft: Vec<u32> = (0..w * h).map(|i| {
            let (x, y) = ((i % w).clamp(1, w - 2), (i / w).clamp(1, h - 2));
            (0..3).fold(0xff << 24, |all, k| all | (0..9).map(|n| px[(y + n / 3 - 1) * w + x + n % 3 - 1].0 >> (8 * k) & 255).sum::<u32>() / 9 << (8 * k))
        }).collect();
        gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &soft)
    });
    let part = |p: u32, k: usize| (p >> (8 * k) & 255) as i32;
    // In the colour of the thick post, with nothing of it near there.
    let left_over = |got: &[u32], want: &[(u32, f32, u8)]| {
        let w = EYE[0] as usize;
        let of_it = |p: u32, by: i32| (0..3).all(|k| (part(p, k) - [115, 102, 84][k]).abs() <= by);
        (w * 200..w * 900).filter(|&i| (4..w - 4).contains(&(i % w)) && of_it(got[i], 6)
            && !(0..81).any(|n| of_it(want[i + (n / 9) * w + n % 9 - 4 * w - 4].0, 6))).count()
    };
    let mut all = Vec::new();
    for (name, x) in [("3 cm", 0.03), ("8 cm", 0.08), ("-8 cm", -0.08)] {
        let now = head(0.0, 0.0, [x, 0.0, 0.0]);
        let mut c = constants();
        Shift::new((from.q, Some(from.p)), (now.q, now.p), IPD, 1.0).apply(&mut c, &pair.guides, (from.q, Some(from.p)), (from.q, Some(from.p)), false, IPD, 1.0);
        gpu.run(|list| {
            warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&pair.guides.depth[0]), None,
                Some(&pair.guides.depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
        });
        for e in 0..2 {
            let (got, want) = (gpu.read(&targets[e], EYE), draw_of(&now, e, EYE, eye_view(e), railing));
            let (share, of_post) = (compare(&got, &want, e, &from, &now).1, left_over(&got, &want));
            println!("railing {name:<6} eye {e}: wrong {share:.2}% torn {} of the post's colour {of_post}", torn(&got, &want, 3));
            save(&format!("railing-{name}-{}", ["L", "R"][e]), got.into_iter());
            save(&format!("railing-{name}-truth-{}", ["L", "R"][e]), want.iter().map(|p| p.0));
            all.push((name, e, of_post));
        }
    }
    for (name, e, of_post) in all {
        assert!(of_post < 20, "{name} eye {e}: {of_post} pixels of the post beside it");
    }
}

/// Sky and leaves behind the front edge of a car's roof, which runs nearly the way the head goes.
fn below_a_roof(o: [f32; 3], dir: [f32; 3]) -> (f32, [f32; 3], u8) {
    let t = (-0.55 - o[2]) / dir[2];
    let (x, y) = (o[0] + t * dir[0], o[1] + t * dir[1]);
    if t > 0.0 && y > 0.2 + 0.08 * x {
        return (t, [0.05, 0.05, 0.05], 1);
    }
    let t = (-15.0 - o[2]) / dir[2];
    if t <= 0.0 {
        return (1e3, [0.3; 3], 3);
    }
    let (x, y) = (o[0] + t * dir[0], o[1] + t * dir[1]);
    if y > 12.0 + 2.0 * (x * 0.4).sin() {
        return (t, [0.6, 0.75, 0.9], 2);
    }
    let v = (x * 9.0 + 2.0 * (y * 3.0).sin()).sin() * (y * 8.0 + 1.5 * (x * 2.0).cos()).sin();
    (t, [0.25 + 0.2 * v, 0.4 + 0.25 * v, 0.15], 2)
}

/// The same with the roof's edge blended into the leaves over one texel of the depth, as the title's
/// own picture has it. The depth has no such texels.
fn below_a_soft_roof(o: [f32; 3], dir: [f32; 3]) -> (f32, [f32; 3], u8) {
    let texel = 2.0 * T[0] / RENDER[0] as f32 * 0.55;
    let at = |k: usize| o[k] + (-0.55 - o[2]) / dir[2] * dir[k];
    let beside = (0.2 + 0.08 * at(0) - at(1)) / texel;
    let (t, c, kind) = below_a_roof(o, dir);
    let share = if kind == 1 || beside > 1.0 { 0.0 } else { 0.7 * (1.0 - beside) };
    (t, c.map(|c| c + (0.05 - c) * share), kind)
}

/// The strip of leaves that comes out from under the roof is not known. It has to look like the
/// leaves beside it: neither streaks nor one color, and without a line of the roof's soft edge.
#[test]
#[ignore = "requires D3D12"]
fn what_comes_out_from_under_a_roof_does_not_streak() {
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let (from, now) = (head(0.0, 0.0, [0.0; 3]), head(0.0, 0.0, [0.05, -0.012, 0.0]));
    let pair = drawn_of(&gpu, &from, below_a_soft_roof);
    let mut c = constants();
    let place = (from.q, Some(from.p));
    Shift::new(place, (now.q, now.p), IPD, 1.0).apply(&mut c, &pair.guides, place, place, false, IPD, 1.0);
    gpu.run(|list| {
        warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&pair.guides.depth[0]), None,
            Some(&pair.guides.depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
    });
    for e in 0..2 {
        let got = gpu.read(&targets[e], EYE);
        let want = draw_of(&now, e, EYE, eye_view(e), below_a_roof);
        save(&format!("roof-{e}"), got.iter().copied());
        save(&format!("roof-{e}-want"), want.iter().map(|p| p.0));
        // How much the green changes from pixel to pixel to the side and down, in the first rows below it.
        let green = |c: u32| (c >> 8 & 255) as i32;
        let mut change = [[0i64; 2]; 2];
        let (mut dark, mut all) = (0, 0);
        for x in 200..EYE[0] as usize - 200 {
            let edge = (0..EYE[1] as usize).rev().find(|y| want[y * EYE[0] as usize + x].2 == 1).unwrap();
            // The leaves are 38 at least, the roof is 13.
            all += 36;
            dark += (edge + 4..edge + 40).filter(|y| green(got[y * EYE[0] as usize + x]) < 34).count();
            for y in edge + 4..edge + 14 {
                let i = y * EYE[0] as usize + x;
                for (n, step) in [1, EYE[0] as usize].into_iter().enumerate() {
                    change[0][n] += i64::from((green(got[i + step]) - green(got[i])).abs());
                    change[1][n] += i64::from((green(want[i + step].0) - green(want[i].0)).abs());
                }
            }
        }
        let share = [0, 1].map(|n| change[0][n] as f64 / change[1][n] as f64);
        let line = dark as f64 / all as f64 * 100.0;
        println!("eye {e}: changes to the side {:.2}, down {:.2} of what they should be, {line:.3} % left of the roof's edge", share[0], share[1]);
        assert!(line < 0.3, "eye {e}: {line}");
        assert!(share.iter().all(|s| (0.6..1.5).contains(s)), "eye {e}: {share:?}");
    }
}

/// A cutscene's picture is a small window: it ends there. One as wide as the view is carried on.
#[test]
#[ignore = "requires D3D12"]
fn only_a_picture_as_wide_as_the_view_is_carried_on_past_its_edge() {
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let (from, now) = (head(0.0, 0.0, [0.0; 3]), head(12.0, 0.0, [0.0; 3]));
    let white = gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &vec![u32::MAX; (SRC[0] * SRC[1]) as usize]);
    let depth = [0, 1].map(|_| gpu.upload(RENDER, DXGI_FORMAT_R32_FLOAT, &vec![(NEAR / 10.0).to_bits(); (RENDER[0] * RENDER[1]) as usize]));
    let guides = Guides { depth, render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] };
    for (size, window, late) in [(T, false, true), ([0.45, 0.42], true, true), (T, false, false), ([0.45, 0.42], true, false)] {
        let mut c = constants();
        (c.tw, c.th, c.clamp_tw, c.clamp_th, c.edge_fade) = (size[0], size[1], size[0], size[1], 0.03);
        Shift::new((from.q, Some(from.p)), (now.q, now.p), IPD, 1.0)
            .apply(&mut c, &guides, (from.q, Some(from.p)), (from.q, Some(from.p)), false, IPD, 1.0);
        if !late {
            c.flags &= !(stereo::F_LATE | stereo::F_LATE_FILL);
            Shift::carry_on(&mut c);
        }
        gpu.run(|list| {
            warp.record(&gpu.device, list, &white, Some(&white), Some(&guides.depth[0]), None,
                Some(&guides.depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
        });
        for e in 0..2 {
            let (got, view) = (gpu.read(&targets[e], EYE), eye_view(e));
            save(&format!("edge-{}-{}-{e}", if late { "late" } else { "plain" }, if window { "window" } else { "whole" }), got.iter().copied());
            // Straight ahead of the drawn head, and past its picture's right and left edges.
            let at = |yaw: f32| {
                let x = ((yaw + 12.0).to_radians().tan() + view[0]) / (view[0] + view[1]) * EYE[0] as f32;
                (0.0..EYE[0] as f32).contains(&x).then(|| {
                    let y = view[2] / (view[2] + view[3]) * EYE[1] as f32;
                    got[(y as u32 * EYE[0] + x as u32) as usize] & 255
                })
            };
            assert_eq!(at(0.0), Some(255));
            if window {
                for yaw in [-40.0, -27.0, 26.0] {
                    assert!(at(yaw).is_none_or(|v| v == 0), "eye {e}: {:?} at {yaw} degrees", at(yaw));
                }
                assert!(at(-23.0).unwrap() < 255, "eye {e}: a hard border");
            } else {
                assert!(got.iter().all(|p| p & 255 > 60), "eye {e}: black beside the picture");
            }
        }
    }
}

#[test]
#[ignore = "requires D3D12"]
fn a_depth_drawn_into_a_corner_of_its_texture_changes_nothing() {
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let (from, now) = (head(4.0, -3.0, [0.0; 3]), head(14.0, -8.0, [0.03, 0.01, -0.02]));
    let mut pair = drawn(&gpu, &from);
    let shown = |warp: &mut StereoResources, pair: &Pair| {
        let mut c = constants();
        Shift::new((from.q, Some(from.p)), (now.q, now.p), IPD, 1.0)
            .apply(&mut c, &pair.guides, (from.q, Some(from.p)), (from.q, Some(from.p)), false, IPD, 1.0);
        let depth = &pair.guides.depth;
        gpu.run(|list| {
            warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&depth[0]), None,
                Some(&depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
        });
        targets.each_ref().map(|t| gpu.read(t, EYE))
    };
    let want = shown(&mut warp, &pair);
    let size = [RENDER[0] + 300, RENDER[1] + 170];
    pair.guides.depth = [0, 1].map(|e| {
        let drew = draw(&from, e, RENDER, [T[0], T[0], T[1], T[1]]);
        // What an earlier, larger picture left around it: something right at the eye.
        let mut px = vec![1f32.to_bits(); (size[0] * size[1]) as usize];
        for (row, part) in px.chunks_mut(size[0] as usize).zip(drew.chunks(RENDER[0] as usize)) {
            row.iter_mut().zip(part).for_each(|(to, from)| *to = (NEAR / from.1).to_bits());
        }
        gpu.upload(size, DXGI_FORMAT_R32_FLOAT, &px)
    });
    let got = shown(&mut warp, &pair);
    for e in 0..2 {
        let off = got[e].iter().zip(&want[e])
            .filter(|(a, b)| (0..3).any(|k| ((*a >> (8 * k) & 255) as i32 - (*b >> (8 * k) & 255) as i32).abs() > 2))
            .count();
        assert!(off < want[e].len() / 5_000, "eye {e}: {off} pixels differ");
    }
}

#[test]
#[ignore = "requires D3D12"]
fn bench_late_warp() {
    let gpu = Gpu::new();
    let eye = [2136u32, 2304];
    let (src, render) = ([2304u32, 2144], [1336u32, 1243]);
    let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
    let mut warp = StereoResources::new(&gpu.device, eye[0], eye[1], render[0], render[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(eye, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let color = gpu.texture(src, DXGI_FORMAT_R8G8B8A8_UNORM, read);
    let full = [T[0], T[0], T[1], T[1]];
    let h = head(0.0, 0.0, [0.0; 3]);
    use late_hands::tests::Wrist;
    let was = Wrist::new([0.12, -0.16, -0.38], [8.0, 6.0, 0.0]);
    let left = Wrist::new([-0.15, -0.20, -0.36], [-8.0, 6.0, 0.0]);
    let [pistol, rifle] = [false, true].map(|rifle| {
    let was = was.rifle(rifle);
    let depth = [0, 1].map(|e| {
        let both = |o, d| {
            let (a, b) = (armed(o, d, &was), armed(o, d, &left));
            if a.0 < b.0 { a } else { b }
        };
        let seen = draw_of(&h, e, render, full, both);
        let px: Vec<u32> = seen.iter().map(|p| (NEAR / p.1).to_bits()).collect();
        // With the title's classes, as in the game.
        let kinds: Vec<u8> = seen.iter().map(|p| if p.2 == 9 { 0x41 } else { 0 }).collect();
        gpu.upload_classes(render, &px, &kinds)
    });
    let guides = Guides { depth, render, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] };
    let mut track = late_hands::Track::default();
    track.pair(1, Wrist::new([0.09, -0.16, -0.38], [8.0, 6.0, 0.0]).rifle(rifle).with(&Wrist::new([-0.18, -0.20, -0.36], [-8.0, 6.0, 0.0])));
    track.pair(2, was.with(&left));
    (guides, track)
    });
    let mut heap = None;
    unsafe {
        gpu.device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut heap).unwrap();
    }
    let heap: ID3D12QueryHeap = heap.unwrap();
    let back = gpu.resource(D3D12_HEAP_TYPE_READBACK, &D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 16, Height: 1, DepthOrArraySize: 1, MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, ..Default::default()
    }, D3D12_RESOURCE_STATE_COPY_DEST);
    let hz = unsafe { gpu.queue.GetTimestampFrequency().unwrap() } as f64;
    let mut base = constants();
    [base.src_w, base.src_h, base.eye_w, base.eye_h] = [src[0], src[1], eye[0], eye[1]];
    base.sharp = 0.4;
    let mut serial = 0u64;
    for (name, step) in [("off", None), ("still", Some(0.0)), ("3 mm", Some(0.003)), ("1 cm", Some(0.01)), ("3 cm", Some(0.03)), ("10 cm", Some(0.10f32)), ("3 cm, generated", Some(-0.03)), ("1 cm, hand 1 cm", Some(0.01)), ("1 cm, hand 7 cm", Some(0.01)), ("generated, hand 7 cm", Some(-0.01)), ("1 cm, rifle, hand 7 cm", Some(0.01)),
        ("1 cm, hand 7 cm ", Some(0.01)), ("1 cm, behind, hand 7 cm", Some(0.01)), ("generated, behind, hand 7 cm", Some(-0.01)), ("1 cm, behind anew, hand 7 cm", Some(0.01))] {
        let between = name.contains("generated");
        let (guides, track) = if name.contains("rifle") { &rifle } else { &pistol };
        let mut c = base;
        [c.rw, c.rh] = render;
        if let Some(m) = step {
            Shift::new((h.q, Some(h.p)), (h.q, [m, 0.0, 0.0]), IPD, 1.0).apply(&mut c, guides, (h.q, Some(h.p)), (h.q, Some(h.p)), between, IPD, 1.0);
        }
        let moved = name.split_once("hand ").and_then(|(_, by)| {
            let by = if by.trim() == "1 cm" { 0.01 } else { 0.07 };
            let now = [Wrist::new([-0.15 + by, -0.20, -0.36], [-8.0, 6.0, 0.0]), Wrist::new([0.12 + by, -0.16, -0.38], [8.0, 6.0, 0.0])];
            let moves = track.moves(now.map(|w| Some(w.grip()))).unwrap();
            track.late(&moves, &late_hands::Picture {
                head: (h.q, h.p), pair: (h.q, h.p), tilt: 0.0, scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T, between: between.then_some(0.5), jitter: [[0.0; 2]; 2], backdrop: name.contains("behind"),
            })
        });
        let mut ms = Vec::new();
        for _ in 0..60 {
            warp.late_hands = moved.as_ref().map(|m| late_hands::Late { words: m.words.clone() });
            let real = name.contains("behind").then_some([&color, &color]);
            (warp.pair_drawn, warp.behind) = (0, None);
            if real.is_some() {
                serial += u64::from(name.contains("anew") || serial == 0);
                let at = |x: f32| [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x + 0.01 * (serial % 2) as f32, 0.0, 0.0, 1.0]];
                let scene = backdrop::Scene { cameras: [at(-0.032), at(0.032)], rides: None, tilt: 0.0, scale: 1.0, spacing: IPD, view: T };
                (warp.pair_drawn, warp.behind) = (serial, Some(backdrop::Shown { scene, between: between.then_some(0.5) }));
            }
            gpu.run(|list| unsafe {
                list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                warp.record(&gpu.device, list, &color, Some(&color), Some(&guides.depth[0]), None, Some(&guides.depth[1]), None, real,
                    [&targets[0], &targets[1]], c, 0, 0).unwrap();
                list.EndQuery(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                list.ResolveQueryData(&heap, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &back, 0);
            });
            unsafe {
                let mut p = std::ptr::null_mut();
                back.Map(0, None, Some(&mut p)).unwrap();
                let t = std::slice::from_raw_parts(p.cast::<u64>(), 2);
                ms.push((t[1] - t[0]) as f64 / hz * 1000.0);
                back.Unmap(0, None);
            }
        }
        ms.sort_by(f64::total_cmp);
        println!("BENCH both eyes, {name:<20}: {:.3} ms", ms[30]);
    }
}

/// A hand with a pistol and its forearm at `on`, in front of the room: boxes, so that their sides
/// show whether they turned.
fn armed(o: [f32; 3], dir: [f32; 3], on: &late_hands::tests::Wrist) -> (f32, [f32; 3], u8) {
    boxed(o, dir, on, 0..3)
}
fn boxed(o: [f32; 3], dir: [f32; 3], on: &late_hands::tests::Wrist, which: std::ops::Range<usize>) -> (f32, [f32; 3], u8) {
    let mut best = scene(o, dir);
    for (n, (map, half)) in on.boxes().into_iter().enumerate().filter(|(n, _)| which.contains(n)) {
        // Into the box's own axes.
        let (at, way) = (map.back(o), map.turned_back(dir));
        let (mut near, mut far, mut side) = (0.02f32, best.0, 0usize);
        for i in 0..3 {
            let w = if way[i].abs() < 1e-7 { 1e-7 } else { way[i] };
            let (a, b) = ((-half[i] - at[i]) / w, (half[i] - at[i]) / w);
            if a.min(b) > near { (near, side) = (a.min(b), i); }
            far = far.min(a.max(b));
        }
        if near < far && near > 0.02 {
            let p: [f32; 3] = std::array::from_fn(|i| at[i] + way[i] * near);
            let wave = 0.12 * ((p[0] * 90.0).sin() + (p[1] * 90.0).sin() + (p[2] * 90.0).cos());
            let base = [[0.8, 0.55, 0.4], [0.85, 0.6, 0.45], [0.25, 0.3, 0.4]][n];
            best = (near, base.map(|v: f32| (v + 0.08 * side as f32 + wave * 0.5).clamp(0.02, 0.98)), 9);
        }
    }
    best
}

/// The same hand just before the frame of a car's window, which goes across the picture.
fn at_a_frame(o: [f32; 3], dir: [f32; 3], on: &late_hands::tests::Wrist) -> (f32, [f32; 3], u8) {
    let (hand, mut best) = (armed(o, dir, on), (1e9f32, 0usize));
    // A bar 5 cm high and 4 cm deep, 47 cm away.
    let (low, high) = ([-3.0, -0.145, -0.51], [3.0, -0.095, -0.47]);
    let (mut near, mut far, mut side) = (0.02f32, 1e9f32, 0usize);
    for i in 0..3 {
        let w = if dir[i].abs() < 1e-7 { 1e-7 } else { dir[i] };
        let (a, b) = ((low[i] - o[i]) / w, (high[i] - o[i]) / w);
        if a.min(b) > near { (near, side) = (a.min(b), i); }
        far = far.min(a.max(b));
    }
    if near < far { best = (near, side); }
    if best.0 >= hand.0 {
        return hand;
    }
    let p: [f32; 3] = std::array::from_fn(|i| o[i] + dir[i] * best.0);
    let wave = 0.10 * ((p[0] * 50.0).sin() + (p[1] * 90.0).sin());
    (best.0, [0.62, 0.15, 0.2].map(|v: f32| (v + 0.1 * best.1 as f32 + wave).clamp(0.02, 0.98)), 7)
}

/// A hand close to something moves alone, if the depth has the title's classes.
#[test]
#[ignore = "requires D3D12"]
fn what_the_hand_comes_close_to_stays() {
    use late_hands::tests::Wrist;
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let from = head(4.0, -3.0, [0.0; 3]);
    let full = [T[0], T[0], T[1], T[1]];
    let was = Wrist::new([0.08, -0.13, -0.32], [4.0, 6.0, 0.0]);
    let color = [0, 1].map(|e| {
        let px: Vec<u32> = draw_of(&from, e, SRC, full, |o, d| at_a_frame(o, d, &was)).iter().map(|p| p.0).collect();
        gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)
    });
    let seen = [0, 1].map(|e| draw_of(&from, e, RENDER, full, |o, d| at_a_frame(o, d, &was)));
    let plain = seen.each_ref().map(|s| {
        let px: Vec<u32> = s.iter().map(|p| (NEAR / p.1).to_bits()).collect();
        (gpu.upload(RENDER, DXGI_FORMAT_R32_FLOAT, &px), px)
    });
    // The frame as part of the car, and as the player's own leg.
    let [marked, leg] = [0x42u8, 0x41].map(|frame| [0, 1].map(|e| {
        let kinds: Vec<u8> = seen[e].iter().map(|p| match p.2 { 9 => 0x41, 7 => frame, _ => 0x04 }).collect();
        gpu.upload_classes(RENDER, &plain[e].1, &kinds)
    }));
    let guides = Guides { depth: plain.map(|p| p.0), render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] };
    let mut track = late_hands::Track::default();
    track.pair(1, was.roomy(0.06));
    track.pair(2, was.roomy(0.06));
    for (name, share, now) in [("along", 0.2, Wrist::new([0.15, -0.13, -0.32], [4.0, 6.0, 0.0])), ("away", 0.7, Wrist::new([0.05, -0.19, -0.30], [8.0, -2.0, 0.0]))] {
        let mut wrong = [[0.0; 2]; 4];
        // The last: as the other hand, the one on a rod.
        for (k, depth) in [&guides.depth, &marked, &leg, &leg].into_iter().enumerate() {
            if k >= 2 {
                let bar = vec![late_hands::Limb { ends: [[-3.0, -0.12, -0.49], [3.0, -0.12, -0.49]], thick: [0.03; 2] }];
                let (left, body) = if k == 2 { (Vec::new(), bar) } else { (bar, Vec::new()) };
                was.worn_beside(&mut track, 3 + k as u64, left, body);
            } else {
                track.pair(2 + 2 * k as u64, was.roomy(0.06));
            }
            let mut c = constants();
            Shift::new((from.q, Some(from.p)), (from.q, from.p), IPD, 1.0).apply(&mut c, &guides, (from.q, Some(from.p)), (from.q, Some(from.p)), false, IPD, 1.0);
            let shown = late_hands::Picture { head: (from.q, from.p), pair: (from.q, from.p), tilt: 0.0, scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T, between: None, jitter: [[0.0; 2]; 2], backdrop: false };
            let moves = track.moves([None, Some(now.grip())]).unwrap();
            warp.late_hands = Some(track.late(&moves, &shown).unwrap());
            gpu.run(|list| {
                warp.record(&gpu.device, list, &color[0], Some(&color[1]), Some(&depth[0]), None, Some(&depth[1]), None, None, [&targets[0], &targets[1]], c, 0, 0).unwrap()
            });
            for e in 0..2 {
                let want = draw_of(&from, e, EYE, eye_view(e), |o, d| at_a_frame(o, d, &now));
                let got = gpu.read(&targets[e], EYE);
                // The head is still: what shows the frame before and after shows it all along. Right
                // beside the hand it may be made up, and its own edge has steps.
                let then = draw_of(&from, e, EYE, eye_view(e), |o, d| at_a_frame(o, d, &was));
                let off = |a: u32, b: u32| (0..3).any(|i| ((a >> (8 * i)) & 255).abs_diff((b >> (8 * i)) & 255) > 24);
                let row = 4 * EYE[0] as usize;
                let clear = |s: &[(u32, f32, u8)], i: usize| [i - row, i - 14, i, i + 14, i + row].iter().all(|k| s[*k].2 == 7);
                let frame: Vec<bool> = (row..got.len() - row).filter(|i| clear(&want, *i) && clear(&then, *i)).map(|i| off(got[i], want[i].0)).collect();
                wrong[k][e] = 100.0 * frame.iter().filter(|b| **b).count() as f32 / frame.len() as f32;
                save(&format!("frame-{name}-{}-{}", ["all", "people", "leg", "other"][k], ["L", "R"][e]), got.into_iter());
                save(&format!("frame-{name}-truth-{}", ["L", "R"][e]), want.iter().map(|p| p.0));
            }
        }
        println!("{name}: {:.2?}% of the frame wrong without classes, {:.2?}% with, {:.2?}% of a leg, {:.2?}% of the other hand", wrong[0], wrong[1], wrong[2], wrong[3]);
        for e in 0..2 {
            assert!(wrong[0][e] > 1.0 && wrong[1][e] < share * wrong[0][e] && (2..4).all(|k| wrong[k][e] < share.max(0.5) * wrong[0][e]), "{name} eye {e}");
        }
    }
}

/// Late Hands against the picture it stands in for: hands drawn at one place and shown at another.
#[test]
#[ignore = "requires D3D12"]
fn the_hand_is_shown_where_the_controller_is_now() {
    use late_hands::tests::Wrist;
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let from = head(4.0, -3.0, [0.0; 3]);
    for (rifle, tilt) in [(false, 0.0f32), (false, 5.5), (true, 0.0)] {
        let thing = if rifle { "rifle-" } else { "" };
        let [was, before] = if rifle {
            // All of the stock is in the picture, close by.
            [Wrist::new([0.05, -0.14, -0.44], [4.0, 2.0, 0.0]), Wrist::new([0.01, -0.15, -0.44], [8.0, 0.0, 0.0])]
        } else {
            [Wrist::new([0.12, -0.16, -0.38], [8.0, 6.0, 0.0]), Wrist::new([0.08, -0.17, -0.38], [12.0, 3.0, 0.0])]
        }.map(|w| w.rifle(rifle));
        let camera = from.down(tilt);
        let full = [T[0], T[0], T[1], T[1]];
        let shot = |on: &Wrist| {
            let color = [0, 1].map(|e| {
                let px: Vec<u32> = draw_of(&camera, e, SRC, full, |o, d| armed(o, d, on)).iter().map(|p| p.0).collect();
                gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)
            });
            let depth = [0, 1].map(|e| {
                let px: Vec<u32> = draw_of(&camera, e, RENDER, full, |o, d| armed(o, d, on)).iter().map(|p| (NEAR / p.1).to_bits()).collect();
                gpu.upload(RENDER, DXGI_FORMAT_R32_FLOAT, &px)
            });
            Pair { color, guides: Guides { depth, render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] } }
        };
        let pair = shot(&was);
        // As the frame generators do it with a hand they lose: half the one, half the other.
        let made_up = [0, 1].map(|e| {
            let [a, b] = [&before, &was].map(|on| draw_of(&camera, e, SRC, full, |o, d| armed(o, d, on)));
            let half = |a: u32, b: u32| (0..4).fold(0, |c, i| c | ((((a >> (8 * i)) & 255) + ((b >> (8 * i)) & 255)) / 2) << (8 * i));
            let px: Vec<u32> = a.iter().zip(&b).map(|(a, b)| half(a.0, b.0)).collect();
            gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)
        });
        for (name, now, at) in [
            ("aside", Wrist::new([0.17, -0.16, -0.38], [8.0, 6.0, 0.0]), from),
            ("swung", Wrist::new([0.02, -0.10, -0.42], [22.0, 14.0, 5.0]), from),
            ("raised_and_stepped", Wrist::new([0.10, -0.08, -0.36], [2.0, 0.0, -8.0]), head(9.0, -6.0, [0.03, 0.01, -0.02])),
            ("between", Wrist::new([0.17, -0.13, -0.38], [5.0, 8.0, 0.0]), from),
            // A revolver thrown shut: more of it comes into sight than the picture has.
            ("flicked", Wrist::new([0.12, -0.15, -0.38], [58.0, 6.0, 0.0]), from),
        ] {
            let (between, now) = (name == "between", now.rifle(rifle));
            let picture = if between { &made_up } else { &pair.color };
            let mut track = late_hands::Track::default();
            track.pair(1, before.hands());
            track.pair(2, was.hands());
            let mut c = constants();
            view_tilt::mark(&mut c, tilt.to_radians());
            let shift = Shift::new((from.q, Some(from.p)), (at.q, at.p), IPD, 1.0);
            shift.apply(&mut c, &pair.guides, (from.q, Some(from.p)), (from.q, Some(from.p)), between, IPD, 1.0);
            let shown = late_hands::Picture {
                head: (from.q, from.p), pair: (from.q, from.p), tilt: tilt.to_radians(), scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T,
                between: between.then_some(0.5), jitter: [[0.0; 2]; 2], backdrop: false,
            };
            let mut errors = [[(0.0, 0.0); 2]; 2];
            for (k, on) in [false, true].into_iter().enumerate() {
                let moves = track.moves([None, Some(now.grip())]).unwrap();
                warp.late_hands = on.then(|| track.late(&moves, &shown).unwrap());
                gpu.run(|list| {
                    warp.record(&gpu.device, list, &picture[0], Some(&picture[1]), Some(&pair.guides.depth[0]), None,
                        Some(&pair.guides.depth[1]), None, Some([&pair.color[0], &pair.color[1]]), [&targets[0], &targets[1]], c, 0, 0).unwrap()
                });
                for e in 0..2 {
                    let want = draw_of(&at, e, EYE, eye_view(e), |o, d| armed(o, d, &now));
                    let got = gpu.read(&targets[e], EYE);
                    errors[k][e] = compare(&got, &want, e, &camera, &at);
                    save(&format!("hand-{thing}{name}-{tilt}-{}-{}", ["old", "late"][k], ["L", "R"][e]), got.into_iter());
                    save(&format!("hand-{thing}{name}-truth-{}", ["L", "R"][e]), want.iter().map(|p| p.0));
                }
            }
            for e in 0..2 {
                println!("{thing}{name:<20} tilt {tilt} eye {e}: drawn mean {:.2} wrong {:.2}%   late mean {:.2} wrong {:.2}%",
                    errors[0][e].0, errors[0][e].1, errors[1][e].0, errors[1][e].1);
            }
            // Most of what a flick brings into sight no picture has yet: the hand is where it should be,
            // but not all of it is right.
            let most = match name { "flicked" => 2.4, "raised_and_stepped" => 1.25, _ => 0.6 };
            for e in 0..2 {
                assert!(errors[1][e].1 < errors[0][e].1 * most, "{thing}{name} tilt {tilt} eye {e}");
            }
        }
    }
}

/// One eye's picture and its depth.
type Shot = (Vec<(u32, f32, u8)>, Vec<(u32, f32, u8)>);
fn shot_of(h: &Head, scene: impl Fn([f32; 3], [f32; 3]) -> (f32, [f32; 3], u8) + Sync + Copy) -> [Shot; 2] {
    let full = [T[0], T[0], T[1], T[1]];
    [0, 1].map(|e| (draw_of(h, e, SRC, full, scene), draw_of(h, e, RENDER, full, scene)))
}
impl Gpu {
    /// The pair as the title gives it, 9 being the player.
    fn given(&self, s: &[Shot; 2]) -> Pair {
        let depth = s.each_ref().map(|(_, px)| {
            let kinds: Vec<u8> = px.iter().map(|p| if p.2 == 9 { 0x41 } else { 0 }).collect();
            self.upload_classes(RENDER, &px.iter().map(|p| (NEAR / p.1).to_bits()).collect::<Vec<_>>(), &kinds)
        });
        let color = s.each_ref().map(|s| self.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &s.0.iter().map(|p| p.0).collect::<Vec<_>>()));
        Pair { color, guides: Guides { depth, render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] } }
    }
}
fn cameras(h: &Head) -> [[[f32; 4]; 4]; 2] {
    [0, 1].map(|e| {
        let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| q_rotate(h.q, v)).map(|v| [v[0], v[1], v[2], 0.0]);
        let p = h.eye(e);
        [x, y, z, [p[0], p[1], p[2], 1.0]]
    })
}

/// Beside a hand that hardly moves is what is there now, not what was there when it came: a shadow
/// went on, or the water did.
#[test]
#[ignore = "requires D3D12"]
fn beside_a_still_hand_is_what_is_there_now() {
    use late_hands::tests::Wrist;
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let h = head(2.0, -2.0, [0.0; 3]);
    let hand = |by: f32| Wrist::new([0.10 + by, -0.16 + 0.6 * by, -0.38], [9.0, 6.0, 0.0]);
    // In the shadow until the hand is there.
    let lit = |on: Wrist, light: f32| move |o: [f32; 3], d: [f32; 3]| {
        let (t, c, id) = armed(o, d, &on);
        (t, if id == 9 { c } else { c.map(|v| v * light) }, id)
    };
    let away = Wrist::new([0.34, -0.42, -0.30], [0.0, -20.0, 0.0]);
    let pairs: Vec<(Wrist, f32)> = vec![(away, 0.3), (hand(0.0), 0.3), (hand(0.002), 1.0), (hand(-0.001), 1.0), (hand(0.001), 1.0)];
    let mut most = 0.0f64;
    // The ones in the middle go well aside, so that what was hidden behind the hand comes out. Before the
    // last ones nobody had seen what is there without it.
    for (k, (between, by, seen)) in [(false, 0.004, true), (true, 0.004, true), (false, 0.05, true), (true, 0.05, true), (false, 0.004, false), (true, 0.004, false)].into_iter().enumerate() {
        let mut track = late_hands::Track::default();
        let now = hand(by);
        warp.forget_behind();
        for (n, (on, light)) in pairs.iter().enumerate().skip(if seen { 0 } else { 1 }) {
            let pair = gpu.given(&shot_of(&h, &lit(*on, *light)));
            on.worn(&mut track, 1 + n as u64, Vec::new());
            let t = (between && n + 1 == pairs.len()).then_some(0.5);
            let mut c = constants();
            Shift::new((h.q, Some(h.p)), (h.q, h.p), IPD, 1.0).apply(&mut c, &pair.guides, (h.q, Some(h.p)), (h.q, Some(h.p)), t.is_some(), IPD, 1.0);
            let shown = late_hands::Picture {
                head: (h.q, h.p), pair: (h.q, h.p), tilt: 0.0, scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T,
                between: t, jitter: [[0.0; 2]; 2], backdrop: true,
            };
            let moves = track.moves([None, Some(now.grip())]).unwrap();
            warp.late_hands = Some(track.late(&moves, &shown).unwrap());
            warp.pair_drawn = 1 + n as u64 + 10 * k as u64;
            let scene = backdrop::Scene { cameras: cameras(&h), rides: None, tilt: 0.0, scale: 1.0, spacing: IPD, view: T };
            warp.behind = Some(backdrop::Shown { scene, between: t });
            gpu.run(|list| {
                warp.record(&gpu.device, list, &pair.color[0], Some(&pair.color[1]), Some(&pair.guides.depth[0]), None,
                    Some(&pair.guides.depth[1]), None, Some([&pair.color[0], &pair.color[1]]), [&targets[0], &targets[1]], c, 0, 0).unwrap()
            });
        }
        for (e, target) in targets.iter().enumerate() {
            let got = gpu.read(target, EYE);
            let want = draw_of(&h, e, EYE, eye_view(e), &lit(now, 1.0));
            let (w, rows) = (EYE[0] as i32, EYE[1] as i32);
            let is_hand = |x: i32, y: i32| (0..w).contains(&x) && (0..rows).contains(&y) && want[(y * w + x) as usize].2 == 9;
            let around = |x: i32, y: i32, r: i32| (0..8).any(|k| { let a = k as f32 * 0.785; is_hand(x + (a.cos() * r as f32) as i32, y + (a.sin() * r as f32) as i32) });
            // Not its soft edge, but all that is close.
            let places: Vec<i32> = (0..w * rows).filter(|i| { let (x, y) = (i % w, i / w); !is_hand(x, y) && !around(x, y, 2) && !around(x, y, 1) && (3..[16, 60][usize::from(by > 0.02)]).any(|r| around(x, y, r)) }).collect();
            let light = |px: u32| (0..3).map(|k| (px >> (8 * k)) & 255).sum::<u32>();
            let wrong = places.iter().filter(|i| { let (g, w) = (light(got[**i as usize]), light(want[**i as usize].0)); 10 * g < 6 * w || 10 * w < 6 * g }).count();
            most = most.max(wrong as f64 / places.len() as f64);
            println!("STILL seen {seen:<5} aside {by:<5} between {between:<5} eye {e}: {wrong} of {} pixels beside the hand are old", places.len());
            save(&format!("still-{k}-{}", ["L", "R"][e]), got.iter().copied());
            save(&format!("still-{k}-{}-want", ["L", "R"][e]), want.iter().map(|p| p.0));
        }
    }
    assert!(most < 0.01, "{most}");
}

/// What a hand leaves is what the pair before saw there, and nothing beside a hand goes along with it.
#[test]
#[ignore = "requires D3D12"]
fn behind_a_hand_is_what_was_seen_there_before() {
    use late_hands::tests::Wrist;
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let full = [T[0], T[0], T[1], T[1]];
    let shot = |h: &Head, on: &Wrist| shot_of(h, |o, d| armed(o, d, on));
    let colors = |px: [&[(u32, f32, u8)]; 2]| px.map(|px| gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px.iter().map(|p| p.0).collect::<Vec<_>>()));
    let given = |s: &[Shot; 2]| gpu.given(s);
    let (first, second) = (head(1.0, -2.0, [-0.02, 0.0, 0.01]), head(4.0, -3.0, [0.0; 3]));
    let middle = Head { q: q_nlerp(first.q, second.q, 0.5), p: std::array::from_fn(|i| 0.5 * (first.p[i] + second.p[i])) };
    let (before, was) = (Wrist::new([0.02, -0.17, -0.38], [12.0, 3.0, 0.0]), Wrist::new([0.12, -0.16, -0.38], [8.0, 6.0, 0.0]));
    // Long before it hung down.
    let (start, down) = (head(-1.0, -1.0, [-0.03, 0.0, 0.02]), Wrist::new([0.34, -0.42, -0.30], [0.0, -20.0, 0.0]));
    let shots = [shot(&start, &down), shot(&first, &before), shot(&second, &was)];
    let pairs = shots.each_ref().map(&given);
    // As the frame generators do it: half see-through, and what is beside the hand dragged along.
    let made_up = [0, 1].map(|e| {
        let [a, b] = [&before, &was].map(|on| draw_of(&middle, e, SRC, full, |o, d| armed(o, d, on)));
        let half = |a: u32, b: u32| (0..4).fold(0, |c, i| c | ((((a >> (8 * i)) & 255) + ((b >> (8 * i)) & 255)) / 2) << (8 * i));
        let of_hand: Vec<bool> = a.iter().zip(&b).map(|(a, b)| a.2 == 9 || b.2 == 9).collect();
        let (w, h) = (SRC[0] as i32, SRC[1] as i32);
        let hand_at = |x: i32, y: i32| (0..w).contains(&x) && (0..h).contains(&y) && of_hand[(y * w + x) as usize];
        let px: Vec<(u32, f32, u8)> = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            let near = [(18, 0), (-18, 0), (0, 18), (0, -18), (12, 12), (-12, 12), (12, -12), (-12, -12), (8, 0), (-8, 0), (0, 8), (0, -8)].iter().any(|(a, b)| hand_at(x + a, y + b));
            let from = if near && !hand_at(x, y) { y * w + (x - 12).max(0) } else { i } as usize;
            (half(a[from].0, b[from].0), 0.0, 0)
        }).collect();
        px
    });
    let made_up = colors(made_up.each_ref().map(|p| &p[..]));
    let mut worst = 0.0f64;
    for (name, now, at, between) in [
        ("aside", Wrist::new([0.19, -0.16, -0.38], [8.0, 6.0, 0.0]), second, false),
        ("up_and_a_step", Wrist::new([0.14, -0.08, -0.36], [2.0, 0.0, -8.0]), head(7.0, -5.0, [0.02, 0.01, -0.02]), false),
        ("between", Wrist::new([0.10, -0.15, -0.38], [9.0, 6.0, 0.0]), middle, true),
        ("between_far", Wrist::new([0.18, -0.12, -0.38], [5.0, 8.0, 0.0]), head(6.0, -4.0, [0.015, 0.0, -0.01]), true),
    ] {
        let mut got: [Vec<Vec<u32>>; 2] = Default::default();
        for (k, on) in [false, true].into_iter().enumerate() {
            let mut track = late_hands::Track::default();
            for (n, (pair, (h, w))) in pairs.iter().zip([(&start, &down), (&first, &before), (&second, &was)]).enumerate() {
                w.worn(&mut track, 1 + n as u64, Vec::new());
                let drawn = if n == 2 && between { &middle } else { h };
                let (to, picture) = if n < 2 { (h, &pair.color) } else { (&at, if between { &made_up } else { &pair.color }) };
                let t = (n == 2 && between).then_some(0.5);
                let mut c = constants();
                Shift::new((drawn.q, Some(drawn.p)), (to.q, to.p), IPD, 1.0).apply(&mut c, &pair.guides, (drawn.q, Some(drawn.p)), (h.q, Some(h.p)), t.is_some(), IPD, 1.0);
                let shown = late_hands::Picture {
                    head: (drawn.q, drawn.p), pair: (h.q, h.p), tilt: 0.0, scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T,
                    between: t, jitter: [[0.0; 2]; 2], backdrop: on,
                };
                // The first one moves a little as well, as a hand always does.
                let hand = match n { 0 => Wrist::new([0.34, -0.415, -0.30], [0.0, -20.0, 0.0]), 1 => Wrist::new([0.025, -0.17, -0.38], [12.0, 3.0, 0.0]), _ => now };
                let moves = track.moves([None, Some(hand.grip())]).unwrap();
                warp.late_hands = Some(track.late(&moves, &shown).unwrap());
                warp.pair_drawn = 1 + n as u64 + 3 * k as u64;
                let scene = backdrop::Scene { cameras: cameras(h), rides: None, tilt: 0.0, scale: 1.0, spacing: IPD, view: T };
                warp.behind = on.then_some(backdrop::Shown { scene, between: t });
                gpu.run(|list| {
                    warp.record(&gpu.device, list, &picture[0], Some(&picture[1]), Some(&pair.guides.depth[0]), None,
                        Some(&pair.guides.depth[1]), None, Some([&pair.color[0], &pair.color[1]]), [&targets[0], &targets[1]], c, 0, 0).unwrap()
                });
            }
            got[k] = targets.iter().map(|t| gpu.read(t, EYE)).collect();
        }
        for e in 0..2 {
            let want = draw_of(&at, e, EYE, eye_view(e), |o, d| armed(o, d, &now));
            let off = |a: u32, b: u32| (0..3).map(|k| ((a >> (8 * k)) & 255).abs_diff((b >> (8 * k)) & 255)).max().unwrap();
            // Where it makes a difference to the background.
            let places: Vec<usize> = (0..want.len()).filter(|i| want[*i].2 != 9 && off(got[0][e][*i], got[1][e][*i]) > 4).collect();
            assert!(places.len() > 1000, "{name} eye {e}: it makes no difference");
            let wrong = [0, 1].map(|k| 100.0 * places.iter().filter(|i| off(got[k][e][**i], want[**i].0) > 24).count() as f64 / places.len() as f64);
            println!("BEHIND {name:<14} eye {e}: {} pixels, without {:.2}% of them wrong, with {:.2}%", places.len(), wrong[0], wrong[1]);
            for (k, got) in got.iter().enumerate() {
                save(&format!("behind-{name}-{}-{}", ["off", "on"][k], ["L", "R"][e]), got[e].iter().copied());
            }
            save(&format!("behind-{name}-truth-{}", ["L", "R"][e]), want.iter().map(|p| p.0));
            worst = worst.max(wrong[1] / wrong[0]);
        }
    }
    assert!(worst < 0.3, "{worst}");
}

/// An arm stretched out ahead, its elbow in the picture as well. Its flesh is thicker than the lines
/// along its bones say, most of all before the elbow. Of colors that nothing else has, in rings and with
/// a side that is lit.
fn reaching(o: [f32; 3], dir: [f32; 3], on: &late_hands::tests::Wrist, shoulder: [f32; 3]) -> (f32, [f32; 3], u8) {
    let mut best = boxed(o, dir, on, 1..2);
    let off = |p: [f32; 3], a: [f32; 3], b: [f32; 3], thick: &dyn Fn(f32) -> f32| {
        let (way, d): ([f32; 3], [f32; 3]) = (std::array::from_fn(|i| b[i] - a[i]), std::array::from_fn(|i| p[i] - a[i]));
        let dot = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| a[i] * b[i]).sum::<f32>();
        let s = (dot(d, way) / dot(way, way)).clamp(0.0, 1.0);
        let apart = std::array::from_fn(|i| d[i] - s * way[i]);
        dot(apart, apart).sqrt() - thick(s)
    };
    let fore = |s: f32| if s < 0.35 { 0.066 + 0.03 * s } else { 0.0765 - 0.055 * (s - 0.35) };
    let long = dir.iter().map(|v| v * v).sum::<f32>().sqrt();
    let mut t = 0.05;
    for _ in 0..60 {
        let p: [f32; 3] = std::array::from_fn(|i| o[i] + dir[i] * t);
        let near = off(p, on.elbow(), on.at(), &fore).min(off(p, shoulder, on.elbow(), &|_| 0.066));
        if near < 0.0004 || t > best.0.min(1.0) {
            break;
        }
        t += 0.9 * near / long;
    }
    if t < best.0.min(1.0) { best = (t, [0.95, 0.1, 0.85], 9); }
    if best.2 == 9 {
        let p: [f32; 3] = std::array::from_fn(|i| o[i] + dir[i] * best.0);
        let (elbow, wrist) = (on.elbow(), on.at());
        let way: [f32; 3] = std::array::from_fn(|i| wrist[i] - elbow[i]);
        let d: [f32; 3] = std::array::from_fn(|i| p[i] - elbow[i]);
        let s = (0..3).map(|i| d[i] * way[i]).sum::<f32>() / way.iter().map(|v| v * v).sum::<f32>();
        // From the elbow in steps of a tenth of the forearm, and left of its bone.
        let (ring, lit) = ((s * 10.0).floor() as i32 & 1 == 0, d[0] < s * way[0]);
        best.1 = [if lit { 0.95 } else { 0.6 }, 0.1, if ring { 0.85 } else { 0.5 }];
    }
    best
}

/// The forearm bends at the elbow when it is moved, and the upper arm stays: nothing of what is
/// behind them shows between the two.
#[test]
#[ignore = "requires D3D12"]
fn a_stretched_arm_is_whole_at_its_elbow() {
    use late_hands::tests::Wrist;
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let full = [T[0], T[0], T[1], T[1]];
    let (mut wrong, mut serial) = (Vec::new(), 0);
    // Stretched out ahead, and as with a pistol in both hands: the elbow right below the picture and
    // on the move itself.
    let stretched = |up: f32, aside: f32| Wrist::new([0.06 + aside, -0.20 + up, -0.55], [4.0, 6.0, 0.0]).bent_at([0.15, -0.31, -0.32]);
    let aiming = |up: f32, aside: f32| {
        Wrist::new([-0.02 + aside, -0.18 + up, -0.39], [12.0, 8.0, 0.0]).bent_at([0.10 + 0.6 * aside, -0.40 + 0.5 * up, -0.27 - 0.3 * up])
    };
    // Then how far on from the pair before the picture is that was made up, and how much may be missing.
    let ways: [(&str, f32, [f32; 3], &dyn Fn(f32, f32) -> Wrist, [f32; 2], f32, f32); 3] = [
        ("stretched", -6.0, [0.20, -0.34, -0.06], &stretched, [-0.03, -0.01], 0.5, 0.1),
        ("aiming", 0.0, [0.18, -0.22, 0.02], &aiming, [-0.03, -0.01], 1.67, 0.4),
        ("aimed", 0.0, [0.18, -0.22, 0.02], &aiming, [0.02, 0.05], 1.67, 0.4),
    ];
    for (way, pitch, shoulder, at, [up, aside], much, most) in ways {
    if std::env::var("LARP_TEST_WAY").is_ok_and(|w| w != way) { continue; }
    let from = head(0.0, pitch, [0.0; 3]);
    let reaching = |o: [f32; 3], d: [f32; 3], on: &Wrist| reaching(o, d, on, shoulder);
    let (before, was) = (at(up, aside), at(0.0, 0.0));
    let halfway = Wrist::between(&before, &was, much);
    let colors = |on: &Wrist| [0, 1].map(|e| {
        let px: Vec<u32> = draw_of(&from, e, SRC, full, |o, d| reaching(o, d, on)).iter().map(|p| p.0).collect();
        gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)
    });
    let depths = |on: &Wrist| [0, 1].map(|e| {
        let seen = draw_of(&from, e, RENDER, full, |o, d| reaching(o, d, on));
        let px: Vec<u32> = seen.iter().map(|p| (NEAR / p.1).to_bits()).collect();
        let kinds: Vec<u8> = seen.iter().map(|p| if p.2 == 9 { 0x41 } else { 0x04 }).collect();
        gpu.upload_classes(RENDER, &px, &kinds)
    });
    let (made, own) = (colors(&halfway), depths(&halfway));
    let pairs = [&before, &was].map(|on| (colors(on), Guides { depth: depths(on), render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] }));
    let upper = |on: &Wrist| vec![late_hands::Limb { ends: [shoulder, on.elbow()], thick: [0.062, 0.052] }];
    let camera = [0, 1].map(|e| {
        let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| q_rotate(from.q, v)).map(|v| [v[0], v[1], v[2], 0.0]);
        let p = from.eye(e);
        [x, y, z, [p[0], p[1], p[2], 1.0]]
    });
    for (name, now) in [("up", at(0.05, 0.0)), ("aside", at(0.0, 0.06))] {
        for (between, backdrop) in [(false, false), (true, false), (false, true), (true, true)] {
            let mut track = late_hands::Track::default();
            for (n, (w, (real, guides))) in [&before, &was].into_iter().zip(&pairs).enumerate() {
                serial += 1;
                w.worn(&mut track, 1 + n as u64, upper(w));
                let t = (n == 1 && between).then_some(much);
                let mut c = constants();
                let place = (from.q, Some(from.p));
                Shift::new(place, (from.q, from.p), IPD, 1.0).apply(&mut c, guides, place, place, t.is_some(), IPD, 1.0);
                let shown = late_hands::Picture {
                    head: (from.q, from.p), pair: (from.q, from.p), tilt: 0.0, scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T,
                    between: t, jitter: [[0.0; 2]; 2], backdrop,
                };
                let to = if n == 1 { now } else { at(0.8 * up, aside) };
                let moves = track.moves([None, Some(to.grip())]).unwrap();
                warp.late_hands = Some(track.late(&moves, &shown).unwrap());
                warp.own_depth = t.map(|_| (own.each_ref().map(|d| (**d).clone()), serial as u32));
                warp.pair_drawn = serial;
                let scene = backdrop::Scene { cameras: camera, rides: None, tilt: 0.0, scale: 1.0, spacing: IPD, view: T };
                warp.behind = backdrop.then_some(backdrop::Shown { scene, between: t });
                let picture = if t.is_some() { &made } else { real };
                gpu.run(|list| {
                    warp.record(&gpu.device, list, &picture[0], Some(&picture[1]), Some(&guides.depth[0]), None, Some(&guides.depth[1]), None,
                        Some([&real[0], &real[1]]), [&targets[0], &targets[1]], c, 0, 0).unwrap()
                });
            }
            // The elbow stays where the picture shows it, unless that is out of sight.
            let elbow = late_hands::ELBOWS.get();
            let stays = if between { halfway.elbow() } else { was.elbow() };
            let went = (0..3).map(|i| (elbow[i] - stays[i]).powi(2)).sum::<f32>().sqrt();
            assert!(if way == "stretched" { went < 0.001 } else { went < 0.08 }, "{way} {name}: {went}");
            println!("ELBOW went {went:.3}");
            let want: [Vec<_>; 2] = [0, 1].map(|e| draw_of(&from, e, EYE, eye_view(e), |o, d| reaching(o, d, &now.bent_at(elbow))));
            for e in 0..2 {
                let (got, want, row) = (gpu.read(&targets[e], EYE), &want[e], EYE[0] as usize);
                // Well within the arm, whose edges may be a little off, and within the drawn picture.
                let view = eye_view(e);
                let low = ((T[1] * 0.97 + view[2]) / (view[2] + view[3]) * EYE[1] as f32) as usize;
                let inside = |i: usize| [i - 6 * row, i - 6, i, i + 6, i + 6 * row].iter().all(|k| want[*k].2 == 9);
                let arm: Vec<usize> = (6 * row..low * row).filter(|i| inside(*i)).collect();
                let hole = arm.iter().filter(|i| (got[**i] >> 8 & 255) > 90).count();
                let share = 100.0 * hole as f32 / arm.len() as f32;
                println!("ELBOW {way:<9} {name:<6} between {between:<5} backdrop {backdrop:<5} eye {e}: {hole} of {} texels, {share:.2}%", arm.len());
                save(&format!("elbow-{way}-{name}-{}{}-{}", ["real", "between"][usize::from(between)], ["", "-back"][usize::from(backdrop)], ["L", "R"][e]), got.iter().copied());
                save(&format!("elbow-{way}-{name}-{}-truth-{}", ["real", "between"][usize::from(between)], ["L", "R"][e]), want.iter().map(|p| p.0));
                if share > most { wrong.push(format!("{way} {name}: {share:.2}% of the arm is missing")); }
            }
        }
    }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A hand at the mouth fills half the picture, and all around it is what it left behind.
#[test]
#[ignore = "requires D3D12"]
fn nothing_around_a_hand_at_the_mouth_is_black() {
    let mut worst = 0.0f32;
    use late_hands::tests::Wrist;
    let gpu = Gpu::new();
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let from = head(4.0, -3.0, [0.0; 3]);
    let full = [T[0], T[0], T[1], T[1]];
    for (n, place, turn) in [(0, [0.02, -0.07, -0.13], [20.0, 30.0, 0.0]), (1, [0.0, -0.06, -0.08], [60.0, 20.0, 0.0]), (2, [0.05, -0.03, -0.07], [80.0, 0.0, 40.0])] {
    let at = |by: f32| Wrist::new([place[0] + by, place[1], place[2]], turn);
    let [before, was, now] = [0.004, 0.0, -0.004].map(at);
    let colors = |on: &Wrist| [0, 1].map(|e| {
        let px: Vec<u32> = draw_of(&from, e, SRC, full, |o, d| armed(o, d, on)).iter().map(|p| p.0).collect();
        gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)
    });
    let depths = |on: &Wrist| [0, 1].map(|e| {
        let seen = draw_of(&from, e, RENDER, full, |o, d| armed(o, d, on));
        let px: Vec<u32> = seen.iter().map(|p| (NEAR / p.1).to_bits()).collect();
        let kinds: Vec<u8> = seen.iter().map(|p| if p.2 == 9 { 0x41 } else { 0x04 }).collect();
        gpu.upload_classes(RENDER, &px, &kinds)
    });
    let halfway = Wrist::between(&before, &was, 0.5);
    let (real, made, own) = (colors(&was), colors(&halfway), depths(&halfway));
    let guides = Guides { depth: depths(&was), render: RENDER, near: NEAR, far: 10_000.0, inverted: true, jitter: [[0.0; 2]; 2] };
    for (name, between, moved) in [("drawn", false, 0.0), ("between", true, 0.0), ("drawn-stepped", false, 0.004), ("between-stepped", true, 0.004)] {
        let to = head(4.0, -3.0, [moved, 0.0, 0.0]);
        let mut track = late_hands::Track::default();
        before.worn(&mut track, 1, Vec::new());
        was.worn(&mut track, 2, Vec::new());
        let mut c = constants();
        let place = (from.q, Some(from.p));
        Shift::new(place, (to.q, to.p), IPD, 1.0).apply(&mut c, &guides, place, place, false, IPD, 1.0);
        let shown = late_hands::Picture {
            head: (from.q, from.p), pair: (from.q, from.p), tilt: 0.0, scale: 1.0, spacing: IPD, eyes: [c.asw_l, c.asw_r], view: T,
            between: between.then_some(0.5), jitter: [[0.0; 2]; 2], backdrop: false,
        };
        let moves = track.moves([None, Some(now.grip())]).unwrap();
        warp.late_hands = Some(track.late(&moves, &shown).unwrap());
        warp.own_depth = between.then(|| (own.each_ref().map(|d| (**d).clone()), 1));
        let picture = if between { &made } else { &real };
        gpu.run(|list| {
            warp.record(&gpu.device, list, &picture[0], Some(&picture[1]), Some(&guides.depth[0]), None, Some(&guides.depth[1]), None,
                Some([&real[0], &real[1]]), [&targets[0], &targets[1]], c, 0, 0).unwrap()
        });
        for e in 0..2 {
            let got = gpu.read(&targets[e], EYE);
            let black = 100.0 * got.iter().filter(|p| *p & 0xff_ffff == 0).count() as f32 / got.len() as f32;
            save(&format!("mouth-{n}-{name}-{}", ["L", "R"][e]), got.into_iter());
            println!("{n} {name} eye {e}: {black:.2}% black");
            worst = worst.max(black);
        }
    }
    }
    assert!(worst < 0.01, "{worst:.2}% black");
}

/// Around a mirror an in-between picture shows the real one after it, moved as the vehicle there
/// moves. Everything else in it stays as it was made.
#[test]
#[ignore = "requires D3D12"]
fn a_mirror_shows_the_real_picture_between_two() {
    use crate::vr::{DepthSnapshot, mirror_frames};
    let gpu = Gpu::new();
    let made_of = |[w, h]: [u32; 2], f: &dyn Fn(f32, f32) -> u32| -> Vec<u32> {
        (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| f((i as f32 + 0.5) / w as f32, (j as f32 + 0.5) / h as f32)).collect()
    };
    let color = |u: f32, v: f32| (u * 255.0).round() as u32 | ((v * 255.0).round() as u32) << 8;
    const BLUE: u32 = 0xffff_0000;
    let (z, moved) = (0.6f32, [0.05f32, -0.03]);
    let depth = made_of(RENDER, &|_, _| (NEAR / z).to_bits());
    // The vehicle on the left, somebody's sleeve on the right of the mirror.
    let classes: Vec<u8> = made_of(RENDER, &|u, _| if u < 0.55 { 2 } else { 1 }).iter().map(|c| *c as u8).collect();
    let camera = |side: f32| [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, -1.0, 0.0, 0.0], [100.0 + side * IPD, 20.0, 3.0, 1.0]];
    let guide = || {
        Some(DepthSnapshot {
            reset: false,
            depth: Some(gpu.upload_classes(RENDER, &depth, &classes)),
            motion: None,
            motion_stamp: None,
            motion_scale: [1.0; 2],
            jitter: [0.0; 2],
            vectors_jittered: false,
            render: RENDER,
            near: NEAR,
            far: 1000.0,
            fov_rad: 2.0 * T[1].atan(),
            depth_inverted: true,
            game_pitch_rad: None,
            cam_mtx: None,
            seq: 1,
        })
    };
    let guides = [guide(), guide()];
    let real = [0, 1].map(|_| gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &made_of(SRC, &color)));
    let rt = D3D12_RESOURCE_STATE_RENDER_TARGET;
    let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
    let made = [0, 1].map(|_| {
        let tex = gpu.texture(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, rt);
        gpu.run(|list| unsafe { list.ResourceBarrier(&[transition(&tex, rt, D3D12_RESOURCE_STATE_COPY_DEST)]) });
        gpu.fill(&tex, 0, &made_of(SRC, &|_, _| BLUE));
        gpu.run(|list| unsafe { list.ResourceBarrier(&[transition(&tex, D3D12_RESOURCE_STATE_COPY_DEST, read)]) });
        tex
    });
    let place = [-0.1, z, 0.05];
    // In the picture before it stood where its image is `moved` on.
    let before = [place[0] + moved[0] * 2.0 * T[0] * z, z, place[2] - moved[1] * 2.0 * T[1] * z];
    let shown = |pair, place| mirror_frames::Shown { pair, places: [Some(place), None, None], cameras: [-0.5, 0.5].map(camera) };
    let (t, mut round) = (0.25, 0);
    let mut picture = mirror_frames::Picture {
        made: made.each_ref(), real: real.each_ref().map(|r| &**r), guides: &guides, mirrors: Some([shown(1, before), shown(2, place)]), t, tangents: T,
    };
    assert!(gpu.run(|list| mirror_frames::record(&gpu.device, list, &mut round, &picture)));
    gpu.run(|list| unsafe { list.ResourceBarrier(&made.each_ref().map(|m| transition(m, read, rt))) });
    for (e, side) in [-0.5, 0.5].into_iter().enumerate() {
        let got = gpu.read(&made[e], SRC);
        let mut counts = [0usize; 2];
        for (n, &c) in got.iter().enumerate() {
            let uv = [(n as u32 % SRC[0]) as f32 + 0.5, (n as u32 / SRC[0]) as f32 + 0.5];
            let uv = [uv[0] / SRC[0] as f32, uv[1] / SRC[1] as f32];
            let q: [f32; 2] = std::array::from_fn(|i| uv[i] - (1.0 - t) * moved[i]);
            let at = [(q[0] * 2.0 - 1.0) * T[0] * z + side * IPD - place[0], (1.0 - q[1] * 2.0) * T[1] * z - place[2]];
            let away = (at[0] * at[0] + at[1] * at[1]).sqrt();
            // Texels at the edge may fall to either side.
            if (away - 0.2).abs() < 0.01 || (q[0] - 0.55).abs() < 0.01 {
                continue;
            }
            let mirror = away < 0.2 && q[0] < 0.55;
            counts[usize::from(mirror)] += 1;
            let want = if mirror { color(q[0], q[1]) } else { BLUE };
            let off = (0..3).map(|i| ((c >> (8 * i) & 255) as i32 - (want >> (8 * i) & 255) as i32).abs()).max().unwrap();
            assert!(off <= 2, "eye {e} at {uv:?}: {c:08x} instead of {want:08x}");
        }
        assert!(counts[1] > 20_000 && counts[0] > 500_000, "{counts:?}");
    }
    picture.mirrors = Some([shown(1, before), mirror_frames::Shown { places: [None; 3], ..shown(2, place) }]);
    assert!(!gpu.run(|list| mirror_frames::record(&gpu.device, list, &mut round, &picture)));
}

/// Something near comes past what is far behind it. The picture between the two is the one that
/// would have been drawn then, also where it uncovers what neither side of it shows any more.
#[test]
#[ignore = "requires D3D12"]
fn a_picture_between_two_follows_what_moves() {
    use crate::vr::between::{Between, Picture};
    use crate::vr::native_pair::Own;
    use crate::vr::{DepthSnapshot, MotionStamp};
    let gpu = Gpu::new();
    let made_of = |[w, h]: [u32; 2], f: &dyn Fn(f32, f32) -> u32| -> Vec<u32> {
        (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| f((i as f32 + 0.5) / w as f32, (j as f32 + 0.5) / h as f32)).collect()
    };
    // In shares of the picture from one real one to the next.
    let (far, near) = ([0.021f32, -0.008], [-0.063f32, 0.017]);
    let front = |u: f32, v: f32, s: f32| {
        let (x, y) = (u - near[0] * s, v - near[1] * s);
        ((x - 0.6).abs() < 0.12 && (y - 0.45).abs() < 0.2).then_some((x, y))
    };
    let color = |u: f32, v: f32, s: f32| {
        let wave = |x: f32| (127.5 + 90.0 * x.sin()).round() as u32;
        match front(u, v, s) {
            Some((x, y)) => wave(x * 90.0) | wave(y * 70.0 + 1.0) << 8 | 230 << 16 | 255 << 24,
            None => {
                let (x, y) = (u - far[0] * s, v - far[1] * s);
                wave(x * 60.0) | wave(y * 80.0) << 8 | 20 << 16 | 255 << 24
            }
        }
    };
    let half = |v: f32| {
        let b = v.to_bits();
        b >> 16 & 0x8000 | ((b >> 23 & 255) - 112) << 10 | b >> 13 & 0x3ff
    };
    let jitters = [[-0.1f32, 0.4], [0.3, -0.2]];
    let guide = |s: usize, e: usize| {
        let [jx, jy] = std::array::from_fn(|i| jitters[s][i] / RENDER[i] as f32);
        let depth = made_of(RENDER, &|u, v| (NEAR / if front(u + jx, v + jy, s as f32).is_some() { 1.0 } else { 20.0 }).to_bits());
        let moves = made_of(RENDER, &|u, v| {
            let m = if front(u + jx, v + jy, s as f32).is_some() { near } else { far };
            half(-m[0]) | half(-m[1]) << 16
        });
        let number = (2 * s + e) as u64 + 10;
        Some(DepthSnapshot {
            reset: false,
            depth: Some(gpu.upload_classes(RENDER, &depth, &vec![0; depth.len()])),
            motion: Some(gpu.upload(RENDER, DXGI_FORMAT_R16G16_FLOAT, &moves)),
            motion_stamp: Some(MotionStamp { recording: number, middle: Some(0) }),
            motion_scale: RENDER.map(|v| v as f32),
            jitter: jitters[s],
            vectors_jittered: false,
            render: RENDER,
            near: f32::from_bits(NEAR.to_bits() & !1 | e as u32),
            far: 1000.0,
            fov_rad: 2.0 * T[1].atan(),
            depth_inverted: true,
            game_pitch_rad: None,
            cam_mtx: None,
            seq: number,
        })
    };
    let guides = [0, 1].map(|s| [0, 1].map(|e| guide(s, e)));
    let real = [0.0, 1.0].map(|s| [0, 1].map(|_| gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &made_of(SRC, &|u, v| color(u, v, s)))));
    let (rt, read) = (D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
    let mut warp = StereoResources::new(&gpu.device, EYE[0], EYE[1], RENDER[0], RENDER[1], false, DXGI_FORMAT_R8G8B8A8_UNORM).unwrap();
    let targets = [0, 1].map(|_| gpu.texture(EYE, DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET));
    let mut between = None;
    let mut show = |s: usize, serial: u64, t: Option<f32>| {
        let picture = Picture { serial, real: real[s].each_ref().map(|r| &**r), guides: &guides[s], ahead: false, marked: false, clean: true, apart: 0.0, deep: true };
        let own = Between::offer(&mut between, &gpu.device, &picture);
        let done = gpu.run(|list| between.as_mut().unwrap().record(&gpu.device, list, &picture, t));
        match own {
            Own::Ready { images: made, .. } => {
                assert!(done || t.is_none());
                Some((made, between.as_ref().unwrap().depth()))
            }
            _ => {
                assert!(!done);
                None
            }
        }
    };
    assert!(show(0, 7, None).is_none(), "nothing before it");
    // What is behind at a place at the time `t`: whether a real picture has it, with a little room.
    let known = |u: f32, v: f32, t: f32| {
        [0.0, 1.0].into_iter().any(|s| {
            let at = |x: f32, y: f32| (u + far[0] * (s - t) + x, v + far[1] * (s - t) + y);
            [(0.0, 0.0), (0.004, 0.0), (-0.004, 0.0), (0.0, 0.004), (0.0, -0.004)].into_iter().map(|(x, y)| at(x, y)).all(|(x, y)| {
                x > 0.0 && x < 1.0 && y > 0.0 && y < 1.0 && front(x, y, s).is_none()
            })
        })
    };
    // Ahead of the newest nobody has seen all of what is uncovered. The rest is as right.
    for t in [0.5, 0.25, 1.5] {
        let (made, depth) = show(1, 8, Some(t)).unwrap();
        let depth = depth.unwrap();
        // Seen from a head that has moved since: with its own depth nearly all of it is right, with
        // that of the pair after it what lies between the two places of the near thing is not.
        let still = crate::vr::XrQuaternionf { x: 0.0, y: 0.0, z: 0.0, w: 1.0 };
        let moved = [0.04f32, 0.0, 0.0];
        let mut wrongs = [0.0f64; 2];
        for (own, wrong) in wrongs.iter_mut().enumerate() {
            let mut c = constants();
            let place = (still, Some([0.0; 3]));
            let after = Guides::of(&guides[1]).unwrap();
            Shift::new(place, (still, moved), IPD, 1.0).apply(&mut c, &after, place, place, false, IPD, 1.0);
            warp.own_depth = (own == 1).then(|| depth.clone());
            gpu.run(|list| {
                warp.record(&gpu.device, list, &made[0], Some(&made[1]), Some(&after.depth[0]), None, Some(&after.depth[1]), None, None,
                    [&targets[0], &targets[1]], c, 0, 0).unwrap()
            });
            let (got, view) = (gpu.read(&targets[0], EYE), eye_view(0));
            let (mut bad, mut all) = (0u32, 0u32);
            for (i, got) in got.iter().enumerate() {
                let (x, y) = ((i as u32 % EYE[0]) as f32 + 0.5, (i as u32 / EYE[0]) as f32 + 0.5);
                let x = x / EYE[0] as f32 * (view[0] + view[1]) - view[0];
                let y = view[2] - y / EYE[1] as f32 * (view[2] + view[3]);
                // The near thing is 1 m away, the rest 20 m.
                let at = |w: f32| ((((x + moved[0] * w) / T[0]) + 1.0) * 0.5, (1.0 - y / T[1]) * 0.5);
                let ((u, v), (fu, fv)) = (at(1.0), at(0.05));
                let hit = front(u, v, t).is_some();
                let (u, v) = if hit { (u, v) } else { (fu, fv) };
                let edge = |d: f32| [(d, 0.0), (-d, 0.0), (0.0, d), (0.0, -d)].iter().any(|(a, b)| front(u + a, v + b, t).is_some() != hit);
                if !(0.02..0.98).contains(&u) || !(0.02..0.98).contains(&v) || edge(0.002) || (!hit && (front(u, v, t).is_some() || !known(u, v, t))) {
                    continue;
                }
                let want = color(u, v, t);
                all += 1;
                bad += u32::from((0..3).any(|k| ((got >> (8 * k) & 255) as i32 - (want >> (8 * k) & 255) as i32).abs() > 24));
            }
            *wrong = 100.0 * f64::from(bad) / f64::from(all);
            if own == 1 {
                save(&format!("between-moved-{t}"), got.iter().copied());
            } else {
                save(&format!("between-moved-{t}-borrowed"), got.iter().copied());
            }
        }
        println!("t {t} from a moved head: {:.3} % wrong with the depth of the pair after it, {:.3} % with its own", wrongs[0], wrongs[1]);
        assert!(wrongs[1] < 0.6 && wrongs[1] < 0.6 * wrongs[0], "{wrongs:?}");
        gpu.run(|list| unsafe { list.ResourceBarrier(&made.each_ref().map(|m| transition(m, read, rt))) });
        for (e, m) in made.iter().enumerate() {
            let got = gpu.read(m, SRC);
            let want = made_of(SRC, &|u, v| color(u, v, t));
            let off = |a: u32, b: u32| (0..3).map(|i| ((a >> (8 * i) & 255) as i32 - (b >> (8 * i) & 255) as i32).abs()).max().unwrap();
            let share = |n: usize| 100.0 * n as f64 / got.len() as f64;
            let can = made_of(SRC, &|u, v| u32::from(front(u, v, t).is_some() || known(u, v, t)));
            let wrong = share(got.iter().zip(&want).zip(&can).filter(|((a, b), can)| **can == 1 && off(**a, **b) > 12).count());
            let guessed = share(can.iter().filter(|&&c| c == 0).count());
            println!("t {t} eye {e}: {wrong:.3} % wrong, {guessed:.3} % can only be guessed");
            if e == 0 {
                save_of(&format!("between-{t}"), SRC, got.iter().copied());
                save_of(&format!("between-{t}-want"), SRC, want.iter().copied());
            }
            assert!(wrong < 0.5);
        }
        gpu.run(|list| unsafe { list.ResourceBarrier(&made.each_ref().map(|m| transition(m, rt, read))) });
    }
    assert!(show(1, 10, Some(0.5)).is_none(), "the one before it was never seen");
}

/// Somebody with a hat comes past in front of plants and a bright sky, an arm still nearer: many
/// outlines that move each in its own way. Next to none of the pixels may be from elsewhere, like the
/// bits of sky that shone through the hat.
#[test]
#[ignore = "requires D3D12"]
fn in_between_pictures_keep_their_outlines() {
    use crate::vr::between::{Between, Picture};
    use crate::vr::native_pair::Own;
    use crate::vr::{DepthSnapshot, MotionStamp};
    let gpu = Gpu::new();
    // What is at a place at the time `s`: which thing, and where on it. In shares of the height.
    const WIDE: f32 = SRC[0] as f32 / SRC[1] as f32;
    let moved = |k: usize, p: [f32; 2], s: f32| -> [f32; 2] {
        // To the thing's own place: each slides, the hat and the face turn as well.
        let (by, turn, about) = [([-0.085f32, 0.014], 0.0f32, [0.0f32; 2]), ([-0.036, 0.006], 0.06, [0.62, 0.36]), ([-0.030, 0.004], 0.03, [0.62, 0.5]), ([-0.012, 0.0], 0.0, [0.0; 2]), ([-0.004, 0.0], 0.0, [0.0; 2])][k];
        let (sin, cos) = (turn * s).sin_cos();
        let (x, y) = (p[0] - by[0] * s - about[0], p[1] - by[1] * s - about[1]);
        [about[0] + cos * x + sin * y, about[1] - sin * x + cos * y]
    };
    let away = [0.8f32, 1.6, 1.72, 6.0, 900.0];
    let has = |k: usize, [x, y]: [f32; 2]| match k {
        0 => ((x - 0.42) * 0.8 + (y - 0.86) * 0.6).abs() < 0.07 && y > 0.6,
        1 => {
            let crown = (x - 0.62).abs() < 0.13 - 0.2 * (0.36 - y).max(0.0) && (0.2..0.36).contains(&y);
            crown || (((x - 0.62) / 0.21).powi(2) + ((y - 0.37) / 0.035).powi(2) < 1.0)
        }
        2 => ((x - 0.62) / 0.11).powi(2) + ((y - 0.48) / 0.17).powi(2) < 1.0,
        // Stems and leaves with sky between them.
        3 => y > 0.34 + 0.05 * (x * 23.0).sin() && ((x * 61.0 + 2.0 * (y * 31.0).sin()).sin() > -0.3 || y > 0.55),
        _ => true,
    };
    let paint = |k: usize, [x, y]: [f32; 2]| -> [f32; 3] {
        let w = |a: f32, b: f32| 0.5 + 0.5 * (x * a + y * b).sin();
        match k {
            0 => [90.0 + 30.0 * w(70.0, 20.0), 50.0, 45.0],
            1 => [45.0 + 12.0 * w(110.0, 40.0), 38.0, 34.0],
            2 => [120.0 + 30.0 * w(50.0, 60.0), 45.0, 40.0],
            3 => [170.0 * w(150.0, 90.0), 70.0 + 60.0 * w(60.0, 130.0), 10.0],
            _ => [225.0 + 10.0 * w(9.0, 4.0), 232.0, 245.0],
        }
    };
    let seen = |u: f32, v: f32, s: f32| (0..5).map(|k| (k, moved(k, [u * WIDE, v], s))).find(|(k, p)| has(*k, *p)).unwrap();
    // Soft edges, as the title's pictures have them.
    let color = |[w, h]: [u32; 2], s: f32| -> Vec<[f32; 3]> {
        let n = 3;
        (0..w * h).map(|i| {
            let mut sum = [0.0f32; 3];
            for k in 0..n * n {
                let at = |a: u32, k: u32, of: u32| (a as f32 + (k as f32 + 0.5) / n as f32) / of as f32;
                let (k, p) = seen(at(i % w, k % n, w), at(i / w, k / n, h), s);
                for (a, b) in sum.iter_mut().zip(paint(k, p)) { *a += b / (n * n) as f32; }
            }
            sum
        }).collect()
    };
    let bytes = |px: &[[f32; 3]]| -> Vec<u32> { px.iter().map(|c| c[0].round() as u32 | (c[1].round() as u32) << 8 | (c[2].round() as u32) << 16 | 255 << 24).collect() };
    let half = |v: f32| if v.abs() < 6.2e-5 { 0 } else {
        let b = v.to_bits();
        b >> 16 & 0x8000 | ((b >> 23 & 255) - 112) << 10 | b >> 13 & 0x3ff
    };
    // Where the same spot of a thing was one picture before.
    let back = |k: usize, u: f32, v: f32, s: f32| -> [f32; 2] {
        let want = moved(k, [u * WIDE, v], s);
        let mut q = [u * WIDE, v];
        for _ in 0..12 {
            let is = moved(k, q, s - 1.0);
            q = [q[0] + want[0] - is[0], q[1] + want[1] - is[1]];
        }
        [q[0] / WIDE - u, q[1] - v]
    };
    let jitters = [[-0.1f32, 0.4], [0.3, -0.2]];
    let guide = |s: usize, e: usize| {
        let texels: Vec<(u32, u32)> = (0..RENDER[0] * RENDER[1]).map(|i| {
            let [u, v] = [(i % RENDER[0]) as f32 + 0.5 + jitters[s][0], (i / RENDER[0]) as f32 + 0.5 + jitters[s][1]];
            let (u, v) = (u / RENDER[0] as f32, v / RENDER[1] as f32);
            let (k, _) = seen(u, v, s as f32);
            let m = back(k, u, v, s as f32);
            ((NEAR / away[k]).to_bits(), half(m[0]) | half(m[1]) << 16)
        }).collect();
        let (depth, moves): (Vec<u32>, Vec<u32>) = texels.into_iter().unzip();
        let number = (2 * s + e) as u64 + 10;
        Some(DepthSnapshot {
            reset: false,
            depth: Some(gpu.upload_classes(RENDER, &depth, &vec![0; depth.len()])),
            motion: Some(gpu.upload(RENDER, DXGI_FORMAT_R16G16_FLOAT, &moves)),
            motion_stamp: Some(MotionStamp { recording: number, middle: Some(0) }),
            motion_scale: RENDER.map(|v| v as f32),
            jitter: jitters[s],
            vectors_jittered: false,
            render: RENDER,
            near: f32::from_bits(NEAR.to_bits() & !1 | e as u32),
            far: 1000.0,
            fov_rad: 2.0 * T[1].atan(),
            depth_inverted: true,
            game_pitch_rad: None,
            cam_mtx: None,
            seq: number,
        })
    };
    let guides = [0, 1].map(|s| [0, 1].map(|e| guide(s, e)));
    let real = [0.0, 1.0].map(|s| { let px = bytes(&color(SRC, s)); [0, 1].map(|_| gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &px)) });
    let (rt, read) = (D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
    let mut between = None;
    let mut worst = Vec::new();
    for (t, ahead) in [(None, false), (Some(1.0f32 / 3.0), false), (Some(2.0 / 3.0), false), (Some(4.0 / 3.0), true), (Some(5.0 / 3.0), true)] {
        let s = usize::from(t.is_some());
        let picture = Picture { serial: 7 + s as u64, real: real[s].each_ref().map(|r| &**r), guides: &guides[s], ahead, marked: false, clean: true, apart: 0.0, deep: true };
        let own = Between::offer(&mut between, &gpu.device, &picture);
        gpu.run(|list| between.as_mut().unwrap().record(&gpu.device, list, &picture, t));
        let (Some(t), Own::Ready { images: made, .. }) = (t, own) else { continue };
        gpu.run(|list| unsafe { list.ResourceBarrier(&made.each_ref().map(|m| transition(m, read, rt))) });
        let got = gpu.read(&made[0], SRC);
        gpu.run(|list| unsafe { list.ResourceBarrier(&made.each_ref().map(|m| transition(m, rt, read))) });
        let want = color(SRC, t);
        save_of(&format!("outlines-{t:.2}"), SRC, got.iter().copied());
        save_of(&format!("outlines-{t:.2}-want"), SRC, bytes(&want).into_iter());
        let [w, h] = SRC.map(|v| v as i32);
        // From elsewhere: unlike everything within two pixels. Where no real picture has what is
        // there now it can only be guessed: that is counted for itself.
        let (mut bad, mut guessed, mut unknown) = (0u32, 0u32, 0u32);
        let mut marks = vec![0xff00_0000u32; got.len()];
        for y in 24..h - 24 {
            for x in 60..w - 60 {
                let i = (y * w + x) as usize;
                let (mut low, mut high) = ([255.0f32; 3], [0.0f32; 3]);
                for (a, b) in (-2..=2).flat_map(|a| (-2..=2).map(move |b| (a, b))) {
                    for (k, c) in want[((y + b) * w + x + a) as usize].iter().enumerate() {
                        (low[k], high[k]) = (low[k].min(*c), high[k].max(*c));
                    }
                }
                let off = (0..3).map(|k| { let c = (got[i] >> (8 * k) & 255) as f32; (low[k] - c).max(c - high[k]) }).fold(0.0, f32::max);
                let (u, v) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
                let (k, p) = seen(u, v, t);
                let known = [0.0f32, 1.0].into_iter().any(|s| {
                    let mut q = [u * WIDE, v];
                    for _ in 0..12 { let is = moved(k, q, s); q = [q[0] + p[0] - is[0], q[1] + p[1] - is[1]]; }
                    seen(q[0] / WIDE, q[1], s).0 == k
                });
                unknown += u32::from(!known);
                if off > 30.0 {
                    if known { bad += 1 } else { guessed += 1 }
                    marks[i] = if known { 0xff00_00ff } else { 0xff00_ffff };
                }
            }
        }
        save_of(&format!("outlines-{t:.2}-bad"), SRC, marks.into_iter());
        println!("t {t:.2}: {bad} pixels from elsewhere, {guessed} more of {unknown} that nobody saw");
        worst.push(bad);
    }
    assert!(worst.len() == 4 && worst.iter().all(|b| *b < 250), "{worst:?}");
}

/// A post comes past a wall and a floor that goes off into the distance. What it uncovers nobody has
/// seen with that eye, but on one side of the post the other eye looks past it.
#[test]
#[ignore = "requires D3D12"]
fn what_one_eye_never_saw_is_taken_from_the_other() {
    use crate::vr::between::{Between, Picture};
    use crate::vr::native_pair::Own;
    use crate::vr::{DepthSnapshot, MotionStamp};
    let gpu = Gpu::new();
    let made_of = |[w, h]: [u32; 2], f: &dyn Fn(f32, f32) -> u32| -> Vec<u32> {
        (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| f((i as f32 + 0.5) / w as f32, (j as f32 + 0.5) / h as f32)).collect()
    };
    // In shares of the picture: from one real one to the next, and between the eyes for what is 1 m away.
    let (far, near, apart) = ([0.004f32, 0.0], [0.045f32, 0.0], IPD / (2.0 * T[0]));
    let (post, wall) = (1.0 / 0.8f32, 0.1f32);
    // Nearer further down: the floor. 1 / metres.
    let ground = |v: f32| wall + 0.5 * (v - 0.6).max(0.0);
    // To where the middle between the eyes sees it, at the time 0.
    let back = |u: f32, n: f32, m: [f32; 2], s: f32, e: usize| u - m[0] * s + (e as f32 - 0.5) * apart * n;
    let front = |u: f32, v: f32, s: f32, e: usize| (back(u, post, near, s, e) - 0.45).abs() < 0.08 && v > 0.15;
    let color = |u: f32, v: f32, s: f32, e: usize| {
        let wave = |x: f32| (127.5 + 90.0 * x.sin()).round() as u32;
        if front(u, v, s, e) {
            wave(back(u, post, near, s, e) * 90.0) | wave(v * 70.0 + 1.0) << 8 | 230 << 16 | 255 << 24
        } else {
            wave(back(u, ground(v), far, s, e) * 140.0) | wave(v * 80.0) << 8 | 20 << 16 | 255 << 24
        }
    };
    let half = |v: f32| if v.abs() < 6.2e-5 { 0 } else {
        let b = v.to_bits();
        b >> 16 & 0x8000 | ((b >> 23 & 255) - 112) << 10 | b >> 13 & 0x3ff
    };
    let jitters = [[-0.1f32, 0.4], [0.3, -0.2]];
    let guide = |s: usize, e: usize| {
        // Each eye with its own.
        let jitter = [jitters[s][0] + 0.15 * e as f32, jitters[s][1]];
        let [jx, jy] = std::array::from_fn(|i| jitter[i] / RENDER[i] as f32);
        let depth = made_of(RENDER, &|u, v| (NEAR * if front(u + jx, v + jy, s as f32, e) { post } else { ground(v + jy) }).to_bits());
        let moves = made_of(RENDER, &|u, v| half(-if front(u + jx, v + jy, s as f32, e) { near } else { far }[0]));
        let number = (2 * s + e) as u64 + 10;
        Some(DepthSnapshot {
            reset: false,
            depth: Some(gpu.upload_classes(RENDER, &depth, &vec![0; depth.len()])),
            motion: Some(gpu.upload(RENDER, DXGI_FORMAT_R16G16_FLOAT, &moves)),
            motion_stamp: Some(MotionStamp { recording: number, middle: Some(0) }),
            motion_scale: RENDER.map(|v| v as f32),
            jitter,
            vectors_jittered: false,
            render: RENDER,
            near: f32::from_bits(NEAR.to_bits() & !1 | e as u32),
            far: 1000.0,
            fov_rad: 2.0 * T[1].atan(),
            depth_inverted: true,
            game_pitch_rad: None,
            cam_mtx: None,
            seq: number,
        })
    };
    let guides = [0, 1].map(|s| [0, 1].map(|e| guide(s, e)));
    // As soft across as the title's own: the post shows a little beside itself, where the depth is the wall's.
    let soft = |u: f32, v: f32, s: f32, e: usize| -> u32 {
        let px = [-3.0f32, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0].map(|k| (4.0 - k.abs(), color(u + k / SRC[0] as f32, v, s, e)));
        (0..3).fold(255 << 24, |c, i| c | ((px.iter().map(|(w, c)| w * (c >> (8 * i) & 255) as f32).sum::<f32>() / 16.0).round() as u32) << (8 * i))
    };
    let real = [0.0, 1.0].map(|s| [0, 1].map(|e| gpu.upload(SRC, DXGI_FORMAT_R8G8B8A8_UNORM, &made_of(SRC, &|u, v| soft(u, v, s, e)))));
    let (rt, read) = (D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
    for t in [0.5f32, 4.0 / 3.0, 5.0 / 3.0] {
        let mut wrong = [[0u32; 2]; 2];
        for (both, wrong) in wrong.iter_mut().enumerate() {
            let mut between = None;
            let mut show = |s: usize, t: Option<f32>| {
                let apart = if both == 1 { apart } else { 0.0 };
                let picture = Picture { serial: 7 + s as u64, real: real[s].each_ref().map(|r| &**r), guides: &guides[s], ahead: true, marked: false, clean: true, apart, deep: true };
                let own = Between::offer(&mut between, &gpu.device, &picture);
                gpu.run(|list| between.as_mut().unwrap().record(&gpu.device, list, &picture, t));
                own
            };
            show(0, None);
            let Own::Ready { images: made, .. } = show(1, Some(t)) else { panic!("no picture") };
            gpu.run(|list| unsafe { list.ResourceBarrier(&made.each_ref().map(|m| transition(m, read, rt))) });
            for (e, m) in made.iter().enumerate() {
                let (got, want) = (gpu.read(m, SRC), made_of(SRC, &|u, v| soft(u, v, t, e)));
                // Blue is the post's alone: none of it a little to the side of where it is now.
                let blue = (0..got.len()).filter(|i| {
                    let (u, v) = (((i % SRC[0] as usize) as f32 + 0.5) / SRC[0] as f32, ((i / SRC[0] as usize) as f32 + 0.5) / SRC[1] as f32);
                    got[*i] >> 16 & 255 > 60 && ![-5.0f32, 0.0, 5.0].iter().any(|k| front(u + k / SRC[0] as f32, v, t, e))
                }).count();
                println!("t {t:.2} eye {e} {}: {blue} pixels of a line that stayed behind", ["alone", "both"][both]);
                assert!(blue < 300, "t {t} eye {e}: {blue}");
                save_of(&format!("eyes-{t:.2}-{e}-{}", ["alone", "both"][both]), SRC, got.iter().copied());
                let off = |a: u32, b: u32| (0..3).map(|i| ((a >> (8 * i) & 255) as i32 - (b >> (8 * i) & 255) as i32).abs()).max().unwrap();
                wrong[e] = (0..got.len()).filter(|i| (40..SRC[0] as usize - 80).contains(&(i % SRC[0] as usize)) && off(got[*i], want[*i]) > 24).count() as u32;
            }
        }
        println!("t {t:.2}: wrong pixels of each eye {:?} by itself, {:?} with the other one", wrong[0], wrong[1]);
        for e in 0..2 {
            assert!(wrong[1][e] <= wrong[0][e] + 20, "t {t}: {wrong:?}");
        }
        // The post goes to the right. On its left side the left eye looks past it.
        assert!(t < 1.0 || wrong[1][1] * 2 < wrong[0][1], "t {t}: {wrong:?}");
    }
}

/// Pictures made from the title's own motion are shown in turn and without the search, which is
/// not even loaded here. A pair without motion is shown as it is.
#[test]
#[ignore = "requires D3D12"]
fn pictures_by_the_titles_motion_need_no_search() {
    use crate::vr::framegen::alternate::Input;
    use crate::vr::native_pair::{Native, Own};
    let gpu = Gpu::new();
    let [real, made] = [0, 1].map(|_| [0, 1].map(|_| gpu.texture([64, 64], DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_STATE_RENDER_TARGET)));
    let turned = |at: f32| crate::vr::XrQuaternionf { x: 0.0, y: (at * 0.01).sin(), z: 0.0, w: (at * 0.01).cos() };
    let mut fg = Native::new((3, 25));
    let mut at = |serial: u64, tick: u64, ready: bool, ahead: bool| {
        let input = Input {
            serial, fresh: 0, fov: 1.2, baseline: IPD, space: 1, poses: [turned(serial as f32); 2], reset: false, catch_up: false,
        };
        let own = if ready { Own::Ready { images: made.clone(), ahead } } else { Own::NotThisPair };
        let time = (tick as i64 * 10_000_000, 10_000_000, serial * 30);
        fg.display(&gpu.device, &gpu.queue, None, input, real.each_ref(), &[None, None], time, own)
    };
    assert!(at(5, 0, true, false).is_none(), "nothing before it");
    for (tick, step) in [(3, 1), (4, 2), (4, 2)] {
        let (out, t) = at(6, tick, true, false).unwrap();
        assert!((t - step as f32 / 3.0).abs() < 1e-6 && out.images == made);
        assert!((out.poses[0].y - turned(5.0 + t).y).abs() < 1e-5);
    }
    assert!(at(6, 5, true, false).is_none(), "the real one");
    assert!(at(7, 6, false, false).is_none());
    assert!(at(8, 9, true, false).is_some());
    // Ahead: the real one first, and what carries on from it stays until the next is there.
    assert!(at(9, 12, true, true).is_none());
    for (tick, step) in [(13, 4), (14, 5), (15, 6), (18, 6)] {
        let (out, t) = at(9, tick, true, true).unwrap();
        assert!((t - step as f32 / 3.0).abs() < 1e-6);
        assert!((out.poses[0].y - turned(8.0 + t).y).abs() < 1e-5);
    }
    assert!(at(10, 19, true, true).is_none());
}
