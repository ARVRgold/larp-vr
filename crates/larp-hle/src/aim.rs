//! How far away the weapon in the hand points at something, for a crosshair both eyes see there
//! (LarpCity VR, `aim_dot`). The title's own line probe says it after its tick, on its thread.
//!
//! The commands and what they take: viper-community/viper (GPL-3.0-or-later).
use super::*;

/// The title's script commands (1.0.2.1): the hash near their start, and their place.
const PROBE: (u64, usize) = (0x5CE1_AA79_C886_F927, 0x0446_2E00);
const RESULT: (u64, usize) = (0xAEF7_04E2_1217_5383, 0x0445_F390);
/// What stops a shot: the map, vehicles, people and things.
const HITS: u64 = 1 | 2 | 4 | 8 | 16;
/// Farther than this nobody sees the difference (m).
const FAR: f32 = 120.0;
/// What is nearer is the player's own hand, or the weapon.
const NEAR: f32 = 0.05;
const FRESH: Duration = Duration::from_millis(200);

/// Where the aim starts and its direction, as last seen by the camera.
static RAY: Mutex<Option<(V, V, Instant)>> = Mutex::new(None);

/// How far it was at the last tick (m).
static SEEN: Mutex<Option<(f32, Instant)>> = Mutex::new(None);
pub(super) fn far() -> Option<f32> {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).filter(|(_, when)| when.elapsed() < FRESH).map(|(far, _)| far)
}

/// What is aimed at, or `most` ahead if that is nearer (m).
pub(super) fn point(most: f32) -> Option<V> {
    let (from, way, _) = (*RAY.lock().unwrap_or_else(|e| e.into_inner())).filter(|(_, _, when)| when.elapsed() < FRESH)?;
    Some(add(from, scale(unit(way)?, far().unwrap_or(most).min(most))))
}

/// Once per camera: from the barrel, or from the title's own camera where the shots go by that.
pub(super) fn set(ray: Option<(V, V)>) {
    *RAY.lock().unwrap_or_else(|e| e.into_inner()) = ray.map(|(from, way)| (from, way, Instant::now()));
}

fn known(base: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    *KNOWN.get_or_init(|| {
        let there = grab::there(base, &[PROBE, RESULT]);
        vr::log_msg(&format!("vr: crosshair: commands in place={there}"));
        there
    })
}

/// How far the way is free from `from` (m); `ignore`: what the shot leaves out.
fn free_way(base: usize, from: V, way: V, ignore: usize) -> Option<f32> {
    #[repr(C, align(16))]
    struct Four([f32; 4]);
    let to = add(from, scale(way, FAR));
    let args = grab::Args::default().vector(from).vector(to).slot(HITS).entity(grab::handle(base, ignore)).slot(0);
    // SAFETY: checked by `known`; on the title's thread with a live entity.
    let test = unsafe { grab::run(base, PROBE, args, 1) } as u32;
    if test == 0 {
        return None;
    }
    let (mut hit, mut end, mut normal, mut entity) = (0u32, Four([0.0; 4]), Four([0.0; 4]), [0u64; 2]);
    let args = grab::Args::default().slot(u64::from(test)).slot(&raw mut hit as u64).slot(&raw mut end as u64).slot(&raw mut normal as u64)
        .slot(&raw mut entity as u64).yes(false);
    // SAFETY: as above; it writes to these four and releases the probe.
    let status = unsafe { grab::run(base, RESULT, args, 1) } as u32;
    if status != 2 {
        return None;
    }
    if hit as u8 == 0 {
        return Some(FAR);
    }
    Some(length(sub([end.0[0], end.0[1], end.0[2]], from))).filter(|d| d.is_finite()).map(|d| d.clamp(NEAR, FAR))
}

/// After the title's own tick, on its thread.
pub fn tick() {
    let base = BASE.load(Acquire);
    let ray = (*RAY.lock().unwrap_or_else(|e| e.into_inner())).filter(|(_, _, when)| when.elapsed() < FRESH);
    let far = ray.filter(|(from, way, _)| {
        base != 0 && vr::aim_dot() != 0 && !vr::in_cutscene() && from.iter().chain(way).all(|v| v.is_finite()) && known(base)
    }).and_then(|(from, way, _)| {
        let ignore = crate::vehicle::vehicle().filter(|_| vr::in_vehicle()).or_else(|| read::<usize>(base + PLAYER_SLOT)).filter(|&p| p >= 65536)?;
        free_way(base, from, unit(way)?, ignore)
    });
    if let Some(far) = far {
        vr::set_aim_distance(far);
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((far, Instant::now()));
        static SAID: AtomicU64 = AtomicU64::new(0);
        let n = SAID.fetch_add(1, Relaxed);
        if n < 5 || n.is_multiple_of(600) {
            vr::log_msg(&format!("vr: crosshair: {far:.2} m to what is aimed at"));
        }
    }
}
