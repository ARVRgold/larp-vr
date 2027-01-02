//! For finding out what the title's commands and functions do: `LARP_LAB_CALL=<file>` runs the lines
//! of that file on the title's own thread, once, and writes what each gave to `<file>.out`. Only in a
//! build with the feature `lab`.
//!
//! `cmd HASH RVA RESULTS ARGS...` a script command, `fn RVA ARGS...` a function of up to six numbers,
//! `bits N` the switches of `vr::lab_bits`, `view 0` from behind and `view 1` through the eyes, `behind TICKS` from behind for the player's moves only, `opt KEY=VALUE...` settings as in the settings file, `give HASH AMMO` a weapon, `hold HASH` takes one that is carried in the hand.
//! Arguments: `ped` and `veh` the player and their vehicle as commands know them, `ped*` and `veh*`
//! where they are, `ped#` and `veh#` their numbers, `@NAME` the hash of a name, `1.5f`, `0x10`, `-3`,
//! `v1,2,3` a vector, `out` 256 bytes for an answer, which is written as well.
use super::*;

static BEHIND: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn joaat(name: &str) -> u32 {
    let mut h = name.bytes().map(|b| b.to_ascii_lowercase()).fold(0u32, |h, b| {
        let h = h.wrapping_add(u32::from(b));
        let h = h.wrapping_add(h << 10);
        h ^ (h >> 6)
    });
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

fn number(t: &str) -> Option<u64> {
    let (minus, t) = t.strip_prefix('-').map_or((false, t), |t| (true, t));
    let v = t.strip_prefix("0x").map_or_else(|| t.parse().ok(), |t| u64::from_str_radix(t, 16).ok())?;
    Some(if minus { v.wrapping_neg() } else { v })
}

fn line(base: usize, player: usize, line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    let kind = words.next()?;
    if kind == "hold" {
        return Some(arsenal::hold(base, read::<u32>(player + 0x9c)?, u32::try_from(number(words.next()?)?).ok()?).to_string());
    }
    if kind == "opt" {
        vr::take_settings(&words.collect::<Vec<_>>().join("\n"));
        return Some("taken".to_owned());
    }
    // In the player's own eyes or from behind.
    if kind == "view" {
        crate::firstperson::set(number(words.next()?)? != 0);
        return Some("set".to_owned());
    }
    // So many ticks the player's moves see the title's view from behind, not the camera.
    if kind == "behind" {
        BEHIND.store(u32::try_from(number(words.next()?)?).ok()?, std::sync::atomic::Ordering::Relaxed);
        return Some("set".to_owned());
    }
    if kind == "bits" {
        vr::set_lab_bits(u32::try_from(number(words.next()?)?).ok()?);
        return Some("set".to_owned());
    }
    // A test tool by its place in the list, and which of its things.
    if kind == "ask" {
        let (tool, which) = (usize::try_from(number(words.next()?)?).ok()?, usize::try_from(number(words.next()?)?).ok()?);
        let tool = *testing::Tool::ALL.get(tool)?;
        if tool.stays() {
            testing::set(tool, which != 0);
        } else {
            testing::ask(tool, which);
        }
        return Some("asked".to_owned());
    }
    // The practice's places: 1 to 8, 0 back, 9 saves first.
    if kind == "scene" {
        let n = number(words.next()?)?;
        match outing::Scene::from(u32::try_from(n).ok()?) {
            Some(scene) => outing::go(scene),
            None if n == 9 => outing::begin(),
            None => outing::end(),
        }
        return Some(format!("{:?}", outing::status()));
    }
    // A lesson of the practice, and its step.
    if kind == "lesson" {
        let (course, step) = (usize::try_from(number(words.next()?)?).ok()?, usize::try_from(number(words.next()?)?).ok()?);
        return crate::settings::practise_at(course, step);
    }
    if kind == "give" {
        let (hash, ammo) = (u32::try_from(number(words.next()?)?).ok()?, i32::try_from(number(words.next()?)?).ok()?);
        return Some(testing::give(base, read::<u32>(player + 0x9c)?, hash, ammo).to_owned());
    }
    let hash = if kind == "cmd" { number(words.next()?)? } else { 0 };
    let rva = usize::try_from(number(words.next()?)?).ok()?;
    let results = if kind == "cmd" { u32::try_from(number(words.next()?)?).ok()? } else { 0 };
    let vehicle = crate::vehicle::vehicle().unwrap_or(0);
    let mut out = Box::new([0u64; 32]);
    let mut args = grab::Args::default();
    let mut plain = Vec::new();
    for word in words {
        let entity = match &word[..3.min(word.len())] {
            "ped" => player,
            "veh" => vehicle,
            _ => 0,
        };
        if entity >= 65536 && word.len() == 3 {
            args = args.entity(grab::handle(base, entity));
            continue;
        }
        if let Some(v) = word.strip_prefix('v').filter(|v| v.contains(',')) {
            let v: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
            args = args.vector([*v.first()?, *v.get(1)?, *v.get(2)?]);
            continue;
        }
        let value = if entity >= 65536 && word.ends_with('*') {
            entity as u64
        } else if entity >= 65536 && word.ends_with('#') {
            u64::from(read::<u32>(entity + 0x9c)?)
        } else if let Some(name) = word.strip_prefix('@') {
            u64::from(joaat(name))
        } else if word == "out" {
            out.as_mut_ptr() as u64
        } else if let Some(f) = word.strip_suffix('f').filter(|_| !word.starts_with("0x")) {
            u64::from(f.parse::<f32>().ok()?.to_bits())
        } else {
            number(word)?
        };
        plain.push(value);
        args = args.slot(value);
    }
    let result = if kind == "cmd" {
        // SAFETY: a developer's own request; nothing here checks what it does.
        unsafe { grab::run(base, (hash, rva), args, results) }
    } else {
        plain.resize(6, 0);
        // SAFETY: as above.
        let f: extern "system" fn(u64, u64, u64, u64, u64, u64) -> u64 = unsafe { std::mem::transmute(base + rva) };
        f(plain[0], plain[1], plain[2], plain[3], plain[4], plain[5])
    };
    let filled = out.iter().rposition(|&v| v != 0).map_or(0, |n| n + 1);
    Some(format!("{result:#x} f32={} out={:x?}", f32::from_bits(result as u32), &out[..filled]))
}

/// After the title's own tick, on its thread.
pub fn tick() {
    tasks();
    if BEHIND.fetch_update(std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed, |n| n.checked_sub(1)).is_ok() {
        // SAFETY: after the title's tick, on its thread.
        unsafe { crate::firstperson::from_behind_for_a_move() };
    }
    static FILE: OnceLock<Option<String>> = OnceLock::new();
    let Some(file) = FILE.get_or_init(|| std::env::var("LARP_LAB_CALL").ok()) else { return };
    let Ok(text) = std::fs::read_to_string(file) else { return };
    let base = BASE.load(Acquire);
    if base == 0 || std::fs::remove_file(file).is_err() {
        return;
    }
    let player = read::<usize>(base + PLAYER_SLOT).unwrap_or(0);
    let gave: Vec<String> = text.lines().filter(|l| !l.trim().is_empty()).map(|l| format!("{l} -> {}", line(base, player, l).unwrap_or_else(|| "?".to_owned()))).collect();
    let _ = std::fs::write(format!("{file}.out"), gave.join("\n"));
}

/// Logs what the player is at, by the title's own numbers, whenever that changes: with `WATCH` named.
fn tasks() {
    static WATCH: OnceLock<bool> = OnceLock::new();
    static LAST: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    let base = BASE.load(Acquire);
    if base == 0 || !*WATCH.get_or_init(|| std::env::var_os("LARP_LAB_TASKS").is_some()) {
        return;
    }
    let Some(player) = read::<usize>(base + PLAYER_SLOT).filter(|&p| p != 0) else { return };
    let now: Vec<u64> = (0..800).filter(|&n| people::does(base, player, n)).collect();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != now {
        let (new, gone): (Vec<u64>, Vec<u64>) = (now.iter().copied().filter(|n| !last.contains(n)).collect(), last.iter().copied().filter(|n| !now.contains(n)).collect());
        vr::log_msg(&format!("vr: lab: tasks: new {new:?} gone {gone:?}"));
        *last = now;
    }
}

/// Numbers to try out: the file that this variable names has them, as many as `usual`, read again
/// every half second.
pub(super) fn numbers<const N: usize>(name: &'static str, usual: [f32; N]) -> [f32; N] {
    static KEPT: Mutex<Vec<(&'static str, Instant, Vec<f32>)>> = Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let i = kept.iter().position(|k| k.0 == name).unwrap_or_else(|| {
        kept.push((name, Instant::now(), Vec::new()));
        kept.len() - 1
    });
    if kept[i].2.is_empty() || kept[i].1.elapsed() > Duration::from_millis(500) {
        let text = std::env::var(name).ok().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
        let found: Vec<f32> = text.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        kept[i].1 = Instant::now();
        kept[i].2 = if found.len() == N { found } else { usual.to_vec() };
    }
    std::array::from_fn(|k| kept[i].2[k])
}

