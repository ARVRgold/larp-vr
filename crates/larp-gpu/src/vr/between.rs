//! The pictures between two real ones, by the title's own motion.
//!
//! The optical flow of the card searches both real ones for what is alike. Beside a roof or a
//! mirror that rushes past nothing is, and the scenery smeared there or a sign tore. But the title
//! says how far every pixel has moved and how near it is, so each pixel of the in-between picture
//! is looked up in the newest real one along its motion. Where something has moved over it since,
//! the real picture before still has it. What neither has the other eye may see: it looks past the
//! edge of a near thing on one of its sides. This also costs the card far less.
use super::framegen::alternate::{leads_on, native::Own};
use super::{DepthSnapshot, screen_pass, stereo, vr_log};
use crate::host::transition;
use std::sync::OnceLock;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

/// Texels of the depth to a side of a tile that knows what moves in front and what behind.
const TILE: u32 = 32;
const LAYER: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const DEPTH: DXGI_FORMAT = DXGI_FORMAT_R32_FLOAT;
const LANDED: DXGI_FORMAT = DXGI_FORMAT_R32_UINT;
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
const COMPUTE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// Readable by both.
const EITHER: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(READ.0 | COMPUTE.0);
const TARGET: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_RENDER_TARGET;

/// The camera turned further than this (radians) from one real picture to the next: the player turned
/// by a step, or the title cut to another place. Nothing was ever in between. The fastest head turns
/// half as far.
const JUMP: f32 = 0.42;

/// The real pair on show, and whether the camera jumped to it.
#[derive(Default)]
pub(super) struct Jump {
    serial: u64,
    camera: Option<[[f32; 4]; 4]>,
    jumped: bool,
}
impl Jump {
    /// Whether it jumped to the pair `serial`, which is asked for as often as it is shown.
    pub(super) fn at(&mut self, serial: u64, camera: Option<[[f32; 4]; 4]>) -> bool {
        if serial != self.serial {
            self.jumped = self.camera.zip(camera).is_some_and(|(a, b)| {
                let trace: f32 = (0..3).map(|r| (0..3).map(|c| a[r][c] * b[r][c]).sum::<f32>()).sum();
                ((trace - 1.0) * 0.5).clamp(-1.0, 1.0).acos() > JUMP
            });
            (self.serial, self.camera) = (serial, camera);
        }
        self.jumped
    }
}

