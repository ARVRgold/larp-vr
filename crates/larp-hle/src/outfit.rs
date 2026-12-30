//! LarpCity VR: the clothes. Each piece of an outfit brings a skeleton of its own: rings of bones
//! around the chest, the sleeves and the legs, each hung on a bone of the body. The title places
//! them for its own animation before the body is posed around the tracked hands, so without this
//! the arms leave their sleeves.
//!
//! Layout from the title's palette builder: the pieces' skeletons follow the body's, all bones in
//! one count, with one list of parents and one of inverse rest poses.
use super::*;

/// The bones an outfit adds to the body's.
pub(super) struct Outfit {
    /// Where the title keeps it, and so whether it is still the same one.
    key: Vec<usize>,
    /// How many bones the body has: the first of the outfit's comes next.
    first: usize,
    parents: Vec<i16>,
    names: Vec<String>,
    /// As the title has them.
    rest: Vec<(Q, V)>,
    /// What the ones on an arm go by, once the body is known.
    parts: Vec<Option<body::Part>>,
    /// How the title has the ones on an arm beside their rest place there, for the character's
    /// build: averaged, for its animation moves them too.
    build: Vec<Option<(Q, V)>>,
    when: Option<Instant>,
}
/// How long the average looks back, in seconds.
const LOOK_BACK: f32 = 3.0;
/// Further from the rest place than any build: a pose that says nothing about it.
const ODD: f32 = 0.08;

/// The bone's place and turn at rest, from its inverse.
fn at_rest(m: &[f32; 16]) -> (Q, V) {
    // The inverse's columns are the bone's axes.
    let axis = |k: usize| unit([m[k], m[4 + k], m[8 + k]]).unwrap_or([0.0; 3]);
    (qfrom_columns(axis(0), axis(1), axis(2)), rest_place(m))
}

pub(super) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_VR_CLOTHES").as_deref() != Ok("0"))
}

impl Outfit {
    /// How many bones `s` has in all, `bones` of the body and at most `model`.
    pub(super) fn total(s: usize, bones: usize, model: usize) -> Option<usize> {
        let total = usize::try_from(read::<i32>(s.checked_add(0x1d4)?)?).ok()?;
        (on() && (bones + 1..=model).contains(&total)).then_some(total)
    }

    fn key(s: usize, total: usize) -> Option<Vec<usize>> {
        let pieces = read::<i32>(s.checked_add(0x14)?).filter(|n| (2..=48).contains(n))?;
        let mut key = vec![total, read(s + 0x198)?, read(s + 0x1a0)?];
        // The body's own skeleton comes first.
        for k in 0..pieces as usize {
            key.push(read(s + 0x18 + 8 * k)?);
        }
        Some(key)
    }

    /// Reads the outfit of `s` into `kept`, unless that is it already.
    pub(super) fn refresh(kept: &mut Option<Self>, s: usize, bones: usize, total: usize, map: Option<&body::Map>) {
        let Some(key) = Self::key(s, total) else {
            *kept = None;
            return;
        };
        if kept.as_ref().is_none_or(|k| k.key != key || k.first != bones) {
            *kept = Self::load(key, bones, total, map);
            let known = kept.as_ref().map(|k| (k.parents.len(), k.parts.iter().flatten().count()));
            vr::log_msg(&format!("vr: outfit pieces and bones={:?} (bones, on the arms)={known:?}", (kept.as_ref().map(|k| k.key.len() - 4), total - bones)));
        }
    }

    fn load(key: Vec<usize>, first: usize, total: usize, map: Option<&body::Map>) -> Option<Self> {
        let (n, parents, inverse) = (total - first, key[1], key[2]);
        let mut out = Self { first, parents: Vec::with_capacity(n), names: Vec::with_capacity(n), rest: Vec::with_capacity(n), parts: Vec::new(), build: vec![None; n], when: None, key };
        for i in 0..n {
            // A bone's parent comes before it.
            out.parents.push(read::<i16>(parents.checked_add(2 * i)?).filter(|&p| p >= 0 && (p as usize) < first + i)?);
            out.rest.push(at_rest(&read::<[f32; 16]>(inverse.checked_add(64 * i)?)?));
        }
        for &piece in &out.key[4..] {
            let (bones, count) = (read::<usize>(piece.checked_add(0x28)?)?, read::<u16>(piece + 0x6c)?);
            for i in 0..usize::from(count) {
                out.names.push(read::<usize>(bones.checked_add(i * 0x50 + 0x30)?).and_then(read_name).unwrap_or_default().to_ascii_lowercase());
            }
        }
        if out.names.len() != n {
            return None;
        }
        out.parts = map.map_or_else(|| vec![None; n], |map| map.clothes(first, &out.names, &out.parents));
        Some(out)
    }

