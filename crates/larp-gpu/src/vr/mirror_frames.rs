//! The mirrors of the player's vehicle in the pictures between two real ones.
//!
//! What stands in a mirror moves otherwise than its glass, and what the title notes as its motion is
//! neither for certain. So the maker of in-between pictures took one half of the reflection from
//! there and the other from its own search, and the mirror tore in every second picture. Around each
//! mirror the in-between picture therefore shows the newest real one, moved as the mirror itself
//! has moved between the two: the reflection changes with the real pictures and holds together, and
//! rim and glass stay as smooth as before.
use super::{DepthSnapshot, stereo, vr_log};
use crate::host::transition;
use std::mem::ManuallyDrop;
use std::sync::OnceLock;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

type V = [f32; 3];
type Camera = [[f32; 4]; 4];
/// Where the mirrors are from the middle of the eyes, in the world's directions (m): the one in the
/// middle of the vehicle, the left and the right one.
pub(super) type Places = [Option<V>; 3];
/// So far around its middle a mirror and what holds it may reach (m).
const REACH: V = [0.2, 0.3, 0.3];
/// So far, in shares of the picture, it may move from one real picture to the next.
const ROOM: f32 = 0.1;
const NOWHERE: [f32; 4] = [0.0, 0.0, 0.0, -1.0];

#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Constants {
    at: [[f32; 4]; 3],
    was: [[f32; 4]; 3],
    turn: [[f32; 4]; 3],
    tangents: [f32; 2],
    render: [f32; 2],
    left: f32,
    near: f32,
    far: f32,
    inverted: u32,
    marked: u32,
}
const WORDS: u32 = (size_of::<Constants>() / 4) as u32;

/// The mirrors as a real picture has them, and what its eyes were drawn with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    pub pair: u64,
    pub places: Places,
    pub cameras: [Camera; 2],
}
/// The newest real pictures: the one before and the last.
#[derive(Default)]
pub(super) struct Track([Option<Shown>; 2]);
impl Track {
    pub fn pair(&mut self, shown: Option<Shown>) {
        let pair = |s: &Option<Shown>| s.as_ref().map(|s| s.pair);
        if shown.is_none() || pair(&shown) != pair(&self.0[1]) {
            self.0 = [self.0[1], shown];
        }
    }
    pub fn both(&self) -> Option<[Shown; 2]> {
        Some([self.0[0]?, self.0[1]?])
    }
}

/// Half the way from the left eye to the right one, in the world's directions.
fn half(cameras: &[Camera; 2]) -> V {
    std::array::from_fn(|i| 0.5 * (cameras[1][3][i] - cameras[0][3][i]))
}

/// From the directions of `now` (right, up, ahead) to those of `before`.
fn turned(now: &Camera, before: &Camera) -> [[f32; 4]; 3] {
    let axis = |c: &Camera, i: usize| -> V { std::array::from_fn(|k| if i == 2 { -c[i][k] } else { c[i][k] }) };
    let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    std::array::from_fn(|i| std::array::from_fn(|j| if j < 3 { dot(axis(before, i), axis(now, j)) } else { 0.0 }))
}

/// `places` from an eye that stands `off` the middle, on the axes of its camera: right, up, ahead.
fn seen(places: &Places, camera: &Camera, off: V) -> [[f32; 4]; 3] {
    let mut out = [NOWHERE; 3];
    for ((out, place), reach) in out.iter_mut().zip(places).zip(REACH) {
        let Some(place) = place else { continue };
        let v: V = std::array::from_fn(|i| place[i] - off[i]);
        let on = |axis: [f32; 4]| (0..3).map(|i| axis[i] * v[i]).sum::<f32>();
        *out = [on(camera[0]), on(camera[1]), -on(camera[2]), reach];
    }
    out
}

/// The part of a picture of `size` that a mirror can be in, with room for what moves.
fn part(at: [f32; 4], tangents: [f32; 2], size: [u32; 2]) -> Option<RECT> {
    let [x, y, z, reach] = at;
    if reach <= 0.0 || z < 0.1 {
        return None;
    }
    let near = (z - reach).max(0.1);
    let span = |v: f32, tangent: f32, size: u32| {
        let ends = [v - reach, v + reach].map(|v| if v < 0.0 { [v / near, v / z] } else { [v / z, v / near] });
        let (low, high) = (ends[0][0].min(ends[0][1]), ends[1][0].max(ends[1][1]));
        let to = |t: f32| (0.5 + 0.5 * t / tangent) * size as f32;
        let (size, room) = (size as f32, ROOM * size as f32);
        let ends = [to(low), to(high)];
        if ends[1] < 0.0 || ends[0] > size {
            return [0, 0];
        }
        [(ends[0] - room).max(0.0) as i32, (ends[1] + room).min(size).ceil() as i32]
    };
    let ([left, right], [top, bottom]) = (span(x, tangents[0], size[0]), span(-y, tangents[1], size[1]));
    (right > left && bottom > top).then_some(RECT { left, top, right, bottom })
}

