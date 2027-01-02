//! Optional VR controls. Only the title's settings thread changes scene detail.
use super::{vr_log, wrap_pi};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

macro_rules! option {
    ($slot:ident,$get:ident,$set:ident,$max:literal) => {
        option!($slot, $get, $set, $max, 0);
    };
    ($slot:ident,$get:ident,$set:ident,$max:literal,$first:literal) => {
        static $slot: AtomicU32 = AtomicU32::new($first);
        pub fn $get() -> u32 {
            $slot.load(Relaxed)
        }
        pub fn $set(n: u32) {
            $slot.store(n.min($max), Relaxed)
        }
    };
}
option!(ADAPTIVE_LOD, adaptive_lod, set_adaptive_lod, 2);
// How far the crowd and the traffic may thin out to hold the frame rate:
// 0 not at all, 1 to 70%, 2 to 50%, 3 to 30% of what is set.
option!(ADAPTIVE_CROWD, adaptive_crowd, set_adaptive_crowd, 3);
// Virtual stock for two-handed weapons: 0 off, 1 low, 2 medium, 3 high.
option!(VIRTUAL_STOCK, virtual_stock, set_virtual_stock, 3);
// Late Hands: with Late Head Warp hands and weapons are moved to where the controllers are now.
option!(LATE_HANDS, late_hands, set_late_hands, 1, 1);
// With Late Hands: what is behind a hand is remembered from the pictures before, for when it moves away.
option!(HAND_BACKGROUND, hand_background, set_hand_background, 1, 1);
// How the left hand takes a weapon: 0 left trigger near it, 1 automatic when near.
option!(TWO_HAND_GRAB, two_hand_grab, set_two_hand_grab, 1);
// The left hand's share in where a weapon held with both hands points (percent): at 0 the right hand
// turns it alone, at 100 it points from the right hand to the left. Through a scope it is always 0.
option!(LEFT_HAND_AIMS, left_hand_aims, set_left_hand_aims, 100, 50);
// Weapon magazines, slides and finger poses by hand.
// 1 a magazine near its well is drawn to it and goes home by itself, 2 only the hand moves it. (3 was
// one that waited under the weapon; players took it for a bug and it is 1 now.)
// The launcher only knows it on or off and writes that back at every start, so which of them it is has
// a key of its own.
option!(RELOAD_ON, reload_on, set_reload_on, 1);
option!(RELOAD_STYLE, reload_style, set_reload_style, 3, 1);
pub fn manual_reload() -> u32 {
    match (reload_on(), reload_style()) {
        (0, _) => 0,
        (_, 2) => 2,
        _ => 1,
    }
}
pub fn set_manual_reload(n: u32) {
    set_reload_on(n);
    if n != 0 {
        set_reload_style(n);
    }
}
/// From the settings file, where 1 only says that it is on and builds before this wrote 2 and 3.
pub fn load_manual_reload(n: u32) {
    set_reload_on(n);
    if n > 1 {
        set_reload_style(n);
    }
}
option!(WEAPON_FINGERS, weapon_fingers, set_weapon_fingers, 1, 1);
// The drawn fingers go where the player's are on the controllers: the index with its trigger, the
// thumb with the buttons it touches, the others with the grip.
option!(HAND_FINGERS, hand_fingers, set_hand_fingers, 1, 1);
// A flick of the wrist spins a pistol round the trigger finger.
option!(PISTOL_SPIN, pistol_spin, set_pistol_spin, 1, 1);
// How a revolver is loaded: 0 round by round, 1 all rounds together.
option!(REVOLVER_RELOAD, revolver_reload, set_revolver_reload, 1, 1);
// Pump shotguns: 0 the title pumps, 1 the left hand does after each shot.
option!(SHOTGUN_PUMP, shotgun_pump, set_shotgun_pump, 1);
// Blue arrows to what the left hand does next in a reload. The practice has them on.
option!(RELOAD_ARROWS, reload_arrows, set_reload_arrows, 1);
// Bolt-action rifles, with Manual Reload: 0 the title works the bolt, 1 the left hand does to reload, 2 after each shot, too.
option!(BOLT_BY_HAND, bolt_by_hand, set_bolt_by_hand, 2, 1);
// The settings menu: 0 on a flat screen without the world, 1 hanging in the live world.
option!(MENU_IN_WORLD, menu_in_world, set_menu_in_world, 1, 1);
// Whether the weapon in the hand takes the newest camera's place instead of the last arm pose's.
option!(WEAPON_SYNC, weapon_sync, set_weapon_sync, 1, 1);
// How hard a shot throws the weapon in the hands: 0 not at all, 1 light, 2 medium, 3 strong.
option!(WEAPON_RECOIL, weapon_recoil, set_weapon_recoil, 3);
// The red crosshair where the weapon points: 0 a dot alone, 1 four marks round it, 2 larger.
option!(CROSSHAIR, crosshair, set_crosshair, 2, 1);
// Whether it is shown, and shots that start at the muzzle along the barrel, where the sights point.
option!(AIM_DOT, aim_dot, set_aim_dot, 1, 1);
option!(BARREL_SHOTS, barrel_shots, set_barrel_shots, 1, 1);
// The player's body around the hands: 0 the old arms, 1 new arms, 2 new arms and body.
option!(BODY_IK, body_ik, set_body_ik, 2);
// The player's body turns after the head: 0 not at all, 1 once the head is 45 degrees off,
// 2 always.
option!(BODY_TURN, body_turn, set_body_turn, 2, 1);
// How a rifle's scope is looked through: 0 as the title has it, with the left trigger and by the head;
// else along the rifle, 1 with the scope at the eye, 2 with the left grip closed on the rifle, 3 with
// either. Only with [`one_job_per_hand`] and in Native Stereo.
option!(RIFLE_SCOPE, rifle_scope, set_rifle_scope, 3, 3);
/// Whether scopes are looked through along the rifle ([`rifle_scope`]). The title's own view through
/// them, and all that works on it (3D, stabilizer, focus, detail), is for when they are not.
pub fn own_scopes() -> bool {
    rifle_scope() != 0 && one_job_per_hand() && super::stereo_mode() == super::DUAL_PASS
}
/// Whether the weapon is where the player's hand is: its sights are brought to the eye by hand, and
/// nothing may move the camera or the eyes to line them up.
pub(super) fn sights_by_hand() -> bool {
    super::motion_controls() && tracked_hands() != 0
}
// Its horizon and its lines: 0 turn with the rifle, 1 stay upright. The same at the eye and in the
// middle of the view.
option!(SCOPE_UPRIGHT, scope_upright, set_scope_upright, 1, 1);
// Its two enlargements: 0 those of the title's own scope on that rifle, 1 3x and 6x, 2 4x and 8x,
// 3 6x and 12x, 4 8x and 16x.
option!(SCOPE_ZOOM, scope_zoom, set_scope_zoom, 4);
// How much of the hand's trembling is held back (percent): through a scope, and otherwise.
option!(SCOPE_DAMPING, scope_damping, set_scope_damping, 200, 100);
option!(WEAPON_DAMPING, weapon_damping, set_weapon_damping, 200, 100);
// How much larger what a hand holds is drawn: 5% each.
option!(HELD_LARGER, held_larger, set_held_larger, 4);
pub fn held_size() -> f32 {
    1.0 + 0.05 * held_larger() as f32
}
// Pistols and revolvers on top of that, 5% each: they look small beside the hand.
option!(PISTOL_LARGER, pistol_larger, set_pistol_larger, 4, 2);
pub fn pistol_size() -> f32 {
    1.0 + 0.05 * pistol_larger() as f32
}
// Guns sit in the hand where the title's own animation holds them, the barrel in line with the
// forearm and the web of the thumb on the backstrap; 0: at the palm and 11 degrees down.
option!(WEAPON_SEAT, weapon_seat, set_weapon_seat, 1, 1);
// The right grip closed at a place on the body draws a weapon or puts it away: 1 at the right hip
// and behind the right shoulder the last one, 2 each weapon has its own place.
option!(HOLSTERS, holsters, set_holsters, 2, 2);
// Whether a short squeeze of the right grip also draws away from those places. Only with
// [`one_job_per_hand`].
option!(DRAW_ANYWHERE, draw_anywhere, set_draw_anywhere, 1);
// Native Stereo may draw more than 30 pairs a second ([`pairs_uncapped`]).
option!(FREE_PAIRS, free_pairs, set_free_pairs, 1, 1);
/// Whether the title's cap of 60 pictures a second counts pairs of them now.
pub(crate) fn pairs_uncapped() -> bool {
    free_pairs() != 0 && super::active() && super::native_stereo()
}
// Loose things are picked up with the grips and thrown. Only with [`one_job_per_hand`].
option!(HAND_GRAB, hand_grab, set_hand_grab, 1, 1);
// So are small things the title keeps frozen, the goods on a shelf.
option!(HAND_GOODS, hand_goods, set_hand_goods, 1, 1);
// What a free hand can take near the player has a small mark on it.
option!(HAND_MARKS, hand_marks, set_hand_marks, 1, 1);
// Doors follow a hand that holds them and open for one that pushes. As above.
option!(HAND_DOORS, hand_doors, set_hand_doors, 1, 1);
// A grip closed on somebody holds them, with nothing in the hands. As above. Who is knocked out
// 1: stays in the hand, 2: goes onto the shoulder.
option!(HAND_PEOPLE, hand_people, set_hand_people, 2, 1);
// Fists hit who they meet, as hard as they are fast, and catch blows before the face. Off, a swing
// is the title's button for its own punch.
option!(HAND_FISTS, hand_fists, set_hand_fists, 1, 1);
// So do blades and clubs in the right hand, where they meet somebody. Off, as above.
option!(HAND_BLADES, hand_blades, set_hand_blades, 1, 1);
// What is thrown flies the way the hand swings, or to where it points. Off, to where the player looks.
option!(HAND_THROWS, hand_throws, set_hand_throws, 1, 1);
// A fishing rod casts, hooks and reels as the hands move.
option!(HAND_FISHING, hand_fishing, set_hand_fishing, 1, 1);
// A knife points 0: down out of the fist, as the title's own animation has it, 1: up and ahead.
option!(KNIFE_GRIP, knife_grip, set_knife_grip, 1, 1);
// A gun pointed at somebody is aimed at them, without the left trigger. As above.
option!(GUN_THREAT, gun_threat, set_gun_threat, 1, 1);
// Who meets the player faster than at a stroll staggers.
option!(PEOPLE_STAGGER, people_stagger, set_people_stagger, 1, 1);
// The performance panel and the practice board are a layer of their own that keeps still before
// the eyes; 0: drawn into the title's picture.
option!(HEAD_PANELS, head_panels, set_head_panels, 1, 1);
// The right controller points at the slots of the title's weapon wheel.
option!(WHEEL_LASER, wheel_laser, set_wheel_laser, 1, 1);
// Getting into a vehicle, the way the player looks then becomes the vehicle's ahead.
option!(VEHICLE_FORWARD, vehicle_forward, set_vehicle_forward, 1, 1);
// In a vehicle the hands follow the controllers, and hold the wheel from a grip that closes there; 0:
// they are on the wheel until the phone or a weapon is out. Only with [`one_job_per_hand`].
option!(VEHICLE_HANDS, vehicle_hands, set_vehicle_hands, 1, 1);
// The left stick is gas and brake, too. Only with [`one_job_per_hand`].
option!(STICK_DRIVES, stick_drives, set_stick_drives, 1, 1);
// The head to the side steers a motorcycle. As above.
option!(BIKE_LEAN, bike_lean, set_bike_lean, 1, 1);
// How much of its pitch and roll the view takes from a plane, and from every other vehicle: 0 none, 1 half,
// 2 all of it, 3 what the launcher says.
option!(PLANE_LEAN, plane_lean, set_plane_lean, 2, 2);
option!(VEHICLE_LEAN, vehicle_lean, set_vehicle_lean, 3, 3);
// Ladders are climbed with the hands, and food is eaten at the mouth. As above.
option!(HAND_CLIMB, hand_climb, set_hand_climb, 1, 1);
// In the water the hands' strokes swim, in either button layout.
option!(HAND_SWIM, hand_swim, set_hand_swim, 1, 1);
// A hand that pulls opens the parachute, and both hands steer it by its lines.
// With 1 the view goes along as the parachute turns, with 2 it stays as on foot.
option!(HAND_CHUTE, hand_chute, set_hand_chute, 2, 1);
// A grip takes the throttle beside the wheel of a boat.
option!(HAND_THROTTLE, hand_throttle, set_hand_throttle, 1, 1);
// Both hands take a kayak's paddle, and its strokes drive.
option!(HAND_PADDLE, hand_paddle, set_hand_paddle, 1, 1);
// A wave greets people and a raised middle finger taunts them, in either button layout.
option!(HAND_GESTURES, hand_gestures, set_hand_gestures, 1, 1);
option!(HAND_FOOD, hand_food, set_hand_food, 1, 1);
// The grip of a hand next to a thing takes what the title has a prompt with Y for.
option!(HAND_TAKE, hand_take, set_hand_take, 1, 1);
// How the right stick turns the view on foot: 0 smoothly, else a step for each push, 1 by 30, 2 by
// 45, 3 by 60 degrees.
option!(SNAP_TURN, snap_turn, set_snap_turn, 3);
/// The step in radians, if it turns in steps.
pub fn snap_step() -> Option<f32> {
    [None, Some(30.0), Some(45.0), Some(60.0)][(snap_turn() as usize).min(3)].map(f32::to_radians)
}
// The view narrows while the sticks move or turn the player: 0 not, 1 a little, 2 a lot.
option!(TUNNEL, tunnel, set_tunnel, 2);
// The right controller points at the settings menu's rows and its trigger chooses them.
option!(LASER_MENU, laser_menu, set_laser_menu, 1, 1);
// How far the player is with the controls: 0 never told where to learn them, 1 told, 2 practised.
option!(CONTROLS_LEARNED, controls_learned, set_controls_learned, 2);
// How often the player was told what the triggers do with a weapon at the wheel.
option!(VEHICLE_HINT, vehicle_hint, set_vehicle_hint, 3);
// And how an aircraft is flown.
option!(FLIGHT_HINT, flight_hint, set_flight_hint, 3);
/// And how to fish.
option!(FISHING_HINT, fishing_hint, set_fishing_hint, 3);
// The phone in the hand: 0 as the title has it, 1 with the right stick as its D-pad, 2 also taken
// out with B.
option!(PHONE_CONTROLS, phone_controls, set_phone_controls, 2);
// What the controllers' buttons do on foot and at the wheel: 0 as an Xbox pad has them, 1 one job
// per hand. The right hand holds the weapon (its grip is LB, B drops the magazine, the stick's
// click crouches and held takes cover); the left one is the D-pad while its grip is held, steers
// and holds the phone.
option!(BUTTON_LAYOUT, button_layout, set_button_layout, 1, 1);
pub fn one_job_per_hand() -> bool {
    button_layout() == 1
}
/// Steering by moving the left hand while its grip is held: 0 off, else how much a move of the hand
/// steers, in percent. Only with [`one_job_per_hand`].
static HAND_STEERING: AtomicU32 = AtomicU32::new(100);
pub fn hand_steering() -> u32 {
    HAND_STEERING.load(Relaxed)
}
/// The first builds with this kept 1 to 3: a far, a middle and a short way.
pub fn set_hand_steering(n: u32) {
    HAND_STEERING.store(match n { 0 => 0, 1 => 70, 2 => 100, 3 => 150, n => n.clamp(40, 200) }, Relaxed)
}
/// Flying by moving the hands while their grips are held: 0 off, else how much a move steers, in
/// percent. Only with [`one_job_per_hand`].
static HAND_FLYING: AtomicU32 = AtomicU32::new(100);
pub fn hand_flying() -> u32 {
    HAND_FLYING.load(Relaxed)
}
pub fn set_hand_flying(n: u32) {
    HAND_FLYING.store(if n == 0 { 0 } else { n.clamp(40, 200) }, Relaxed)
}
// Which hand has the stick of an aircraft: 0 as in its cockpit, where a pilot who sits on the left has
// the throttle between the seats, to the right; 1 always the right one, 2 always the left one.
option!(FLIGHT_HANDS, flight_hands, set_flight_hands, 2);
// With [`one_job_per_hand`], the hand that has the phone: 0 the left one, with its grip and stick
// and its X and Y; 1 the right one, as the title has it, with B to take it out, the right stick to
// move on it and the title's own keys.
option!(PHONE_HAND, phone_hand, set_phone_hand, 1);
// Cutscenes: 0 the title's wide picture on a panel of `menu_screen_deg`, which makes everything in
// it smaller, 1 all round the player and as large as life, 2 the title's own shots on a flat screen
// of that size, for which the head does not move the camera.
option!(CUTSCENE_VIEW, cutscene_view, set_cutscene_view, 2, 1);
// The title's films keep their blur and coloured fringes towards the edges of the view. They only
// look right from one place, and in the headset the eyes go there.
option!(FILM_BLUR, film_blur, set_film_blur, 1);
// The mirrors of the vehicle the player sits in: 0 as the title has them, 1 turned to the player's
// head and with nearly the same view for both eyes. They are hardly wider than the eyes are apart:
// as they are, one eye sees the road and the other the inside of the vehicle. 2 besides curved, as
// real ones at the sides are: they show more of the road, and smaller.
option!(CAR_MIRRORS, car_mirrors, set_car_mirrors, 2, 2);
/// What the tracers of reflections are told of the mirrors, 0 in the first for nothing. There the
/// highest bit is for seen from nearly the middle of the eyes, the next for curved, and then come
/// 15 bits each for where straight back goes on the level and for its height. After it the
/// mirrors from the middle of the eyes, in the world's directions (m): the one in the middle of
/// the vehicle, the left and the right one.
pub type Mirrors = [u32; 10];
static MIRRORS: std::sync::Mutex<Mirrors> = std::sync::Mutex::new([0; 10]);
// Around these mirrors the in-between pictures show the newest real one (`mirror_frames`): 0 off,
// 1 on, 2 marks them to look at.
option!(MIRROR_FRAMES, mirror_frames, set_mirror_frames, 2, 1);
// Pictures from the title's own motion (`between`): 0 none, they are searched for, 1 between two
// real ones, 2 ahead of the newest real one, which is then shown sooner. 3 and 4 are the same with
// marks where each pixel is from: green the newest real picture, blue the one before, pink the other
// eye's, red none of them.
option!(EXACT_FRAMES, exact_frames, set_exact_frames, 4, 1);
// Late Head Warp goes by the depth of such a picture itself (1), not by that of the pair after it.
option!(EXACT_DEPTH, exact_depth, set_exact_depth, 1, 1);
// What is where in such a picture: by where each pixel of the real one lands (1), or by the search
// there was before (0), which left bits of the background in moving outlines. 2: as 1, and what an
// eye has never seen behind something near is taken from the other eye where that one sees it.
option!(CLEAN_EDGES, clean_edges, set_clean_edges, 2, 2);
// The field of view: as large as this headset shows (1, `view_tilt::whole`), or the chosen number (0).
option!(WHOLE_VIEW, whole_view, set_whole_view, 1, 1);
// The menu has the test tools: five pulls of the trigger on its name show them or hide them again.
option!(TEST_TOOLS, test_tools, set_test_tools, 1);
// The driver's low latency mode (`crate::reflex`) in a headset: 0 paused, 1 as set for the monitor.
option!(VR_REFLEX, vr_reflex, set_vr_reflex, 1);
// Somebody limp in a hand is drawn at the palm, wherever the title's physics have them by then.
option!(BODY_IN_HAND, body_in_hand, set_body_in_hand, 1, 1);
// Hand Prediction (`pose_lead::hand`).
option!(HAND_LEAD, hand_lead, set_hand_lead, 1, 1);
static PLACES: std::sync::Mutex<super::mirror_frames::Places> = std::sync::Mutex::new([None; 3]);
pub(super) fn mirror_places() -> super::mirror_frames::Places {
    *PLACES.lock().unwrap_or_else(|e| e.into_inner())
}
/// The player looks out of a vehicle's inside: the way straight back from it, and its mirrors.
pub fn set_mirrors(seen: Option<([f32; 3], [Option<[f32; 3]>; 3])>) {
    *PLACES.lock().unwrap_or_else(|e| e.into_inner()) = seen.map_or([None; 3], |(_, at)| at);
    *MIRRORS.lock().unwrap_or_else(|e| e.into_inner()) = seen.map_or([0; 10], |(back, at)| told(car_mirrors(), back, at));
}
/// How the glasses at the left and the right were found to stand in the world since the last call,
/// each with the way straight back from the vehicle in that picture.
pub fn mirror_normals() -> [Option<([f32; 3], [f32; 3])>; 2] {
    crate::rt::mirror_normals().map(|seen| seen.map(|(normal, word)| (normal, straight_back(word))))
}
fn straight_back(word: u32) -> [f32; 3] {
    let round = ((word >> 15 & 0x7fff) as f32 / 32767.0 - 0.5) * std::f32::consts::TAU;
    let z = (word & 0x7fff) as f32 / 16383.5 - 1.0;
    let level = (1.0 - z * z).max(0.0).sqrt();
    [round.cos() * level, round.sin() * level, z]
}
pub(crate) fn mirrors() -> Mirrors {
    *MIRRORS.lock().unwrap_or_else(|e| e.into_inner())
}
fn told(how: u32, back: [f32; 3], at: [Option<[f32; 3]>; 3]) -> Mirrors {
    let mut out = [0; 10];
    if how == 0 {
        return out;
    }
    let part = |v: f32| ((v.clamp(0.0, 1.0) * 32767.0).round()) as u32;
    let round = back[1].atan2(back[0]) / std::f32::consts::TAU + 0.5;
    out[0] = 1 << 31 | u32::from(how == 2) << 30 | part(round) << 15 | part(back[2] * 0.5 + 0.5);
    for (i, v) in at.iter().flat_map(|at| at.unwrap_or([1.0e3; 3])).enumerate() {
        out[1 + i] = v.to_bits();
    }
    out
}
#[test]
fn the_way_back_fits_beside_the_switches() {
    for back in [[0.0f32, -1.0, 0.0], [0.6, 0.0, 0.8], [-1.0, 0.0, 0.0], [-0.48, 0.64, -0.6]] {
        let w = told(2, back, [None; 3])[0];
        assert_eq!(w >> 30, 3);
        assert!(straight_back(w).iter().zip(back).all(|(a, b)| (a - b).abs() < 3e-4), "{back:?} {:?}", straight_back(w));
    }
    let left = [None, Some([-0.5, 0.25, -0.125]), None];
    assert_eq!(told(0, [0.0, 1.0, 0.0], left), [0; 10]);
    let one = told(1, [0.0, 1.0, 0.0], left);
    assert_eq!((one[0] >> 30, one[4..7].iter().map(|&v| f32::from_bits(v)).collect::<Vec<_>>()), (2, vec![-0.5, 0.25, -0.125]));
    assert!(f32::from_bits(one[1]) > 100.0 && f32::from_bits(one[9]) > 100.0);
}
/// The title looks at a thing up close through a narrow lens from elsewhere than the player's eyes:
/// a keypad, a cap being tried on. Life-size it would be small and far, so it is flat in every view.
static CLOSE_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_close_up(on: bool) {
    if CLOSE_UP.swap(on, Relaxed) != on {
        vr_log(&format!("vr: close-up={on}"));
    }
}
pub fn life_size_cutscene() -> bool {
    super::in_cutscene() && cutscene_view() == 1 && !CLOSE_UP.load(Relaxed)
}
pub fn flat_cutscene() -> bool {
    super::in_cutscene() && (cutscene_view() == 2 || CLOSE_UP.load(Relaxed))
}
/// How much taller than its shot a flat cutscene is drawn on a picture of `aspect`. The shots are
/// framed for 16:9: a narrower picture of the same height would cut off their sides.
fn open_matte(aspect: f32) -> f32 {
    if flat_cutscene() && aspect.is_finite() { taller(aspect) } else { 1.0 }
}
fn taller(aspect: f32) -> f32 {
    (16.0 / 9.0 / aspect.clamp(0.5, 4.0)).max(1.0)
}
/// The vertical view in degrees that has the sides of a 16:9 shot of `fov` degrees too.
pub fn open_matte_fov(fov: f32, aspect: f32) -> f32 {
    let by = open_matte(aspect);
    if by == 1.0 || !(1.0..=120.0).contains(&fov) { fov } else { opened(fov, by) }
}
fn opened(fov: f32, by: f32) -> f32 {
    (((fov * 0.5).to_radians().tan() * by).atan() * 2.0).to_degrees()
}
#[cfg(test)]
mod matte {
    #[test]
    fn a_flat_shot_keeps_the_sides_of_its_film() {
        let aspect = 2688.0 / 2496.0;
        let by = super::taller(aspect);
        for fov in [12.0_f32, 27.0, 50.0] {
            let wide = |fov: f32, aspect: f32| (fov * 0.5).to_radians().tan() * aspect;
            assert!((wide(super::opened(fov, by), aspect) - wide(fov, 16.0 / 9.0)).abs() < 1e-5);
        }
        assert_eq!(super::taller(16.0 / 9.0), 1.0);
        assert_eq!(super::taller(21.0 / 9.0), 1.0);
    }
}
pub fn phone_in_left_hand() -> bool {
    one_job_per_hand() && phone_hand() == 0
}
// How much larger the phone is drawn, and further from the wrist: 10% each.
option!(PHONE_LARGER, phone_larger, set_phone_larger, 5);
// A finger of the other hand strokes and taps the phone.
option!(PHONE_TOUCH, phone_touch, set_phone_touch, 1, 1);
pub fn phone_size() -> f32 {
    1.0 + 0.1 * phone_larger() as f32
}
/// How far the head may turn from the drawn body, in radians.
pub fn body_turn_limit() -> Option<f32> {
    match body_turn() {
        0 => None,
        1 => Some(std::f32::consts::FRAC_PI_4),
        _ => Some(0.0),
    }
}
option!(PACING_TRACE, pacing_trace, set_pacing_trace, 1);
// Native Stereo with the title's list calls translated by threads of the layer's, from the next
// start on (`crate::xr::native_deferred_at_launch`).
option!(NATIVE_DEFER_LISTS, native_defer_lists, set_native_defer_lists, 1);
// What moves by itself moves once for both eyes (`dual::once`): 0 nothing, 1 spray, smoke and
// sparks, 2 the wind too.
option!(SHARED_MOTION, shared_motion, set_shared_motion, 2, 2);
// Water and the marks on things at their real distance in native stereo (`dual::own_origin`):
// 0 as before, 1 on.
option!(WATER_DEPTH, water_depth, set_water_depth, 1, 1);
option!(HUD_FOLLOW, hud_follow, set_hud_follow, 2);
option!(AFW_NEAR, afw_near, set_afw_near, 5);
static AFW_NEAR_VEH: AtomicU32 = AtomicU32::new(1);
pub fn afw_near_veh() -> u32 {
    AFW_NEAR_VEH.load(Relaxed)
}
pub fn set_afw_near_veh(n: u32) {
    AFW_NEAR_VEH.store(n.min(1), Relaxed)
}
option!(HYBRID_FILL, hybrid_fill, set_hybrid_fill, 1);
/// Kestrel Hybrid: keep mirrors, reflections and highlights in place in the projected eye
/// (searched view-dependent shift). 0 Off (default), 1 On, 2 Debug (tints touched pixels).
/// Kestrel Hybrid + DLSS FG: give DLSS-G camera-reprojected motion vectors instead of
/// optical flow alone (which leaves halos on foliage against the sky). Experimental, Off.
/// Kestrel Hybrid edge stabilization: 0 off (default, no visible effect in testing), 1-3 low..high.
static HYBRID_SETTLE: AtomicU32 = AtomicU32::new(0);
pub fn hybrid_settle() -> u32 {
    HYBRID_SETTLE.load(Relaxed)
}
pub fn set_hybrid_settle(n: u32) {
    HYBRID_SETTLE.store(n.min(3), Relaxed)
}
/// Kestrel Hybrid debug view: 0 off, 1 no reconstruction (both eyes show the newest view,
/// flat), 2 colour the reconstruction paths.
static HYBRID_DEBUG: AtomicU32 = AtomicU32::new(0);
pub fn hybrid_debug() -> u32 {
    HYBRID_DEBUG.load(Relaxed)
}
pub fn set_hybrid_debug(n: u32) {
    HYBRID_DEBUG.store(n.min(2), Relaxed)
}
static HYBRID_REFLECT: AtomicU32 = AtomicU32::new(0);
pub fn hybrid_reflect() -> u32 {
    HYBRID_REFLECT.load(Relaxed)
}
pub fn set_hybrid_reflect(n: u32) {
    HYBRID_REFLECT.store(n.min(2), Relaxed)
}
option!(TRACKED_HANDS, tracked_hands, set_tracked_hands, 2);
/// `6DoF Motion Controls` = 1: larp-vr's own arm IK (first person).
pub fn larp_arms() -> bool {
    tracked_hands() == 1
}
/// `6DoF Motion Controls` = 2: an external body mod in `mods\` moves the arms; larp-vr's arm IK and
/// motion aim stay off and the camera mode is left alone. Saved as `skeletal_ik = 2` in
/// vr_settings.ini, which such a mod can read.
pub fn external_arms() -> bool {
    tracked_hands() == 2
}
static TIER: AtomicU32 = AtomicU32::new(0);
pub fn adaptive_tier() -> u32 {
    TIER.load(Relaxed).min(limit(adaptive_lod()))
}
fn limit(mode: u32) -> u32 {
    match mode {
        1 => 6,
        2 => 8,
        _ => 0,
    }
}

