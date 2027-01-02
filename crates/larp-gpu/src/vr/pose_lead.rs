//! Aims the title's camera at the headset refresh that will show its picture.
//!
//! The camera takes the head pose predicted for the refresh being prepared, but Native Stereo
//! shows that picture several refreshes later: after the title's update, both eyes, the copy and
//! the Hybrid in-between pair. The headset turns the late picture into place, so its centre stays
//! right while its leading edge runs out of pixels until the next pair arrives.
//!
//! Every picture carries the tag of its camera pose, so the delay is measured, not estimated: the
//! refresh that first shows a pair minus the refresh its pose was read for. The bounded, slewed
//! horizon follows `PipelinePrediction` in dariulone/cyberpunk-vr-port (MIT), which fits a line
//! through its presents instead. Only the orientation is led. The position is not warped by the
//! headset, so noise in a predicted position would show as a moving world.
use super::openxr::{XrPosef, XrQuaternionf};
use super::crosshair::{self, Line};
use super::comfort;
use super::late_hands::{self, Hands};
use super::mirror_frames::Places;
use super::scope::ScopeLens;
use super::{CAM_POSE_SLOTS, q_conj, q_mul, q_nlerp, q_norm};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Head Latency Compensation: 0 off, 1 half of the measured delay, 2 all of it.
static MODE: AtomicU32 = AtomicU32::new(0);
pub fn head_lead() -> u32 {
    MODE.load(Relaxed)
}
pub fn set_head_lead(n: u32) {
    MODE.store(n.min(2), Relaxed)
}
fn strength(mode: u32) -> f64 {
    f64::from(mode.min(2)) * 0.5
}

/// A turn changes too much over a longer horizon for its speed now to tell where it ends.
const CAP_NS: f64 = 50_000_000.0;
/// A delay past this is a hitch or a loading stop, not the pipeline.
const HITCH_NS: i64 = 250_000_000;
/// The camera never leaves the measured gaze by more than this.
const MAX_TURN: f32 = 0.35;

/// What a camera pose was read for. Travels with the pose tag to the headset.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeadAim {
    /// The refresh being prepared when the pose was read (OpenXR nanoseconds), 0 for none.
    base: i64,
    /// The head pose at that refresh: the one the camera takes with the setting off.
    measured: [f32; 4],
    space: u32,
    /// The head position the camera was put at (LOCAL metres), if it followed the head at all.
    eye: Option<[f32; 3]>,
    /// How far the camera was pitched down from the head's pose (View Tilt, radians).
    tilt: f32,
    /// The camera looks through a scope and not with the head.
    lens: Option<ScopeLens>,
    /// Where a shot went when the picture was drawn.
    line: Option<Line>,
    /// The hands in it.
    hands: Hands,
    /// The mirrors of the player's vehicle in it.
    mirrors: Places,
    /// It is not to be shown, the picture before it stays ([`HeadAim::unseen`]).
    unseen: bool,
}
impl HeadAim {
    pub const NONE: Self = Self {
        base: 0,
        measured: [0.0, 0.0, 0.0, 1.0],
        space: 0,
        eye: None,
        tilt: 0.0,
        lens: None,
        line: None,
        hands: Hands::NONE,
        mirrors: [None; 3],
        unseen: false,
    };
    /// For a moment in which the title's camera is somewhere else, and the player should not notice.
    pub fn unseen(self, unseen: bool) -> Self {
        Self { unseen, ..self }
    }
    pub(super) fn is_unseen(&self) -> bool {
        self.unseen
    }
    pub(super) fn new(base: i64, q: XrQuaternionf, space: u32) -> Self {
        Self {
            base,
            measured: [q.x, q.y, q.z, q.w],
            space,
            eye: None,
            tilt: 0.0,
            lens: None,
            line: None,
            hands: Hands::NONE,
            mirrors: [None; 3],
            unseen: false,
        }
    }
    /// The same aim, for a camera put at this head position.
    pub fn at(self, eye: Option<[f32; 3]>) -> Self {
        Self { eye, ..self }
    }
    /// The same aim, for a camera pitched down by `tilt` radians.
    pub fn tilted(self, tilt: f32) -> Self {
        Self { tilt, ..self }
    }
    /// The same moment, for a camera that looks through a scope.
    pub fn through(self, lens: ScopeLens) -> Self {
        Self { eye: None, tilt: 0.0, lens: Some(lens), ..self }
    }
    pub(super) fn tilt(&self) -> f32 {
        self.tilt
    }
    pub(super) fn lens(&self) -> Option<ScopeLens> {
        self.lens
    }
    pub(super) fn line(&self, space: u32) -> Option<Line> {
        self.line.filter(|_| self.space == space)
    }
    pub(super) fn hands(&self, space: u32) -> Hands {
        if self.space == space { self.hands } else { Hands::NONE }
    }
    pub(super) fn mirrors(&self) -> Places {
        self.mirrors
    }
    pub(super) fn eye(&self, space: u32) -> Option<[f32; 3]> {
        self.eye.filter(|_| self.space == space)
    }
}