struct Shared {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    targets: ID3D12DescriptorHeap,
}
// SAFETY: free-threaded D3D12 objects.
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}
/// Tables for both eyes of so many pictures under way.
const ROUNDS: u32 = 4;
const VIEWS: u32 = 3;

impl Shared {
    fn new(device: &ID3D12Device, code: &[Vec<u8>; 2]) -> windows::core::Result<Self> {
        let range = D3D12_DESCRIPTOR_RANGE {
            RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
            NumDescriptors: VIEWS,
            ..Default::default()
        };
        let params = [
            crate::host::root_param_constants(0, WORDS),
            D3D12_ROOT_PARAMETER {
                ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous: D3D12_ROOT_PARAMETER_0 {
                    DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: &range },
                },
                ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxLOD: f32::MAX,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters: params.len() as u32,
            pParameters: params.as_ptr(),
            NumStaticSamplers: 1,
            pStaticSamplers: &sampler,
            Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let heap = |kind, count, flags| D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: count, Flags: flags, NodeMask: 0 };
        // SAFETY: descriptions and code live through the calls.
        unsafe {
            let mut blob = None;
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let blob = blob.ok_or(windows::Win32::Foundation::E_FAIL)?;
            let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes)?;
            let [vs, ps] = code.each_ref().map(|c| D3D12_SHADER_BYTECODE { pShaderBytecode: c.as_ptr().cast(), BytecodeLength: c.len() });
            let mut pso = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: ManuallyDrop::new(Some(root.clone())),
                VS: vs,
                PS: ps,
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            pso.RTVFormats[0] = FORMAT;
            pso.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
            let made = device.CreateGraphicsPipelineState(&pso);
            drop(ManuallyDrop::into_inner(pso.pRootSignature));
            Ok(Self {
                root,
                pso: made?,
                views: device.CreateDescriptorHeap(&heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, ROUNDS * 2 * VIEWS, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE))?,
                targets: device.CreateDescriptorHeap(&heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV, ROUNDS * 2, D3D12_DESCRIPTOR_HEAP_FLAG_NONE))?,
            })
        }
    }
}

/// What the maker of in-between pictures draws into.
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;

fn compiled() -> Result<[Vec<u8>; 2], String> {
    let source = include_str!("mirror_frames.hlsl");
    let make = |entry, target| crate::host::compile(source, entry, target).map_err(|e| e.to_string());
    Ok([make(s!("VS"), s!("vs_5_1"))?, make(s!("PS"), s!("ps_5_1"))?])
}

/// `None` until the shaders are there: the headset does not wait for them.
fn shared(device: &ID3D12Device) -> Option<&'static Shared> {
    static CODE: OnceLock<Result<[Vec<u8>; 2], String>> = OnceLock::new();
    static ASKED: std::sync::Once = std::sync::Once::new();
    static SHARED: OnceLock<Option<Shared>> = OnceLock::new();
    ASKED.call_once(|| {
        let job = || drop(CODE.set(compiled()));
        if cfg!(test) {
            job();
        } else {
            let _ = std::thread::Builder::new().name("larp-mirror-shaders".into()).spawn(job);
        }
    });
    let code = CODE.get()?;
    let made = SHARED.get_or_init(|| {
        let made = code.as_ref().map_err(Clone::clone).and_then(|c| Shared::new(device, c).map_err(|e| e.to_string()));
        match made {
            Ok(shared) => {
                vr_log("vr: mirrors hold together in in-between pictures");
                Some(shared)
            }
            Err(e) => {
                vr_log(&format!("vr: mirrors in in-between pictures stay as they are made: {e}"));
                None
            }
        }
    });
    made.as_ref()
}

