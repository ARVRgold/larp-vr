//! What a vehicle is steered with, where its own skeleton has it now: a wheel by its middle, a
//! handlebar by its two grips.
//!
//! The function and the skeleton's layout: viper-community/viper (GPL-3.0-or-later).
use super::*;

/// Gives an entity's skeleton (1.0.2.1), and how it starts.
const GET_SKELETON: usize = 0x04E2_58A0;
const STARTS: [u8; 16] = [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0xe8, 0x43, 0x00, 0x00, 0x00, 0x48, 0x85, 0xc0];

/// `joaat` of a bone's name.
const STEERINGWHEEL: u32 = 0x4EFA_9C74;
const HANDLEBARS: u32 = 0xAE29_F7F3;
const GRIP_LEFT: u32 = 0x06D8_C72B;
const GRIP_RIGHT: u32 = 0x3881_AA80;
/// Where the throttle turns around the right grip: `throttle`, `throttle_mesh`, `throttle_mover`.
const THROTTLES: [u32; 3] = [0xEA01_51DC, 0x2FF1_8CFA, 0x2E71_C225];
/// A boat's lever beside its wheel: where the driver's hand closes, `ik_throttle`, else what turns,
/// `throttle_boat_mover`.
const LEVERS: [u32; 2] = [0xEEF8_1AFE, 0x5893_8056];

/// Nothing hangs deeper in a vehicle.
const DEEPEST: usize = 24;
const FRESH: Duration = Duration::from_millis(300);

/// A bone's place and axes (columns: right, ahead, up).
type Place = (V, [V; 3]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Shape {
    Wheel,
    /// Its left and right grip.
    Bar([V; 2]),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Helm {
    pub vehicle: usize,
    pub at: V,
    pub axes: [V; 3],
    pub shape: Shape,
    /// The vehicle's own axes, as those: right, ahead, up.
    pub sides: [V; 3],
    /// Its throttle beside a wheel, if it has a bone for it.
    pub lever: Option<V>,
}

/// The bones of one vehicle that say so, each with those above it, the uppermost last.
struct Bones {
    vehicle: usize,
    data: usize,
    helm: Vec<usize>,
    /// The left grip may be missing: then it is the right one's mirror image.
    grips: Option<(Option<Vec<usize>>, Vec<usize>)>,
    lever: Option<Vec<usize>>,
}

static NOW: Mutex<Option<(Helm, Instant)>> = Mutex::new(None);

fn heap(p: usize) -> bool {
    p >= 0x1_0000 && p >> 47 == 0
}

fn find(vehicle: usize, data: usize) -> Option<Bones> {
    let count = usize::from(read::<u16>(data + 0x6c)?).min(1024);
    let bones = read::<usize>(data + 0x28).filter(|&p| heap(p))?;
    let parents = read::<usize>(data + 0x40).filter(|&p| heap(p))?;
    let ids: Vec<u32> = (0..count).map(|k| read::<u32>(bones + k * 0x50 + 0x1c).unwrap_or(0)).collect();
    let chain = |id: u32| {
        let mut chain = vec![ids.iter().position(|&i| i == id)?];
        while let Ok(up) = usize::try_from(read::<i16>(parents + chain[chain.len() - 1] * 2)?) {
            if up >= count || chain.len() >= DEEPEST {
                return None;
            }
            chain.push(up);
        }
        Some(chain)
    };
    let first = |ids: &[u32]| ids.iter().find_map(|&id| chain(id));
    if let Some(helm) = chain(STEERINGWHEEL) {
        return Some(Bones { vehicle, data, helm, grips: None, lever: first(&LEVERS).or_else(|| first(&THROTTLES)) });
    }
    let right = chain(GRIP_RIGHT).or_else(|| first(&THROTTLES))?;
    Some(Bones { vehicle, data, helm: chain(HANDLEBARS)?, grips: Some((chain(GRIP_LEFT), right)), lever: None })
}

/// One bone on the one above it: how it is turned and where it is.
fn step((at, axes): Place, turn: Q, by: V) -> Place {
    (add(qrot(turn, at), by), axes.map(|a| qrot(turn, a)))
}

/// Where a bone is in the vehicle, from the skeleton's own places.
fn place(places: usize, chain: &[usize]) -> Option<Place> {
    chain.iter().try_fold(([0.0; 3], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]), |so_far, bone| {
        let [x, y, z, w, a, b, c, _] = read::<[f32; 8]>(places + bone * 0x30)?;
        // What is not written yet is no turn.
        let long = x * x + y * y + z * z + w * w;
        let sane = (0.98..1.02).contains(&long) && [a, b, c].iter().all(|v| v.abs() < 30.0);
        sane.then(|| step(so_far, [x, y, z, w], [a, b, c]))
    })
}

/// The other side of a handlebar.
fn mirrored(right: V, (at, axes): Place) -> V {
    let there = axes.map(|a| dot(a, sub(right, at)));
    (0..3).fold(at, |p, k| add(p, scale(axes[k], if k == 0 { -there[k] } else { there[k] })))
}

fn look(base: usize, vehicle: usize) -> Option<Helm> {
    static THERE: OnceLock<bool> = OnceLock::new();
    // SAFETY: only read, where the memory is.
    if !*THERE.get_or_init(|| region(base + GET_SKELETON, 16, false) && unsafe { ((base + GET_SKELETON) as *const [u8; 16]).read() } == STARTS) {
        return None;
    }
    // SAFETY: checked just now, for a live entity on the title's thread.
    let skeleton = unsafe { std::mem::transmute::<usize, extern "system" fn(usize) -> usize>(base + GET_SKELETON) }(vehicle);
    let data = Some(skeleton).filter(|&s| heap(s)).and_then(|s| read::<usize>(s + 0x18)).filter(|&d| heap(d))?;
    static BONES: Mutex<(usize, usize, Option<Bones>)> = Mutex::new((0, 0, None));
    let mut bones = BONES.lock().unwrap_or_else(|e| e.into_inner());
    if (bones.0, bones.1) != (vehicle, data) {
        *bones = (vehicle, data, find(vehicle, data));
        vr::log_msg(&match &bones.2 {
            Some(b) => format!("vr: at the wheel: {} of the vehicle, bone {}", if b.grips.is_some() { "handlebar" } else { "steering wheel" }, b.helm[0]),
            None => "vr: at the wheel: the vehicle has no bone for it".to_owned(),
        });
    }
    let bones = bones.2.as_ref().filter(|b| (b.vehicle, b.data) == (vehicle, data))?;
    let places = read::<usize>(skeleton).filter(|&p| heap(p))?;
    let (at, axes) = place(places, &bones.helm)?;
    let shape = match &bones.grips {
        None => Shape::Wheel,
        Some((left, right)) => {
            let right = place(places, right)?.0;
            let left = match left {
                Some(left) => place(places, left)?.0,
                None => mirrored(right, (at, axes)),
            };
            Shape::Bar([left, right])
        }
    };
    let lever = bones.lever.as_ref().and_then(|lever| place(places, lever)).map(|l| l.0);
    Some(Helm { vehicle, at, axes, shape, sides: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], lever })
}

