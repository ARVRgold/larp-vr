//! Food and drinks in the hand: brought to the mouth, the character bites or drinks. The title's
//! own button does it.

use super::*;

/// The title's task of somebody with food or a drink in the hand.
const FOOD: u64 = 354;
/// The mouth from the eyes: ahead and down.
const MOUTH: [f32; 2] = [0.05, -0.09];
/// How near the hand has to come, and how far it has to go before the next bite.
const AT: f32 = 0.17;
const AWAY: f32 = 0.26;
/// A hand that stays there goes on eating.
const AGAIN: Duration = Duration::from_millis(1600);

pub(super) struct Food {
    asked: Option<Instant>,
    has: bool,
    there: bool,
    bite: Option<Instant>,
}

impl Food {
    pub(super) const NONE: Self = Self { asked: None, has: false, there: false, bite: None };

    /// Whether it bites now, with a hand this far from the mouth.
    fn step(&mut self, now: Instant, far: Option<f32>) -> bool {
        self.there = far.is_some_and(|d| d < if self.there { AWAY } else { AT });
        if !self.there {
            self.bite = None;
            return false;
        }
        let bites = self.bite.is_none_or(|at| now.saturating_duration_since(at) >= AGAIN);
        if bites {
            self.bite = Some(now);
        }
        bites
    }

    /// On the title's own thread. `palms` in the world, `view` the camera. Whether it bites.
    pub(super) fn tick(&mut self, base: usize, player: usize, palms: [Option<V>; 2], view: Option<Matrix>, now: Instant) -> bool {
        if vr::hand_food() == 0 {
            return false;
        }
        if self.asked.is_none_or(|at| now.saturating_duration_since(at) >= Duration::from_millis(250)) {
            let has = people::does(base, player, FOOD);
            if has != self.has {
                vr::log_msg(&format!("vr: food in the hand: {has}"));
            }
            (self.asked, self.has) = (Some(now), has);
        }
        let mouth = view.filter(|_| self.has).and_then(|v| {
            let [_, ahead, up] = basis(v)?;
            Some(add(world(v[3]), add(scale(ahead, MOUTH[0]), scale(up, MOUTH[1]))))
        });
        let far = mouth.and_then(|m| palms.iter().flatten().map(|p| length(sub(*p, m))).reduce(f32::min));
        let bites = self.step(now, far);
        if bites {
            vr::log_msg(&format!("vr: food at the mouth, {far:.2?} m"));
            vr::press(vr::Presses::Eats, 120);
        }
        bites
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_bite_each_time_the_hand_comes_to_the_mouth() {
        let mut f = Food::NONE;
        let t0 = Instant::now();
        let mut bites = 0;
        let mut at = |f: &mut Food, ms: u64, far: f32| bites += i32::from(f.step(t0 + Duration::from_millis(ms), Some(far)));
        at(&mut f, 0, 0.5);
        for i in 0..40 {
            at(&mut f, 100 + i * 20, 0.16 + 0.03 * (i % 2) as f32);
        }
        at(&mut f, 1000, 0.4);
        at(&mut f, 1100, 0.1);
        assert_eq!(bites, 2);
        // It stays there.
        let mut more = 0;
        for i in 0..200 {
            more += i32::from(f.step(t0 + Duration::from_millis(1120 + i * 20), Some(0.1)));
        }
        assert_eq!(more, 2);
    }
}
