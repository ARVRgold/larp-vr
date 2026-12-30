//! LarpCity VR: what the title's interface plane has all over the picture. Loading pictures cover it
//! while the camera moves already, so that they came as the small panel of the HUD and back:
//! covered, the plane is the one large screen. A fade to or from black is a black plane that is seen
//! through, and was a black rectangle in the middle of the view: it is a veil over all of it.
//! `LARP_VR_COVER=0`: as without this.
use super::vr_log;
use std::{
    mem::ManuallyDrop,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};
use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::*};

/// Where the plane is looked at, in parts of its size: the middle and near the corners.
const SPOTS: [[f32; 2]; 5] = [[0.5, 0.5], [0.04, 0.05], [0.96, 0.05], [0.04, 0.95], [0.96, 0.95]];
/// One texel each, where a copy may start in a buffer.
const APART: usize = 512;
const BYTES: usize = SPOTS.len() * APART;
/// From here on nothing is seen through it (of 255).
const OPAQUE: u8 = 250;

/// Black, up to here (of 255).
const BLACK: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Plane {
    Hud,
    Picture,
    Veil,
}
static PLANE: AtomicU32 = AtomicU32::new(Plane::Hud as u32);

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_VR_COVER").as_deref() != Ok("0"))
}

/// A picture of the title's lies over the world.
pub(super) fn covered() -> bool {
    PLANE.load(Relaxed) == Plane::Picture as u32
}
/// Black lies over it, as thick as the plane's corners say.
pub(super) fn veiled() -> bool {
    PLANE.load(Relaxed) == Plane::Veil as u32
}

/// What the plane is by its middle and its corners.
fn plane([middle, corners @ ..]: [[u8; 4]; SPOTS.len()]) -> Plane {
    let black = |t: &[u8; 4]| t[..3].iter().all(|&c| c <= BLACK);
    let (least, most) = corners.iter().fold((255, 0), |(l, m), t| (t[3].min(l), t[3].max(m)));
    // Bars above and below a film leave the middle free; words may stand there on the black.
    if least >= 3 && most - least <= 3 && middle[3] >= least.saturating_sub(3) && corners.iter().all(black) {
        Plane::Veil
    } else if least >= OPAQUE && middle[3] >= OPAQUE {
        Plane::Picture
    } else {
        Plane::Hud
    }
}

fn observe(texels: [[u8; 4]; SPOTS.len()]) {
    let now = plane(texels);
    if PLANE.swap(now as u32, Relaxed) != now as u32 {
        static SAID: AtomicU32 = AtomicU32::new(0);
        if SAID.fetch_add(1, Relaxed) < 60 {
            vr_log(&format!("vr: the title's interface is now a {now:?} {texels:?}"));
        }
    }
}

#[derive(Default)]
pub(super) struct Probe {
    buffer: Option<ID3D12Resource>,
    pending: Option<u64>,
}

impl Probe {
    /// Reads what was copied, once the copy is done.
    pub(super) fn retire(&mut self, completed: u64) {
        if completed == u64::MAX || !self.pending.is_some_and(|ticket| ticket <= completed) {
            return;
        }
        self.pending = None;
        let Some(buffer) = self.buffer.as_ref() else { return };
        let mut at = std::ptr::null_mut();
        // SAFETY: the copy into this buffer is done, and it is `BYTES` long.
        unsafe {
            if buffer.Map(0, None, Some(&mut at)).is_err() || at.is_null() {
                return;
            }
            let texels = std::array::from_fn(|i| at.cast::<u8>().add(i * APART).cast::<[u8; 4]>().read_unaligned());
            buffer.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
            observe(texels);
        }
    }
    pub(super) fn cancel(&mut self, ticket: u64) {
        if self.pending == Some(ticket) {
            self.pending = None;
        }
    }
    /// There is no such plane.
    pub(super) fn none(&mut self) {
        self.pending = None;
        PLANE.store(Plane::Hud as u32, Relaxed);
    }
    /// Copies the spots of `plane`, which is in the state COPY_SOURCE.
    pub(super) fn record(&mut self, device: &ID3D12Device, list: &ID3D12GraphicsCommandList, plane: &ID3D12Resource, ticket: u64) {
        if !on() || self.pending.is_some() {
            return;
        }
        // SAFETY: a live texture.
        let desc = unsafe { plane.GetDesc() };
        let eight_bits = matches!(
            desc.Format,
            DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_TYPELESS
                | DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_R8G8B8A8_TYPELESS
        );
        if !eight_bits || desc.SampleDesc.Count != 1 {
            return;
        }
        if self.buffer.is_none() {
            self.buffer = allocate(device);
        }
        let Some(buffer) = self.buffer.as_ref() else { return };
        for (i, spot) in SPOTS.iter().enumerate() {
            let (x, y) = ((desc.Width as f32 * spot[0]) as u32, (desc.Height as f32 * spot[1]) as u32);
            let area = D3D12_BOX { left: x, top: y, front: 0, right: x + 1, bottom: y + 1, back: 1 };
            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: (i * APART) as u64,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: desc.Format, Width: 1, Height: 1, Depth: 1, RowPitch: 256 },
            };
            let mut to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(Some(buffer.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
            };
            let mut from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: ManuallyDrop::new(Some(plane.clone())),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            // SAFETY: both live until `ticket` is done: the ring holds the plane, this the buffer.
            unsafe {
                list.CopyTextureRegion(&to, 0, 0, 0, &from, Some(&area));
                ManuallyDrop::drop(&mut to.pResource);
                ManuallyDrop::drop(&mut from.pResource);
            }
        }
        self.pending = Some(ticket);
    }
}

fn allocate(device: &ID3D12Device) -> Option<ID3D12Resource> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: BYTES as u64,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default() };
    let mut made = None;
    // SAFETY: a plain buffer for reading.
    unsafe { device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made).ok()? };
    made
}

#[test]
fn a_picture_a_fade_and_the_hud_are_told_apart() {
    let all = |t: [u8; 4]| [t; SPOTS.len()];
    let middle = |m: [u8; 4], t: [u8; 4]| [m, t, t, t, t];
    assert_eq!([all([32, 32, 44, 255]), middle([200, 90, 10, 255], [32, 32, 44, 255])].map(plane), [Plane::Picture; 2]);
    // From nearly nothing to all black, and with words in the middle.
    assert_eq!([all([0, 0, 0, 4]), all([0, 0, 0, 247]), all([0, 0, 0, 255]), middle([180, 20, 30, 250], [0, 0, 0, 120])].map(plane), [Plane::Veil; 4]);
    // The HUD, the weapon wheel's middle, the bars of a film.
    assert_eq!([all([0; 4]), middle([0, 0, 0, 255], [0; 4]), middle([0; 4], [0, 0, 0, 255])].map(plane), [Plane::Hud; 3]);
}