static AIMS: Mutex<[HeadAim; CAM_POSE_SLOTS]> = Mutex::new([HeadAim::NONE; CAM_POSE_SLOTS]);
pub(super) fn stamp(tag: u32, aim: HeadAim) {
    let aim = HeadAim { line: crosshair::line(), hands: late_hands::noted(), mirrors: comfort::mirror_places(), ..aim };
    AIMS.lock().unwrap_or_else(|e| e.into_inner())[tag as usize % CAM_POSE_SLOTS] = aim;
}
/// The aim behind a tagged near plane (bits `1..6`, as `lookup_stamped_pose`).
pub(super) fn lookup(near: f32) -> HeadAim {
    AIMS.lock().unwrap_or_else(|e| e.into_inner())[(near.to_bits() >> 1) as usize & 63]
}

/// The scope the camera behind a pose tag looks through.
pub(super) fn lens(tag: u32) -> Option<ScopeLens> {
    AIMS.lock().unwrap_or_else(|e| e.into_inner())[tag as usize % CAM_POSE_SLOTS].lens
}

fn angle(a: XrQuaternionf, b: XrQuaternionf) -> f32 {
    // The vector part, since acos loses small angles next to 1.
    let d = q_mul(q_conj(q_norm(a)), q_norm(b));
    2.0 * (d.x * d.x + d.y * d.y + d.z * d.z).sqrt().atan2(d.w.abs())
}

/// Keeps a prediction within `MAX_TURN` of the measured pose.
fn bounded(measured: XrQuaternionf, led: XrQuaternionf) -> XrQuaternionf {
    let turn = angle(measured, led);
    if turn > MAX_TURN {
        q_nlerp(measured, led, MAX_TURN / turn)
    } else {
        q_norm(led)
    }
}

/// So much of a hand's prediction is left out, softly: one held still trembles by about that (m,
/// radians). And no more than this is taken of it.
const HAND_STILL: (f32, f32) = (0.004, 0.012);
const HAND_MOST: (f32, f32) = (0.25, 0.7);

/// Hand Prediction: where the title is told a controller is, from where the runtime has it `now`
/// and where it will have it (`led`) when the picture is shown. Late Hands then has only to put
/// right what the hand did differently, and uncovers that much less of what is behind it.
pub(super) fn hand(now: XrPosef, led: XrPosef) -> XrPosef {
    let past = |x: f32, still: f32, most: f32| if x > 1e-6 { ((x.hypot(still) - still) / x).min(most / x) } else { 0.0 };
    let (a, b) = (now.position, led.position);
    let way = [b.x - a.x, b.y - a.y, b.z - a.z];
    let far = (way[0] * way[0] + way[1] * way[1] + way[2] * way[2]).sqrt();
    let turn = angle(now.orientation, led.orientation);
    if !far.is_finite() || !turn.is_finite() {
        return now;
    }
    let k = past(far, HAND_STILL.0, HAND_MOST.0);
    let mut at = a;
    (at.x, at.y, at.z) = (a.x + k * way[0], a.y + k * way[1], a.z + k * way[2]);
    XrPosef { orientation: q_nlerp(now.orientation, led.orientation, past(turn, HAND_STILL.1, HAND_MOST.1)), position: at }
}

