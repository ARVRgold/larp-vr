//! Place geometric eyes in the local view plane after the centre pose is resolved.
pub(super) fn apply(frame: &mut [[f32; 4]; 4], roll: f32, shift_m: f32) -> [f32; 3] {
    if roll.is_finite() && roll != 0. {
        let (s, c) = roll.sin_cos();
        // OpenXR +Z roll lifts the right eye. The title stores right, forward,
        // up and position as rows. Preserve row tags and the world sector.
        let (right, up) = (frame[0], frame[2]);
        for i in 0..3 {
            frame[0][i] = c * right[i] + s * up[i];
            frame[2][i] = c * up[i] - s * right[i];
        }
    }
    let delta = std::array::from_fn(|i| frame[0][i] * shift_m);
    for i in 0..3 {
        frame[3][i] += delta[i];
    }
    delta
}

/// Rotates the camera basis `(right = frame[0], forward = frame[1])` rightward around local
/// `up = frame[2]` by `cant_rad` (negative = left, positive = right) for canted Asymmetric AER.
/// Keeps the game's projection matrix 100% symmetric (compatible with `rt_per_eye` GI/reflections).
pub(super) fn cant_yaw(frame: &mut [[f32; 4]; 4], cant_rad: f32) {
    if !cant_rad.is_finite() || cant_rad.abs() < 1e-5 {
        return;
    }
    let (s, c) = cant_rad.sin_cos();
    let (right, fwd) = (frame[0], frame[1]);
    for i in 0..3 {
        frame[0][i] = c * right[i] - s * fwd[i];
        frame[1][i] = c * fwd[i] + s * right[i];
    }
}

/// Pitches the camera down around its own right axis (View Tilt). Leaves the position alone.
pub(super) fn pitch_down(frame: &mut [[f32; 4]; 4], tilt: f32) {
    if !tilt.is_finite() || tilt == 0.0 {
        return;
    }
    let (s, c) = tilt.sin_cos();
    let (fwd, up) = (frame[1], frame[2]);
    for i in 0..3 {
        frame[1][i] = c * fwd[i] - s * up[i];
        frame[2][i] = c * up[i] + s * fwd[i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: [[f32; 4]; 4] = [
        [1., 0., 0., 11.],
        [0., 1., 0., 12.],
        [0., 0., 1., 13.],
        [0.2, 0.3, 1.4, 14.],
    ];
    fn dot(v: [f32; 3], axis: [f32; 4]) -> f32 {
        (0..3).map(|i| v[i] * axis[i]).sum()
    }
    #[test]
    fn geometric_eyes_remain_rectified_at_every_tilt() {
        for pitch in [-0.8_f32, 0., 0.7] {
            let (s, c) = pitch.sin_cos();
            let mut center = BASE;
            center[1] = [0., c, s, 12.];
            center[2] = [0., -s, c, 13.];
            for deg in [-90_f32, -45., -30., 0., 30., 45., 90.] {
                let roll = deg.to_radians();
                let mut left = center;
                let mut right = center;
                let dl = apply(&mut left, roll, -0.034);
                let dr = apply(&mut right, roll, 0.034);
                let sep = std::array::from_fn(|i| right[3][i] - left[3][i]);
                assert!((dot(sep, center[2]) - 0.068 * roll.sin()).abs() < 1e-6);
                assert!((dot(sep, left[0]) - 0.068).abs() < 1e-6);
                assert!(dot(sep, left[1]).abs() < 1e-6);
                assert!(dot(sep, left[2]).abs() < 1e-6);
                assert_eq!(left[..3], right[..3]);
                assert_eq!(left[1], center[1]);
                for i in 0..3 {
                    assert_eq!(dl[i], -dr[i]);
                    assert!(((left[3][i] + right[3][i]) * 0.5 - center[3][i]).abs() < 1e-6);
                }
                for i in 0..4 {
                    assert_eq!(left[i][3], center[i][3]);
                }
            }
        }
    }
    #[test]
    fn off_axis_landmarks_have_equal_vertical_coordinates() {
        let mut l = BASE;
        let mut r = BASE;
        let roll = 30_f32.to_radians();
        apply(&mut l, roll, -0.034);
        apply(&mut r, roll, 0.034);
        for z in [0.4_f32, 1., 3., 100.] {
            let point = [0.26, 0.3 + z, 1.49];
            let y = |eye: [[f32; 4]; 4]| {
                let ray = std::array::from_fn(|i| point[i] - eye[3][i]);
                dot(ray, eye[2]) / dot(ray, eye[1])
            };
            assert!((y(l) - y(r)).abs() < 1e-6);
            // Old path: roll the view, but leave the centres on the level axis.
            let (mut old_l, mut old_r) = (l, r);
            old_l[3] = [0.166, 0.3, 1.4, 14.];
            old_r[3] = [0.234, 0.3, 1.4, 14.];
            assert!(((y(old_l) - y(old_r)).abs() * z - 0.034).abs() < 1e-6);
        }
    }
    #[test]
    fn zero_or_invalid_roll_preserves_level_camera() {
        for angle in [0., f32::NAN, f32::INFINITY] {
            let mut camera = BASE;
            assert_eq!(apply(&mut camera, angle, 0.034), [0.034, 0., 0.]);
            assert_eq!(camera[..3], BASE[..3]);
        }
    }
    #[test]
    fn pitch_down_looks_further_down_and_stays_put() {
        let mut cam = BASE;
        apply(&mut cam, 0.3, 0.032);
        let level = cam;
        pitch_down(&mut cam, 5.5_f32.to_radians());
        let (s, c) = 5.5_f32.to_radians().sin_cos();
        // The level view's forward lies above the middle of the picture. Its right does not move.
        let seen = |row: usize| dot([level[1][0], level[1][1], level[1][2]], cam[row]);
        assert!((seen(1) - c).abs() < 1e-6 && (seen(2) - s).abs() < 1e-6 && seen(0).abs() < 1e-6);
        assert_eq!((cam[0], cam[3]), (level[0], level[3]));
        assert!((0..3).all(|r| cam[r][3] == level[r][3]));
    }
    #[test]
    fn cant_yaw_matches_warp_unrotation() {
        // Real asymmetric headset FOV: L = -52.5..+42.5 deg (cant = -5 deg), R = -42.5..+52.5 deg (cant = +5 deg).
        for (cant_deg, edge_deg, expected_deg) in [
            (-5.0_f32, -52.5_f32, -47.5_f32),
            (-5.0_f32, 42.5_f32, 47.5_f32),
            (5.0_f32, -42.5_f32, -47.5_f32),
            (5.0_f32, 52.5_f32, 47.5_f32),
        ] {
            let cant = cant_deg.to_radians();
            let mut cam = BASE;
            cant_yaw(&mut cam, cant);
            assert!((dot([cam[0][0], cam[0][1], cam[0][2]], cam[1])).abs() < 1e-6);
            assert_eq!(cam[0][3], BASE[0][3]);
            assert_eq!(cam[1][3], BASE[1][3]);
            let (se, ce) = edge_deg.to_radians().sin_cos();
            let wr = [se, 0.0, -ce];
            let (sc, cc) = cant.sin_cos();
            let unrot = [cc * wr[0] + sc * wr[2], wr[1], cc * wr[2] - sc * wr[0]];
            let tx = unrot[0] / -unrot[2];
            assert!((tx - expected_deg.to_radians().tan()).abs() < 1e-5);
        }
    }
}