/// Percent of the set crowd and traffic density the title should use now.
static CROWD_PCT: AtomicU32 = AtomicU32::new(100);
pub fn adaptive_crowd_pct() -> u32 {
    if adaptive_crowd() == 0 { 100 } else { CROWD_PCT.load(Relaxed) }
}
fn crowd_floor(mode: u32) -> u32 {
    match mode {
        1 => 70,
        2 => 50,
        3 => 30,
        _ => 100,
    }
}

/// Mean wait in the cap (ms) that counts as real headroom. A held rate alone
/// does not: at the edge the wait is near zero, and with room to spare it is
/// ten and more. Without a reading the rate has to do.
const HEADROOM_MS: f64 = 5.0;

/// One reading of the paced frames: display time, native frames, the time
/// one may take (ns), and the cap's counters.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    now: i64,
    frames: u64,
    budget: u64,
    held: (u64, u64),
}
impl Reading {
    pub(super) fn take(now: i64, frames: u64, period: u64) -> Self {
        // Native Stereo presents each eye of a pair, so two frames a picture.
        // 1x has no cap to hold: half the refresh is what it has to sustain.
        let budget = if super::native_stereo() {
            native_budget(period, super::native_rate())
        } else {
            period * lock_divider()
        };
        Self { now, frames, budget, held: crate::dlssfg::optical_pacing::held_totals() }
    }
}
fn native_budget(period: u64, rate: u32) -> u64 {
    period * u64::from(rate.max(2)) / 2
}
/// Room to spare: the wait in the cap for one picture, or frames well past
/// the target where no cap holds them.
fn has_room(ratio: f64, spare: Option<f64>, presents: f64) -> bool {
    ratio >= 1.15 || spare.is_none_or(|ms| ms * presents >= HEADROOM_MS)
}
/// What a window of about a second gave.
enum Window {
    Open,
    Broken,
    /// Achieved part of the target, and whether there was room to spare.
    Closed(f64, bool),
}
fn window(base: &mut Option<Reading>, r: Reading) -> Window {
    let b = *base.get_or_insert(r);
    let dt = r.now.saturating_sub(b.now);
    if r.budget == 0 || dt < 0 || dt > 2_000_000_000 || r.budget.abs_diff(b.budget) > b.budget / 50 || r.frames < b.frames {
        return Window::Broken;
    }
    if dt < 1_000_000_000 {
        return Window::Open;
    }
    *base = Some(r);
    let spare = crate::dlssfg::optical_pacing::spare_ms(b.held, r.held);
    let ratio = (r.frames - b.frames) as f64 * r.budget as f64 / dt as f64;
    let presents = if super::native_stereo() { 2.0 } else { 1.0 };
    Window::Closed(ratio, has_room(ratio, spare, presents))
}

