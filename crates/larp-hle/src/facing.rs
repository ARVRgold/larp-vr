//! LarpCity VR: turns the drawn body after the head. The title turns the player's body where it
//! walks or aims, not where the player looks. A look around, or a turn with the stick, leaves it
//! behind, up to facing backwards: the shoulders are then on the wrong sides of the tracked hands
//! and the arms cross the chest. Only what is drawn turns. The title's own heading, which its
//! movement and animations use, stays.
use super::*;
use std::f32::consts::{PI, TAU};

/// How the body is drawn turned: `by` radians to the left around the upright axis through `about`,
/// in model space.
#[derive(Clone, Copy, Debug)]
pub(super) struct Facing {
    pub by: f32,
    pub about: V,
}

impl Facing {
    pub(super) const NONE: Self = Self { by: 0.0, about: [0.0; 3] };

    pub(super) fn is_none(&self) -> bool {
        self.by.abs() < 1e-4
    }
    pub(super) fn turn(&self) -> Q {
        let (sin, cos) = (0.5 * self.by).sin_cos();
        [0.0, 0.0, sin, cos]
    }
    /// From the turned body's own space to where it is drawn.
    pub(super) fn out(&self, v: V) -> V {
        add(self.about, qrot(self.turn(), sub(v, self.about)))
    }
    pub(super) fn bone(&self, mut bone: Bone) -> Bone {
        let (turn, at) = (qmul(self.turn(), orientation(bone)), self.out(position(bone)));
        bone[..4].copy_from_slice(&turn);
        bone[4..7].copy_from_slice(&at);
        bone
    }
    /// The other way: a tracked hand and the head, as the turned body has them.
    pub(super) fn target(&self, t: Target) -> Target {
        let back = conj(self.turn());
        Target { wrist: add(self.about, qrot(back, sub(t.wrist, self.about))), rotation: qmul(back, t.rotation) }
    }
    pub(super) fn posture(&self, p: body::Posture) -> body::Posture {
        body::Posture { lean: qrot(conj(self.turn()), p.lean), yaw: wrap(p.yaw - self.by), ..p }
    }
    pub(super) fn wrist(&self, w: Wrist) -> Wrist {
        let turn = self.turn();
        Wrist {
            chain: w.chain.map(|v| self.out(v)),
            elbow: self.out(w.elbow),
            to: self.out(w.to),
            goal: self.out(w.goal),
            rotation: qmul(turn, w.rotation),
            delta: qmul(turn, w.delta),
            ..w
        }
    }
}

fn wrap(a: f32) -> f32 {
    a - TAU * (a / TAU).round()
}

/// Behind the body the head stays on the side it came from until this far past its back, or the
/// body would swing to and fro.
const PAST: f32 = PI + 0.5;
/// How much farther than its limit the head may get while the body still catches up.
const SLACK: f32 = 0.26;

/// Follows the head from camera to camera.
#[derive(Clone, Copy)]
pub(super) struct Follow {
    player: usize,
    when: Instant,
    /// Where the head looks, to the left of the title's body and past its back.
    head: f32,
    by: f32,
}

impl Follow {
    /// How far to draw the body turned, with the head `yaw` radians to the left of the title's
    /// body and at most `limit` from the drawn one.
    pub(super) fn step(slot: &mut Option<Self>, player: usize, yaw: f32, limit: f32, now: Instant) -> f32 {
        let last = slot.filter(|s| s.player == player && now.saturating_duration_since(s.when) < Duration::from_secs(1));
        let mut head = last.map_or(yaw, |s| s.head + wrap(yaw - s.head));
        if head.abs() > PAST {
            head -= TAU * head.signum();
        }
        let wanted = head - head.clamp(-limit, limit);
        let mut by = last.map_or(wanted, |s| {
            let dt = now.saturating_duration_since(s.when).as_secs_f32();
            s.by + wrap(wanted - s.by) * (1.0 - (-dt / 0.10).exp())
        });
        let off = wrap(head - by);
        let most = limit + SLACK;
        if off.abs() > most {
            by += off - most * off.signum();
        }
        let by = wrap(by);
        *slot = Some(Self { player, when: now, head, by });
        by
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: f32 = std::f32::consts::FRAC_PI_4;

    /// The body after each head direction, 60 times a second.
    fn follow(heads: impl Iterator<Item = f32>) -> Vec<(f32, f32)> {
        let (mut slot, start) = (None, Instant::now());
        heads
            .enumerate()
            .map(|(i, yaw)| (yaw, Follow::step(&mut slot, 1, wrap(yaw), LIMIT, start + Duration::from_millis(16 * i as u64))))
            .collect()
    }

    #[test]
    fn the_body_stays_until_the_head_turns_past_its_limit() {
        for (_, by) in follow((0..200).map(|i| LIMIT * 0.98 * (i as f32 * 0.1).sin())) {
            assert_eq!(by, 0.0);
        }
    }

    #[test]
    fn the_head_never_gets_far_from_the_body() {
        // Two turns around at half a turn a second, then a sudden look back.
        let around = (0..240).map(|i| i as f32 * PI / 60.0);
        let back = (0..60).map(|_| 4.0 * PI - 2.0);
        let seen = follow(around.chain(back));
        for (i, (yaw, by)) in seen.iter().enumerate() {
            let jump = (240..260).contains(&i);
            assert!(wrap(yaw - by).abs() < LIMIT + SLACK + 1e-3 || jump, "{i}: {yaw} {by}");
        }
        assert!((wrap(seen[299].0 - seen[299].1).abs() - LIMIT).abs() < 0.02);
    }

    #[test]
    fn a_head_behind_the_back_keeps_its_side() {
        let seen = follow((0..400).map(|i| PI + 0.3 * (i as f32 * 0.2).sin()));
        for w in seen[1..].windows(2) {
            assert!(wrap(w[1].1 - w[0].1).abs() < 0.12, "{w:?}");
        }
    }

    #[test]
    fn turned_hands_come_back_to_the_controllers() {
        let facing = Facing { by: 2.4, about: [0.1, 0.2, 0.0] };
        let hand = Target { wrist: [0.3, 0.4, 0.5], rotation: qnorm([0.1, 0.5, -0.3, 0.7]) };
        let within = facing.target(hand);
        let mut bone: Bone = [0.0; 12];
        bone[..4].copy_from_slice(&within.rotation);
        bone[4..7].copy_from_slice(&within.wrist);
        let drawn = facing.bone(bone);
        assert!(length(sub(position(drawn), hand.wrist)) < 1e-5);
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            assert!(length(sub(qrot(orientation(drawn), axis), qrot(hand.rotation, axis))) < 1e-5);
        }
        let p = facing.posture(body::Posture { lean: [0.0, 0.1, -0.2], yaw: 2.4, armed: false });
        assert!(p.yaw.abs() < 1e-5 && (p.lean[2] + 0.2).abs() < 1e-6);
    }
}
