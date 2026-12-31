//! How fast each hand goes, from the headset's own samples: one for every refresh, each with the time
//! it is for. The title's thread sees a hand only some twenty times a second, which is too seldom
//! to tell a throw's speed.
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

type V = [f32; 3];

/// The speed is taken over so long, and the fastest of the last moment counts (ns).
const OVER: i64 = 35_000_000;
const LATELY: i64 = 230_000_000;
/// Faster than any arm: the hand was lost and found (m/s).
const LOST: f32 = 16.0;

struct Rush {
    path: [VecDeque<(i64, V)>; 2],
    noted: Option<Instant>,
}
static RUSH: Mutex<Rush> = Mutex::new(Rush { path: [const { VecDeque::new() }; 2], noted: None });

/// Where the hands are at the time `at` of the headset (ns).
pub(super) fn note(at: i64, hands: [Option<V>; 2]) {
    let mut rush = RUSH.lock().unwrap_or_else(|e| e.into_inner());
    rush.noted = Some(Instant::now());
    for (path, hand) in rush.path.iter_mut().zip(hands) {
        step(path, at, hand);
    }
}

fn step(path: &mut VecDeque<(i64, V)>, at: i64, hand: Option<V>) {
    let Some(p) = hand.filter(|p| p.iter().all(|x| x.is_finite())) else {
        path.clear();
        return;
    };
    if path.back().is_some_and(|last| at <= last.0) {
        return;
    }
    path.push_back((at, p));
    while path.front().is_some_and(|first| at - first.0 > LATELY) {
        path.pop_front();
    }
}

fn fastest(path: &VecDeque<(i64, V)>) -> Option<f32> {
    let speeds = path.iter().enumerate().filter_map(|(i, a)| {
        let b = path.iter().skip(i).find(|b| b.0 - a.0 >= OVER)?;
        let d: V = std::array::from_fn(|i| b.1[i] - a.1[i]);
        Some(d.iter().map(|x| x * x).sum::<f32>().sqrt() / ((b.0 - a.0) as f32 * 1e-9))
    });
    speeds.filter(|v| *v < LOST).reduce(f32::max)
}

/// How fast that hand was at its fastest within the last moment (m/s), if the headset saw it.
pub fn hand_rush(hand: usize) -> Option<f32> {
    let rush = RUSH.lock().unwrap_or_else(|e| e.into_inner());
    rush.noted.filter(|at| at.elapsed() < Duration::from_millis(150)).and_then(|_| fastest(&rush.path[hand.min(1)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    const REFRESH: i64 = 13_888_889;

    #[test]
    fn a_swing_is_as_fast_as_its_fastest_part() {
        let (mut path, mut y) = (VecDeque::new(), 0.0);
        for i in 0..40i64 {
            // Up to 6 m/s in the middle, and still again.
            let v = 6.0 * (1.0 - ((i - 20) as f32 / 8.0).powi(2)).max(0.0);
            y += v * REFRESH as f32 * 1e-9;
            step(&mut path, i * REFRESH, Some([0.0, y, 0.0]));
            if i == 24 {
                assert!((5.4..6.1).contains(&fastest(&path).unwrap()), "{:?}", fastest(&path));
            }
        }
        // Long over by then.
        for i in 40..60 {
            step(&mut path, i * REFRESH, Some([0.0, y, 0.0]));
        }
        assert!(fastest(&path).unwrap() < 0.01);
    }

    #[test]
    fn a_hand_that_was_lost_is_not_fast() {
        let mut path = VecDeque::new();
        for i in 0..10i64 {
            step(&mut path, i * REFRESH, Some([if i < 5 { 0.0 } else { 2.0 }, 0.0, 0.0]));
        }
        assert!(fastest(&path).unwrap() < 0.01);
        step(&mut path, 11 * REFRESH, None);
        assert!(path.is_empty() && fastest(&path).is_none());
    }
}