/// After the title's own tick, on its thread. `vehicle`: what the player drives.
pub(super) fn tick(base: usize, vehicle: Option<usize>) {
    let found = vehicle.and_then(|v| look(base, v));
    let mut now = NOW.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(helm) = found {
        *now = Some((helm, Instant::now()));
    } else if vehicle.is_none() {
        *now = None;
    }
}

/// As the player's body sees it.
pub(super) fn from(body: Matrix) -> Option<Helm> {
    let (helm, _) = (*NOW.lock().unwrap_or_else(|e| e.into_inner())).filter(|(_, when)| when.elapsed() < FRESH)?;
    let vehicle = read::<Matrix>(helm.vehicle + 0x40)?;
    let (out, into) = (basis(vehicle)?, basis(body)?);
    let origin = sub(world(vehicle[3]), world(body[3]));
    let turned = |v: V| {
        let there = (0..3).fold([0.0; 3], |p, k| add(p, scale(out[k], v[k])));
        into.map(|a| dot(a, there))
    };
    let middle = into.map(|a| dot(a, origin));
    let moved = |v: V| add(middle, turned(v));
    let shape = match helm.shape {
        Shape::Wheel => Shape::Wheel,
        Shape::Bar(grips) => Shape::Bar(grips.map(moved)),
    };
    let helm = Helm { at: moved(helm.at), axes: helm.axes.map(turned), shape, sides: helm.sides.map(turned), lever: helm.lever.map(moved), ..helm };
    // Nobody drives from farther away.
    (length(helm.at) < 2.0).then_some(helm)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V, b: V) -> bool {
        length(sub(a, b)) < 2e-3
    }

    #[test]
    fn a_wheel_is_where_the_bones_above_it_put_it() {
        // As in a car of the title: the column leans, the wheel sits at its end.
        let bones: [[f32; 8]; 3] = [
            [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            [-0.216, 0.0, 0.0, 0.9764, -0.363, 0.587, 0.315, 0.0],
            [0.0, 0.0, 0.0, 1.0, 0.0, -0.350, 0.0, 0.0],
        ];
        let mut places = vec![[0u8; 0x30]; 3];
        for (place, bone) in places.iter_mut().zip(bones) {
            for (k, v) in bone.iter().enumerate() {
                place[k * 4..k * 4 + 4].copy_from_slice(&v.to_le_bytes());
            }
        }
        let (at, axes) = place(places.as_ptr() as usize, &[2, 1, 0]).unwrap();
        assert!(close(at, [-0.363, 0.270, 0.463]) || close(at, [-0.363, 0.2697, 0.4626]), "{at:?}");
        // Along the column is ahead and down.
        assert!(axes[1][1] > 0.9 && axes[1][2] < -0.4 && close(axes[0], [1.0, 0.0, 0.0]), "{axes:?}");
        // Garbage is nothing.
        places[1][0..4].copy_from_slice(&7.0f32.to_le_bytes());
        assert!(place(places.as_ptr() as usize, &[2, 1, 0]).is_none());
    }

    #[test]
    fn the_left_grip_is_across_from_the_right_one() {
        let straight = ([0.0, 0.5, 0.4], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert!(close(mirrored([0.29, 0.45, 0.36], straight), [-0.29, 0.45, 0.36]));
        // Turned to the left by a quarter the right grip is ahead, the left one behind.
        let left = ([0.0, 0.5, 0.4], [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        assert!(close(mirrored([0.05, 0.79, 0.36], left), [0.05, 0.21, 0.36]));
    }
}