fn percentiles(v: &mut [f32]) -> (f32, f32) {
    if v.is_empty() {
        return (0.0, 0.0);
    }
    v.sort_unstable_by(f32::total_cmp);
    (v[v.len() / 2], v[(v.len() * 95 / 100).min(v.len() - 1)])
}

/// A pair as the headset is about to show it.
pub(super) struct Shown {
    pub pair: u64,
    pub midpoint: bool,
    pub time: i64,
    pub aim: HeadAim,
    /// The pose the picture was drawn with, and the head's now.
    pub drawn: XrQuaternionf,
    pub head: XrQuaternionf,
    pub space: u32,
}

#[derive(Default)]
pub(super) struct Lead {
    /// The newest measured delays, for their median: one hitch must not move the aim.
    delays: [i64; 5],
    count: usize,
    measured_at: i64,
    lead: f64,
    last: i64,
    first_seen: Option<u64>,
    real_seen: Option<u64>,
    previous: Option<(i64, XrQuaternionf)>,
    report: Report,
}

#[derive(Default)]
struct Report {
    delay: Vec<f32>,
    first: Vec<f32>,
    lead: Vec<f32>,
    /// How far the head had turned past the picture, with the pose used and with the one stock uses.
    gap: Vec<f32>,
    stock: Vec<f32>,
    /// Turn asked of the runtime against the turn its answer had.
    asked: f32,
    given: f32,
}

impl Lead {
    /// Forgets the horizon. The pair on screen stays known: still showing it is not a new delay.
    pub(super) fn reset(&mut self) {
        *self = Self {
            first_seen: self.first_seen,
            real_seen: self.real_seen,
            report: std::mem::take(&mut self.report),
            ..Self::default()
        };
    }

    fn delay(&self, now: i64) -> Option<i64> {
        let n = self.count.min(self.delays.len());
        if n < 3 || !(0..=HITCH_NS).contains(&(now - self.measured_at)) {
            return None;
        }
        let mut sorted = self.delays;
        sorted[..n].sort_unstable();
        Some(sorted[n / 2])
    }

    /// How far past `now`, the refresh being prepared, the camera should look (nanoseconds).
    pub(super) fn advance(&mut self, now: i64, period: u64, mode: u32) -> i64 {
        if mode == 0 || now <= 0 || !(4_000_000..=40_000_000).contains(&period) {
            self.lead = 0.0;
            self.last = now;
            return 0;
        }
        let gap = now - self.last;
        if self.last != 0 && !(1..=HITCH_NS).contains(&gap) {
            self.lead = 0.0;
        }
        let step = if self.last == 0 {
            period as f64
        } else {
            (gap as f64).clamp(0.0, 40e6)
        };
        self.last = now;
        let want = self
            .delay(now)
            .map_or(0.0, |d| (d as f64 * strength(mode)).clamp(0.0, CAP_NS));
        // At most a tenth of the time that passes: the camera moves at 0.9 to 1.1 of the head's
        // speed while the horizon changes.
        let filtered = self.lead + (want - self.lead) * (1.0 - (-step / 100e6).exp());
        self.lead = filtered
            .clamp(self.lead - step * 0.1, self.lead + step * 0.1)
            .clamp(0.0, CAP_NS);
        self.lead as i64
    }