/// Logs a number that changes all the time: its mean and most, every half second.
pub(super) fn average(name: &'static str, v: f32) {
    static KEPT: Mutex<Vec<(&'static str, Instant, f32, f32, u32)>> = Mutex::new(Vec::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let i = kept.iter().position(|k| k.0 == name).unwrap_or_else(|| {
        kept.push((name, Instant::now(), 0.0, 0.0, 0));
        kept.len() - 1
    });
    let k = &mut kept[i];
    (k.2, k.3, k.4) = (k.2 + v, k.3.max(v), k.4 + 1);
    if k.1.elapsed() > Duration::from_millis(500) {
        vr::log_msg(&format!("vr: lab: {name} {:.3} on average, {:.3} at most, {} times", k.2 / k.4 as f32, k.3, k.4));
        (k.1, k.2, k.3, k.4) = (Instant::now(), 0.0, 0.0, 0);
    }
}

/// Writes the lens the title chose for its camera to the log whenever it is another one.
pub fn lens(fov: f32) {
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let was = f32::from_bits(LAST.load(Relaxed));
    if (fov - was).abs() > 0.02 * was.abs() {
        LAST.store(fov.to_bits(), Relaxed);
        larp_gpu::vr::log_msg(&format!("vr: lab lens {fov:.2}"));
    }
}
