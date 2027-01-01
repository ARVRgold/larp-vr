//! Comfort while the sticks move the player: the view narrows. The eye's rim is what feels that the
//! world moves though the body stands still.
use super::comfort::tunnel;
use std::sync::Mutex;
use std::time::Instant;

/// How much of the way to black at each strength. The shader draws it (`tunnel`, vrstereo.hlsl).
const HOW: [f32; 3] = [0.0, 0.6, 0.85];
/// How long it takes to close and to open (s).
const CLOSES: f32 = 0.18;
const OPENS: f32 = 0.45;
/// A word from the sticks is good for this long (s).
const FRESH: f32 = 0.3;

struct Ease {
    /// What the sticks do, 0 to 1, and when that was said.
    moves: f32,
    said: Option<Instant>,
    now: f32,
    drawn: Option<Instant>,
}
static EASE: Mutex<Ease> = Mutex::new(Ease::new());

impl Ease {
    const fn new() -> Self {
        Self { moves: 0.0, said: None, now: 0.0, drawn: None }
    }

    fn step(&mut self, now: Instant) -> f32 {
        let moves = if self.said.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() < FRESH) { self.moves } else { 0.0 };
        let passed = self.drawn.replace(now).map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32());
        self.now = if moves > self.now { (self.now + passed / CLOSES).min(moves) } else { (self.now - passed / OPENS).max(moves) };
        self.now
    }
}

/// How much the sticks move the player (`walk`) and turn the view (`turn`), each 0 to 1.
pub fn sticks_move(walk: f32, turn: f32) {
    let mut e = EASE.lock().unwrap_or_else(|e| e.into_inner());
    // A slow walk needs as much of it as a run.
    let of = |v: f32| ((v.abs() - 0.15) / 0.35).clamp(0.0, 1.0);
    (e.moves, e.said) = (of(walk).max(of(turn)), Some(Instant::now()));
}

/// How far the view is narrowed in the picture that is drawn now, 0 to 1.
pub(super) fn narrowed() -> f32 {
    let how = HOW[(tunnel() as usize).min(2)];
    if how == 0.0 {
        return 0.0;
    }
    how * EASE.lock().unwrap_or_else(|e| e.into_inner()).step(Instant::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_view_closes_fast_opens_slowly_and_never_stays_shut() {
        let (mut e, t) = (Ease::new(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert_eq!(e.step(at(0)), 0.0);
        (e.moves, e.said) = (1.0, Some(at(0)));
        assert!((e.step(at(90)) - 0.5).abs() < 0.01);
        assert_eq!(e.step(at(200)), 1.0);
        // Nobody says anything any more: a menu, a film, a controller that is gone.
        assert!((e.step(at(425)) - 0.5).abs() < 0.01);
        assert_eq!(e.step(at(1200)), 0.0);
    }
}