    /// The camera's orientation from the runtime's prediction `lead` ahead. Also notes whether the
    /// runtime looks that far at all, which OpenXR leaves to it.
    pub(super) fn aim(
        &mut self,
        now: i64,
        lead: i64,
        head: XrQuaternionf,
        led: XrQuaternionf,
    ) -> XrQuaternionf {
        if let Some((at, before)) = self.previous
            && (1..=40_000_000).contains(&(now - at))
        {
            let speed = angle(before, head) / (now - at) as f32;
            // 20 degrees a second: enough to stand out of the tracker's noise.
            if speed > 0.35e-9 && lead > 5_000_000 {
                self.report.asked += speed * lead as f32;
                self.report.given += angle(head, led);
            }
        }
        bounded(head, led)
    }
    pub(super) fn note_head(&mut self, now: i64, head: XrQuaternionf) {
        self.previous = Some((now, head));
    }

    pub(super) fn shown(&mut self, s: Shown) {
        if s.aim.base <= 0 || s.aim.space != s.space {
            return;
        }
        let delay = s.time - s.aim.base;
        if !(0..=HITCH_NS).contains(&delay) {
            return;
        }
        let ms = delay as f32 * 1e-6;
        if self.first_seen.replace(s.pair) != Some(s.pair) {
            self.report.first.push(ms);
        }
        // An in-between picture stands for an earlier moment than its pair.
        if s.midpoint || self.real_seen.replace(s.pair) == Some(s.pair) {
            return;
        }
        self.delays[self.count % self.delays.len()] = delay;
        self.count += 1;
        self.measured_at = s.time;
        self.report.delay.push(ms);
        self.report.lead.push(self.lead as f32 * 1e-6);
        let [x, y, z, w] = s.aim.measured;
        let stock = angle(XrQuaternionf { x, y, z, w }, s.head).to_degrees();
        // Through a scope the picture is where the rifle points, not the head.
        if stock >= 1.0 && s.aim.lens.is_none() {
            self.report.stock.push(stock);
            self.report.gap.push(angle(s.drawn, s.head).to_degrees());
        }
    }

