//! Swimming with the arms: a hand that pushes water back towards the body carries the character
//! ahead, and they glide on for a moment. The title's own swimming does it: it only gets the left
//! stick. The player's own stick wins.

use super::*;
use std::sync::atomic::AtomicU32;

/// The title's task of somebody whose feet carry nothing: swimming, but also falling.
const AFLOAT: u64 = 19;
/// `(point, height*)`: whether there is water at the point's x and y, and how high it stands
/// (viper-community/viper, `GET_WATER_HEIGHT`).
const WATER: (u64, usize) = (0x5D9D_3FC0_230C_96F5, 0x04A8_7930);
/// A swimmer's middle is no further above the water than this (m).
const ABOVE: f32 = 0.6;
/// Slower than this a hand only keeps still in the water (m/s).
const LEAST: f32 = 0.35;
/// How much of full speed one metre of a stroke gives, and how long it lasts (s).
const GAIN: f32 = 2.2;
const GLIDE: f32 = 1.1;
/// Below this nothing is pushed; the title needs this much of the stick to move at all.
const STILL: f32 = 0.12;
const FROM: f32 = 0.4;
/// A hand that is faster was lost and found again (m/s).
const JUMP: f32 = 9.0;
/// How long the speed of a hand is taken over (s).
const SMOOTH: f32 = 0.04;
/// How often the title is asked whether somebody swims.
const ASKS: Duration = Duration::from_millis(200);

pub(super) struct Swim {
    asked: Option<Instant>,
    swims: bool,
    last: Option<Instant>,
    hand: [Option<V>; 2],
    /// How fast each hand goes back towards the body (m/s).
    back: [f32; 2],
    strokes: [bool; 2],
    speed: f32,
}

/// Where the head looks, level, in the room (y up, ahead is -z).
fn ahead([x, y, z, w]: [f32; 4]) -> Option<V> {
    unit([-2.0 * (x * z + w * y), 0.0, 2.0 * (x * x + y * y) - 1.0])
}

impl Swim {
    pub(super) const NONE: Self = Self { asked: None, swims: false, last: None, hand: [None; 2], back: [0.0; 2], strokes: [false; 2], speed: 0.0 };

    /// `hands` in the room. Gives how far to push the stick, and which hand has just begun a stroke.
    fn step(&mut self, now: Instant, hands: [Option<V>; 2], ahead: V) -> (f32, [bool; 2]) {
        let dt = self.last.replace(now).map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32());
        let was = std::mem::replace(&mut self.hand, hands);
        let mut begun = [false; 2];
        // A picture that took very long says nothing about the hands.
        if !(0.0005..0.25).contains(&dt) {
            self.back = [0.0; 2];
            return (0.0, begun);
        }
        self.speed *= (-dt / GLIDE).exp();
        for k in 0..2 {
            let v = was[k].zip(hands[k]).map(|(a, b)| scale(sub(b, a), 1.0 / dt)).filter(|v| length(*v) < JUMP);
            let Some(v) = v else {
                (self.back[k], self.strokes[k]) = (0.0, false);
                continue;
            };
            self.back[k] += (-dot(v, ahead) - self.back[k]) * (1.0 - (-dt / SMOOTH).exp());
            let strokes = self.back[k] > if self.strokes[k] { LEAST * 0.6 } else { LEAST };
            begun[k] = strokes && !self.strokes[k];
            self.strokes[k] = strokes;
            if strokes {
                self.speed = (self.speed + self.back[k] * dt * GAIN).min(1.0);
            }
        }
        (if self.speed > STILL { FROM + (1.0 - FROM) * self.speed } else { 0.0 }, begun)
    }
}

/// How high the water stands over somebody who swims.
static STANDS: AtomicU32 = AtomicU32::new(f32::NEG_INFINITY.to_bits());
/// A swimmer's eyes are no higher over the water than this (m).
const EYES: f32 = 0.5;
/// Eyes as close to the water as this are in it every other moment, with the waves.
const LINE: f32 = 0.35;
/// Whether somebody with the eyes at `height` swims, over water or under it. All is seen through a haze there
/// that the hands light up, or through the surface, which shows them in another place.
pub(super) fn swims(height: f32) -> bool {
    height < f32::from_bits(STANDS.load(Relaxed)) + EYES
}
/// Whether the surface is right at the eyes.
pub(super) fn waterline(height: f32) -> bool {
    (height - f32::from_bits(STANDS.load(Relaxed))).abs() < LINE
}

/// Whether the player is in the water there and not over it.
fn in_water(base: usize, player: usize) -> bool {
    static KNOWN: OnceLock<bool> = OnceLock::new();
    let Some(at) = read::<[f32; 4]>(player + 0x70).map(world).filter(|_| *KNOWN.get_or_init(|| grab::there(base, &[WATER]))) else { return false };
    let mut height = [f32::NAN; 4];
    // SAFETY: on the title's own thread, the command was checked and writes one number.
    let found = unsafe { grab::run(base, WATER, grab::Args::default().vector(at).slot(height.as_mut_ptr() as u64), 1) } & 0xff != 0;
    let there = found && at[2] < height[0] + ABOVE;
    STANDS.store(if there { height[0] } else { f32::NEG_INFINITY }.to_bits(), Relaxed);
    there
}