    /// Moves the clothes with the body: `changes` has the bones of the body that moved, by their
    /// place in `poses`, and gets those of the outfit. `table` has the place of every bone.
    pub(super) fn dress(&mut self, body: Option<(&body::Map, &body::Posed)>, poses: &[Bone], table: &[i16], changes: &mut Vec<(usize, Bone)>) {
        let place = |i: usize| usize::try_from(*table.get(i)?).ok().filter(|&v| v < poses.len());
        let mut moved = vec![None; poses.len()];
        for (idx, bone) in changes.iter() {
            moved[*idx] = Some(*bone);
        }
        let now = Instant::now();
        let dt = self.when.replace(now).map_or(0.0, |was| (now - was).as_secs_f32());
        for (k, &parent) in self.parents.iter().enumerate() {
            let Some(idx) = place(self.first + k).filter(|&idx| moved[idx].is_none()) else { continue };
            let mut bone = poses[idx];
            if !valid(bone) {
                continue;
            }
            // On an arm from its rest place, as the arm's own skin.
            let on_arm = self.parts.get(k).copied().flatten().zip(body);
            let on_arm = on_arm.and_then(|(part, (map, posed))| posed.on_arm(map, part, self.rest[k])).map(|(ours, own)| {
                let build = &mut self.build[k];
                if let Some(own) = own {
                    let off = qrot(conj(own.turn), sub(position(bone), own.at));
                    let turn = qnorm(qmul(conj(qmul(own.turn, own.rest)), orientation(bone)));
                    if length(off) < ODD {
                        let share = (dt / LOOK_BACK).min(1.0);
                        *build = Some(build.map_or((turn, off), |(q, v)| (qblend(q, turn, share), add(v, scale(sub(off, v), share)))));
                    }
                }
                let (turn, off) = build.unwrap_or(([0.0, 0.0, 0.0, 1.0], [0.0; 3]));
                (qnorm(qmul(qmul(ours.turn, ours.rest), turn)), add(ours.at, qrot(ours.turn, off)))
            });
            let new = on_arm.or_else(|| {
                let up = place(parent as usize)?;
                let (was, now) = (poses[up], moved[up]?);
                let turn = qnorm(qmul(orientation(now), conj(orientation(was))));
                Some((qnorm(qmul(turn, orientation(bone))), add(position(now), qrot(turn, sub(position(bone), position(was))))))
            });
            let Some((q, at)) = new else { continue };
            bone[..4].copy_from_slice(&q);
            bone[4..7].copy_from_slice(&at);
            if valid(bone) {
                moved[idx] = Some(bone);
                changes.push((idx, bone));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(q: Q, at: V) -> Bone {
        [q[0], q[1], q[2], q[3], at[0], at[1], at[2], 0.0, 1.0, 1.0, 1.0, 0.0]
    }

    #[test]
    fn clothes_follow_the_bone_they_hang_on_and_each_other() {
        let still = [0.0, 0.0, 0.0, 1.0];
        let quarter = [0.0, 0.0, 0.5f32.sqrt(), 0.5f32.sqrt()];
        // Two bones of the body, a ring's bone on the second, and one that hangs on that. The
        // places in the palette are in another order.
        let mut outfit = Outfit { key: vec![], first: 2, parents: vec![1, 2, 0], names: vec![], rest: vec![], parts: vec![None; 3], build: vec![None; 3], when: None };
        let table = [0i16, 2, 1, 4, 3];
        let mut poses = vec![bone(still, [0.0; 3]); 5];
        poses[2] = bone(still, [0.0, 0.0, 1.0]);
        poses[1] = bone(still, [0.1, 0.0, 1.0]);
        poses[4] = bone(still, [0.2, 0.0, 1.0]);
        let mut changes = vec![(2, bone(quarter, [0.0, 0.5, 1.0]))];
        outfit.dress(None, &poses, &table, &mut changes);
        let at = |idx: usize| changes.iter().find(|c| c.0 == idx).map(|c| position(c.1));
        let near = |a: Option<V>, b: V| assert!(length(sub(a.unwrap(), b)) < 1e-5, "{a:?} {b:?}");
        near(at(1), [0.0, 0.6, 1.0]);
        near(at(4), [0.0, 0.7, 1.0]);
        assert!(at(3).is_none(), "its bone did not move");
        // One moved already stays there.
        let mut changes = vec![(2, bone(quarter, [0.0; 3])), (1, bone(still, [3.0, 0.0, 0.0]))];
        outfit.dress(None, &poses, &table, &mut changes);
        assert_eq!(changes.iter().filter(|c| c.0 == 1).count(), 1);
    }
}