    /// One line for the pacing report, or `None` when no pair was shown since the last.
    pub(super) fn line(&mut self, mode: u32) -> Option<String> {
        let mut r = std::mem::take(&mut self.report);
        if r.delay.is_empty() {
            return None;
        }
        let pairs = r.delay.len();
        let (d50, d95) = percentiles(&mut r.delay);
        let (f50, _) = percentiles(&mut r.first);
        let (l50, _) = percentiles(&mut r.lead);
        let turns = r.stock.len();
        let (s50, s95) = percentiles(&mut r.stock);
        let (g50, g95) = percentiles(&mut r.gap);
        let runtime = if r.asked > 0.0 {
            format!("{:.2}", r.given / r.asked)
        } else {
            "n/a".into()
        };
        Some(format!(
            "vr: head latency mode={mode} pairs={pairs} pose_to_headset_ms p50={d50:.1} p95={d95:.1} first_image_ms={f50:.1} lead_ms={l50:.1} turning={turns} gap_deg p50={g50:.1} p95={g95:.1} uncompensated p50={s50:.1} p95={s95:.1} runtime_prediction={runtime}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REFRESH: u64 = 6_944_444;

    fn yaw(rad: f32) -> XrQuaternionf {
        XrQuaternionf {
            x: 0.0,
            y: (rad * 0.5).sin(),
            z: 0.0,
            w: (rad * 0.5).cos(),
        }
    }
    fn deg(q: XrQuaternionf) -> f32 {
        (2.0 * q.y.atan2(q.w)).to_degrees()
    }
    fn shown(pair: u64, time: i64, delay: i64) -> Shown {
        Shown {
            pair,
            midpoint: false,
            time,
            aim: HeadAim::new(time - delay, yaw(0.0), 7),
            drawn: yaw(0.0),
            head: yaw(0.0),
            space: 7,
        }
    }
    /// Runs refreshes with a new pair every fourth, all with the same delay.
    fn run(lead: &mut Lead, from: i64, refreshes: i64, delay: i64, mode: u32) -> (i64, i64) {
        let (mut now, mut out) = (from, 0);
        for i in 0..refreshes {
            now += REFRESH as i64;
            if i % 4 == 0 {
                lead.shown(shown(now as u64, now, delay));
            }
            out = lead.advance(now, REFRESH, mode);
        }
        (now, out)
    }

    #[test]
    fn off_never_moves_the_camera_but_still_measures() {
        let mut lead = Lead::default();
        assert_eq!(run(&mut lead, 1_000_000_000, 200, 40_000_000, 0).1, 0);
        let line = lead.line(0).unwrap();
        assert!(
            line.contains("mode=0 pairs=50 ") && line.contains("p50=40.0"),
            "{line}"
        );
        assert!(line.contains("lead_ms=0.0"), "{line}");
        assert!(lead.line(0).is_none());
    }

    #[test]
    fn settles_on_the_measured_delay_its_half_and_the_cap() {
        for (delay, mode, want) in [
            (40, 2, 40.0),
            (40, 1, 20.0),
            (120, 2, 50.0),
            (120, 1, 50.0),
            (3, 2, 3.0),
        ] {
            let mut lead = Lead::default();
            let got = run(&mut lead, 1_000_000_000, 400, delay * 1_000_000, mode).1 as f64 * 1e-6;
            assert!((got - want).abs() < 0.3, "delay={delay} mode={mode}: {got}");
        }
    }

    #[test]
    fn the_horizon_moves_at_a_tenth_of_time_at_most() {
        let mut lead = Lead::default();
        let (mut now, mut before) = (1_000_000_000, 0);
        for i in 0..600 {
            now += REFRESH as i64;
            // The delay jumps between extremes and measurements stop near the end.
            if i % 4 == 0 && i < 500 {
                lead.shown(shown(
                    i,
                    now,
                    if (i / 100) % 2 == 0 {
                        45_000_000
                    } else {
                        5_000_000
                    },
                ));
            }
            let out = lead.advance(now, REFRESH, 2);
            assert!(
                (out - before).abs() <= REFRESH as i64 / 10 + 1,
                "{before} -> {out}"
            );
            before = out;
        }
        assert!(before < 5_000_000, "old measurements must fade: {before}");
    }

    #[test]
    fn a_hitch_and_a_foreign_space_are_not_the_pipeline() {
        let mut lead = Lead::default();
        let (now, settled) = run(&mut lead, 1_000_000_000, 400, 30_000_000, 2);
        lead.shown(shown(1, now, 240_000_000));
        lead.shown(shown(2, now, 900_000_000));
        lead.shown(shown(3, now, -1));
        lead.shown(Shown {
            space: 8,
            ..shown(4, now, 5_000_000)
        });
        lead.shown(Shown {
            aim: HeadAim::NONE,
            ..shown(5, now, 5_000_000)
        });
        let next = lead.advance(now + REFRESH as i64, REFRESH, 2);
        assert!((next - settled).abs() < 300_000, "{settled} -> {next}");
        // The session slept: start again from the measured pose.
        assert_eq!(lead.advance(now + 2_000_000_000, REFRESH, 2), 0);
    }

    #[test]
    fn only_the_first_real_picture_of_a_pair_counts() {
        let mut lead = Lead::default();
        for pair in 0..4u64 {
            let t = 1_000_000_000 + pair as i64 * 40_000_000;
            for (k, midpoint) in [(0, true), (1, true), (2, false), (3, false)] {
                let time = t + k * 10_000_000;
                lead.shown(Shown {
                    midpoint,
                    aim: HeadAim::new(t - 20_000_000, yaw(0.0), 7),
                    ..shown(pair, time, 0)
                });
            }
        }
        assert_eq!(
            (lead.count, lead.delay(1_140_000_000)),
            (4, Some(40_000_000))
        );
        let line = lead.line(2).unwrap();
        assert!(
            line.contains("pairs=4")
                && line.contains("p50=40.0")
                && line.contains("first_image_ms=20.0"),
            "{line}"
        );
    }

    #[test]
    fn reset_drops_the_horizon_and_keeps_the_report() {
        let mut lead = Lead::default();
        let (now, _) = run(&mut lead, 1_000_000_000, 100, 40_000_000, 2);
        lead.reset();
        assert_eq!(lead.advance(now + REFRESH as i64, REFRESH, 2), 0);
        // The pair on screen when the player recentred is still there a refresh later.
        let held = lead.real_seen.unwrap();
        lead.shown(shown(held, now + REFRESH as i64, 90_000_000));
        assert_eq!(lead.count, 0);
        assert!(lead.line(2).unwrap().contains("pairs=25"));
    }

    #[test]
    fn small_angles_survive_and_large_predictions_are_bounded() {
        assert!((angle(yaw(0.0), yaw(1e-4)) - 1e-4).abs() < 1e-6);
        let q = yaw(0.3);
        assert!(
            angle(
                q,
                XrQuaternionf {
                    x: -q.x,
                    y: -q.y,
                    z: -q.z,
                    w: -q.w
                }
            ) < 1e-5
        );
        assert!((deg(bounded(yaw(0.0), yaw(0.1))) - 0.1f32.to_degrees()).abs() < 0.01);
        assert!((deg(bounded(yaw(0.0), yaw(1.2))) - MAX_TURN.to_degrees()).abs() < 1.0);
    }

    /// The whole loop on a real head turn: 90 degrees in half a second, pictures 45 ms late.
    #[test]
    fn a_head_turn_outruns_the_picture_less() {
        let head_at = |ns: i64| {
            let t = ((ns - 3_000_000_000) as f32 * 1e-9 / 0.5).clamp(0.0, 1.0);
            yaw(std::f32::consts::FRAC_PI_2 * t * t * t * (10.0 - 15.0 * t + 6.0 * t * t))
        };
        // Constant speed from the last 5 ms, as a tracker without acceleration would.
        let predict = |now: i64, lead: i64| {
            let step = 5_000_000;
            let v = deg(q_mul(q_conj(head_at(now - step)), head_at(now))) / step as f32;
            yaw((deg(head_at(now)) + v * lead as f32).to_radians())
        };
        let worst = [0, 2].map(|mode| {
            let (mut lead, mut worst) = (Lead::default(), 0.0f32);
            let mut queue = std::collections::VecDeque::new();
            for i in 1..600i64 {
                let now = 1_000_000_000 + i * REFRESH as i64;
                let head = head_at(now);
                let ahead = lead.advance(now, REFRESH, mode);
                let drawn = if ahead > 0 {
                    lead.aim(now, ahead, head, predict(now, ahead))
                } else {
                    head
                };
                lead.note_head(now, head);
                if i % 4 == 0 {
                    queue.push_back((
                        now + 45_000_000,
                        i as u64,
                        HeadAim::new(now, head, 7),
                        drawn,
                    ));
                }
                while queue.front().is_some_and(|f| f.0 <= now) {
                    let (_, pair, aim, drawn) = queue.pop_front().unwrap();
                    lead.shown(Shown {
                        pair,
                        midpoint: false,
                        time: now,
                        aim,
                        drawn,
                        head,
                        space: 7,
                    });
                    worst = worst.max(angle(drawn, head).to_degrees());
                }
            }
            if mode == 2 {
                let ratio = lead.report.given / lead.report.asked;
                assert!(
                    (ratio - 1.0).abs() < 0.1,
                    "runtime prediction ratio {ratio}"
                );
            }
            worst
        });
        assert!(worst[0] > 13.0, "stock falls behind: {worst:?}");
        assert!(worst[1] < worst[0] * 0.5, "compensated: {worst:?}");
    }
}
