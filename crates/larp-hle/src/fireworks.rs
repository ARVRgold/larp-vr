//! Fireworks (only with the feature `test-tools`): the title's own sparkling explosions high over the place one looks
//! at, without harm. The command and its arguments are from viper-community/viper (GPL-3.0-or-later).
use super::*;

const EXPLODE: (u64, usize) = (0xC598_5661_AC45_DA60, 0x03C0_48A0);
/// The kinds that look like it: a burst of sparks, long rays and a small flash.
const KINDS: [u32; 5] = [6, 4, 6, 6, 0];
/// How long a show is, and its last part, in which they come faster (s).
const LASTS: f32 = 90.0;
const FINALE: f32 = 12.0;

/// How long after the last one this one comes (ms): a few together, then a moment of dark.
fn waits(n: u32, finale: bool) -> u64 {
    match n % 6 {
        0 if !finale => 1400,
        3 | 4 => 110,
        _ if finale => 160,
        _ => 420,
    }
}

/// Where it bursts, before the one who stands at `feet`: never near enough to push anybody.
fn place(n: u32, feet: V, ahead: V) -> V {
    let ahead = unit([ahead[0], ahead[1], 0.0]).unwrap_or([0.0, 1.0, 0.0]);
    let right = [ahead[1], -ahead[0], 0.0];
    // Each of them goes evenly through its range, and they do not repeat together.
    let along = |step: f32| (n as f32 * step).fract();
    let (side, far, up) = ((along(0.618_034) - 0.5) * 1.3, 17.0 + 11.0 * along(0.754_878), 12.0 + 9.0 * along(0.569_84));
    add(feet, add(add(scale(ahead, far * side.cos()), scale(right, far * side.sin())), [0.0, 0.0, up]))
}

/// The show that is on: since when, how many there were, and when the last one was.
static SHOW: Mutex<Option<(Instant, u32, Instant)>> = Mutex::new(None);

/// After the title's own tick, on its thread, with the player in play. Whether it goes on.
pub(super) fn tick(base: usize, player: usize, on: bool) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    let mut show = SHOW.lock().unwrap_or_else(|e| e.into_inner());
    if !on {
        *show = None;
        return false;
    }
    let now = Instant::now();
    if show.is_none() {
        let known = *KNOWN.get_or_init(|| grab::there(base, &[EXPLODE]));
        vr::log_msg(&format!("vr: fireworks: begin, known={known}"));
        if !known {
            return false;
        }
    }
    let (since, n, last) = show.get_or_insert((now, 0, now));
    let shown = since.elapsed().as_secs_f32();
    if shown > LASTS {
        vr::log_msg(&format!("vr: fireworks: over after {n}"));
        *show = None;
        return false;
    }
    if last.elapsed() < Duration::from_millis(waits(*n, shown > LASTS - FINALE)) {
        return true;
    }
    let (Some(feet), Some(rows)) = (read::<[f32; 4]>(player + 0x70).map(world), read::<Matrix>(player + 0x40)) else { return true };
    let looks = (*ACTOR.lock().unwrap_or_else(|e| e.into_inner())).filter(|f| f.player == player && f.when.elapsed() < Duration::from_secs(1)).map_or(rows[1], |f| f.view[1]);
    let at = place(*n, feet, world(looks));
    // No damage, heard, seen, and the view does not shake.
    let args = grab::Args::default().vector(at).slot(u64::from(KINDS[*n as usize % KINDS.len()])).slot(0).slot(0).yes(true).yes(false).slot(0);
    // SAFETY: on the title's own thread in play, and the command was checked.
    unsafe { grab::run(base, EXPLODE, args, 0) };
    (*n, *last) = (*n + 1, now);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_burst_high_up_before_the_one_who_looks() {
        let feet = [100.0, 200.0, 5.0];
        for n in 0..400 {
            let to = sub(place(n, feet, [1.0, 0.0, -0.4]), feet);
            assert!(to[2] >= 12.0 && to[2] <= 21.0 && to[0] > 12.0 && to[1].abs() < to[0], "{n}: {to:?}");
        }
    }

    #[test]
    fn a_show_has_pauses_and_ends_faster() {
        let all = |finale| (0..60).map(|n| waits(n, finale)).sum::<u64>();
        assert!(all(true) * 2 < all(false));
        assert_eq!((0..60).filter(|n| waits(*n, false) > 1000).count(), 10);
    }
}
