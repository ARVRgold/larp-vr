//! What is behind the hands (`hand_background`).
//!
//! Late Hands moves a hand off the place where the picture shows it, and nothing was drawn there. So
//! every real pair of pictures is remembered without its hands: what it shows beside them as it is, and
//! behind them what the pairs before had seen, moved as the camera moved since (`CS_Backdrop`). Where a
//! hand leaves, the background is there already. It also tells which color an edge of the hand has of
//! its own, and stands in for what the maker of in-between pictures drags along with a hand.
use super::late_hands::{self, turned_rows};
use super::stereo::{color_srv_format, create_default_resource};
use super::XrQuaternionf;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

type V = [f32; 3];
pub(super) type Matrix = [[f32; 4]; 4];

/// Further than this from one pair to the next is another place (the title's metres).
const FAR: f32 = 4.0;
/// Rows of the shader's numbers, after those of the hands: what there is, then for each eye the way from
/// the newest pair to the one remembered before it, in the world and in a vehicle, and from the picture on
/// show to the newest pair.
pub(super) const ROWS: usize = 1 + 3 * 6;
/// In the first of them.
const THERE: u32 = 1;
const OLDER: u32 = 2;
const RIDES: u32 = 4;

/// What a real pair was drawn with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scene {
    /// Each eye's camera in the world: right, up, back and its place.
    pub cameras: [Matrix; 2],
    /// The head in the room, if the player sits in something that moves: what is near goes with it.
    pub rides: Option<(XrQuaternionf, V)>,
    pub tilt: f32,
    pub scale: f32,
    pub spacing: f32,
    /// The tangents to the picture's edges, to the side and up.
    pub view: [f32; 2],
}
impl Scene {
    /// Rows of the map from this one's axes to those of `to`, for what stands still in the world.
    fn world(&self, to: &Self, eye: usize) -> [[f32; 4]; 3] {
        between(&self.cameras[eye], &to.cameras[eye])
    }
    /// The same for what goes along with the seat.
    fn ride(&self, to: &Self, eye: usize) -> Option<[[f32; 4]; 3]> {
        let seat = [[-0.5, 0.5][eye] * self.spacing, 0.0, 0.0];
        Some(turned_rows((self.rides?, self.tilt), (to.rides?, to.tilt), self.scale, seat))
    }
    /// Whether what it saw may still be there for `to`.
    fn reaches(&self, to: &Self) -> bool {
        let (a, b) = (&self.cameras[0], &to.cameras[0]);
        let far = (0..3).map(|i| (a[3][i] - b[3][i]).powi(2)).sum::<f32>().sqrt();
        let ahead = (0..3).map(|i| a[2][i] * b[2][i]).sum::<f32>();
        far < FAR && ahead > 0.5 && self.rides.is_some() == to.rides.is_some()
    }
}
/// From the axes of one camera to those of another.
fn between(from: &Matrix, to: &Matrix) -> [[f32; 4]; 3] {
    let dot = |a: &[f32; 4], b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    std::array::from_fn(|i| {
        let way = |j: usize| dot(&to[i], [from[j][0], from[j][1], from[j][2]]);
        let off = std::array::from_fn(|k| from[3][k] - to[3][k]);
        [way(0), way(1), way(2), dot(&to[i], off)]
    })
}

/// For the next picture: the newest pair, and how far an in-between picture is from the one before to it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shown {
    pub scene: Scene,
    pub between: Option<f32>,
}

/// The remembered pictures, both eyes side by side: colors and inverse distances (0: nothing known).
pub(super) struct Backdrop {
    size: [u32; 2],
    eyes: [[ID3D12Resource; 2]; 2],
    /// Which of the two was written last, for which pair, and what that was drawn with.
    newest: usize,
    made: Option<(u64, Scene)>,
    /// The last two pairs, remembered or not.
    pairs: [Option<(u64, Scene)>; 2],
}
/// What to do with it for this picture.
pub(super) struct Work {
    pub rows: [[f32; 4]; ROWS],
    /// This pair is not in it yet.
    pub draw: bool,
}
pub(super) const COLOR: DXGI_FORMAT = DXGI_FORMAT_R10G10B10A2_UNORM;
pub(super) const INVERSE: DXGI_FORMAT = DXGI_FORMAT_R16_FLOAT;