/// The picture to work on: both eyes of an in-between picture and of the real one after it.
pub(super) struct Picture<'a> {
    pub made: [&'a ID3D12Resource; 2],
    pub real: [&'a ID3D12Resource; 2],
    pub guides: &'a [Option<DepthSnapshot>; 2],
    /// The mirrors in the real one before it and in the one after.
    pub mirrors: Option<[Shown; 2]>,
    /// How far it is on the way to the real one.
    pub t: f32,
    pub tangents: [f32; 2],
}

/// Says why the mirrors stay as they are made, each reason once.
fn left_alone(reason: u32, text: std::fmt::Arguments) -> bool {
    static SAID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if SAID.fetch_or(1 << reason, std::sync::atomic::Ordering::Relaxed) >> reason & 1 == 0 {
        vr_log(&format!("vr: mirrors in in-between pictures left alone: {text}"));
    }
    false
}

/// Records it. All textures are and stay readable by compute shaders.
pub(super) fn record(device: &ID3D12Device, list: &ID3D12GraphicsCommandList, round: &mut u32, picture: &Picture) -> bool {
    let Some([before, now]) = &picture.mirrors else { return false };
    if now.places.iter().all(Option::is_none) {
        return false;
    }
    let [Some(l), Some(r)] = picture.guides else { return left_alone(0, format_args!("no depth")) };
    let halves = [half(&before.cameras), half(&now.cameras)];
    if halves.iter().any(|h| h.iter().map(|v| v * v).sum::<f32>() > 0.01) {
        return left_alone(1, format_args!("eyes {halves:?}"));
    }
    let mut done = false;
    for (e, guide) in [l, r].into_iter().enumerate() {
        let [off_before, off] = halves.map(|h| h.map(|v| if e == 0 { -v } else { v }));
        let (made, real) = (picture.made[e], picture.real[e]);
        let Some(depth) = &guide.depth else {
            left_alone(2, format_args!("no depth of eye {e}"));
            continue;
        };
        // SAFETY: live textures.
        let [to, from, d] = unsafe { [made.GetDesc(), real.GetDesc(), depth.GetDesc()] };
        let Some(class) = stereo::class_srv_format(d.Format) else {
            left_alone(3, format_args!("depth {:?}", d.Format));
            continue;
        };
        let size = [to.Width as u32, to.Height];
        if to.Format != FORMAT || to.Flags.0 & D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET.0 == 0 || size != [from.Width as u32, from.Height] {
            left_alone(4, format_args!("{:?} {:?} {size:?} of {}x{}", to.Format, to.Flags, from.Width, from.Height));
            continue;
        }
        let mut at = seen(&now.places, &now.cameras[e], off);
        let was = seen(&before.places, &before.cameras[e], off_before);
        // It just came, or it is behind the eye.
        for (at, was) in at.iter_mut().zip(&was) {
            if was[3] < 0.0 || was[2] < 0.1 {
                *at = NOWHERE;
            }
        }
        let parts: Vec<RECT> = at.iter().filter_map(|&at| part(at, picture.tangents, size)).collect();
        if parts.is_empty() {
            continue;
        }
        let Some(shared) = shared(device) else { return false };
        let render = guide.render.map(|v| v.max(1) as f32);
        let constants = Constants {
            at,
            was,
            turn: turned(&now.cameras[e], &before.cameras[e]),
            tangents: picture.tangents,
            render,
            left: 1.0 - picture.t,
            near: guide.near,
            far: guide.far,
            inverted: u32::from(guide.depth_inverted),
            marked: u32::from(super::mirror_frames() == 2),
        };
        let place = *round % (ROUNDS * 2);
        *round = round.wrapping_add(1);
        let view = |format, plane| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, PlaneSlice: plane, ..Default::default() } },
        };
        // SAFETY: live objects on one device and an open list. The tables of a picture still under
        // way are not written again (`ROUNDS`).
        unsafe {
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let cpu = shared.views.GetCPUDescriptorHandleForHeapStart().ptr;
            for (i, (texture, desc)) in [
                (real, view(stereo::color_srv_format(from.Format), 0)),
                (depth, view(stereo::depth_srv_format(d.Format), 0)),
                (depth, view(class, 1)),
            ]
            .into_iter()
            .enumerate()
            {
                let to = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu + ((place * VIEWS + i as u32) * step) as usize };
                device.CreateShaderResourceView(texture, Some(&desc), to);
            }
            let target = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: shared.targets.GetCPUDescriptorHandleForHeapStart().ptr
                    + (place * device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV)) as usize,
            };
            device.CreateRenderTargetView(made, None, target);
            let (compute, pixel) = (D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
            let turn = |a, b, x, y| [transition(real, a, b), transition(depth, a, b), transition(made, x, y)];
            list.ResourceBarrier(&turn(compute, pixel, compute, D3D12_RESOURCE_STATE_RENDER_TARGET));
            list.SetGraphicsRootSignature(&shared.root);
            list.SetPipelineState(&shared.pso);
            list.SetDescriptorHeaps(&[Some(shared.views.clone())]);
            list.SetGraphicsRoot32BitConstants(0, WORDS, (&raw const constants).cast(), 0);
            let table = shared.views.GetGPUDescriptorHandleForHeapStart().ptr + u64::from(place * VIEWS * step);
            list.SetGraphicsRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: table });
            list.OMSetRenderTargets(1, Some(&target), false, None);
            list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size[0] as f32, Height: size[1] as f32, MinDepth: 0.0, MaxDepth: 1.0 }]);
            list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            for part in parts {
                list.RSSetScissorRects(&[part]);
                list.DrawInstanced(3, 1, 0, 0);
            }
            list.ResourceBarrier(&turn(pixel, compute, D3D12_RESOURCE_STATE_RENDER_TARGET, compute));
        }
        done = true;
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mirror_is_found_where_the_camera_sees_it() {
        // Looking along +y, turned by nothing: right +x, up +z, back -y.
        let camera = [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, -1.0, 0.0, 0.0], [5.0, 6.0, 7.0, 1.0]];
        let places = [Some([0.3, 0.6, 0.1]), None, Some([0.5, -0.6, 0.0])];
        let at = seen(&places, &camera, [0.03, 0.0, 0.0]);
        assert!(at[0].iter().zip([0.27, 0.1, 0.6, REACH[0]]).all(|(a, b)| (a - b).abs() < 1e-6), "{at:?}");
        assert_eq!(at[1], NOWHERE);
        assert_eq!(part(at[1], [1.0, 1.0], [1000, 1000]), None);
        assert_eq!(part(at[2], [1.0, 1.0], [1000, 1000]), None, "behind the head");
        let p = part(at[0], [1.0, 1.0], [1000, 1000]).unwrap();
        let inside = |x: f32, y: f32| x > p.left as f32 && x < p.right as f32 && y > p.top as f32 && y < p.bottom as f32;
        assert!(inside(500.0 + 500.0 * 0.27 / 0.6, 500.0 - 500.0 * 0.1 / 0.6));
        // The nearest and the furthest point of what belongs to it.
        assert!(inside(500.0 + 499.0 * 0.47 / 0.6, 500.0) && inside(500.0 + 500.0 * 0.08 / 0.6, 500.0 + 500.0 * 0.09 / 0.6), "{p:?}");
        assert!(!inside(400.0, 500.0));
    }

    #[test]
    fn what_a_camera_saw_is_where_the_one_before_saw_it() {
        let camera = |a: f32| {
            let (s, c) = a.sin_cos();
            [[c, -s, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [-s, -c, 0.0, 0.0], [5.0, 6.0, 7.0, 1.0]]
        };
        let (now, before) = (camera(0.3), camera(0.1));
        let place = [Some([0.2, 0.7, -0.1]), None, None];
        let (at, was) = (seen(&place, &now, [0.0; 3])[0], seen(&place, &before, [0.0; 3])[0]);
        let turn = turned(&now, &before);
        for i in 0..3 {
            let to: f32 = (0..3).map(|j| turn[i][j] * at[j]).sum();
            assert!((to - was[i]).abs() < 1e-6, "{to} {}", was[i]);
        }
    }

    #[test]
    fn the_two_newest_pictures_are_kept() {
        let shown = |pair| Some(Shown { pair, places: [None; 3], cameras: [[[0.0; 4]; 4]; 2] });
        let mut track = Track::default();
        let mut pairs = |s| {
            track.pair(s);
            track.both().map(|b| b.map(|s| s.pair))
        };
        assert_eq!(pairs(shown(1)), None);
        assert_eq!(pairs(shown(2)), Some([1, 2]));
        assert_eq!(pairs(shown(2)), Some([1, 2]), "shown again");
        assert_eq!(pairs(None), None);
        assert_eq!(pairs(shown(4)), None);
        assert_eq!(pairs(shown(5)), Some([4, 5]));
    }
}