/// Thins the crowd and the traffic once Adaptive LOD has nothing left to
/// give. The density only governs who spawns, so the effect takes seconds:
/// every step waits, and a step back that did not hold makes the next wait
/// longer.
pub(super) struct Crowd {
    base: Option<Reading>,
    pct: u32,
    low: u32,
    stable: u32,
    hold: u32,
    /// Windows since the last step up, and since the last step down.
    raised: u32,
    lowered: u32,
}
impl Default for Crowd {
    fn default() -> Self {
        Self {
            base: None, pct: 100, low: 0, stable: 0,
            hold: Self::HOLD, raised: u32::MAX, lowered: 0,
        }
    }
}
impl Crowd {
    const STEP: u32 = 10;
    const LOW: u32 = 4;
    const HOLD: u32 = 20;
    const HOLD_MAX: u32 = 160;
    fn observe(&mut self, r: Reading, floor: u32, lod: (u32, u32)) {
        if floor >= 100 {
            *self = Self::default();
            return;
        }
        self.pct = self.pct.max(floor);
        let (ratio, room) = match window(&mut self.base, r) {
            Window::Open => return,
            // A menu, a load or a new refresh rate: count again, keep the rest.
            Window::Broken => return self.pause(),
            Window::Closed(ratio, room) => (ratio, room),
        };
        self.raised = self.raised.saturating_add(1);
        self.lowered = self.lowered.saturating_add(1);
        if self.lowered >= 300 {
            self.hold = Self::HOLD;
        }
        let (tier, tier_max) = lod;
        if ratio < 0.96 {
            self.stable = self.stable.saturating_sub(5);
            self.low = if ratio > 0.25 && tier >= tier_max { self.low + 1 } else { 0 };
            if self.low >= Self::LOW && self.pct > floor {
                if self.raised < 90 {
                    self.hold = (self.hold * 2).min(Self::HOLD_MAX);
                    self.raised = u32::MAX;
                }
                self.pct = self.pct.saturating_sub(Self::STEP).max(floor);
                self.low = 0;
                self.stable = 0;
                self.lowered = 0;
            }
        } else {
            self.low = 0;
            if ratio >= 0.97 && room && tier <= 1 {
                self.stable += 1;
            }
            if self.stable >= self.hold && self.pct < 100 {
                self.pct = (self.pct + Self::STEP).min(100);
                self.stable = 0;
                self.raised = 0;
            }
        }
    }
    fn pause(&mut self) {
        self.base = None;
        self.low = 0;
    }
    pub(super) fn frame(&mut self, live: bool, r: Reading) {
        // Synced Stereo never supplies a paced sample to restore a previous reduction.
        let floor = if super::stereo_synced() { 100 } else { crowd_floor(adaptive_crowd()) };
        if !live && floor < 100 {
            self.pause();
            return;
        }
        self.observe(r, floor, (adaptive_tier(), limit(adaptive_lod())));
        if CROWD_PCT.swap(self.pct, Relaxed) != self.pct {
            vr_log(&format!(
                "vr: adaptive crowd={}% target={:.1}Hz",
                self.pct,
                1e9 / r.budget.max(1) as f64
            ));
        }
    }
}
impl Drop for Crowd {
    fn drop(&mut self) {
        CROWD_PCT.store(100, Relaxed);
    }
}