impl Backdrop {
    pub(super) fn new(device: &ID3D12Device, size: [u32; 2], like: DXGI_FORMAT) -> Result<Self, String> {
        let color = if color_srv_format(like) == DXGI_FORMAT_R16G16B16A16_FLOAT { DXGI_FORMAT_R16G16B16A16_FLOAT } else { COLOR };
        let make = |Format| {
            create_default_resource(device, &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(2 * size[0]), Height: size[1], DepthOrArraySize: 1, MipLevels: 1, Format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            }, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)
        };
        let eyes = [[make(color)?, make(INVERSE)?], [make(color)?, make(INVERSE)?]];
        Ok(Self { size, eyes, newest: 0, made: None, pairs: [None; 2] })
    }
    pub(super) fn fits(&self, size: [u32; 2]) -> bool {
        self.size == size
    }
    /// What the shader reads: the one for this pair, and the one before it.
    pub(super) fn views(&self, work: &Work) -> [&[ID3D12Resource; 2]; 2] {
        let newest = self.newest ^ usize::from(work.draw);
        [&self.eyes[newest], &self.eyes[1 - newest]]
    }
    pub(super) fn plan(&mut self, pair: u64, shown: &Shown) -> Work {
        if self.pairs[1].as_ref().is_none_or(|p| p.0 != pair) {
            self.pairs = [self.pairs[1], Some((pair, shown.scene))];
        }
        // The pair's own, not what the settings have become since.
        let scene = self.pairs[1].map_or(shown.scene, |p| p.1);
        let draw = self.made.is_none_or(|m| m.0 != pair);
        let older = self.made.filter(|(_, old)| draw && old.reaches(&scene)).map(|m| m.1);
        let mut out = [[0.0; 4]; ROWS];
        let bits = THERE | if older.is_some() { OLDER } else { 0 } | if scene.rides.is_some() { RIDES } else { 0 };
        let view = older.map_or(scene.view, |o| o.view);
        out[0] = [bits as f32, 0.0, view[0], view[1]];
        let before = self.pairs[0].map(|p| p.1).filter(|b| b.reaches(&scene));
        for eye in 0..2 {
            let still = scene.world(&scene, eye);
            let mut put = |at: usize, m: [[f32; 4]; 3]| out[1 + 6 * at + 3 * eye..][..3].copy_from_slice(&m);
            put(0, older.map_or(still, |o| scene.world(&o, eye)));
            put(1, older.and_then(|o| scene.ride(&o, eye)).unwrap_or(still));
            put(2, shown.between.zip(before).map_or(still, |(t, b)| {
                let way = late_hands::part_way(&b.cameras[eye], &scene.cameras[eye], t);
                between(&way, &scene.cameras[eye])
            }));
        }
        Work { rows: out, draw }
    }
    /// The commands that remember this pair were recorded.
    pub(super) fn drawn(&mut self) {
        self.newest = 1 - self.newest;
        self.made = self.pairs[1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera(yaw: f32, at: V) -> Matrix {
        let (s, c) = yaw.to_radians().sin_cos();
        // The world has z up; looking along y at yaw 0.
        [[c, s, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [s, -c, 0.0, 0.0], [at[0], at[1], at[2], 1.0]]
    }
    fn seen(c: &Matrix, p: V) -> V {
        std::array::from_fn(|i| (0..3).map(|k| c[i][k] * (p[k] - c[3][k])).sum())
    }
    fn through(m: &[[f32; 4]], p: V) -> V {
        std::array::from_fn(|i| m[i][0] * p[0] + m[i][1] * p[1] + m[i][2] * p[2] + m[i][3])
    }
    fn scene(yaw: f32, at: V) -> Scene {
        let eye = |x: f32| {
            let c = camera(yaw, at);
            camera(yaw, std::array::from_fn(|i| at[i] + c[0][i] * x))
        };
        Scene { cameras: [eye(-0.032), eye(0.032)], rides: None, tilt: 0.0, scale: 1.0, spacing: 0.064, view: [1.4, 1.3] }
    }
    fn close(a: V, b: V) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 2e-3), "{a:?} {b:?}");
    }

    #[test]
    fn what_stands_still_is_found_in_the_pair_before() {
        let (a, b) = (scene(20.0, [100.0, 50.0, 3.0]), scene(27.0, [100.3, 50.1, 3.0]));
        let post = [101.0, 54.0, 2.5];
        for eye in 0..2 {
            close(through(&b.world(&a, eye), seen(&b.cameras[eye], post)), seen(&a.cameras[eye], post));
            // A picture in between shows it on the way.
            let way = late_hands::part_way(&a.cameras[eye], &b.cameras[eye], 0.5);
            let half = scene(23.5, [100.15, 50.05, 3.0]);
            close(seen(&way, post), seen(&half.cameras[eye], post));
            close(through(&between(&way, &b.cameras[eye]), seen(&way, post)), seen(&b.cameras[eye], post));
        }
    }

    #[test]
    fn what_rides_along_stays_by_the_seat() {
        // The head turns by itself while the vehicle goes on.
        let q = |deg: f32| {
            let (y, w) = (0.5 * deg.to_radians()).sin_cos();
            XrQuaternionf { x: 0.0, y, z: 0.0, w }
        };
        let a = Scene { rides: Some((q(0.0), [0.0, 1.6, 0.0])), ..scene(0.0, [0.0; 3]) };
        let b = Scene { rides: Some((q(10.0), [0.1, 1.6, 0.0])), ..scene(0.0, [0.0, 2.0, 0.0]) };
        // A dashboard half a metre ahead of where the head was, in the room.
        let board = [0.05, 1.4, -0.5];
        let from = |(q, p): (XrQuaternionf, V), x: f32| {
            let v = super::super::q_rotate(super::super::q_conj(q), std::array::from_fn(|i| board[i] - p[i]));
            [v[0] - x, v[1], v[2]]
        };
        for (eye, x) in [(0, -0.032), (1, 0.032)] {
            close(through(&b.ride(&a, eye).unwrap(), from(b.rides.unwrap(), x)), from(a.rides.unwrap(), x));
        }
        assert!(scene(0.0, [0.0; 3]).ride(&a, 0).is_none());
    }

    #[test]
    fn another_place_is_not_the_background() {
        let a = scene(0.0, [0.0; 3]);
        assert!(scene(20.0, [1.0, 1.0, 0.0]).reaches(&a));
        assert!(!scene(0.0, [5.0, 0.0, 0.0]).reaches(&a));
        assert!(!scene(120.0, [0.0; 3]).reaches(&a));
    }
}