#[test]
fn there_is_nothing_between_two_pictures_when_the_camera_jumped() {
    let turned = |deg: f32| {
        let (s, c) = deg.to_radians().sin_cos();
        Some([[c, s, 0.0, 0.0], [-s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [5.0, 6.0, 7.0, 1.0]])
    };
    let mut j = Jump::default();
    assert!(!j.at(1, turned(0.0)));
    // A fast head, then a step of 30 degrees, for as long as that pair is on show.
    assert!(!j.at(2, turned(12.0)) && !j.at(2, turned(12.0)));
    assert!(j.at(3, turned(42.0)) && j.at(3, turned(42.0)));
    assert!(!j.at(4, turned(43.0)));
    // Without a camera nobody knows.
    assert!(!j.at(5, None) && !j.at(6, turned(0.0)));
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Constants {
    render: [f32; 2],
    jitter: [f32; 2],
    before_jitter: [f32; 2],
    motion_uv: [f32; 2],
    depth_size: [f32; 2],
    size: [f32; 2],
    left: f32,
    near: f32,
    far: f32,
    inverted: u32,
    marked: u32,
    clean: u32,
    other_jitter: [f32; 2],
    apart: f32,
    fringe: i32,
}
const WORDS: u32 = (size_of::<Constants>() / 4) as u32;
/// Real, before, motion, depth, depth before, tiles in front and behind, what landed where, and
/// the real one of the other eye with its depth.
const VIEWS: u32 = 10;
/// Tiles, tiles with those around them, the picture, its depth.
const PASSES: u32 = 4;
/// Two for the tiles, two for those with the ones around them, the picture, its depth.
const TARGETS: u32 = 6;
/// Tables for both eyes of so many pictures under way.
const ROUNDS: u32 = 4;

struct Shared {
    root: ID3D12RootSignature,
    passes: [ID3D12PipelineState; PASSES as usize],
    /// Empty what is landed on, land.
    lands: [ID3D12PipelineState; 2],
}
/// The compiled programs, in the order of `compiled`.
type Code = [Vec<u8>; 7];
// SAFETY: free-threaded D3D12 objects.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}

impl Shared {
    fn new(device: &ID3D12Device, [vs, tiles, wide, picture, depth, clear, land]: &Code) -> windows::core::Result<Self> {
        let root = screen_pass::root(device, WORDS, VIEWS)?;
        let make = |ps: &[u8], formats: &[DXGI_FORMAT]| screen_pass::pipeline(device, &root, [vs, ps], formats);
        let passes = [make(tiles, &[LAYER; 2])?, make(wide, &[LAYER; 2])?, make(picture, &[FORMAT])?, make(depth, &[DEPTH])?];
        let lands = [screen_pass::program(device, &root, clear)?, screen_pass::program(device, &root, land)?];
        Ok(Self { root, passes, lands })
    }
}

fn compiled() -> Result<Code, String> {
    let source = include_str!("between.hlsl");
    let make = |entry, target| crate::host::compile(source, entry, target).map_err(|e| e.to_string());
    let (ps, cs) = (s!("ps_5_1"), s!("cs_5_1"));
    Ok([
        make(s!("VS"), s!("vs_5_1"))?, make(s!("PS_Tiles"), ps)?, make(s!("PS_Wide"), ps)?, make(s!("PS"), ps)?, make(s!("PS_Depth"), ps)?,
        make(s!("CS_Clear"), cs)?, make(s!("CS_Land"), cs)?,
    ])
}

/// `None` until the shaders are there: the headset does not wait for them.
fn shared(device: &ID3D12Device) -> Option<&'static Shared> {
    static CODE: OnceLock<Result<Code, String>> = OnceLock::new();
    static ASKED: std::sync::Once = std::sync::Once::new();
    static SHARED: OnceLock<Option<Shared>> = OnceLock::new();
    ASKED.call_once(|| {
        let job = || drop(CODE.set(compiled()));
        if cfg!(test) {
            job();
        } else {
            let _ = std::thread::Builder::new().name("larp-between-shaders".into()).spawn(job);
        }
    });
    let code = CODE.get()?;
    let made = SHARED.get_or_init(|| match code.as_ref().map_err(Clone::clone).and_then(|c| Shared::new(device, c).map_err(|e| e.to_string())) {
        Ok(shared) => {
            vr_log("vr: in-between pictures follow the title's own motion");
            Some(shared)
        }
        Err(e) => {
            vr_log(&format!("vr: no in-between pictures by the title's motion: {e}"));
            None
        }
    });
    made.as_ref()
}

/// A real picture for both eyes.
pub(super) struct Picture<'a> {
    /// Real pictures count up by one.
    pub serial: u64,
    pub real: [&'a ID3D12Resource; 2],
    pub guides: &'a [Option<DepthSnapshot>; 2],
    /// Pictures carry on from this one instead of leading up to it.
    pub ahead: bool,
    pub marked: bool,
    /// Searched by where each texel lands, so that outlines stay clean.
    pub clean: bool,
    /// By how much of the picture's width the eyes see something a metre away apart, to take what
    /// neither picture of an eye shows from the other one. 0: not from there.
    pub apart: f32,
    /// Makes the depth of the in-between picture as well.
    pub deep: bool,
}

/// A real picture kept for the ones after it: the title draws over its own soon.
struct Kept {
    serial: Option<u64>,
    images: [ID3D12Resource; 2],
    guides: [Option<DepthSnapshot>; 2],
}

pub(super) struct Between {
    shape: Shape,
    kept: [Kept; 2],
    /// The in-between picture. There is only ever one on show.
    made: [ID3D12Resource; 2],
    depth: [ID3D12Resource; 2],
    layers: [ID3D12Resource; 4],
    /// Which texel of the real picture is now at each place.
    landed: ID3D12Resource,
    views: ID3D12DescriptorHeap,
    targets: ID3D12DescriptorHeap,
    round: u32,
    /// The in-between picture that is done already: it is shown for several refreshes.
    done: Option<(u64, u32, bool)>,
}
/// Size and format of the pictures, and what the tiles cover.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Shape {
    size: [u32; 2],
    format: DXGI_FORMAT,
    render: [u32; 2],
}