static PUSH: AtomicU32 = AtomicU32::new(0);
static AT: AtomicU64 = AtomicU64::new(0);

/// On the title's own thread. Gives which hand has just begun a stroke.
pub(super) fn tick(swim: &mut Swim, base: usize, player: usize, now: Instant) -> [bool; 2] {
    let may = vr::hand_swim() != 0 && !vr::in_vehicle() && !vr::in_cutscene();
    if may && swim.asked.is_none_or(|at| now.saturating_duration_since(at) >= ASKS) {
        let swims = people::does(base, player, AFLOAT) && in_water(base, player);
        if !swims {
            STANDS.store(f32::NEG_INFINITY.to_bits(), Relaxed);
        }
        if swims != swim.swims {
            vr::log_msg(&format!("vr: swimming: {swims}"));
        }
        (swim.asked, swim.swims) = (Some(now), swims);
    }
    if !may {
        STANDS.store(f32::NEG_INFINITY.to_bits(), Relaxed);
    }
    if !may || !swim.swims {
        *swim = Swim { asked: swim.asked.filter(|_| may), ..Swim::NONE };
        PUSH.store(0, Relaxed);
        return [false; 2];
    }
    let cs = vr::playing_state();
    let hands = [(cs.left_pos_valid, cs.left_pos), (cs.right_pos_valid, cs.right_pos)]
        .map(|(seen, p)| Some([p.x, p.y, p.z]).filter(|p| cs.active && seen && p.iter().all(|x| x.is_finite())));
    let Some(ahead) = ahead(vr::head_drive_state().head_q) else { return [false; 2] };
    let (push, begun) = swim.step(now, hands, ahead);
    PUSH.store(push.to_bits(), Relaxed);
    AT.store(now_ms(), Relaxed);
    begun
}

/// In the water: how far the strokes push the left stick ahead.
pub fn pushes() -> Option<f32> {
    let live = now_ms().saturating_sub(AT.load(Relaxed)) < 200;
    Some(f32::from_bits(PUSH.load(Relaxed))).filter(|p| live && *p > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1.0 / 45.0;
    const AHEAD: V = [0.0, 0.0, -1.0];

    struct Run(Swim, Instant);
    impl Run {
        /// Both hands go this fast ahead for so long (s). The stick at the end, and how many strokes began.
        fn go(&mut self, speed: f32, secs: f32) -> (f32, usize) {
            let (mut last, mut n) = (0.0, 0);
            for _ in 0..(secs / DT) as usize {
                self.1 += Duration::from_secs_f32(DT);
                let hands = std::array::from_fn(|k| Some(add(self.0.hand[k].unwrap_or([k as f32 * 0.4, 1.2, -0.3]), scale(AHEAD, speed * DT))));
                let (push, begun) = self.0.step(self.1, hands, AHEAD);
                (last, n) = (push, n + begun.iter().filter(|b| **b).count());
            }
            (last, n)
        }
    }
    fn run() -> Run {
        Run(Swim::NONE, Instant::now())
    }

    #[test]
    fn strokes_carry_ahead_and_the_hands_coming_forward_again_do_not() {
        let mut r = run();
        assert_eq!(r.go(1.0, 0.5), (0.0, 0));
        let (push, begun) = r.go(-1.0, 0.5);
        assert!(push > 0.9 && begun == 2, "{push}");
        // Glides on while they come forward for the next one, and stops without one.
        assert!(r.go(1.0, 0.5).0 > 0.6);
        assert!(r.go(-1.0, 0.5).0 > 0.9);
        assert_eq!(r.go(0.0, 3.0).0, 0.0);
    }

    #[test]
    fn hands_that_only_tread_water_do_not_swim() {
        let mut r = run();
        for i in 0..20 {
            assert_eq!(r.go(if i % 2 == 0 { 0.25 } else { -0.25 }, 0.3), (0.0, 0));
        }
    }

    #[test]
    fn a_hand_that_jumps_is_no_stroke() {
        let mut r = run();
        r.go(0.0, 0.2);
        r.1 += Duration::from_secs_f32(DT);
        assert_eq!(r.0.step(r.1, [Some([0.0, 1.2, 0.6]), None], AHEAD), (0.0, [false; 2]));
    }

    #[test]
    fn ahead_is_where_the_head_looks() {
        let near = |a: Option<V>, b: V| assert!(length(sub(a.unwrap(), b)) < 1e-3, "{a:?} {b:?}");
        near(ahead([0.0, 0.0, 0.0, 1.0]), AHEAD);
        // A quarter turn to the left, and looking down.
        let h = std::f32::consts::FRAC_1_SQRT_2;
        near(ahead([0.0, h, 0.0, h]), [-1.0, 0.0, 0.0]);
        near(ahead([-0.3, 0.0, 0.0, (1.0f32 - 0.09).sqrt()]), AHEAD);
    }
}