fn lock_divider() -> u64 {
    match super::fps_lock_mode() {
        3 => 4,
        2 => 3,
        1 => 2,
        _ if super::afw_fg_selected() => 2,
        _ => 1,
    }
}

pub(super) struct Governor {
    base: Option<Reading>,
    tier: u32,
    pressure: u8,
    stable: u32,
    /// Windows with headroom before a level comes back. Doubles when the
    /// last one did not hold, so the detail does not go back and forth.
    hold: u32,
    raised: u32,
    lowered: u32,
}
impl Default for Governor {
    fn default() -> Self {
        Self { base: None, tier: 0, pressure: 0, stable: 0, hold: Self::HOLD, raised: u32::MAX, lowered: 0 }
    }
}
impl Governor {
    const HOLD: u32 = 10;
    const HOLD_MAX: u32 = 40;
    // Count native submissions over a window, never interpolated frames. At a
    // half-rate cap the best sustainable ratio is 1, so the wait in the cap
    // tells whether there is room for more detail.
    fn observe(&mut self, r: Reading, max: u32) -> u32 {
        if max == 0 || r.budget == 0 {
            *self = Self::default();
            return 0;
        }
        self.tier = self.tier.min(max);
        let (ratio, room) = match window(&mut self.base, r) {
            Window::Open => return self.tier,
            Window::Broken => {
                *self = Self::default();
                return 0;
            }
            Window::Closed(ratio, room) => (ratio, room),
        };
        self.raised = self.raised.saturating_add(1);
        self.lowered = self.lowered.saturating_add(1);
        if self.lowered >= 120 {
            self.hold = Self::HOLD;
        }
        if ratio < 0.96 && ratio > 0.25 {
            self.stable = 0;
            self.pressure += 1;
            if self.pressure >= if self.tier >= 6 { 4 } else { 2 } {
                if self.tier < max {
                    if self.raised < 15 {
                        self.hold = (self.hold * 2).min(Self::HOLD_MAX);
                    }
                    self.raised = u32::MAX;
                    self.lowered = 0;
                    self.tier += 1;
                }
                self.pressure = 0;
            }
        } else {
            self.pressure = 0;
            self.stable = if ratio < 0.985 { 0 } else if room { self.stable + 1 } else { self.stable.saturating_sub(1) };
            if self.stable >= self.hold && self.tier > 0 {
                self.tier -= 1;
                self.stable = 0;
                self.raised = 0;
            }
        }
        self.tier
    }
    pub(super) fn frame(&mut self, live: bool, r: Reading) {
        let mode = adaptive_lod();
        if mode == 0 && self.base.is_none() && TIER.load(Relaxed) == 0 {
            return;
        }
        let tier = self.observe(r, if live { limit(mode) } else { 0 });
        if TIER.swap(tier, Relaxed) != tier {
            vr_log(&format!(
                "vr: adaptive LOD tier={tier} target={:.1}Hz",
                1e9 / r.budget.max(1) as f64
            ));
        }
    }
}
impl Drop for Governor {
    fn drop(&mut self) {
        TIER.store(0, Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Follow {
    anchor: Option<(f32, f32)>,
    time: i64,
    generation: u32,
    mode: u32,
}
impl Follow {
    /// Comfortable deadzone in Lazy mode so the player can glance toward corner HUD elements
    /// before the panel begins drifting to follow head rotation.
    const DEAD_YAW_RAD: f32 = 15.0 * std::f32::consts::PI / 180.0;
    const DEAD_PITCH_RAD: f32 = 10.0 * std::f32::consts::PI / 180.0;
    /// Smooth exponential time constant (seconds) for normal Lazy head-following.
    const TAU_LAZY_S: f32 = 0.30;
    /// Faster gentle recenter time constant (seconds) when pulling the panel back to gaze
    /// (e.g. opening the weapon wheel or aiming down sights).
    const TAU_PULL_S: f32 = 0.12;

    /// Updates and returns the 3D HUD panel's target `(yaw, pitch)` in `LOCAL` space.
    /// - `mode == 0` (`Head`): tracks `(head_yaw, head_pitch)` immediately (0 lag).
    /// - `mode == 1` (`Lazy`): holds inside a `+-15 deg` yaw / `+-10 deg` pitch deadzone and
    ///   glides smoothly (`tau = 0.30 s`) beyond it; when `pull_to_gaze` is true, gently centers
    ///   onto the player's current gaze (`tau = 0.12 s`).
    /// - `mode == 2` (`Room`): stays anchored to `room_yp` (recentered forward direction).
    pub(super) fn update_pose(
        &mut self,
        mode: u32,
        now: i64,
        generation: u32,
        head_yp: (f32, f32),
        room_yp: (f32, f32),
        pull_to_gaze: bool,
    ) -> (f32, f32) {
        let dt = now.saturating_sub(self.time);
        if mode != self.mode || generation != self.generation || !(1..=150_000_000).contains(&dt) {
            self.anchor = None;
        }
        self.time = now;
        self.generation = generation;
        self.mode = mode;
        if mode == 0 {
            self.anchor = None;
            return head_yp;
        }
        if mode == 2 {
            self.anchor = Some(room_yp);
            return room_yp;
        }
        let (yaw, pitch) = head_yp;
        let (y, p) = self.anchor.get_or_insert((yaw, pitch));
        let dt_s = (dt as f32 * 1e-9).clamp(0.0, 0.15);
        let dy = wrap_pi(yaw - *y);
        let dp = pitch - *p;
        if pull_to_gaze {
            let alpha = 1.0 - (-dt_s / Self::TAU_PULL_S).exp();
            *y = wrap_pi(*y + dy * alpha);
            *p += dp * alpha;
        } else {
            let alpha = 1.0 - (-dt_s / Self::TAU_LAZY_S).exp();
            *y = wrap_pi(*y + (dy - dy.clamp(-Self::DEAD_YAW_RAD, Self::DEAD_YAW_RAD)) * alpha);
            *p += (dp - dp.clamp(-Self::DEAD_PITCH_RAD, Self::DEAD_PITCH_RAD)) * alpha;
        }
        (*y, *p)
    }

    #[cfg(test)]
    pub(super) fn update(
        &mut self,
        mode: u32,
        now: i64,
        generation: u32,
        yaw: f32,
        pitch: f32,
    ) -> [f32; 2] {
        if mode == 0 {
            self.anchor = None;
            self.time = now;
            self.generation = generation;
            self.mode = mode;
            return [0.; 2];
        }
        let (ay, ap) = self.update_pose(mode, now, generation, (yaw, pitch), (0.0, 0.0), false);
        [
            wrap_pi(yaw - ay).clamp(-1.5, 1.5).tan(),
            (pitch - ap).clamp(-1.5, 1.5).tan(),
        ]
    }
}

/// Where one pass of the OpenXR worker went, for the log line of a stall.
pub(super) struct Stages {
    last: std::time::Instant,
    parts: [(&'static str, u64); 8],
    n: usize,
}
impl Stages {
    /// A pass this long (after `xrWaitFrame`) shows an old image in the headset.
    const STALL_US: u64 = 50_000;
    pub(super) fn new() -> Self {
        Self { last: std::time::Instant::now(), parts: [("", 0); 8], n: 0 }
    }
    pub(super) fn mark(&mut self, name: &'static str) {
        let now = std::time::Instant::now();
        if let Some(part) = self.parts.get_mut(self.n) {
            *part = (name, now.duration_since(self.last).as_micros() as u64);
            self.n += 1;
        }
        self.last = now;
    }
    fn line(&self) -> Option<String> {
        let parts = &self.parts[..self.n];
        let total: u64 = parts.iter().map(|p| p.1).sum();
        (total >= Self::STALL_US).then(|| {
            let parts: Vec<_> = parts.iter().map(|(name, us)| format!("{name}={:.1}", *us as f64 / 1000.0)).collect();
            format!("vr: worker stall {:.0} ms: {}", total as f64 / 1000.0, parts.join(" "))
        })
    }
    /// At most two lines a second: a run of stalls must not fill the log.
    pub(super) fn report(&self, last_ms: &mut u64, skipped: &mut u32) {
        let Some(line) = self.line() else { return };
        let now = super::elapsed_ms();
        if *last_ms != 0 && now.saturating_sub(*last_ms) < 500 {
            *skipped += 1;
            return;
        }
        *last_ms = now;
        vr_log(&format!("{line} at_ms={now} unlogged={}", std::mem::take(skipped)));
    }
}

#[derive(Default)]
pub(super) struct Trace {
    start: i64,
    last: i64,
    missed: u64,
    work: Vec<u64>,
    base: u64,
    held: (u64, u64),
}
impl Trace {
    pub(super) fn record(
        &mut self,
        now: i64,
        period: u64,
        real: u64,
        work: Option<std::time::Instant>,
    ) {
        let Some(work) = work else {
            if self.last != 0 {
                *self = Self::default();
            }
            return;
        };
        if period == 0 {
            return;
        }
        if self.last == 0 || now <= self.last || now - self.last > 1_000_000_000 {
            self.start = now;
            self.base = real;
            self.work.clear();
            self.missed = 0;
        } else {
            self.missed += (((now - self.last) as u64 + period / 2) / period).saturating_sub(1);
        }
        self.last = now;
        self.work.push(work.elapsed().as_micros() as u64);
        let elapsed = now - self.start;
        if elapsed >= 5_000_000_000 {
            let held = crate::dlssfg::optical_pacing::held_totals();
            let spare = crate::dlssfg::optical_pacing::spare_ms(self.held, held);
            self.held = held;
            self.work.sort_unstable();
            let n = self.work.len();
            vr_log(&format!(
                "vr: timing native={:.1}fps xr_gaps={} worker_us p50={} p95={} max={} over_budget={} tier={} crowd={}% cap_wait_ms={} gpu_busy={} deferred_lists={}",
                real.saturating_sub(self.base) as f64 * 1e9 / elapsed as f64,
                self.missed,
                self.work[n / 2],
                self.work[n * 95 / 100],
                self.work[n - 1],
                self.work.iter().filter(|v| **v > period / 1000).count(),
                adaptive_tier(),
                adaptive_crowd_pct(),
                // Time a real frame waited in the cap, on average. The
                // frame interval less this is what a frame costs.
                spare.map_or("n/a".into(), |v| format!("{v:.1}")),
                crate::overlay::perf::gpu_busy().map_or("n/a".into(), |v| format!("{v:.0}%")),
                u8::from(crate::list::thin_on()),
            ));
            self.start = now;
            self.base = real;
            self.missed = 0;
            self.work.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The launcher writes 1 for whatever is on.
    #[test]
    fn the_launcher_does_not_change_how_one_reloads() {
        set_manual_reload(2);
        assert_eq!((reload_on(), reload_style()), (1, 2));
        load_manual_reload(1);
        assert_eq!(manual_reload(), 2);
        load_manual_reload(0);
        assert_eq!((manual_reload(), reload_style()), (0, 2));
        load_manual_reload(3);
        assert_eq!(manual_reload(), 1);
        load_manual_reload(2);
        assert_eq!(manual_reload(), 2);
        set_manual_reload(1);
        assert_eq!(manual_reload(), 1);
        set_manual_reload(0);
        assert_eq!((manual_reload(), reload_style()), (0, 1));
    }
    #[test]
    fn a_stall_names_its_stages_and_a_normal_pass_says_nothing() {
        let mut s = Stages::new();
        s.parts[0] = ("fence", 2_000);
        s.n = 1;
        assert_eq!(s.line(), None);
        s.parts[1] = ("end_frame", 200_000);
        s.n = 2;
        assert_eq!(s.line().unwrap(), "vr: worker stall 202 ms: fence=2.0 end_frame=200.0");
        for _ in 0..20 {
            s.mark("more");
        }
        assert_eq!(s.n, 8);
    }
    #[test]
    fn native_stereo_counts_both_presents_of_a_pair() {
        let period = 12_500_000; // 80 Hz
        // Presents a second: 1x and 2x hold 40 pairs, 4x holds 20.
        for (rate, presents) in [(1, 80), (2, 80), (4, 40)] {
            assert_eq!(1_000_000_000 / native_budget(period, rate), presents);
        }
        assert!(!has_room(1.0, Some(2.0), 1.0));
        assert!(!has_room(1.0, Some(2.0), 2.0));
        assert!(has_room(1.0, Some(3.0), 2.0));
        assert!(has_room(1.2, Some(0.0), 2.0));
        assert!(has_room(1.0, None, 1.0));
    }
    /// One reading a second at the given native rates; `ms` is the wait in the cap.
    struct Run(Reading);
    impl Run {
        fn new(hz: u64) -> Self {
            Self(Reading { now: 0, frames: 0, budget: 2_000_000_000 / hz, held: (0, 0) })
        }
        fn go(&mut self, secs: u32, fps: u64, ms: u64, mut each: impl FnMut(Reading)) {
            for _ in 0..secs {
                self.0.now += 1_000_000_000;
                self.0.frames += fps;
                self.0.held.0 += fps * ms * 1_000_000;
                self.0.held.1 += fps;
                each(self.0);
            }
        }
    }
    #[test]
    fn governor_recovers_and_limits_distance() {
        for hz in [72, 80, 90, 120] {
            let (full, slow) = (hz / 2, hz / 2 - 3);
            let (mut g, mut t) = (Governor::default(), Run::new(hz));
            t.go(23, slow, 0, |r| assert!(g.observe(r, limit(1)) <= 6));
            assert_eq!(g.tier, 6);
            t.go(8, slow, 0, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 8);
            // The rate holds with nothing to spare: no more detail yet.
            t.go(60, full, 1, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 8);
            t.go(9, full, 12, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 8);
            t.go(1, full, 12, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 7);
            // That level did not hold: the next one waits twice as long.
            t.go(4, slow, 0, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 8);
            t.go(19, full, 12, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 8);
            t.go(1, full, 12, |r| { g.observe(r, limit(2)); });
            assert_eq!(g.tier, 7);
            t.go(1, full, 12, |r| assert_eq!(g.observe(r, 0), 0));
        }
    }
    #[test]
    fn crowd_thins_last_and_comes_back_slowly() {
        for hz in [72, 80, 90, 120] {
            let (full, slow) = (hz / 2, hz / 2 - 3);
            let (mut c, mut t) = (Crowd::default(), Run::new(hz));
            macro_rules! run {
                ($secs:expr, $fps:expr, $ms:expr, $floor:expr, $lod:expr) => {{
                    t.go($secs, $fps, $ms, |r| c.observe(r, $floor, $lod));
                    c.pct
                }};
            }
            // Adaptive LOD still has steps left: the crowd stays.
            assert_eq!(run!(30, slow, 0, 70, (3, 6)), 100);
            assert_eq!(run!(4, slow, 0, 70, (6, 6)), 90);
            // Never under the floor.
            assert_eq!(run!(60, slow, 0, 70, (6, 6)), 70);
            // The detail comes back first, and only with room to spare.
            assert_eq!(run!(60, full, 12, 70, (4, 6)), 70);
            assert_eq!(run!(60, full, 1, 70, (0, 6)), 70);
            assert_eq!(run!(20, full, 12, 70, (0, 6)), 80);
            // That did not hold: the next try waits twice as long.
            assert_eq!(run!(4, slow, 0, 70, (6, 6)), 70);
            assert_eq!(run!(39, full, 12, 70, (0, 6)), 70);
            assert_eq!(run!(1, full, 12, 70, (0, 6)), 80);
            // A pause keeps the crowd; a stall (a load) does not thin it.
            c.pause();
            assert_eq!(run!(20, 3, 0, 70, (6, 6)), 80);
            assert_eq!(run!(120, full, 12, 70, (0, 6)), 100);
            assert_eq!(run!(60, slow, 0, 70, (6, 6)), 70);
            // Off restores everything.
            assert_eq!(run!(1, full, 12, 100, (0, 6)), 100);
        }
        // With Adaptive LOD off the crowd is the first to give.
        let (mut c, mut t) = (Crowd::default(), Run::new(90));
        t.go(5, 38, 0, |r| c.observe(r, 70, (0, 0)));
        assert_eq!(c.pct, 90);
    }
    #[test]
    fn timing_gaps_and_discontinuities() {
        let mut trace = Trace::default();
        for t in [1, 2, 4, 7] {
            trace.record(t * 13_888_889, 13_888_889, 0, Some(std::time::Instant::now()));
        }
        assert_eq!(trace.missed, 3);
        trace.record(3_000_000_000, 13_888_889, 0, Some(std::time::Instant::now()));
        assert_eq!(trace.missed, 0);
        trace.record(3_013_888_889, 13_888_889, 0, None);
        assert!(trace.work.is_empty());
    }

    #[test]
    fn hud_wrap_recenter_and_modes() {
        let mut f = Follow::default();
        assert_eq!(f.update(1, 1, 0, 3.13, 0.), [0.; 2]);
        assert!(f.update(1, 13_888_889, 0, -3.13, 0.)[0].abs() < 0.03);
        let a = f.update(1, 27_777_778, 0, -2.5, 0.)[0];
        assert!(a > f.update(1, 41_666_667, 0, -2.5, 0.)[0]);
        assert_eq!(f.update(1, 55_555_556, 1, -2.5, 0.), [0.; 2]);
        assert!(f.update(2, 69_444_445, 1, 0.3, 0.)[0] > 0.3);
        assert_eq!(f.update(0, 83_333_334, 1, 0.3, 0.), [0.; 2]);
    }

    #[test]
    fn hud_pose_holds_deadzone_glides_and_pulls_to_gaze() {
        let mut f = Follow::default();
        // Initial anchor locks onto starting head pose.
        assert_eq!(f.update_pose(1, 1, 0, (0.0, 0.0), (0.0, 0.0), false), (0.0, 0.0));
        // Small glance inside +-15 deg yaw / +-10 deg pitch keeps panel stationary.
        let p_in = f.update_pose(1, 16_000_000, 0, (12.0_f32.to_radians(), 8.0_f32.to_radians()), (0.0, 0.0), false);
        assert_eq!(p_in, (0.0, 0.0));
        // Turning past deadzone (30 deg) smoothly advances the panel toward head yaw.
        let p_out = f.update_pose(1, 32_000_000, 0, (30.0_f32.to_radians(), 0.0), (0.0, 0.0), false);
        assert!(p_out.0 > 0.0 && p_out.0 < 15.0_f32.to_radians());
        // Pull-to-gaze (weapon wheel / ADS) glides toward current gaze even inside the deadzone.
        let p_pull = f.update_pose(1, 48_000_000, 0, (10.0_f32.to_radians(), 5.0_f32.to_radians()), (0.0, 0.0), true);
        assert!(p_pull.0 > p_out.0 && p_pull.1 > 0.0);
        // Room mode stays pinned to recentered room forward.
        assert_eq!(f.update_pose(2, 64_000_000, 0, (0.8, 0.2), (-0.4, 0.0), false), (-0.4, 0.0));
    }
}