/// What was written there is there for what comes next.
fn written_to(texture: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            // SAFETY: a borrowed pointer; the barrier never releases it.
            UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: unsafe { std::mem::transmute_copy(texture) } }),
        },
        ..Default::default()
    }
}

/// So many texels beside something nearer still have some of its colour in the title's pictures.
const FRINGE: i32 = 2;
#[cfg(not(any(test, feature = "lab")))]
fn fringe() -> i32 {
    FRINGE
}
/// To be tried out while it runs: the number in the file that `LARP_LAB_FRINGE` names.
#[cfg(any(test, feature = "lab"))]
fn fringe() -> i32 {
    std::env::var("LARP_LAB_FRINGE").ok().and_then(|f| std::fs::read_to_string(f).ok()?.trim().parse().ok()).unwrap_or(FRINGE)
}

/// Says why there is no such picture, each reason once.
fn left_alone(reason: u32, text: std::fmt::Arguments) {
    static SAID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if SAID.fetch_or(1 << reason, std::sync::atomic::Ordering::Relaxed) >> reason & 1 == 0 {
        vr_log(&format!("vr: no in-between picture by the title's motion: {text}"));
    }
}

/// What an eye of an in-between picture is made from.
struct Eye<'a> {
    now: &'a DepthSnapshot,
    was: &'a DepthSnapshot,
    before: &'a ID3D12Resource,
    motion: (&'a ID3D12Resource, DXGI_FORMAT),
    depth: [&'a ID3D12Resource; 2],
    depth_size: [u32; 2],
    depth_format: DXGI_FORMAT,
}

impl Between {
    fn new(device: &ID3D12Device, shape: Shape) -> Result<Self, String> {
        let texture = |[w, h]: [u32; 2], format, flags, state| {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: w.into(),
                Height: h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: flags,
                ..Default::default()
            };
            stereo::create_default_resource(device, &desc, state)
        };
        let kept = || -> Result<Kept, String> {
            let image = || texture(shape.size, shape.format, D3D12_RESOURCE_FLAG_NONE, READ);
            Ok(Kept { serial: None, images: [image()?, image()?], guides: [None, None] })
        };
        let drawn = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        let made = || texture(shape.size, FORMAT, drawn, COMPUTE);
        let deep = || texture(shape.render, DEPTH, drawn, COMPUTE);
        let layer = || texture(shape.render.map(|v| v.div_ceil(TILE)), LAYER, drawn, EITHER);
        let heap = |kind, each| screen_pass::heap(device, kind, ROUNDS * 2 * each).map_err(|e| e.to_string());
        Ok(Self {
            shape,
            kept: [kept()?, kept()?],
            made: [made()?, made()?],
            depth: [deep()?, deep()?],
            layers: [layer()?, layer()?, layer()?, layer()?],
            landed: texture(shape.render, LANDED, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, READ)?,
            views: heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, PASSES * VIEWS + 1)?,
            targets: heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV, TARGETS)?,
            round: 0,
            done: None,
        })
    }

    /// Whether the pictures between the one before and `picture` can be made, and where they will
    /// be. What `this` held before may only be in lists that are done.
    pub fn offer(this: &mut Option<Self>, device: &ID3D12Device, picture: &Picture) -> Own {
        let render = picture.guides[0].as_ref().map_or([0; 2], |g| g.render);
        // SAFETY: a live texture.
        let desc = unsafe { picture.real[0].GetDesc() };
        let shape = Shape { size: [desc.Width as u32, desc.Height], format: desc.Format, render };
        if shape.render.contains(&0) || shape.size.contains(&0) {
            return Own::NotThisPair;
        }
        if this.as_ref().is_none_or(|b| b.shape != shape) {
            *this = None;
            match Self::new(device, shape) {
                Ok(made) => *this = Some(made),
                Err(e) => left_alone(0, format_args!("{e}")),
            }
        }
        match this {
            Some(this) if this.eyes(picture).is_some() && shared(device).is_some() => Own::Ready { images: this.made.clone(), ahead: picture.ahead },
            _ => Own::NotThisPair,
        }
    }

    /// Draws the picture that is `t` of the way to `picture`, if one is asked for, and keeps
    /// `picture` for the next. All textures are and stay readable by compute shaders.
    pub fn record(&mut self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, picture: &Picture, t: Option<f32>) -> bool {
        let drawn = t.is_some_and(|t| self.draw(device, list, picture, t));
        self.keep(list, picture);
        drawn
    }

    /// Both eyes or none.
    fn eyes<'a>(&'a self, picture: &'a Picture) -> Option<[Eye<'a>; 2]> {
        let before = picture.serial.checked_sub(1)?;
        let before = self.kept.iter().find(|k| k.serial == Some(before))?;
        let eye = |e: usize| {
            let (Some(now), Some(was)) = (&picture.guides[e], &before.guides[e]) else {
                left_alone(1, format_args!("nothing known of eye {e}"));
                return None;
            };
            if !leads_on(now, was) || [now.render, was.render] != [self.shape.render; 2] {
                left_alone(2, format_args!("the motion of eye {e} is not from the picture before"));
                return None;
            }
            let (Some(motion), Some(depth), Some(depth_before)) = (now.motion.as_deref(), now.depth.as_deref(), was.depth.as_deref()) else {
                left_alone(3, format_args!("eye {e}: motion {} depth {} {}", now.motion.is_some(), now.depth.is_some(), was.depth.is_some()));
                return None;
            };
            // SAFETY: live textures.
            let [m, d, b, real] = unsafe { [motion.GetDesc(), depth.GetDesc(), depth_before.GetDesc(), picture.real[e].GetDesc()] };
            let Some(format) = stereo::motion_format(m.Format) else {
                left_alone(4, format_args!("motion {:?}", m.Format));
                return None;
            };
            let size = |d: &D3D12_RESOURCE_DESC| [d.Width as u32, d.Height];
            let covers = |d: &D3D12_RESOURCE_DESC| size(d).iter().zip(self.shape.render).all(|(a, b)| *a >= b);
            if (size(&d), d.Format) != (size(&b), b.Format) || !covers(&d) || !covers(&m) || (size(&real), real.Format) != (self.shape.size, self.shape.format) {
                left_alone(5, format_args!("depth {:?} {:?}, motion {:?}, picture {:?}", size(&d), size(&b), size(&m), size(&real)));
                return None;
            }
            Some(Eye { now, was, before: &before.images[e], motion: (motion, format), depth: [depth, depth_before], depth_size: size(&d), depth_format: d.Format })
        };
        Some([eye(0)?, eye(1)?])
    }

    fn keep(&mut self, list: &ID3D12GraphicsCommandList, picture: &Picture) {
        // SAFETY: live textures.
        let fits = |r: &ID3D12Resource| unsafe { r.GetDesc() };
        let fits = picture.real.map(fits).iter().all(|d| ([d.Width as u32, d.Height], d.Format) == (self.shape.size, self.shape.format));
        if !fits || self.kept.iter().any(|k| k.serial == Some(picture.serial)) {
            return;
        }
        // Not over the one before: pictures between the two may still come.
        let before = picture.serial.checked_sub(1);
        let kept = &mut self.kept[usize::from(self.kept[0].serial == before)];
        for (to, from) in kept.images.iter().zip(picture.real) {
            let place = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer; the location never releases it.
                pResource: unsafe { std::mem::transmute_copy(r) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let (source, dest) = (D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST);
            // SAFETY: live textures of one shape and an open list.
            unsafe {
                list.ResourceBarrier(&[transition(from, COMPUTE, source), transition(to, READ, dest)]);
                list.CopyTextureRegion(&place(to), 0, 0, 0, &place(from), None);
                list.ResourceBarrier(&[transition(from, source, COMPUTE), transition(to, dest, READ)]);
            }
        }
        kept.serial = Some(picture.serial);
        kept.guides = picture.guides.clone().map(|g| g.map(|g| DepthSnapshot { motion: None, ..g }));
    }

    /// The depth of the picture that was drawn last, as the title has it for its own ones, and a
    /// number for it. `None` if it was not asked for.
    pub fn depth(&self) -> Option<([ID3D12Resource; 2], u32)> {
        self.done.filter(|d| d.2).map(|d| (self.depth.clone(), d.1))
    }

    fn draw(&mut self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, picture: &Picture, t: f32) -> bool {
        let done = Some((picture.serial, t.to_bits(), picture.deep));
        if self.done == done {
            return true;
        }
        let (Some(eyes), Some(shared)) = (self.eyes(picture), shared(device)) else { return false };
        let mut round = self.round;
        let render = self.shape.render.map(|v| v as f32);
        // Of both eyes, as each may read the other's. They can share one.
        let mut read: Vec<&ID3D12Resource> = Vec::new();
        for (e, eye) in eyes.iter().enumerate() {
            for texture in [picture.real[e], eye.motion.0, eye.depth[0], eye.depth[1]] {
                if !read.contains(&texture) {
                    read.push(texture);
                }
            }
        }
        let turn = |from, to| read.iter().map(|r| transition(r, from, to)).collect::<Vec<_>>();
        let others = [1, 0].map(|e: usize| (picture.real[e], eyes[e].depth[0], eyes[e].now.jitter));
        // SAFETY: live textures and an open list.
        unsafe { list.ResourceBarrier(&turn(COMPUTE, EITHER)) };
        for (e, eye) in eyes.into_iter().enumerate() {
            let Eye { now, was, before, motion: (motion, motion_format), depth: [depth, depth_before], depth_size, depth_format } = eye;
            let (made, deep) = (&self.made[e], &self.depth[e]);
            let constants = Constants {
                render,
                jitter: now.jitter,
                before_jitter: was.jitter,
                motion_uv: std::array::from_fn(|i| now.motion_scale[i] / render[i]),
                depth_size: depth_size.map(|v| v as f32),
                size: self.shape.size.map(|v| v as f32),
                left: 1.0 - t,
                near: now.near,
                far: now.far,
                inverted: u32::from(now.depth_inverted),
                marked: u32::from(picture.marked),
                clean: u32::from(picture.clean),
                other_jitter: others[e].2,
                // Further to the left for the right eye.
                apart: if e == 0 { -picture.apart } else { picture.apart },
                fringe: fringe(),
            };
            let place = round % (ROUNDS * 2);
            round = round.wrapping_add(1);
            let (color, near) = (screen_pass::view(stereo::color_srv_format(self.shape.format), 0), screen_pass::view(stereo::depth_srv_format(depth_format), 0));
            let (moves, layer, landed) = (screen_pass::view(motion_format, 0), screen_pass::view(LAYER, 0), screen_pass::view(LANDED, 0));
            // SAFETY: live objects on one device and an open list. The tables of a picture still
            // under way are not written again (`ROUNDS`).
            unsafe {
                let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
                let cpu = self.views.GetCPUDescriptorHandleForHeapStart().ptr;
                for pass in 0..PASSES {
                    // The first pass has nothing to read there and the last reads the second's.
                    let tiles = if pass == 1 { &self.layers[..2] } else { &self.layers[2..] };
                    let set = [
                        (picture.real[e], &color),
                        (before, &color),
                        (motion, &moves),
                        (depth, &near),
                        (depth_before, &near),
                        (&tiles[0], &layer),
                        (&tiles[1], &layer),
                        (&self.landed, &landed),
                        (others[e].0, &color),
                        (others[e].1, &near),
                    ];
                    for (i, (texture, desc)) in set.into_iter().enumerate() {
                        let at = (place * PASSES + pass) * VIEWS + i as u32;
                        device.CreateShaderResourceView(texture, Some(desc), D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu + (at * step) as usize });
                    }
                }
                let rtv = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV);
                let first = self.targets.GetCPUDescriptorHandleForHeapStart().ptr + (place * TARGETS * rtv) as usize;
                let targets: [_; TARGETS as usize] = std::array::from_fn(|i| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: first + i * rtv as usize });
                for (texture, target) in self.layers.iter().chain([made, deep]).zip(targets) {
                    device.CreateRenderTargetView(texture, None, target);
                }
                let gpu = self.views.GetGPUDescriptorHandleForHeapStart().ptr;
                // After the tables of all rounds.
                let writes = ROUNDS * 2 * PASSES * VIEWS + place;
                device.CreateUnorderedAccessView(&self.landed, None, None, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu + (writes * step) as usize });
                let written = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
                list.SetDescriptorHeaps(&[Some(self.views.clone())]);
                list.ResourceBarrier(&[transition(made, COMPUTE, TARGET), transition(deep, COMPUTE, TARGET)]);
                list.SetGraphicsRootSignature(&shared.root);
                list.SetGraphicsRoot32BitConstants(0, WORDS, (&raw const constants).cast(), 0);
                let tiles = self.shape.render.map(|v| v.div_ceil(TILE));
                for (pass, pipeline) in (0..PASSES - u32::from(!picture.deep)).zip(&shared.passes) {
                    let table = gpu + u64::from((place * PASSES + pass) * VIEWS * step);
                    // With the tiles, before the picture is drawn from it.
                    if pass == 2 && picture.clean {
                        list.ResourceBarrier(&[transition(&self.landed, READ, written)]);
                        list.SetComputeRootSignature(&shared.root);
                        list.SetComputeRoot32BitConstants(0, WORDS, (&raw const constants).cast(), 0);
                        list.SetComputeRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: table });
                        list.SetComputeRootDescriptorTable(2, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu + u64::from(writes * step) });
                        for program in &shared.lands {
                            list.SetPipelineState(program);
                            list.Dispatch(self.shape.render[0].div_ceil(8), self.shape.render[1].div_ceil(8), 1);
                            list.ResourceBarrier(&[written_to(&self.landed)]);
                        }
                        list.ResourceBarrier(&[transition(&self.landed, written, READ)]);
                    }
                    list.SetGraphicsRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: table });
                    list.SetPipelineState(pipeline);
                    let own = (pass * 2) as usize;
                    if let Some([near, far]) = self.layers.get(own..own + 2) {
                        list.ResourceBarrier(&[transition(near, EITHER, TARGET), transition(far, EITHER, TARGET)]);
                        screen_pass::fill(list, &targets[own..own + 2], tiles, screen_pass::whole(tiles));
                        list.ResourceBarrier(&[transition(near, TARGET, EITHER), transition(far, TARGET, EITHER)]);
                    } else {
                        let (target, size) = if pass == 2 { (4, self.shape.size) } else { (5, self.shape.render) };
                        screen_pass::fill(list, &targets[target..=target], size, screen_pass::whole(size));
                    }
                }
                list.ResourceBarrier(&[transition(made, TARGET, COMPUTE), transition(deep, TARGET, COMPUTE)]);
            }
        }
        // SAFETY: as above.
        unsafe { list.ResourceBarrier(&turn(EITHER, COMPUTE)) };
        self.round = round;
        self.done = done;
        true
    }
}
