//! A picture seen through a rifle's scope. The title's camera looks along the barrel with a narrow lens
//! then, and the picture does not go with the head: a round window, one picture for both eyes, black
//! around it. It is where the rifle points, or in the middle of the view with its horizon level.
use super::openxr::XrQuaternionf;
use super::{q_from_z_roll, q_mul, q_rotate};
use super::stereo::{F_AER, F_AFW, F_HANDS, F_RETICLE, F_SCOPE, StereoConstants};

/// How such a picture is shown. Travels with its pose tag ([`super::HeadAim::through`]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScopeLens {
    /// Half the picture's height on the display, as a tangent.
    pub half: f32,
    /// How much larger everything in it is.
    pub zoom: f32,
    /// How far the eye is beside its middle, to the right and up: at 1 there is hardly a picture left.
    pub beside: [f32; 2],
    /// It is in the middle of the view, wherever the rifle is held.
    pub ahead: bool,
    /// How far it is turned to the left there with the rifle (radians), 0 with a level horizon.
    pub tilt: f32,
}

/// The title's own lens for such a picture (radians), if that is what it was drawn with.
pub(super) fn vfov(drawn: Option<f32>) -> Option<f32> {
    drawn.filter(|f| (0.02..0.60).contains(f))
}

/// The pose of a picture in the middle of the view, its horizon level however the head is tilted, but
/// for `tilt`.
pub(super) fn ahead(head: XrQuaternionf, tilt: f32) -> XrQuaternionf {
    let to = q_rotate(head, [0.0, 0.0, -1.0]);
    let flat = to[0].hypot(to[2]);
    // Straight up or down nothing is level.
    if flat.is_nan() || flat < 0.17 {
        return head;
    }
    let (sy, cy) = ((-to[0]).atan2(-to[2]) * 0.5).sin_cos();
    let (sp, cp) = (to[1].atan2(flat) * 0.5).sin_cos();
    q_mul(XrQuaternionf { x: cy * sp, y: sy * cp, z: -sy * sp, w: cy * cp }, q_from_z_roll(tilt))
}

/// Draws the scope over the picture these constants are for. Only two real eyes show one.
pub(super) fn mark(c: &mut StereoConstants, lens: Option<ScopeLens>) {
    let Some(lens) = lens.filter(|_| c.flags & (F_AER | F_AFW) == F_AER) else { return };
    // The marks of the hands and the crosshair are placed for a view at its own size.
    c.flags = c.flags & !(F_HANDS | F_RETICLE) | F_SCOPE;
    [c.reticle_tx, c.reticle_ty] = lens.beside;
    c.hand_l[0] = lens.zoom.round() as u32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scope_takes_the_place_of_what_is_drawn_for_the_eyes() {
        let lens = ScopeLens { half: 0.5, zoom: 5.0, beside: [0.25, -0.5], ahead: false, tilt: 0.0 };
        let mut c = StereoConstants { flags: F_AER | F_HANDS | F_RETICLE, reticle_tx: 9.0, ..Default::default() };
        let without = c.flags;
        mark(&mut c, None);
        assert!(c.flags == without && c.reticle_tx == 9.0);
        mark(&mut c, Some(lens));
        assert_eq!((c.flags, c.reticle_tx, c.reticle_ty, c.hand_l[0]), (F_AER | F_SCOPE, 0.25, -0.5, 5));
        // The bits from 17 on are a distance there.
        let mut c = StereoConstants { flags: F_AER | F_AFW, ..Default::default() };
        mark(&mut c, Some(lens));
        assert_eq!(c.flags, F_AER | F_AFW);
    }

    #[test]
    fn a_picture_ahead_is_level_and_where_the_head_looks() {
        let turn = |axis: [f32; 3], deg: f32| {
            let (s, c) = (deg.to_radians() * 0.5).sin_cos();
            XrQuaternionf { x: axis[0] * s, y: axis[1] * s, z: axis[2] * s, w: c }
        };
        for (yaw, pitch, roll) in [(0.0, 0.0, 0.0), (35.0, 20.0, 15.0), (-120.0, -50.0, -30.0), (170.0, 5.0, 60.0)] {
            let looks = super::super::q_mul(turn([0.0, 1.0, 0.0], yaw), turn([1.0, 0.0, 0.0], pitch));
            let q = ahead(super::super::q_mul(looks, turn([0.0, 0.0, 1.0], roll)), 0.0);
            let same = q.x * looks.x + q.y * looks.y + q.z * looks.z + q.w * looks.w;
            assert!(same.abs() > 0.99999, "{yaw} {pitch} {roll}: {same}");
        }
        // Turned with the rifle its right side is up when that is turned to the left.
        let side = q_rotate(ahead(turn([0.0, 0.0, 1.0], -40.0), 0.5), [1.0, 0.0, 0.0]);
        assert!((side[1] - 0.5f32.sin()).abs() < 1e-4, "{side:?}");
        // Straight down it stays with the head.
        let down = turn([1.0, 0.0, 0.0], -89.0);
        assert_eq!(ahead(down, 0.0).x, down.x);
    }

    #[test]
    fn only_a_narrow_lens_is_a_scope_s() {
        assert_eq!(vfov(Some(0.17)), Some(0.17));
        assert!(vfov(Some(1.88)).is_none() && vfov(Some(f32::NAN)).is_none() && vfov(None).is_none());
    }
}
