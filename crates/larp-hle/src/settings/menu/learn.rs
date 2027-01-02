//! What every button does, to look up in the menu and to practise while playing.
//!
//! The practice shows one thing at a time over the view, both controllers with the button marked,
//! and goes on once the player has done it. The buttons are those of the title's Default control
//! scheme, as its Settings show them for each situation. The phone, the holsters, reloading, the
//! D-pad and which hand does what follow the settings of this mod.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use larp_gpu::overlay::{self, Band, Gun, Panel, Row, Tone, Touch, pad};
use larp_gpu::vr;

use crate::arm_ik::chute::{self, Air, Lines};
use crate::arm_ik::outing::{self, Did, Scene, Status};
use crate::arm_ik::testing::{self, Tool};
use super::start::{BUTTON_LAYOUT, Big, Item, Line};
use super::{ControlRow, LEARN_PAGE, State, VrRow, close, row, rule, span, wrap};

pub(super) const DOES_AT: u16 = 34;

/// A button or two and what they do.
pub(super) struct Key {
    on: &'static str,
    does: &'static str,
    about: &'static str,
    lit: u32,
}

const fn key(on: &'static str, does: &'static str, lit: u32, about: &'static str) -> Key {
    Key { on, does, about, lit }
}

/// What turns the left stick into the D-pad.
fn dpad() -> (&'static str, u32) {
    match vr::dpad_mod_mode() {
        1 => ("Touch A and B + left stick", pad::A | pad::B | pad::LEFT_STICK),
        5 => ("Right stick click + left stick", pad::RIGHT_CLICK | pad::LEFT_STICK),
        _ => ("Right thumbrest + left stick", pad::THUMBREST | pad::LEFT_STICK),
    }
}

/// The D-pad's own buttons are only on a gamepad.
fn no_dpad() -> bool {
    vr::dpad_mod_mode() == 3
}

/// B takes the phone out and opens the map.
fn phone_on_b() -> bool {
    if vr::one_job_per_hand() { !vr::phone_in_left_hand() } else { vr::phone_controls() == 2 }
}

/// The button of the controllers that does what a key of the keyboard does
/// (`mnk::CONTROLS`), in the title's Default control scheme.
pub(super) fn button(key: &str) -> Option<String> {
    let by_hand = vr::one_job_per_hand();
    let to = |way: &str| match (by_hand, no_dpad()) {
        (true, _) => Some(format!("Left grip + left stick {way}")),
        (false, true) => None,
        (false, false) => Some(format!("{} {way}", dpad().0)),
    };
    let on = match key {
        "MoveUp" => "Left stick up / right trigger",
        "MoveDown" => "Left stick down / left trigger",
        "MoveLeft" => "Left stick left",
        "MoveRight" => "Left stick right",
        "Sprint" | "Horn" | "AircraftGear" => "Left stick click",
        "RT" => "Right trigger",
        "LT" => "Left trigger",
        "A" => "Left stick click / A",
        "B" if vr::manual_reload() == 0 => "X / B",
        "B" if by_hand && phone_on_b() => "Hold B",
        "B" if by_hand => "B",
        "B" => "Right stick click / B",
        "X" => "A / X",
        "Y" => "Y",
        "LB" if by_hand => "Right grip",
        "LB" => "Left grip",
        "RB" if by_hand => "Hold right stick click",
        "RB" => "Right grip",
        "LS" if by_hand => "Right stick click",
        "LS" if phone_on_b() => "Hold B",
        "LS" => "B",
        "RS" => "Right stick click",
        "Focus" => "Both sticks clicked",
        "Menu" => "Menu button, left hand",
        "View" if by_hand || phone_on_b() => "B twice",
        "DpadUp" if phone_on_b() => "B",
        "DpadUp" => return to("up"),
        "DpadDown" => return to("down"),
        "DpadLeft" => return to("left"),
        "DpadRight" => return to("right"),
        "Handbrake" => "A",
        "AircraftYawLeft" => "X",
        "AircraftYawRight" | "Headlights" => "B",
        "AircraftPitchForward" => "Left stick up",
        "AircraftPitchBack" => "Left stick down",
        "QuickThrow" | "Dive" if by_hand => "Left grip",
        "VehicleAim" if by_hand && vr::vehicle_hands() != 0 => "Right trigger, weapon in hand",
        "VehicleAim" if by_hand => "Right grip + right trigger",
        "QuickThrow" | "Dive" | "VehicleAim" => "Right grip",
        "RightStickMouse" => "Right stick",
        "LookUp" => "Right stick up",
        "LookDown" => "Right stick down",
        "LookLeft" => "Right stick left",
        "LookRight" => "Right stick right",
        _ => return None,
    };
    Some(on.to_owned())
}

const BOTH: u32 = pad::LEFT_GRIP | pad::RIGHT_GRIP;
/// Where the holsters are.
const PLACES: u32 = pad::RIGHT_HIP | pad::LEFT_HIP | pad::RIGHT_SHOULDER | pad::LEFT_SHOULDER | pad::CHEST;
/// The D-pad of [`vr::one_job_per_hand`].
const LEFT_HAND: u32 = pad::LEFT_GRIP | pad::LEFT_STICK;

/// The groups of what the buttons do in the title's Default control scheme, as the settings of
/// this mod have them now.
fn keys() -> Vec<(&'static str, Vec<Key>)> {
    if vr::one_job_per_hand() {
        return keys_by_hand();
    }
    let (dpad, dpad_lit) = dpad();
    let foot = vec![
        key("Left stick", "Walk", pad::LEFT_STICK, "Walks the way you push it, seen from where you look."),
        key("Right stick", "Turn", pad::RIGHT_STICK, "Turns you to the left and right. You can also just turn yourself."),
        key("Left stick click", "Run", pad::LEFT_CLICK, "Press the left stick in while you walk to run. In the water it swims faster."),
        key("A", "Jump, climb", pad::A, "Jumps, and climbs over what is in front of you. In the water it brings you up."),
        key("X", "Hit", pad::X, "Hits and kicks, and breaks the window of a locked car."),
        block(),
        key("Y", "Get in, use", pad::Y, "Gets into the vehicle next to you, and uses what the game offers you."),
        key("Left trigger", "Talk to people", pad::LEFT_TRIGGER, "With empty hands: look at somebody and hold it to see what you can do."),
        if phone_on_b() {
            key("Hold B", "Crouch", pad::B, "Hold it for a moment to crouch, and again to stand up. With a weapon in your hand a tap is enough.")
        } else {
            key("B", "Crouch", pad::B, "Crouches, and stands up again.")
        },
        key("Right grip", "Take cover", pad::RIGHT_GRIP, "Next to a wall or a car it hides behind it, and leaves it again. In the water it dives."),
    ];
    let mut phone = Vec::new();
    if phone_on_b() {
        phone.push(key("B", "Phone", pad::B, "On foot with empty hands: tap B to take the phone out, and B again to put it away."));
        phone.push(key("B twice", "Map", pad::B, "On foot with empty hands: tap B twice quickly. B closes the map."));
    } else if !no_dpad() {
        phone.push(key(dpad, "Phone: push up", dpad_lit, "Push the left stick up while you hold this to take the phone out. B puts it away."));
    }
    if vr::phone_controls() != 0 {
        phone.push(key("Right stick", "Move on the phone", pad::RIGHT_STICK, "While the phone is out: each push goes to the next app. A opens it, B goes back."));
    } else if !no_dpad() {
        phone.push(key(dpad, "Move on the phone", dpad_lit, "While the phone is out: each push goes to the next app. A opens it, B goes back."));
    }
    phone.push(key("Right trigger", "On the map: set a destination", pad::RIGHT_TRIGGER, "Point at the place and pull. Hold it and move your hand to drag the map; the right stick zooms."));
    if !no_dpad() {
        phone.extend([
            key(dpad, "Down: what to do next", dpad_lit, "Push the left stick down while you hold this to see your task and the small map. Keep it down for quick navigation."),
            key(dpad, "Right: partner", dpad_lit, "Keep the left stick pushed to the right while you hold this, for what your partner can do."),
            key(dpad, "Left: radio, vehicle", dpad_lit, "On foot the radio. In a vehicle a tap is the turn signal; keep it pushed for the vehicle's menu."),
        ]);
    }
    let mut weapons = Vec::new();
    weapons.extend(holster());
    weapons.extend([
        key("Left grip", "Draw, put away", pad::LEFT_GRIP, "A short squeeze draws your weapon or puts it away."),
        key("Hold left grip + right stick", "Weapon wheel", pad::LEFT_GRIP | pad::RIGHT_STICK, "Hold the left grip, choose with the right stick and let go. The right grip changes between weapons and items. B drops what you chose!"),
        key("Hold left trigger", "Aim", pad::LEFT_TRIGGER, "Hold it and point your right hand. With binoculars it looks through them."),
        key("Right trigger", "Shoot", pad::RIGHT_TRIGGER, "Shoots at where the weapon points."),
    ]);
    weapons.push(if vr::manual_reload() != 0 {
        key("Right stick click", "Reload by hand", pad::RIGHT_CLICK, "Drops the magazine. Reach to your belt with the left hand, hold its trigger to take a new one, and push it into the weapon. If the weapon was empty, draw the slide.")
    } else {
        key("X", "Reload", pad::X, "Reloads the weapon in your hand.")
    });
    weapons.extend([
        two_hands(),
        swings(),
        throws(),
        key("Y while you aim", "Last weapon", pad::Y | pad::LEFT_TRIGGER, "Changes to the weapon you had before."),
    ]);
    vec![
        ("Menus and view", vec![
            key("Both grips + X", "This menu", BOTH | pad::X, "Opens and closes this menu anywhere in the game."),
            key("Both grips + Y", "Recenter the view", BOTH | pad::Y, "Sit or stand the way you play and look ahead. Hold both grips and press Y: the view then faces that way."),
            key("Menu button, left hand", "Pause menu", pad::MENU, "The game's own menu: map, saving, settings. Point and pull the trigger there too. The button under it leads here. If SteamVR takes this button, both grips + A do the same."),
        ]),
        ("On foot", foot),
        ("Phone, map and D-pad", phone),
        ("Weapons", weapons),
        ("Driving", vec![
            key("Right trigger", "Drive", pad::RIGHT_TRIGGER, "The further you pull it, the faster you go."),
            key("Left trigger", "Brake, reverse", pad::LEFT_TRIGGER, "Brakes, and drives backwards once you stand still."),
            key("Left stick", "Steer", pad::LEFT_STICK, "Steers to the left and right."),
            key("A", "Handbrake", pad::A, "For tight turns."),
            key("Left stick click", "Horn", pad::LEFT_CLICK, "Sounds the horn. Cars with nitrous use it here too."),
            key("B", "Headlights", pad::B, "Tap it for the lights, hold it to duck."),
            key("Right grip", "Shoot", pad::RIGHT_GRIP, "Shoots with the weapon in your hand."),
            key("Right stick click", "Look behind", pad::RIGHT_CLICK, "Shows what is behind the vehicle."),
            key("Y", "Get out", pad::Y, "Stops and gets out."),
        ]),
        ("Flying", flying()),
    ]
}

/// The same with one job for each hand.
fn keys_by_hand() -> Vec<(&'static str, Vec<Key>)> {
    let mut foot = vec![
        key("Left stick", "Walk", pad::LEFT_STICK, "Walks the way you push it, seen from where you look."),
        key("Right stick", "Turn", pad::RIGHT_STICK, "Turns you to the left and right. You can also just turn yourself."),
        key("Left stick click", "Run", pad::LEFT_CLICK, "Press the left stick in while you walk to run. In the water it swims faster."),
        key("Right stick click", "Crouch", pad::RIGHT_CLICK, "Press the right stick in to crouch, and again to stand up. If the game asks for a click of the right stick, this is it too."),
        key("Hold right stick click", "Take cover", pad::RIGHT_CLICK, "Next to a wall or a car: keep the right stick pressed in for half a second to hide behind it, and again to leave it."),
        key("A", "Jump, climb", pad::A, "Jumps, and climbs over what is in front of you. In the water it brings you up."),
        key("X", "Hit", pad::X, "Hits and kicks, and breaks the window of a locked car."),
        block(),
        key("Y", "Get in, use", pad::Y, "Gets into the vehicle next to you, and uses what the game offers you."),
        key("Left trigger", "Talk to people", pad::LEFT_TRIGGER, "With empty hands: look at somebody and hold it to see what you can do. The right trigger punches!"),
        key("Left grip", "Scan, throw, dive", pad::LEFT_GRIP, "A short squeeze, without the stick. The game shows it when it has something for it. In the water it dives."),
        key("Both sticks clicked", "Focus", pad::LEFT_CLICK | pad::RIGHT_CLICK, "Press both sticks in together."),
    ];
    if vr::hand_grab() != 0 {
        foot.insert(9, key("Either grip at a loose thing", "Pick up, throw", BOTH, "Reach for a cone, a bottle, a box. When the controller buzzes, squeeze that grip and keep it held. Let go to put it down, or swing and let go to throw it."));
    }
    if vr::hand_fists() != 0 {
        let at = foot.iter().position(|k| k.does == block().does).unwrap_or(foot.len());
        foot.splice(at..(at + 1).min(foot.len()), fists());
    }
    if vr::hand_people() != 0 {
        foot.insert(9, key("Grip on someone lying down", "Search, carry", BOTH, if vr::hand_people() == 2 {
            "Reach down to someone who is knocked out. A short squeeze searches their pockets. Keep the grip squeezed to lift them onto your shoulder. Then grab them there and pull: slowly puts them down, fast throws them."
        } else {
            "Reach down to someone who is knocked out. A short squeeze searches their pockets. Keep the grip squeezed to hold them by that arm or leg: lift it, drag them along, take the other hand as well. Let go to drop them, or swing and let go to throw them."
        }));
        foot.insert(9, key("Either grip on a person", "Grab them", BOTH, "With empty hands, reach out until you touch someone. When the controller buzzes, squeeze that grip to hold them, and swing the other hand to hit them. Open your hand to let go. This starts a fight."));
    }
    if vr::hand_gestures() != 0 {
        foot.insert(9, key("Wave", "Greet people", pad::FACE, "With empty hands, look at someone, hold an open hand up and wave. It also calms down someone you have made angry."));
        foot.insert(10, key("Back of a hand, trigger", "The finger", pad::LEFT_TRIGGER | pad::RIGHT_TRIGGER, "With empty hands, look at someone, raise one hand with the back of it to them and pull its trigger. Leave the grip open. They will not like it."));
    }
    if vr::hand_climb() != 0 {
        foot.insert(9, key("Either grip on a ladder", "Climb", BOTH, "Walk up to a ladder to get on it. Then close a grip and pull your hand down, hand over hand. Push it up to go down. The left stick climbs as well."));
    }
    if vr::hand_swim() != 0 {
        foot.insert(9, key("Pull your hands back in water", "Swim", BOTH, "Reach ahead and pull both hands back towards you, or one after the other: you swim where you look. Keep pulling to go faster. The left stick swims as well."));
    }
    if vr::hand_fishing() != 0 {
        foot.insert(9, key("Fishing rod", "Cast, hook, reel in", pad::LEFT_TRIGGER | pad::RIGHT_GRIP, "Y at the water's edge takes it out. Hold the left trigger, swing it forward and let go: that casts. Turn the crank with your right grip closed. One short shake is a nibble. It shakes on? Jerk the rod up. While the fish fights, lean the rod the other way; reel while it rests. B throws your catch back."));
    }
    if vr::hand_food() != 0 {
        foot.insert(9, key("Hand to your mouth", "Eat, drink", pad::FACE, "With food or a drink in your hand: each time you bring it to your mouth you take a bite or a sip."));
    }
    if vr::hand_doors() != 0 {
        foot.insert(9, key("Either grip at a door", "Move the door", BOTH, "Reach for a door. When the controller buzzes, squeeze that grip and move your hand: the door follows. You can also just push it. Hit a locked one hard to break it open, where that works."));
    }
    let mut phone = if phone_on_b() {
        vec![
            key("B", "Phone", pad::B, "On foot with empty hands: tap B. The phone comes out in your right hand."),
            key("Right stick", "Move on the phone", pad::RIGHT_STICK, "While the phone is out: each push goes to the next app."),
            key("A, B", "Phone: select, back", pad::A | pad::B, "While the phone is out: A opens what is marked. B goes back, and at the end puts the phone away."),
        ]
    } else {
        vec![
            key("Left grip + left stick up", "Phone", LEFT_HAND, "Hold the left grip and push the left stick up. The phone comes out in your left hand."),
            key("Left grip + left stick", "Move on the phone", LEFT_HAND, "While the phone is out: keep the left grip held, and each push goes to the next app. Without the grip you walk or drive."),
            key("Left grip + stick click, or A", "Phone: select", pad::LEFT_GRIP | pad::LEFT_CLICK | pad::A, "While the phone is out: keep the left grip held and press the left stick in to open what is marked. A does the same."),
            key("B", "Phone: back", pad::B, "While the phone is out: goes back, and at the end puts the phone away."),
            key("X, Y", "Phone: more in an app", pad::X | pad::Y, "While the phone is out: what else an app offers, such as Reminders, or the gallery in the camera."),
            key("Hold right grip", "Phone: weapon wheel", pad::RIGHT_GRIP, "While the phone is out: hold the right grip to choose a weapon. The phone goes away for that, and comes back if you choose none."),
        ]
    };
    if vr::phone_touch() != 0 {
        phone.push(key("A finger on the phone", "Phone: stroke, tap", pad::FACE, "While the phone is out, with the other hand empty: stroke the screen to move what is marked, tap it to open that, and tap the phone's own button below the screen to go back."));
    }
    phone.extend([
        if vr::manual_reload() != 0 || phone_on_b() {
            key("B twice", "Map", pad::B, "Tap B twice quickly, on foot with empty hands or at the wheel. B closes the map.")
        } else {
            key("B twice", "Map", pad::B, "Tap B twice quickly, on foot or at the wheel. B closes the map.")
        },
        key("Right trigger", "On the map: set a destination", pad::RIGHT_TRIGGER, "Point at the place and pull. Hold it and move your hand to drag the map; the right stick zooms."),
        key("Left grip + left stick", "On the map: find shops", LEFT_HAND, "On the map: keep the left grip held and push the left stick up or down to choose what it shows, such as weapons, clothes or food. Right opens the kinds of them."),
        key("Left grip + left stick down", "What to do next", LEFT_HAND, "Shows your task and the small map. Keep the stick down for quick navigation."),
        key("Left grip + left stick right", "Partner", LEFT_HAND, "Keep the stick pushed to the right for what your partner can do."),
        key("Left grip + left stick left", "Radio, vehicle", LEFT_HAND, "On foot the radio. In a vehicle a tap is the turn signal; keep it pushed for the vehicle's menu."),
    ]);
    let mut weapons = Vec::new();
    weapons.extend(holster());
    weapons.extend([
        if at_its_place() {
            key("Right grip", "Put away, pick up", pad::RIGHT_GRIP, "A short squeeze puts your weapon away, or picks up what lies in front of you. To draw, squeeze at the weapon's place on your body.")
        } else {
            key("Right grip", "Draw, put away, pick up", pad::RIGHT_GRIP, "A short squeeze draws your weapon, puts it away, or picks up what lies in front of you.")
        },
        key("Hold right grip + right stick", "Weapon wheel", pad::RIGHT_GRIP | pad::RIGHT_STICK, "Hold the right grip, point at a weapon or push the right stick to it, and let go. The left grip changes between weapons and items. B drops what you chose!"),
        key("Hold left trigger", "Aim", pad::LEFT_TRIGGER, "Hold it and point your right hand. With binoculars it looks through them."),
        key("Right trigger", "Shoot", pad::RIGHT_TRIGGER, "Shoots at where the weapon points."),
        if vr::manual_reload() != 0 {
            key("Left grip at your left pocket", "Reload by hand", pad::LEFT_GRIP | pad::BELT, "Takes a new magazine. Lift it to the weapon: it goes in by itself. If the weapon was empty, draw the slide back then. B drops a magazine that is not empty yet.")
        } else {
            key("X", "Reload", pad::X, "Reloads the weapon in your hand.")
        },
        two_hands(),
        swings(),
        throws(),
        key("Y while you aim", "Last weapon", pad::Y | pad::LEFT_TRIGGER, "Changes to the weapon you had before."),
    ]);
    if vr::rifle_scope() != 0 {
        weapons.extend(scope(vr::rifle_scope()));
    }
    if vr::manual_reload() != 0 && vr::bolt_by_hand() != 0 {
        weapons.push(key("Left grip at a rifle's bolt", "Work the bolt", pad::LEFT_GRIP, if vr::bolt_by_hand() == 1 {
            "Rifles with a bolt: empty, pull it back and the old magazine drops. Behind the new one pull it back once more. B works it as well."
        } else {
            "Rifles with a bolt: after each shot pull it back and push it home, or let go. Empty, that drops the old magazine. B works it as well."
        }));
    }
    if vr::gun_threat() != 0 {
        weapons.push(key("Point your gun at someone", "Threaten them", pad::RIGHT_GRIP, "Keep it on them for a moment and they notice, on foot and from the car. Lower it and it is over. No button is needed."));
    }
    if vr::pistol_spin() != 0 {
        weapons.push(key("Flick your wrist", "Spin your pistol", pad::RIGHT_GRIP | pad::RIGHT_TRIGGER, "With a pistol in your hand, flick your wrist up or down: it comes loose and spins on your finger. Keep it going with your wrist. The grip or the trigger catches it."));
    }
    let (own, stick) = (vr::vehicle_hands() != 0, vr::stick_drives() != 0);
    let mut wheel = vec![
        if stick {
            key("Left stick", "Drive, brake, steer", pad::LEFT_STICK, "Forward drives, back brakes and reverses, to the sides steers. It always does, also with a weapon in your hand.")
        } else {
            key("Left stick", "Steer", pad::LEFT_STICK, "Steers to the left and right.")
        },
        key("Right trigger", "Drive", pad::RIGHT_TRIGGER, if own { "The further you pull it, the faster you go. With a weapon in your hand it shoots instead." } else { "The further you pull it, the faster you go." }),
        key("Left trigger", "Brake, reverse", pad::LEFT_TRIGGER, "Brakes, and drives backwards once you stand still. It does so with a weapon in your hand, too."),
    ];
    if vr::hand_steering() != 0 {
        wheel.push(if own {
            key("Grip at the steering wheel", "Steer by hand", BOTH, "Reach for the wheel and close either grip there: your hand holds it. The left hand steers right when it goes forward or up, and left when it goes back or down. The right hand does the opposite. Open it to let go.")
        } else {
            key("Hold left grip, move your hand", "Steer by hand", pad::LEFT_GRIP, "Forward or up steers right, back or down steers left. Let go of the grip to drive straight.")
        });
    }
    if own && vr::hand_throttle() != 0 {
        wheel.push(key("Grip at a boat's throttle", "Boat: go by hand", BOTH, "Close a grip at the lever beside the wheel: forward goes, back slows down and goes astern. It stays where you leave it; a trigger takes over."));
    }
    if own && vr::hand_paddle() != 0 {
        wheel.push(key("Both grips at a kayak's paddle", "Kayak: paddle", BOTH, "Dip a blade and pull it back: the kayak goes ahead and turns away from that side, so change sides. Push the blade forward to brake. A trigger paddles for you. In an inflatable, pull your open hands back beside it."));
    }
    if vr::bike_lean() != 0 {
        wheel.push(key("Lean to the side", "Steer a motorcycle", 0, "Move your head and body to the left or right: the motorcycle turns there, on top of the stick and your hands. How you sat when you got on is straight ahead."));
    }
    if own {
        wheel.extend([
            if at_its_place() {
                key("Right grip at your right hip", "Draw, put away, driving", pad::RIGHT_GRIP | pad::RIGHT_HIP, "Takes your weapon in the right hand. A short squeeze anywhere but at the steering wheel puts it away again.")
            } else {
                key("Squeeze right grip briefly", "Draw, put away, driving", pad::RIGHT_GRIP, "A short squeeze takes your weapon in the right hand or puts it away, also with the hand at the steering wheel.")
            },
            key("Hold right grip + right stick", "Weapon wheel, driving", pad::RIGHT_GRIP | pad::RIGHT_STICK, "With the hand away from the steering wheel: hold the right grip for a moment, point at a weapon or push the right stick to it, and let go."),
            key("Right trigger, weapon in hand", "Shoot, driving", pad::RIGHT_TRIGGER, "Shoots where the weapon points. The left stick drives meanwhile. A trigger that you still hold from driving stays the gas until you let go of it."),
        ]);
    } else {
        wheel.extend([
            key("Hold right grip + right stick", "Weapon wheel, driving", pad::RIGHT_GRIP | pad::RIGHT_STICK, "Hold the right grip for a moment, choose with the right stick and let go. A short squeeze draws the weapon or puts it away."),
            key("Hold right grip + right trigger", "Shoot, driving", pad::RIGHT_GRIP | pad::RIGHT_TRIGGER, "The weapon is in your right hand and shoots where it points. Hold the right grip, let go of the trigger and pull it: each pull shoots. The vehicle keeps its speed until you brake or let go of the grip."),
        ]);
    }
    wheel.extend([
        key("A", "Handbrake", pad::A, "For tight turns."),
        key("Left stick click", "Horn", pad::LEFT_CLICK, if vr::vehicle_hands() != 0 {
            "Sounds the horn. So does a free hand that you push onto the middle of the steering wheel. Cars with nitrous use the click too."
        } else {
            "Sounds the horn. Cars with nitrous use it here too."
        }),
        key("B", "Headlights, duck, map", pad::B, "Tap it for the lights, hold it to duck, tap it twice for the map."),
        key("X", "Camera", pad::X, "What the game has on X: another view from the vehicle."),
        key("Left grip + left stick up", "Phone, driving", LEFT_HAND, if phone_on_b() {
            "The phone comes out in your right hand. The right stick moves on it, A selects and B puts it away."
        } else {
            "With the hand away from the steering wheel. Keep the grip held: the stick moves on the phone and a click of it selects. B puts it away. Without the grip the stick drives."
        }),
        key("Right stick click", "Look behind", pad::RIGHT_CLICK, "Shows what is behind the vehicle."),
        key("Y", "Get out", pad::Y, "Stops and gets out."),
    ]);
    let mut air = flying();
    if vr::hand_flying() != 0 {
        let [(stick, stick_lit), (power, power_lit)] = flying_hands(vr::flight_hands() == 2);
        if vr::flight_hands() == 0 {
            air.insert(0, key("Seat on the left of a plane", "The hands change over", BOTH, "The throttle is between the seats then: your right hand has it, and your left one the stick. Flying, Hands in the settings has it another way."));
        }
        air.splice(0..0, [
            key(stick, "The stick", stick_lit, "Squeeze it wherever your hand is comfortable: that is the middle. Tilt your hand forward to dive, back to climb, to a side to roll there. Let go and the stick is straight again."),
            key(power, "The power", power_lit, "In a helicopter up climbs, down sinks, and letting go hovers. In a plane forward is faster and back is slower or brakes, and the throttle stays where you leave it."),
            key("Both grips, right trigger", "Shoot", pad::RIGHT_TRIGGER | BOTH, "With both hands on the controls the right trigger fires. An armed plane starts with no gun chosen. With one hand on the controls the triggers are the power, as without."),
            key("Both grips, left trigger", "Choose a gun", pad::LEFT_TRIGGER | BOTH, "Hold it: the weapon wheel opens, with the guns of an armed plane on it. Point at one, or push the right stick to it, and let go of the trigger."),
            key("Right stick left, right", "Turn the nose", pad::RIGHT_STICK, "As the pedals do. In a helicopter that is how you turn on the spot. A plane turns by rolling to a side and pulling back. In third person the stick turns the camera instead: X and B turn the nose there."),
        ]);
    }
    air.push(key("Hold Y", "Get out", pad::Y, "Half a second. A tap does nothing, so you do not jump out by mistake. High up you then have a parachute."));
    if vr::hand_chute() != 0 {
        air.extend([
            key("Falling: grip, pull down", "Open the parachute", BOTH, "Close either grip and pull your hand down, as if you pulled the handle at your chest. A opens it as well."),
            key("Grips above you, pull down", "Steer the parachute", BOTH, "Each closed hand holds a steering line. Pull the left one down to turn left and the right one to turn right. Pull both to brake just before you land. The left stick forward dives. Hold Y to cut it loose."),
        ]);
    }
    if !no_dpad() {
        let (dpad, lit) = dpad();
        air.push(key(dpad, "D-pad", lit, "In an aircraft the D-pad is on the button chosen under D-Pad Modifier."));
    }
    vec![
        ("Menus and view", vec![
            key("Both grips + X", "This menu", BOTH | pad::X, "Opens and closes this menu anywhere in the game. In a vehicle squeeze both grips at the same moment."),
            key("Both grips + Y", "Recenter the view", BOTH | pad::Y, "Sit or stand the way you play and look ahead. Hold both grips and press Y: the view then faces that way."),
            key("Menu button, left hand", "Pause menu", pad::MENU, "The game's own menu: map, saving, settings. Point and pull the trigger there too. The button under it leads here. If SteamVR takes this button, both grips + A do the same."),
            key("Left grip, right grip", "Game menus: change tab", BOTH, "In the game's own menus: left for the tab before, right for the next one. The game shows them as LG and RG, or LB and RB."),
        ]),
        ("On foot", foot),
        ("Phone, map and D-pad", phone),
        ("Weapons", weapons),
        ("Car, motorcycle and boat", wheel),
        ("Flying", air),
    ]
}

/// The places on the body.
fn holster() -> Option<Key> {
    match vr::holsters() {
        0 => None,
        1 => Some(key("Right grip at your hip", "Draw, put away", pad::RIGHT_GRIP | pad::RIGHT_HIP | pad::RIGHT_SHOULDER, "Reach to your right hip or behind your right shoulder. When the controller buzzes, squeeze the grip: it draws your weapon, and there again it puts it away.")),
        _ => Some(key("Right grip at your body", "Draw, put away", pad::RIGHT_GRIP | PLACES, "Where it buzzes. Pistols: right hip. Long guns: behind your right shoulder, a second one behind the left. Knives and grenades: left hip, a second one on your chest. Put one away at an empty place and it stays there.")),
    }
}

fn block() -> Key {
    key("A in a fight", "Block, dodge", pad::A | pad::LEFT_STICK, "While you fight with empty hands: blocks a punch. Push the left stick to a side with it to dodge.")
}

/// Fists that hit for themselves.
fn fists() -> [Key; 2] {
    [
        key("Trigger and a swing", "Punch", pad::LEFT_TRIGGER | pad::RIGHT_TRIGGER, "With empty hands: hold a trigger to make a fist and hit somebody with it. It lands where your hand does, and a fast one hurts more. An open hand only pushes them away."),
        key("Fists before your face", "Block", pad::FACE, "Hold both hands up in front of your face: blows hardly hurt you then. A with the left stick to a side still dodges."),
    ]
}

/// Looking through a rifle's scope.
fn scope(how: u32) -> [Key; 2] {
    [
        match how {
            1 => key("Rifle at your eye", "Look through the scope", pad::FACE, "Raise a rifle with a scope to your eye as if to look through it. The scope points where the rifle does. The left trigger opens it as well, wherever you hold the rifle."),
            2 => key("Left grip on the rifle", "Look through the scope", pad::LEFT_GRIP, "Bring the left hand to the front of a rifle with a scope and hold the grip. The scope points where the rifle does. The left trigger opens it as well."),
            _ => key("Rifle at your eye, or left grip", "Look through the scope", pad::FACE | pad::LEFT_GRIP, "Raise a rifle with a scope to your eye, or hold the left grip with the left hand at the front of the rifle. The scope points where the rifle does. The left trigger opens it as well."),
        },
        key("Left grip + stick in the scope", "Zoom", LEFT_HAND, "While you look through the scope: hold the left grip and push the left stick up to see closer. Push it up again to go back."),
    ]
}

/// Hits with what is in the right hand.
fn swings() -> Key {
    key("Hold right trigger and swing", "Hit with your hand", pad::RIGHT_TRIGGER, if vr::hand_blades() != 0 {
        "With empty hands: hold the trigger and swing your hand. A knife cuts where it touches, without the trigger."
    } else {
        "With empty hands or a knife: hold the trigger and swing your hand."
    })
}

fn throws() -> Key {
    key("Right trigger with a grenade", "Throw", pad::RIGHT_TRIGGER, if vr::hand_throws() != 0 {
        "A grenade, a bottle or a knife: point with your hand, pull the trigger and let go. Swing your arm as you let go to throw it further. Do not hold a grenade for long."
    } else {
        "A grenade or a bottle: hold the trigger and let go. It flies to where you look. Do not hold a grenade for long."
    })
}

fn two_hands() -> Key {
    if vr::two_hand_grab() == 0 {
        key("Left trigger at the weapon", "Hold with both hands", pad::LEFT_TRIGGER, "Bring the left hand to the front of the weapon and hold its trigger. That steadies the aim.")
    } else {
        key("Left hand at the weapon", "Hold with both hands", 0, "Bring the left hand to the front of the weapon: it takes hold by itself and steadies the aim.")
    }
}

fn flying() -> Vec<Key> {
    vec![
        key("Left stick", "Climb, dive, roll", pad::LEFT_STICK, "Pull it back to climb, push it to dive, and roll to the sides."),
        key("Right and left trigger", "More and less power", pad::RIGHT_TRIGGER | pad::LEFT_TRIGGER, "Right for more, left for less."),
        key("X and B", "Turn the nose left, right", pad::X | pad::B, "X turns the nose to the left and B to the right, as the pedals do. In a helicopter that is how you turn on the spot. A plane turns by rolling to a side and pulling back."),
        key("Left stick click", "Landing gear", pad::LEFT_CLICK, "Takes the wheels in and lets them out."),
    ]
}

fn all_keys() -> Vec<Key> {
    keys().into_iter().flat_map(|group| group.1).collect()
}

pub(super) fn lines(s: &State) -> Vec<Line> {
    let (name, about) = match &s.menu.lesson.practice {
        Some(_) => ("Stop practising", ["You can start again at any time.", ""]),
        None => ("Practise now", ["Takes you to a beach, a store and a car,", "and back. Nothing you do there is kept."]),
    };
    let second = if s.menu.lesson.practice.is_some() {
        Big { item: Item::Skip, name: "Next step", about: ["Leaves out the step it shows now.", ""] }
    } else {
        Big { item: Item::Vr(VrRow::ButtonLayout), name: "Button layout", about: BUTTON_LAYOUT }
    };
    let own = if vr::one_job_per_hand() {
        vec![
            Big { item: Item::Vr(VrRow::HandSteering), name: "Steering by hand", about: ["Hold the steering wheel with a grip and move it.", "Less: calmer. More: a small move is enough."] },
            Big { item: Item::Vr(VrRow::PhoneHand), name: "Phone", about: ["Left hand: left grip + left stick up.", "Right hand: B, and the right stick moves on it."] },
        ]
    } else {
        vec![
            Big { item: Item::Vr(VrRow::DpadMod), name: "D-pad button", about: ["What you hold to use the left stick", "as the game's D-pad."] },
            Big { item: Item::Vr(VrRow::PhoneControls), name: "Phone", about: ["B Opens: tap B for the phone and twice", "for the map; the right stick moves on it."] },
        ]
    };
    let mut lines = vec![Line::Big(vec![Big { item: Item::Practice, name, about }, second]), Line::Big(own)];
    if s.menu.lesson.practice.is_none() {
        lines.push(Line::Big(vec![
            Big { item: Item::Course(Course::Weapons), name: "Practise weapons", about: ["Six guns in the sand: shoot and reload", "each by hand. Then back to your game."] },
            Big { item: Item::Course(Course::Flying), name: "Practise flying", about: ["A helicopter, the parachute and a plane", "at an airfield. Then back to your game."] },
        ]));
    }
    if vr::one_job_per_hand() {
        lines.push(Line::One(Item::Control(ControlRow::PromptStyle)));
    }
    let mut at = 0;
    for (name, keys) in keys() {
        lines.push(Line::Head(name));
        lines.extend((at..at + keys.len()).map(|i| Line::One(Item::Key(i))));
        at += keys.len();
    }
    lines
}

const AWAY_FROM_IT: &str = "Your game is saved first and comes back at the end: nothing of the practice is kept. Best between two missions. A small board shows the button to press. Both grips and A: the next step, B: the one before.";

/// A setting's name, value and explanation, for what is not one.
pub(super) fn view(s: &State, item: Item) -> (&'static str, String, String) {
    match item {
        Item::Key(i) => all_keys().into_iter().nth(i).map_or(("", String::new(), String::new()), |k| (k.on, k.does.to_owned(), k.about.to_owned())),
        Item::Course(_) => ("", String::new(), AWAY_FROM_IT.into()),
        Item::Practice => ("", s.menu.lesson.practice.as_ref().map_or(String::new(), Practice::place), AWAY_FROM_IT.into()),
        Item::Learn => ("", String::new(), "Opens the page with every button. Start there if you are new to this mod.".into()),
        Item::Tools => ("", String::new(), if testing::MENU { "Goes down to them: weapons and vehicles at once, ammunition that does not run out, no danger and no police." } else { "" }.into()),
        Item::Find => ("", String::new(), "Goes down to the alphabet and to what the settings are about. Choose one and the settings for it follow.".into()),
        _ => ("", String::new(), String::new()),
    }
}

/// Both controllers with the buttons of the line the cursor is on.
pub(super) fn controllers(on: Option<Item>) -> Row {
    let key = on.and_then(|item| if let Item::Key(i) = item { all_keys().into_iter().nth(i) } else { None });
    match key {
        Some(key) => row(Band::Pads { lit: key.lit }, vec![span(1, key.on, Tone::Heading), span(1, key.does, Tone::Text)]),
        None => row(Band::Pads { lit: 0 }, vec![span(1, "Your controllers", Tone::Heading), span(1, "Left hand and right hand", Tone::Text)]),
    }
}

pub(super) fn press(s: &mut State, item: Item) {
    match item {
        Item::Practice if s.menu.lesson.practice.is_some() => {
            let tour = s.menu.lesson.practice.take().is_some_and(|p| p.tour);
            s.menu.note = Some("Practice stopped.".to_owned());
            if tour {
                outing::end();
                close(s);
            }
        }
        Item::Practice | Item::Course(_) => {
            let course = if let Item::Course(course) = item { course } else { Course::All };
            let practice = Practice::tour(course);
            if practice.tour {
                outing::begin();
            }
            s.menu.lesson.practice = Some(practice);
            s.menu.lesson.first = false;
            close(s);
        }
        Item::Skip => {
            let over = s.menu.lesson.practice.as_mut().is_some_and(|p| !p.next());
            if over && s.menu.lesson.practice.take().is_some_and(|p| p.tour) {
                outing::end();
            }
            s.menu.lesson.first = false;
            close(s);
        }
        _ => {}
    }
}

/// What the practice looks at.
#[derive(Clone, Copy, Default)]
struct Now {
    pad: vr::VrControllerState,
    /// In play, without the title's menus and map.
    play: bool,
    foot: bool,
    phone: bool,
    map: bool,
    armed: bool,
    wheel: bool,
    menu: bool,
    /// A hand has a thing it picked up.
    holds: bool,
    /// A hand is on the steering wheel, and a weapon is out there.
    steers: bool,
    gun: bool,
    /// Both fists are up before the face.
    guards: bool,
    /// In the pilot's seat, how the player comes down, and the parachute's lines.
    air: bool,
    falls: Air,
    lines: Lines,
    /// The kind of gun in the hand, where the practice gives some, and a scope to look through.
    kind: Option<Tool>,
    scope: bool,
    /// Something to eat or drink is in a hand.
    food: bool,
    /// Binoculars are at the eyes, the horn sounds, and the title wants the right stick for a game of
    /// its own, as to start a car without its key.
    glasses: bool,
    honks: bool,
    picks: bool,
    /// How often each was done, and shot: since the step began, for the step.
    did: outing::Counts,
    shots: u32,
}

impl Now {
    fn read(menu: bool) -> Self {
        let play = crate::modules::gameinput::in_play();
        Self {
            pad: vr::controller_state(),
            play,
            foot: play && crate::vehicle::seat() == crate::vehicle::Seat::None,
            phone: crate::arm_ik::phone_out(),
            map: crate::mouselook::map_active(),
            armed: vr::current_weapon() != 0,
            wheel: vr::radial_wheel_open(),
            menu,
            holds: (0..2).any(crate::arm_ik::grab::holds),
            steers: crate::arm_ik::atwheel::holds(),
            gun: crate::arm_ik::weapon_out_in_vehicle(),
            guards: crate::arm_ik::strike::guards(),
            air: play && crate::vehicle::seat() == crate::vehicle::Seat::AircraftPilot,
            falls: if play { chute::air() } else { Air::No },
            lines: chute::pulled(),
            kind: outing::gun(),
            scope: crate::arm_ik::scope::open(),
            food: (0..2).any(crate::arm_ik::food::full),
            glasses: crate::arm_ik::scope::glasses(),
            honks: vr::pressed(vr::Presses::Horn),
            picks: crate::native_actions::right_stick_context(crate::vehicle::seat) == crate::native_actions::StickContext::Minigame,
            did: outing::counts(),
            shots: crate::arm_ik::gunplay::shots(),
        }
    }

    fn has_done(&self, what: Did) -> bool {
        self.did[what as usize] != 0
    }

    /// What was counted since `from`.
    fn since(&self, from: (outing::Counts, u32)) -> Self {
        Self { did: std::array::from_fn(|i| self.did[i].wrapping_sub(from.0[i])), shots: self.shots.wrapping_sub(from.1), ..*self }
    }

    fn both(&self) -> bool {
        self.pad.left_grip && self.pad.right_grip
    }
    /// 0 the left one.
    fn grip(&self, hand: usize) -> bool {
        [self.pad.left_grip, self.pad.right_grip][hand.min(1)]
    }

    fn walks(&self) -> bool {
        self.pad.left_x.hypot(self.pad.left_y) > 0.5
    }

    /// The right stick is pushed to a side.
    fn stick(&self) -> bool {
        self.pad.right_x.hypot(self.pad.right_y) > 0.6
    }

    /// The left hand is closed, as on a magazine.
    fn takes(&self) -> bool {
        self.pad.left_trigger > 0.45 || (vr::one_job_per_hand() && self.pad.left_grip && !self.pad.right_grip)
    }

    /// The left stick is the D-pad and pushed.
    fn dpad(&self) -> bool {
        let held = if vr::one_job_per_hand() { self.pad.left_grip && !self.pad.right_grip } else { vr::dpad_mod_active(&self.pad) };
        held && self.pad.left_x.hypot(self.pad.left_y) > 0.45
    }
}

struct Step {
    on: &'static str,
    /// Two lines at most.
    does: &'static str,
    lit: u32,
    done: fn(&Now) -> bool,
    /// How long it has to be so.
    hold_ms: u64,
    /// What has to be so before, and what to do about it.
    first: Option<(fn(&Now) -> bool, &'static str)>,
    /// Where it is held, and the gun it is about.
    at: Option<Scene>,
    with: Option<Tool>,
    /// The picture beside it: a gun, and what a hand does to it.
    shows: Option<(Gun, Touch)>,
}

const fn step(on: &'static str, does: &'static str, lit: u32, hold_ms: u64, done: fn(&Now) -> bool) -> Step {
    Step { on, does, lit, done, hold_ms, first: None, at: None, with: None, shows: None }
}

const FOOT: (fn(&Now) -> bool, &str) = (|n| n.foot, "Get out of the vehicle first: Y");
const EMPTY: (fn(&Now) -> bool, &str) = (|n| n.foot && !n.armed, "Put your weapon away first");
const ARMED: (fn(&Now) -> bool, &str) = (|n| n.foot && n.armed, "Take a weapon first. Near your home you cannot.");
const PHONE: (fn(&Now) -> bool, &str) = (|n| n.phone, "Take out the phone: left grip + left stick up");
const SEATED: (fn(&Now) -> bool, &str) = (|n| n.play && !n.foot, "Get into a car first: stand next to it, press Y");

fn after(first: (fn(&Now) -> bool, &'static str), mut step: Step) -> Step {
    step.first = Some(first);
    step
}

/// What can be practised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Course {
    /// On foot, the phone, weapons and driving.
    All,
    Weapons,
    /// The controls, the jump and the parachute.
    Flying,
}

fn steps(course: Course) -> Vec<Step> {
    match course {
        Course::All => all_steps(),
        Course::Weapons => {
            let (how, away) = holster_step();
            let mut all = weapon_steps();
            all.push(after(ARMED, step(how.0, away, how.1, 300, |n| n.foot && !n.armed)));
            all.push(after(FOOT, step(how.0, "The same again takes it out.", how.1, 300, |n| n.armed)));
            all
        }
        Course::Flying => flying_steps(),
    }
}

/// How a weapon is put away.
fn holster_step() -> ((&'static str, u32), &'static str) {
    let by_hand = vr::one_job_per_hand();
    if vr::holsters() == 2 {
        (("Right grip at your body", pad::RIGHT_GRIP | PLACES & !pad::CHEST), "Pistols: right hip. Long guns: right shoulder, the second one left. Knives: left hip. It buzzes there.")
    } else if vr::holsters() != 0 {
        (("Right grip at your hip", pad::RIGHT_GRIP | pad::RIGHT_HIP), "Reach to your right hip. When it buzzes, squeeze: the weapon goes there.")
    } else if by_hand {
        (("Right grip", pad::RIGHT_GRIP), "A short squeeze puts the weapon away.")
    } else {
        (("Left grip", pad::LEFT_GRIP), "A short squeeze puts the weapon away.")
    }
}

/// Everything the player carries.
fn wheel_step() -> Step {
    let by_hand = vr::one_job_per_hand();
    let (wheel, wheel_lit) = if by_hand { ("Hold right grip + right stick", pad::RIGHT_GRIP) } else { ("Hold left grip + right stick", pad::LEFT_GRIP) };
    after(FOOT, if vr::wheel_laser() != 0 {
        step(if by_hand { "Hold right grip and point" } else { "Hold left grip and point" }, "The weapon wheel: point your right hand at a weapon and let go of the grip. The right stick works too.", wheel_lit, 0,
            |n| n.wheel && (n.stick() || vr::wheel_pointed().is_some()))
    } else {
        step(wheel, "The weapon wheel: push the stick to a weapon and let go of the grip.", wheel_lit | pad::RIGHT_STICK, 0, |n| n.wheel && n.stick())
    })
}

fn weapon_steps() -> Vec<Step> {
    let by_hand = vr::one_job_per_hand();
    let mut all = vec![
        wheel_step(),
        after(ARMED, step("Hold left trigger", "Aims: point your right hand at something.", pad::LEFT_TRIGGER, 900, |n| n.armed && n.pad.left_trigger > 0.6)),
        after(ARMED, step("Right trigger", "Shoots. Point at the ground: people call the police.", pad::RIGHT_TRIGGER, 0, |n| n.armed && n.pad.right_trigger > 0.6)),
    ];
    if vr::manual_reload() != 0 {
        const DROPS: &str = "Drops the magazine of the gun in your hand.";
        all.extend([
            after(ARMED, if by_hand {
                step("B", DROPS, pad::B, 0, |n| n.pad.b && !n.both())
            } else {
                step("Right stick click", DROPS, pad::RIGHT_CLICK, 0, |n| n.pad.right_stick_click)
            }),
            // Held first, and then let go.
            if by_hand {
                after((Now::takes, "Left hand down to your pocket, then hold its grip"),
                    step("Left grip at your left pocket", "Takes a new magazine. Lift it to the gun, then let go of the grip.", pad::LEFT_GRIP | pad::BELT, 0, |n| !n.takes()))
            } else {
                after((Now::takes, "Left hand to your pocket, then hold the left trigger"),
                    step("Left trigger at your left pocket", "Takes a new magazine. Push it into the gun from below, then let go of the trigger.", pad::LEFT_TRIGGER | pad::BELT, 0, |n| !n.takes()))
            },
            if by_hand {
                after(ARMED, step("Left grip at the slide", "Only when the gun was empty: hold it on top of the gun, pull back and let go.", pad::LEFT_GRIP, 0, Now::takes))
            } else {
                after(ARMED, step("Left trigger at the slide", "Only when the gun was empty: hold it on top of the gun, pull back and let go.", pad::LEFT_TRIGGER, 0, Now::takes))
            },
        ]);
    } else {
        all.push(after(ARMED, step("X", "Reloads.", pad::X, 0, |n| n.armed && n.pad.x && !n.both())));
    }
    all
}

const PILOT: (fn(&Now) -> bool, &str) = (|n| n.air, "Get into a plane or a helicopter first");
const JUMPED: (fn(&Now) -> bool, &str) = (|n| n.falls != Air::No, "Jump out of an aircraft first, high up: hold Y");
const HANGS: (fn(&Now) -> bool, &str) = (|n| n.falls == Air::Hangs, "Open the parachute first");

/// The grip for the stick and the one for the power, and what is lit for them.
fn flying_hands(left: bool) -> [(&'static str, u32); 2] {
    if left {
        [("Hold left grip, tilt your hand", pad::LEFT_GRIP), ("Hold right grip, move your hand", pad::RIGHT_GRIP)]
    } else {
        [("Hold right grip, tilt your hand", pad::RIGHT_GRIP), ("Hold left grip, move your hand", pad::LEFT_GRIP)]
    }
}

/// What a step says and lights. Which hand has the stick depends on the aircraft they sit in.
fn by_the_seat(step: &Step) -> (&'static str, u32) {
    [false, true].iter().find_map(|&left| flying_hands(left).iter().position(|h| h.0 == step.on)).map_or((step.on, step.lit), |i| flying_hands(vr::stick_hand() == 0)[i])
}

/// The same with a helicopter and a plane that stand there, and the way up to jump ([`outing`]).
fn flying_tour() -> Vec<Step> {
    let held = |at: Scene, step: Step| Step { at: Some(at), ..step };
    let mut all = vec![held(Scene::Airfield, after(FOOT, step("Y", "The helicopter is for you. Walk to its door and press Y to get in.", pad::Y, 0, |n| n.air)))];
    // From the jump on high up.
    let mut at = Scene::Airfield;
    for step in flying_steps() {
        if step.on == JUMP {
            at = Scene::High;
        }
        all.push(held(at, Step { does: if step.on == JUMP { "You are 1,000 m up. Hold it for half a second, and you jump." } else { step.does }, ..step }));
    }
    let by_hand = vr::hand_flying() != 0 && vr::one_job_per_hand();
    all.extend([
        after(FOOT, step("Y", "Now a plane. Walk to its door and press Y to get in.", pad::Y, 0, |n| n.air)),
        after(PILOT, if by_hand && vr::flight_hands() != 1 {
            // One sits on the left in this one.
            step("Hold right grip, hand forward", "The throttle is on your right here. Fast enough? Hold the left grip and tilt that hand back.", BOTH, 9000, |n| n.air && n.pad.right_grip)
        } else if by_hand {
            step("Hold left grip, hand forward", "It rolls faster and faster. Then tilt your right hand back, with its grip held: it takes off.", BOTH, 9000, |n| n.air && n.pad.left_grip)
        } else {
            step("Right trigger", "It rolls faster and faster. Then pull the left stick back: it takes off.", pad::RIGHT_TRIGGER | pad::LEFT_STICK, 9000, |n| n.air && n.pad.right_trigger > 0.3)
        }),
        step("Land, or hold Y high up", "Slow down over the runway and touch it gently. Or jump, and use the parachute once more.", if by_hand { BOTH | pad::Y } else { pad::Y }, 2000, |n| n.foot && n.falls == Air::No),
    ].map(|step| held(Scene::Runway, step)));
    all
}
/// What the step is called that leaves the aircraft.
const JUMP: &str = "Hold Y";

fn flying_steps() -> Vec<Step> {
    let mut all = if vr::hand_flying() != 0 && vr::one_job_per_hand() {
        let [(stick, stick_lit), (power, power_lit)] = flying_hands(vr::flight_hands() == 2);
        let held: [fn(&Now) -> bool; 2] = [|n| n.air && n.grip(vr::stick_hand()), |n| n.air && n.grip(1 - vr::stick_hand())];
        vec![
            after(PILOT, step(power, "The power. Helicopter: up climbs, down sinks. Plane: forward is faster, back is slower.", power_lit, 2500, held[1])),
            after(PILOT, step(stick, "The stick. Where you close the grip is the middle. Forward dives, back climbs.", stick_lit, 2500, held[0])),
            after(PILOT, step("Right stick left, right", "Turns the nose, as the pedals do.", pad::RIGHT_STICK, 700, |n| n.air && n.pad.right_x.abs() > 0.5)),
            after(PILOT, step("Both grips", "Both hands on the controls. Fly on like that for a while.", BOTH, 6000, |n| n.air && n.both())),
        ]
    } else {
        vec![
            after(PILOT, step("Right trigger", "More power. The left one is for less.", pad::RIGHT_TRIGGER | pad::LEFT_TRIGGER, 2500, |n| n.air && n.pad.right_trigger > 0.3)),
            after(PILOT, step("Left stick", "Forward dives, back climbs, to a side rolls.", pad::LEFT_STICK, 2500, |n| n.air && n.walks())),
            after(PILOT, step("X or B", "Turn the nose, as the pedals do.", pad::X | pad::B, 500, |n| n.air && (n.pad.x || n.pad.b))),
        ]
    };
    all.push(after(PILOT, step(JUMP, "High up, hold it for half a second: you jump.", pad::Y, 0, |n| n.falls != Air::No)));
    let by_hand = vr::hand_chute() != 0 && vr::one_job_per_hand();
    all.extend(if by_hand {
        vec![
            after(JUMPED, step("Close a grip, pull down", "Opens the parachute. Soon: you fall 200 m in four seconds.", BOTH, 0, |n| n.falls == Air::Hangs)),
            after(HANGS, step("Grips above you, pull one down", "Each hand holds a steering line. The left one turns you left, the right one right.", BOTH, 900, |n| n.lines.turns[0].max(n.lines.turns[1]) > 0.3)),
            after(HANGS, step("Pull both down", "Brakes. Do it just above the ground and you land softly.", BOTH, 500, |n| n.lines.brakes > 0.4)),
        ]
    } else {
        vec![
            after(JUMPED, step("A", "Opens the parachute. Soon: you fall 200 m in four seconds.", pad::A, 0, |n| n.falls == Air::Hangs)),
            after(HANGS, step("Left and right trigger", "The steering lines: they turn you left and right.", pad::LEFT_TRIGGER | pad::RIGHT_TRIGGER, 900, |n| n.pad.left_trigger.max(n.pad.right_trigger) > 0.3)),
        ]
    });
    all.push(step("Come down", "Look for sand, grass or a wide road, and brake just before you touch it.", if by_hand { BOTH } else { pad::LEFT_STICK }, 1500, |n| n.foot && n.falls == Air::No));
    all
}

/// Walking, jumping, fists. With `people`, also how to talk to them.
fn foot_steps(people: bool) -> Vec<Step> {
    let by_hand = vr::one_job_per_hand();
    let mut all = vec![
        after(FOOT, step("Left stick", "Push it to walk.", pad::LEFT_STICK, 900, |n| n.walks())),
        after(FOOT, step("Right stick", "Push it left or right to turn.", pad::RIGHT_STICK, 500, |n| n.pad.right_x.abs() > 0.5)),
        after(FOOT, step("Left stick click", "Press it in while you walk, to run.", pad::LEFT_CLICK, 0, |n| n.pad.left_stick_click && n.walks())),
        after(FOOT, step("Both sticks clicked", "The focus mode of the game: press both sticks in together.", pad::LEFT_CLICK | pad::RIGHT_CLICK, 0, |n| n.pad.left_stick_click && n.pad.right_stick_click)),
        after(FOOT, step("A", "Jumps, or climbs over what is in front of you.", pad::A, 0, |n| n.pad.a && !n.both())),
        after(FOOT, if by_hand {
            step("Right stick click", "Crouches. Again: stands up. Held in for half a second next to a wall it takes cover.", pad::RIGHT_CLICK, 0, |n| n.pad.right_stick_click)
        } else if phone_on_b() {
            step("Hold B", "Crouches. Again: stands up.", pad::B, 300, |n| n.pad.b && !n.both())
        } else {
            step("B", "Crouches. Again: stands up.", pad::B, 0, |n| n.pad.b && !n.both())
        }),
        after(EMPTY, step("X", "Hits. Keep away from people while you try it.", pad::X, 0, |n| n.pad.x && !n.both())),
        after(EMPTY, step("Hold both triggers", if vr::hand_fists() != 0 { "Makes fists. Swing one and it hits whoever it meets, harder when it is fast." } else { "Fists: hold them and swing a hand to punch with it." }, pad::LEFT_TRIGGER | pad::RIGHT_TRIGGER, 900, |n| n.pad.left_trigger.min(n.pad.right_trigger) > 0.6)),
        after(EMPTY, if vr::hand_fists() != 0 {
            step("Hands before your face", "Blocks. Hold both hands up in front of your face when somebody hits you.", pad::FACE, 500, |n| n.guards)
        } else {
            step("A in a fight", "Blocks a punch. Push the left stick to a side with it to dodge.", pad::A | pad::LEFT_STICK, 0, |n| n.pad.a && !n.both())
        }),
    ];
    if people {
        all.insert(6, after(EMPTY, step("Hold left trigger", "Talks: look at somebody near you and hold it. Do not use the right one, it punches.", pad::LEFT_TRIGGER, 900, |n| n.pad.left_trigger > 0.6)));
    }
    all
}

/// The phone, the map and the D-pad.
fn phone_steps() -> Vec<Step> {
    let by_hand = vr::one_job_per_hand();
    let mut all = Vec::new();
    if phone_on_b() {
        all.push(after(EMPTY, step("B", "Tap it to take out the phone.", pad::B, 0, |n| n.phone)));
        all.push(after((|n| n.phone, "Take out the phone first: B"), step("Right stick", "Moves on the phone. A opens an app.", pad::RIGHT_STICK, 0, |n| n.stick())));
        all.push(step("B", "Puts the phone away.", pad::B, 400, |n| n.play && !n.phone));
    } else if by_hand {
        all.extend([
            after(FOOT, step("Hold left grip + left stick", "While you hold it, the stick is the D-pad. Push it down: your task and the small map.", LEFT_HAND, 0, Now::dpad)),
            after(FOOT, step("Hold left grip + left stick up", "The phone comes out in your left hand.", LEFT_HAND, 0, |n| n.phone)),
            after(PHONE, step("Left grip + left stick", "Moves on the phone while you hold the grip. Without the grip you walk, phone in hand.", LEFT_HAND, 300, |n| n.phone && n.dpad())),
            after(PHONE, step("Left grip + stick click, or A", "Opens what is marked on the phone.", pad::LEFT_GRIP | pad::LEFT_CLICK | pad::A, 0, |n| n.phone && (n.pad.a || n.pad.left_stick_click))),
            step("B", "Goes back. Press it until the phone is gone: that puts it away.", pad::B, 400, |n| n.play && !n.phone),
        ]);
    }
    if by_hand {
        all.push(after(if vr::manual_reload() != 0 || phone_on_b() { EMPTY } else { FOOT }, step("B twice, quickly", "Opens the map. B closes it again.", pad::B, 0, |n| n.map)));
        if phone_on_b() {
            all.push(after(FOOT, step("Hold left grip + left stick", "While you hold it, the stick is the D-pad. Push it down: your task and the small map.", LEFT_HAND, 0, Now::dpad)));
        }
    } else if phone_on_b() {
        all.push(after(EMPTY, step("B twice, quickly", "Opens the map. B closes it again.", pad::B, 0, |n| n.map)));
    } else {
        all.push(step("Menu button, left hand", "Opens the game's menu. The map is there too.", pad::MENU, 0, |n| n.pad.menu || (n.both() && n.pad.a)));
    }
    if !by_hand && !no_dpad() {
        let (how, lit) = dpad();
        all.push(after(FOOT, step(how, "The D-pad. Down shows your task and the small map, right is for your partner.", lit, 0, Now::dpad)));
    }
    all
}

/// From getting in to getting out.
fn car_steps() -> Vec<Step> {
    let by_hand = vr::one_job_per_hand();
    let mut all = vec![
        after(FOOT, step("Y, and X if it is locked", "Stand at the door of a car. Y gets in. Locked? X breaks the window first.", pad::Y | pad::X, 0, |n| n.play && !n.foot)),
        after(SEATED, step("Both sticks, to start it", "No key? Two rings show up. Push both sticks towards each other and hold them until the rings are full.", pad::LEFT_STICK | pad::RIGHT_STICK, 2500, |n| n.play && !n.foot && !n.picks)),
    ];
    let own = by_hand && vr::vehicle_hands() != 0;
    all.extend(if by_hand && vr::stick_drives() != 0 {
        [
            after(SEATED, step("Left stick", "Forward drives, back brakes and reverses, to the sides steers.", pad::LEFT_STICK, 1200, |n| !n.foot && n.pad.left_y > 0.4)),
            after(SEATED, step("Right or left trigger", "Drives and brakes, too. With a weapon in your hand the right one shoots.", pad::RIGHT_TRIGGER | pad::LEFT_TRIGGER, 300, |n| !n.foot && n.pad.left_trigger.max(n.pad.right_trigger) > 0.3)),
        ]
    } else {
        [
            after(SEATED, step("Right trigger", "Drives. The left stick steers.", pad::RIGHT_TRIGGER | pad::LEFT_STICK, 1200, |n| !n.foot && n.pad.right_trigger > 0.3)),
            after(SEATED, step("Left trigger", "Brakes, and drives backwards.", pad::LEFT_TRIGGER, 300, |n| !n.foot && n.pad.left_trigger > 0.5)),
        ]
    });
    if own && vr::hand_steering() != 0 {
        all.push(after(SEATED, step("Grip at the steering wheel", "Reach for it and close a grip: your hand holds it. Left hand up steers right, down left.", BOTH, 1500, |n| !n.foot && n.steers)));
    } else if by_hand && vr::hand_steering() != 0 {
        all.push(after(SEATED, step("Hold left grip, move your hand", "Forward or up steers right, back or down steers left. Let go: straight on.", pad::LEFT_GRIP, 1500, |n| !n.foot && n.pad.left_grip && !n.pad.right_grip)));
    }
    if own {
        all.extend([
            after(SEATED, step("Middle of the steering wheel", "Push a hand onto it: that honks. A click of the left stick does as well.", pad::LEFT_CLICK, 0, |n| !n.foot && (n.honks || n.pad.left_stick_click))),
            after(SEATED, if at_its_place() {
                step("Right grip at your right hip", "Draws your pistol. Now the right trigger shoots, and the left stick drives.", pad::RIGHT_GRIP | pad::RIGHT_HIP, 700, |n| !n.foot && n.gun)
            } else {
                step("Squeeze right grip briefly", "That draws your weapon. Now the right trigger shoots, and the left stick drives.", pad::RIGHT_GRIP, 700, |n| !n.foot && n.gun)
            }),
            after(SEATED, step("Squeeze right grip briefly", "Puts it away, wherever your hand is. Held, it is the weapon wheel.", pad::RIGHT_GRIP, 700, |n| !n.foot && !n.gun)),
        ]);
    } else if by_hand {
        all.push(after(SEATED, step("Hold right grip + right stick", "The weapon wheel. Hold the grip and pull the trigger to shoot; the car keeps its speed.", pad::RIGHT_GRIP | pad::RIGHT_STICK | pad::RIGHT_TRIGGER, 0, |n| !n.foot && n.wheel)));
    }
    all.extend([
        after(SEATED, step("Y", "Stop at the side of the road first. Then Y gets you out.", pad::Y, 0, |n| n.foot)),
    ]);
    all
}

fn last_steps() -> [Step; 2] {
    [
        step("Both grips + Y", "Recenters. Do it whenever you sat down, stood up or turned your chair: look ahead, press it.", BOTH | pad::Y, 0, |n| n.both() && n.pad.y),
        step("Both grips + X", "Opens the menu of this mod. Every button is listed there, under Learn.", BOTH | pad::X, 0, |n| n.menu),
    ]
}

/// Where the player is, with what they have.
fn all_steps() -> Vec<Step> {
    let by_hand = vr::one_job_per_hand();
    let mut all = foot_steps(true);
    all.extend(phone_steps());
    all.extend(weapon_steps());
    let (how, away) = holster_step();
    all.push(after(ARMED, step(how.0, away, how.1, 300, |n| n.foot && !n.armed)));
    if by_hand && vr::hand_grab() != 0 {
        all.push(after(EMPTY, step("Either grip at a loose thing", "A cone, a bottle, a box: squeeze where it buzzes. Swing and let go to throw it.", BOTH, 0, |n| n.holds)));
    }
    all.push(after(FOOT, step(how.0, "The same again takes it out.", how.1, 300, |n| n.armed)));
    all.extend(car_steps());
    all.extend(last_steps());
    all
}

/// The same lessons at places made for them, with what they need ([`outing`]).
fn tour(course: Course) -> Option<Vec<Step>> {
    let held = |at: Scene, steps: Vec<Step>| steps.into_iter().map(move |step| Step { at: Some(at), ..step });
    let guns = held(Scene::Guns, gun_steps());
    match course {
        Course::Flying => Some(flying_tour()),
        Course::Weapons => Some(guns.collect()),
        Course::All => {
            let mut all: Vec<Step> = held(Scene::Beach, foot_steps(false)).collect();
            all.extend(held(Scene::Beach, phone_steps()));
            all.extend(guns);
            if vr::one_job_per_hand() && vr::hand_fishing() != 0 {
                all.extend(held(Scene::Water, fishing_steps()));
            }
            if vr::one_job_per_hand() && vr::hand_food() != 0 && vr::hand_take() != 0 {
                all.extend(held(Scene::Store, food_steps()));
            }
            all.extend(held(Scene::Street, car_steps()));
            // Away from the road, wherever that was.
            all.extend(held(Scene::Beach, last_steps().into()));
            Some(all)
        }
    }
}

/// This gun is to be in the hand.
fn holding(kind: Tool, step: Step) -> Step {
    let first: (fn(&Now) -> bool, &'static str) = match kind {
        Tool::Pistol => (|n| n.foot && n.kind == Some(Tool::Pistol), "Take the pistol: in the sand, or at your right hip"),
        Tool::Revolver => (|n| n.foot && n.kind == Some(Tool::Revolver), "Take the revolver: right grip at it, or the wheel"),
        Tool::Shotgun => (|n| n.foot && n.kind == Some(Tool::Shotgun), "Take the shotgun: right grip at it, or the wheel"),
        Tool::Rifle => (|n| n.foot && n.kind == Some(Tool::Rifle), "Take the black rifle: right grip at it, or the wheel"),
        Tool::Sniper => (|n| n.foot && n.kind == Some(Tool::Sniper), "Take the rifle with the scope: right grip at it"),
        Tool::Blade => (|n| n.foot && n.kind == Some(Tool::Blade), "Take the knife: in the sand, or at your left hip"),
        Tool::Thrown => (|n| n.foot && n.kind == Some(Tool::Thrown), "Take a grenade: at your left hip, or on the wheel"),
        Tool::Glasses => (|n| n.foot && n.kind == Some(Tool::Glasses), "Take the binoculars: they are on the weapon wheel"),
        Tool::Rod => (|n| n.foot && n.kind == Some(Tool::Rod), "Take the fishing rod: it is on the weapon wheel"),
        _ => (|n| n.foot && n.kind == Some(Tool::Launcher), "Take the launcher: right grip at it, or the wheel"),
    };
    Step { first: Some(first), with: Some(kind), ..step }
}

/// What the steps are called that begin with another gun ([`Practice::begins_with`]).
const TAKE: &str = "Right grip at a gun";
const TAKE_KNIFE: &str = "Right grip at the knife";
fn takes(on: &str) -> bool {
    on == TAKE || on == TAKE_KNIFE
}
const ANOTHER: &str = "Take another one. The last one goes to its place.";

/// A gun's picture beside that step.
fn pictured(touch: Touch, step: Step) -> Step {
    let gun = match step.with {
        Some(Tool::Pistol) => Gun::Pistol,
        Some(Tool::Revolver) => Gun::Revolver,
        Some(Tool::Shotgun) => Gun::Shotgun,
        Some(Tool::Rifle) => Gun::Rifle,
        Some(Tool::Sniper) => Gun::Sniper,
        Some(Tool::Launcher) => Gun::Launcher,
        _ => return step,
    };
    Step { shows: Some((gun, touch)), ..step }
}

/// Whether the right grip draws at a place on the body only.
fn at_its_place() -> bool {
    vr::one_job_per_hand() && vr::holsters() == 2 && vr::draw_anywhere() == 0
}

/// One gun after the other that lies in the sand.
fn gun_steps() -> Vec<Step> {
    let take = |kind: Tool, does: &'static str, done: fn(&Now) -> bool| pictured(Touch::Takes, Step { with: Some(kind), ..after(FOOT, step(if kind == Tool::Blade { TAKE_KNIFE } else { TAKE }, does, pad::RIGHT_GRIP, 300, done)) });
    let mut all = vec![take(Tool::Pistol, "Guns lie in the sand before you. Reach down to any of them: when it buzzes, squeeze.", |n| n.kind == Some(Tool::Pistol))];
    let ((on, lit), away) = if vr::holsters() == 2 {
        (("Right grip at your right hip", pad::RIGHT_GRIP | pad::RIGHT_HIP), "Your pistol goes there. Reach to your hip, and when it buzzes, squeeze.")
    } else {
        holster_step()
    };
    let again = if vr::holsters() == 2 { "Take it out again the same way. Each weapon stays at its own place." } else { "The same again takes it out." };
    let away = [
        after(ARMED, step(on, away, lit, 300, |n| n.foot && !n.armed)),
        after(FOOT, step(on, again, lit, 300, |n| n.armed)),
    ];
    if !vr::one_job_per_hand() || vr::manual_reload() == 0 {
        all.extend(weapon_steps());
        all.extend(away);
        return all;
    }
    const POCKET: &str = "Left grip at your left pocket";
    let of = |kind: Tool, touch: Touch, step: Step| pictured(touch, holding(kind, step));
    all.extend(away);
    all.extend([
        of(Tool::Pistol, Touch::Shoots, step("Right trigger", "Shoots where the gun points. Shoot three times.", pad::RIGHT_TRIGGER, 0, |n| n.shots >= 3)),
        of(Tool::Pistol, Touch::Drops, step("B", "Drops the magazine.", pad::B, 0, |n| n.has_done(Did::Opens))),
        of(Tool::Pistol, Touch::Loads, step(POCKET, "Hold it: a new magazine. Push it in from below, let go. Was it empty? Pull the slide too.", pad::LEFT_GRIP | pad::BELT, 0, |n| n.has_done(Did::Loads))),
        take(Tool::Revolver, ANOTHER, |n| n.kind == Some(Tool::Revolver)),
        of(Tool::Revolver, Touch::Drops, step("B", "Opens the cylinder. The empty rounds fall out.", pad::B, 0, |n| n.has_done(Did::Opens))),
        of(Tool::Revolver, Touch::Loads, step(POCKET, "Hold it: new rounds. Bring them to the cylinder, then flick your right wrist: it shuts.", pad::LEFT_GRIP | pad::BELT, 0, |n| n.has_done(Did::Loads))),
        take(Tool::Shotgun, ANOTHER, |n| n.kind == Some(Tool::Shotgun)),
    ]);
    if vr::shotgun_pump() != 0 {
        all.push(of(Tool::Shotgun, Touch::Pumps, step("Left grip on the fore-end", "Shoot, then pump: hold the grip there, pull it back and push it forward.", pad::RIGHT_TRIGGER | pad::LEFT_GRIP, 0, |n| n.has_done(Did::Racks))));
    }
    all.extend([
        of(Tool::Shotgun, Touch::Loads, step(POCKET, "One shell at a time: take it, and push it in from below.", pad::LEFT_GRIP | pad::BELT, 0, |n| n.has_done(Did::Seats))),
        take(Tool::Rifle, ANOTHER, |n| n.kind == Some(Tool::Rifle)),
        of(Tool::Rifle, Touch::Holds, step("Left grip at its front", "Both hands hold it: less recoil. Keep the grip closed and shoot.", pad::LEFT_GRIP | pad::RIGHT_TRIGGER, 0, |n| n.pad.left_grip && n.shots >= 3)),
    ]);
    if vr::holsters() == 2 {
        // Once more, with a long one.
        all.extend([
            after(ARMED, step("Right grip, right shoulder", "Long guns go behind your right shoulder, a second one behind the left. Squeeze when it buzzes.", pad::RIGHT_GRIP | pad::RIGHT_SHOULDER, 300, |n| n.foot && !n.armed)),
            after(FOOT, step("Right grip, right shoulder", "Take it out again the same way. Your pistol is at your right hip at any time.", pad::RIGHT_GRIP | pad::RIGHT_SHOULDER, 300, |n| n.armed)),
        ]);
    }
    all.push(take(Tool::Sniper, ANOTHER, |n| n.kind == Some(Tool::Sniper)));
    if vr::rifle_scope() != 0 {
        let [look, _] = scope(vr::rifle_scope());
        all.push(of(Tool::Sniper, Touch::Looks, step(look.on, "Look through it: it points where the rifle does.", look.lit, 800, |n| n.scope)));
    }
    if vr::bolt_by_hand() != 0 {
        all.push(of(Tool::Sniper, Touch::Racks, step("Left grip at the bolt", "Shoot, then pull the bolt back and push it home. B works it as well.", pad::RIGHT_TRIGGER | pad::LEFT_GRIP, 0, |n| n.has_done(Did::Racks))));
    }
    all.extend([
        take(Tool::Launcher, "Now the big one.", |n| n.kind == Some(Tool::Launcher)),
        of(Tool::Launcher, Touch::Drops, step("B", "Opens the launcher.", pad::B, 0, |n| n.has_done(Did::Opens))),
        of(Tool::Launcher, Touch::Loads, step(POCKET, "Hold it: a round. Bring it to the barrel, then flick your wrist: it shuts. Aim at the water.", pad::LEFT_GRIP | pad::BELT, 0, |n| n.has_done(Did::Loads))),
    ]);
    const HAS: (fn(&Now) -> bool, &str) = (|n| n.foot && n.kind.is_some(), "Take the knife: in the sand, or at your left hip");
    if vr::holsters() == 2 && vr::hand_throws() != 0 {
        if vr::hand_blades() != 0 {
            all.extend([
                take(Tool::Blade, "And the knife, at the right end. It cuts wherever its blade goes. Swing it.", |n| n.kind == Some(Tool::Blade)),
                after(HAS, step("Right grip at your left hip", "Reach across to your left hip, as in the picture, and squeeze when it buzzes: the knife hangs there.", pad::RIGHT_GRIP | pad::LEFT_HIP, 300, |n| n.foot && n.kind.is_none())),
                after(FOOT, step("Right grip at your left hip", "Take it out again the same way. A second knife or a grenade goes on your chest.", pad::RIGHT_GRIP | pad::LEFT_HIP, 300, |n| n.kind == Some(Tool::Blade))),
                holding(Tool::Blade, step("Right trigger", "Pull it and let go: the knife flies to the crosshair. Get it back with a grip.", pad::RIGHT_TRIGGER, 0, |n| n.has_done(Did::Throws))),
            ]);
        }
        all.push(holding(Tool::Thrown, step("Hold right trigger and swing", "A grenade. Swing your arm and let go of the trigger: it flies that way. Out to the water!", pad::RIGHT_TRIGGER, 0, |n| n.has_done(Did::Throws))));
    }
    all.push(wheel_step());
    if vr::rifle_scope() != 0 {
        all.push(holding(Tool::Glasses, step("Binoculars at your eyes", "Hold them up as real ones and you look through them. They are on the weapon wheel.", pad::FACE, 800, |n| n.glasses)));
    }
    all
}

/// At the water, with a rod.
fn fishing_steps() -> Vec<Step> {
    vec![
        holding(Tool::Rod, step("Hold left trigger, swing", "Face open water. Hold it, swing your left arm forward and let go on the way: the line flies.", pad::LEFT_TRIGGER, 0, |n| n.has_done(Did::Casts))),
        holding(Tool::Rod, step("Right grip at the crank", "Close it there and turn the crank slowly. A fish shakes the rod on and on? Jerk it up.", pad::RIGHT_GRIP, 0, |n| n.did[Did::Reels as usize] >= 2)),
    ]
}

/// Before the fridges of a store.
fn food_steps() -> Vec<Step> {
    const SNACK: (fn(&Now) -> bool, &str) = (|n| n.food, "Take a drink or a snack first: a grip at a shelf");
    vec![
        after(EMPTY, step("Either grip at a shelf", "Reach for a thing until its name tag shows, and squeeze. In the list squeeze again: it is yours.", BOTH, 0, |n| n.food)),
        after(SNACK, step("Hand to your mouth", "A bite or a sip each time. Squeeze it with the other hand to change hands.", pad::FACE, 0, |n| n.has_done(Did::Eats))),
        after(SNACK, step("Trigger of that hand", "Throws what is in your hand where the hand points. Try it on a wall.", pad::RIGHT_TRIGGER | pad::LEFT_TRIGGER, 0, |n| n.has_done(Did::Throws))),
    ]
}

const PRAISE: Duration = Duration::from_millis(1100);

pub(super) struct Practice {
    course: Course,
    /// The button layout the steps are for.
    layout: u32,
    steps: Vec<Step>,
    at: usize,
    /// What has to be so before was so: what it asks for may end that.
    ready: bool,
    /// Since when what it asks for is so.
    since: Option<Instant>,
    /// When the step was done.
    done: Option<Instant>,
    /// Both grips are held, with A for the next step or with B for the one before.
    pressed: [bool; 2],
    /// It was gone back to: what it asks for has to end first if it is so already.
    again: bool,
    /// What the step is about was given to the player.
    gave: bool,
    /// The player is taken to where the lessons are ([`outing`]).
    tour: bool,
    /// What was counted when the step began.
    from: Option<(outing::Counts, u32)>,
    /// Since when the gun it is about is not in the hand.
    lacks: Option<Instant>,
}
/// So long a gun is looked for before it comes by itself, and what does not lie there.
const SEEKS: Duration = Duration::from_secs(30);
const BRINGS: Duration = Duration::from_millis(300);

impl Practice {
    fn new(course: Course) -> Self {
        Self { course, layout: vr::button_layout(), steps: steps(course), at: 0, ready: false, since: None, done: None, pressed: [false; 2], again: false, gave: false, tour: false, from: None, lacks: None }
    }

    /// The same away from the story, if there is a place for it.
    fn tour(course: Course) -> Self {
        let steps = tour(course);
        Self { tour: steps.is_some(), steps: steps.unwrap_or_else(|| self::steps(course)), ..Self::new(course) }
    }

    /// What is to be waited for.
    fn waits(&self, n: &Now) -> Option<&'static str> {
        let at = self.steps[self.at].at;
        match outing::status() {
            _ if !self.tour => None,
            Status::Saves => Some("Your game is being saved. Nothing you do here is kept."),
            Status::Travels => Some("On the way to the place for it ..."),
            Status::Lays if matches!(at, Some(Scene::Airfield | Scene::Runway)) => Some("It is being brought. A moment ..."),
            Status::Lays => Some("The guns are being laid out. A moment ..."),
            Status::There => at.filter(|at| !outing::is_at(*at)).map(|at| stays(at, n).unwrap_or("On the way to the place for it ...")),
            _ => None,
        }
    }

    /// What is seen, counted from when the step began.
    fn seen(&self, n: &Now) -> Now {
        n.since(self.from.unwrap_or((n.did, n.shots)))
    }

    fn place(&self) -> String {
        format!("{} of {}", self.at + 1, self.steps.len())
    }

    /// Goes on, unless this was the last step.
    fn next(&mut self) -> bool {
        self.go(self.at + 1);
        self.at < self.steps.len()
    }
    fn back(&mut self) {
        self.go(self.at.saturating_sub(1));
        self.again = true;
    }
    fn go(&mut self, to: usize) {
        (self.at, self.ready, self.since, self.done, self.from, self.lacks) = (to, false, None, None, None, None);
        (self.again, self.gave) = (false, false);
    }

    /// What has to be done before this step.
    fn blocked(&self, n: &Now) -> Option<&'static str> {
        if let Some(waits) = self.waits(n) {
            return Some(waits);
        }
        let (step, n) = (&self.steps[self.at], &self.seen(n));
        step.first.filter(|first| self.done.is_none() && !(first.0)(n) && !(self.ready && (step.done)(n))).map(|first| first.1)
    }

    /// The player took this one and not the one that is next: its steps come first then.
    fn begins_with(&mut self, kind: Tool) {
        let at = self.at;
        let begins = |s: &Step| takes(s.on);
        if !begins(&self.steps[at]) || self.steps[at].with == Some(kind) {
            return;
        }
        let Some(from) = (at + 1..self.steps.len()).find(|&i| begins(&self.steps[i]) && self.steps[i].with == Some(kind)) else { return };
        let to = (from + 1..self.steps.len()).find(|&i| begins(&self.steps[i]) || self.steps[i].at != self.steps[from].at || self.steps[i].with.is_some_and(|k| k.guns().is_empty() || !outing::GUNS.iter().any(|g| g.0 == k))).unwrap_or(self.steps.len());
        // What the first and the last say goes by the order.
        let says: Vec<&'static str> = self.steps.iter().filter(|s| begins(s)).map(|s| s.does).collect();
        self.steps[at..to].rotate_right(to - from);
        self.steps.iter_mut().filter(|s| begins(s)).zip(says).for_each(|(s, does)| s.does = does);
    }

    fn poll(&mut self, n: &Now, now: Instant) -> bool {
        let passed = |since: Option<Instant>, long: Duration| since.is_some_and(|at| now.saturating_duration_since(at) >= long);
        // In the air B turns the nose.
        let pressed = [n.both() && n.pad.a, n.both() && n.pad.b && !n.air];
        let was = std::mem::replace(&mut self.pressed, pressed);
        let [skips, back] = [0, 1].map(|i| pressed[i] && !was[i]);
        if self.tour {
            match outing::status() {
                // Not now: where the player is, then.
                Status::Refused => {
                    *self = Self::new(self.course);
                    return true;
                }
                // The player has loaded a game.
                Status::Off | Status::Returns | Status::Stuck => return false,
                _ => {}
            }
            if let Some(at) = self.steps[self.at].at
                && self.waits(n).is_some()
            {
                if stays(at, n).is_none() || outing::is_at(at) {
                    outing::go(at);
                    return true;
                }
                if back {
                    self.back();
                }
                return !skips || self.next();
            }
            if let Some(kind) = self.steps[self.at].with.filter(|k| n.kind != Some(*k)) {
                let lies = outing::GUNS.iter().any(|g| g.0 == kind);
                if passed(Some(*self.lacks.get_or_insert(now)), if lies || self.gave { SEEKS } else { BRINGS }) {
                    outing::hand_over(kind);
                    (self.lacks, self.gave) = (None, true);
                }
            } else {
                self.lacks = None;
            }
        }
        if back {
            self.back();
            return true;
        }
        if self.done.is_some() {
            return !passed(self.done, PRAISE) || self.next();
        }
        if let Some(kind) = n.kind {
            self.begins_with(kind);
        }
        self.from.get_or_insert((n.did, n.shots));
        let whole = n;
        let n = &self.seen(whole);
        let step = &self.steps[self.at];
        self.ready |= step.first.is_none_or(|first| (first.0)(n));
        self.again &= (step.done)(n);
        if (step.done)(n) && !self.again && self.blocked(whole).is_none() {
            if passed(Some(*self.since.get_or_insert(now)), Duration::from_millis(step.hold_ms)) {
                self.done = Some(now);
            }
        } else {
            self.since = None;
        }
        !skips || self.next()
    }

    fn panel(&self, blocked: Option<&'static str>) -> Panel {
        let step = &self.steps[self.at];
        let (on, lit) = by_the_seat(step);
        let mut lines = vec![span(1, on, Tone::Heading)];
        lines.extend(wrap(step.does, 52).into_iter().take(2).map(|line| span(1, line, Tone::Text)));
        if self.done.is_some() {
            lines.push(span(1, "Well done!", Tone::Now));
        } else if let Some(first) = blocked {
            lines.push(span(1, first, Tone::Later));
        }
        let mut panel = board(vec![span(1, "Practice", Tone::Heading), span(15, self.place(), Tone::Value)], lit, lines, "Both grips and A: next step   B: back   X: the menu, to stop");
        if let Some((gun, touch)) = step.shows {
            panel.rows.insert(3, row(Band::Gun { gun, touch }, Vec::new()));
        }
        panel
    }

    /// Where the top of its board is.
    fn top(&self, n: &Now) -> u32 {
        if n.picks {
            OVER_THE_WHEEL
        } else if self.steps[self.at].shows.is_some() {
            WITH_A_GUN
        } else if n.foot && self.steps[self.at].lit == pad::Y {
            UNDER_IT
        } else {
            BOARD_AT
        }
    }
}

/// Why the player cannot be taken there now.
fn stays(to: Scene, n: &Now) -> Option<&'static str> {
    if to == Scene::High {
        (!n.air).then_some("Get into the aircraft first: Y")
    } else if !n.foot {
        Some("Get out first: Y")
    } else {
        (n.falls != Air::No).then_some("Come down first")
    }
}

const BOARD: u16 = 64;
/// Its top, in hundredths of the view's height: below what is ahead, where the eyes rest.
const BOARD_AT: u32 = 36;
/// Above the title's own picture for starting a car; and with a gun on it, which makes it taller.
const OVER_THE_WHEEL: u32 = 29;
const WITH_A_GUN: u32 = 24;
/// Below the aircraft to get into, which stands straight ahead.
const UNDER_IT: u32 = 60;

fn board(title: Vec<super::Span>, lit: u32, lines: Vec<super::Span>, foot: &'static str) -> Panel {
    // The empty line keeps the tops of the controllers clear of the title.
    let rows = vec![row(Band::Title, title), row(Band::Plain, Vec::new()), row(Band::Pads { lit }, lines), rule(), row(Band::Plain, vec![span(1, foot, Tone::Dim)])];
    Panel { columns: BOARD, rows }
}

/// What the menu keeps for this.
#[derive(Default)]
pub(super) struct Lesson {
    pub(super) practice: Option<Practice>,
    /// Since when a new player could be shown the menu.
    new: Option<Instant>,
    /// It was opened for them.
    told: bool,
    /// It is open for them now.
    pub(super) first: bool,
    /// Since when a weapon is out at the wheel, and when it was last seen.
    armed: Option<(Instant, Instant)>,
    /// Since when an aircraft is flown, and the rod is out.
    flies: Option<Instant>,
    fishes: Option<Instant>,
    /// What stands over the view: the step, whether it is done, and what comes before it.
    drawn: Option<(usize, bool, Option<&'static str>, u32)>,
    next: Option<Instant>,
}

impl Lesson {
    /// What the menu says that opened by itself.
    pub(super) fn welcome(&self) -> Option<String> {
        self.first.then(|| "New here? Both grips + X closes this menu. The same opens it again.".to_owned())
    }
    /// Whether it says so once more instead of closing.
    pub(super) fn reminds(&mut self) -> bool {
        std::mem::take(&mut self.first)
    }
}

/// In play for this long before the menu opens for a new player.
const SETTLE: Duration = Duration::from_secs(4);
/// How often it is told what the triggers do with a weapon at the wheel, and for how long.
const HINTS: u32 = 3;
const HINT: Duration = Duration::from_secs(5);
/// For how long it is told how to fly.
const FLIGHT: Duration = Duration::from_secs(14);
/// And how to fish.
const FISHING: Duration = Duration::from_secs(12);
/// A weapon is put away when it was not seen for this long: a long frame is no reason to tell again.
const AWAY: Duration = Duration::from_secs(2);
const EVERY: Duration = Duration::from_millis(25);

/// Both grips with A or B are for the practice now, not for the title.
static PRACTISING: AtomicBool = AtomicBool::new(false);

pub(crate) fn practising() -> bool {
    PRACTISING.load(Ordering::Relaxed)
}

/// The lab's: that course from this step on, both counted from 0.
#[cfg(feature = "lab")]
pub(crate) fn practise_at(course: usize, step: usize) -> Option<String> {
    let course = *[Course::All, Course::Weapons, Course::Flying].get(course)?;
    let mut state = super::state();
    let lesson = &mut state.as_mut()?.menu.lesson;
    if lesson.practice.as_ref().is_none_or(|p| p.course != course) {
        outing::begin();
        lesson.practice = Some(Practice::tour(course));
    }
    let practice = lesson.practice.as_mut()?;
    practice.go(step.min(practice.steps.len() - 1));
    Some(format!("{}: {}", practice.place(), practice.steps[practice.at].on))
}

/// Follows the practice and draws it when it changed.
pub(super) fn poll(s: &mut State, now: Instant) {
    PRACTISING.store(s.menu.lesson.practice.is_some(), Ordering::Relaxed);
    if s.menu.lesson.flies.is_some() && !flies() {
        s.menu.lesson.flies = None;
    }
    if s.menu.lesson.fishes.is_some() && !fishes() {
        s.menu.lesson.fishes = None;
    }
    let hint = (vr::vehicle_hint() < HINTS || vr::flight_hint() < HINTS) && vr::in_vehicle() || vr::fishing_hint() < 1 && fishes();
    let idle = s.menu.lesson.practice.is_none() && back(outing::status()).is_none() && s.menu.lesson.drawn.is_none() && vr::controls_learned() != 0 && !hint;
    if idle || !vr::active() || s.menu.lesson.next.is_some_and(|at| now < at) {
        return;
    }
    s.menu.lesson.next = Some(now + EVERY);
    let n = Now::read(s.menu.open);
    follow(s, &n, now);
}

fn follow(s: &mut State, n: &Now, now: Instant) {
    let lesson = &mut s.menu.lesson;
    let mut want = None;
    let mut panel = None;
    if let Some(practice) = &mut lesson.practice {
        if practice.layout != vr::button_layout() {
            *practice = if practice.tour { Practice::tour(practice.course) } else { Practice::new(practice.course) };
        }
        if !practice.poll(n, now) {
            let tour = practice.tour;
            lesson.practice = None;
            vr::set_controls_learned(2);
            vr::save_settings();
            if tour {
                outing::end();
                if s.menu.open {
                    close(s);
                }
            } else if s.menu.open {
                s.menu.page = LEARN_PAGE;
                s.menu.note = Some("That was the last step. Here you can look up every button.".to_owned());
                super::show(s);
            }
        } else if n.play && !n.menu && n.pad.active && !vr::radial_wheel_open() {
            let blocked = practice.blocked(n);
            want = Some((practice.at, practice.done.is_some(), blocked, practice.top(n)));
            panel = (want != lesson.drawn).then(|| practice.panel(blocked));
        }
    } else if let Some(how) = back(outing::status()) {
        want = (!n.menu).then_some((usize::MAX - 3, false, Some(how), BOARD_AT));
        panel = (want.is_some() && want != lesson.drawn).then(|| board(vec![span(1, "Practice", Tone::Heading)], 0, vec![span(1, "That was it.", Tone::Heading), span(1, how, Tone::Text)], ""));
    } else if vr::controls_learned() == 0 && (n.menu || !lesson.told) {
        if n.menu {
            lesson.new = None;
            vr::set_controls_learned(1);
            vr::save_settings();
        } else if !n.play || !n.pad.active || vr::in_cutscene() {
            lesson.new = None;
        } else {
            let since = now.saturating_duration_since(*lesson.new.get_or_insert(now));
            if since >= SETTLE {
                (lesson.told, lesson.first) = (true, true);
                super::open(s);
                return;
            }
        }
    } else if vr::flight_hint() < HINTS && flies() {
        // The first times the player sits in the pilot's seat.
        let since = lesson.flies.get_or_insert(now);
        if now.saturating_duration_since(*since) < FLIGHT {
            want = (n.play && !n.menu && n.pad.active).then_some((usize::MAX - 2, false, None, OVER_THE_WHEEL));
            panel = (want.is_some() && want != lesson.drawn).then(|| at_the_controls(crate::vehicle::in_helicopter()));
        } else if lesson.drawn.is_some() {
            vr::set_flight_hint(vr::flight_hint() + 1);
            vr::save_settings();
        }
    } else if vr::fishing_hint() < 1 && fishes() {
        // The first time the rod is out, until a line is.
        let since = lesson.fishes.get_or_insert(now);
        if now.saturating_duration_since(*since) < FISHING && crate::arm_ik::fish::casts() {
            want = (n.play && !n.menu && n.pad.active).then_some((usize::MAX - 4, false, None, BOARD_AT));
            panel = (want.is_some() && want != lesson.drawn).then(with_the_rod);
        } else if lesson.drawn.is_some() {
            vr::set_fishing_hint(vr::fishing_hint() + 1);
            vr::save_settings();
        }
    } else if vr::vehicle_hint() < HINTS {
        // The first times a weapon is out at the wheel.
        let armed = n.gun && n.play && !n.menu && n.pad.active && crate::arm_ik::atwheel::on() && vr::in_vehicle();
        let past = |t| now.saturating_duration_since(t);
        lesson.armed = lesson.armed.filter(|(_, seen)| armed || past(*seen) < AWAY);
        if armed {
            lesson.armed.get_or_insert((now, now)).1 = now;
        }
        if let Some((since, seen)) = lesson.armed {
            if past(since) < HINT {
                want = (!n.menu && past(seen) < AWAY / 4).then_some((usize::MAX - 1, false, None, OVER_THE_WHEEL));
                panel = (want.is_some() && want != lesson.drawn).then(armed_at_the_wheel);
            } else if lesson.drawn.is_some() {
                vr::set_vehicle_hint(vr::vehicle_hint() + 1);
                vr::save_settings();
            }
        }
    }
    let lesson = &mut s.menu.lesson;
    if let Some(panel) = panel {
        overlay::show_in_view(panel, want.map_or(BOARD_AT, |w| w.3));
    } else if want.is_none() && lesson.drawn.is_some() && s.menu.weapon_menu.is_none() {
        overlay::hide_in_view();
    }
    lesson.drawn = want;
}

/// What is said after the practice, until the game is as it was.
fn back(status: Status) -> Option<&'static str> {
    match status {
        Status::Returns => Some("Your game comes back as you left it ..."),
        Status::Stuck => Some("Load your last save now: menu button, Game, Load Game."),
        _ => None,
    }
}

/// The hands fly what the player sits in.
fn flies() -> bool {
    vr::hand_flying() != 0 && vr::one_job_per_hand() && crate::vehicle::seat() == crate::vehicle::Seat::AircraftPilot
}

/// The hands fish with the rod.
fn fishes() -> bool {
    vr::hand_fishing() != 0 && vr::one_job_per_hand() && crate::arm_ik::arsenal::rod() && !vr::in_vehicle()
}

/// The title's own line next to the rod speaks of triggers: "Grip" and "Pull back".
fn with_the_rod() -> Panel {
    let lines = ["Hold left trigger, swing, let go: cast.", "Swing your left arm forward. The harder, the farther.", "Right grip at the crank: close it and turn. That reels in.", "It shakes on and on? Jerk the rod up."];
    let lines = lines.into_iter().map(|line| span(1, line, Tone::Text)).collect();
    board(vec![span(1, "Fishing rod", Tone::Heading)], pad::LEFT_TRIGGER | pad::RIGHT_GRIP, lines, "\"Grip\" and \"Pull back\" down here mean the left trigger.")
}

fn at_the_controls(helicopter: bool) -> Panel {
    let left = vr::stick_hand() == 0;
    let (title, power) = match (helicopter, left) {
        (true, false) => ("Flying a helicopter", "Left grip: hand up climbs, down sinks."),
        (true, true) => ("Flying a helicopter", "Right grip: hand up climbs, down sinks."),
        (false, false) => ("Flying a plane", "Left grip: hand forward is faster, back slower."),
        (false, true) => ("Flying a plane", "Right grip: hand forward is faster, back slower."),
    };
    let stick = if left { "Left grip: tilt your hand, that is the stick." } else { "Right grip: tilt your hand, that is the stick." };
    let lines = [stick, power, "Right stick left or right: turns the nose.", "Both grips: right trigger shoots, left chooses the gun."];
    let lines = lines.into_iter().map(|line| span(1, line, Tone::Text)).collect();
    board(vec![span(1, title, Tone::Heading)], BOTH | pad::RIGHT_STICK, lines, "Without a grip: left stick steers, triggers are the power.")
}

fn armed_at_the_wheel() -> Panel {
    let (lit, drives) = if vr::stick_drives() != 0 {
        (pad::LEFT_STICK, "The left stick drives and brakes.")
    } else {
        (pad::RIGHT_GRIP, "Put it away to drive on: a short squeeze.")
    };
    let lines = vec![span(1, "Right trigger", Tone::Heading), span(1, "shoots now.", Tone::Text), span(1, drives, Tone::Text)];
    board(vec![span(1, "Weapon in hand", Tone::Heading)], pad::RIGHT_TRIGGER | lit, lines, "A short squeeze of the right grip puts it away.")
}


#[cfg(test)]
mod tests {
    use super::super::{ABOUT_ROWS, COLUMNS, mnk, start};
    use super::*;

    fn every_way(mut check: impl FnMut()) {
        for way in 0..6 * 3 * 2 * 2 * 2 * 2 * 4 * 2 {
            vr::set_vehicle_hands(way / 2 % 2);
            vr::set_stick_drives(way / 8 % 2);
            vr::set_dpad_mod_mode(way % 6);
            vr::set_phone_controls(way / 6 % 3);
            vr::set_holsters(way / 18 % 2 * (1 + way / 72 % 2));
            vr::set_manual_reload(way / 36 % 2 * (1 + way / 2 % 3));
            vr::set_two_hand_grab(way / 72 % 2);
            vr::set_button_layout(way / 144 % 2);
            vr::set_hand_steering(way / 288 % 4 * 50);
            vr::set_phone_hand(way / 1152);
            vr::set_hand_grab(way / 4 % 2);
            vr::set_rifle_scope(way / 2 % 4);
            vr::set_bolt_by_hand(way / 2 % 3);
            check();
        }
    }

    #[test]
    fn what_the_buttons_do_fits_whatever_is_set() {
        if !start::tests::in_headset() {
            return;
        }
        every_way(|| {
            for key in all_keys() {
                assert!(key.on.len() < usize::from(DOES_AT - 2), "{}", key.on);
                assert!(wrap(key.about, overlay::menu_text_columns(COLUMNS - 2)).len() <= ABOUT_ROWS, "{}", key.about);
            }
            let courses = [Course::All, Course::Weapons, Course::Flying];
            for step in courses.into_iter().flat_map(steps).chain(courses.into_iter().filter_map(tour).flatten()) {
                assert!((step.lit != 0 || step.with == Some(Tool::Blade)) && wrap(step.does, 52).len() <= 2, "{}", step.does);
                assert!(step.first.is_none_or(|first| first.1.len() <= 52));
            }
        });
        vr::set_button_layout(1);
        vr::set_manual_reload(1);
        let mut practice = Practice::new(Course::All);
        start::tests::draw_panel(&practice.panel(None), "practice");
        practice.at = 5;
        start::tests::draw_panel(&practice.panel(practice.blocked(&Now::default())), "practice-first");
        practice.done = Some(Instant::now());
        start::tests::draw_panel(&practice.panel(None), "practice-done");
        for (on, name) in [("at your body", "practice-places"), ("at your left pocket", "practice-belt")] {
            vr::set_holsters(2);
            let mut practice = Practice::new(Course::All);
            practice.at = practice.steps.iter().position(|s| s.on.ends_with(on)).unwrap();
            start::tests::draw_panel(&practice.panel(None), name);
        }

        let mut practice = Practice { steps: tour(Course::Weapons).unwrap(), ..Practice::new(Course::Weapons) };
        for at in 0..practice.steps.len() {
            practice.at = at;
            if practice.steps[at].shows.is_some() {
                start::tests::draw_panel(&practice.panel(None), &format!("practice-gun-{at:02}"));
            }
        }

        start::tests::draw_panel(&armed_at_the_wheel(), "armed");
        let mut practice = Practice::new(Course::Flying);
        practice.at = practice.steps.iter().position(|s| s.on.starts_with("Grips above")).unwrap();
        start::tests::draw_panel(&practice.panel(None), "practice-lines");
    }

    #[test]
    fn the_flying_course_ends_on_the_ground() {
        if !start::tests::in_headset() {
            return;
        }
        for (flying, chute) in [(1, 1), (0, 0)] {
            vr::set_button_layout(1);
            vr::set_hand_flying(flying);
            vr::set_hand_chute(chute);
            let mut practice = Practice::new(Course::Flying);
            let t0 = Instant::now();
            let clock = std::cell::Cell::new(0);
            let mut n = Now { play: true, air: true, ..Now::default() };
            let held = |practice: &mut Practice, n: &Now| {
                let at = practice.at;
                for _ in 0..80 {
                    clock.set(clock.get() + 100);
                    if !practice.poll(n, t0 + Duration::from_millis(clock.get())) {
                        return false;
                    }
                    if practice.at != at {
                        return true;
                    }
                }
                panic!("stays at {}: {}", at, practice.steps[at].on);
            };
            (n.pad.left_grip, n.pad.right_grip, n.pad.x) = (true, true, true);
            (n.pad.right_x, n.pad.right_trigger, n.pad.left_y) = (1.0, 1.0, 1.0);
            while practice.steps[practice.at].on != "Hold Y" {
                assert!(held(&mut practice, &n));
            }
            clock.set(clock.get() + 100);
            assert!(practice.poll(&n, t0 + Duration::from_millis(clock.get())), "read in the seat");
            (n.air, n.falls) = (false, Air::Falls);
            assert!(held(&mut practice, &n) && practice.blocked(&n).is_none());
            (n.falls, n.lines) = (Air::Hangs, Lines { turns: [0.0, 0.8], brakes: 0.5, opens: false });
            while practice.steps[practice.at].on != "Come down" {
                assert!(held(&mut practice, &n));
            }
            (n.falls, n.foot) = (Air::No, true);
            assert!(!held(&mut practice, &n), "that was the last");
        }
        vr::set_hand_flying(1);
        vr::set_hand_chute(1);
    }

    #[test]
    fn the_practice_goes_on_when_a_step_is_done_or_left_out() {
        if !start::tests::in_headset() {
            return;
        }
        let t0 = Instant::now();
        let ms = |ms: u64| t0 + Duration::from_millis(ms);
        let mut practice = Practice::new(Course::All);
        let mut n = Now { play: true, foot: true, ..Now::default() };
        assert!(practice.poll(&n, ms(0)) && practice.done.is_none());
        // Walking for a moment, not a touch of the stick.
        n.pad.left_y = 1.0;
        assert!(practice.poll(&n, ms(100)) && practice.poll(&n, ms(900)) && practice.done.is_none());
        assert!(practice.poll(&n, ms(1100)) && practice.done.is_some() && practice.at == 0);
        assert!(practice.poll(&n, ms(2300)) && practice.done.is_none() && practice.at == 1);
        // Seated it says what comes first, and does not count.
        n.foot = false;
        n.pad.right_x = 1.0;
        assert!(practice.blocked(&n).is_some());
        // Both grips and A leave one out for each press.
        (n.pad.left_grip, n.pad.right_grip, n.pad.a) = (true, true, true);
        assert!(practice.poll(&n, ms(2400)) && practice.poll(&n, ms(2500)) && practice.at == 2);
        for at in 3..practice.steps.len() {
            n.pad.a = false;
            assert!(practice.poll(&n, ms(2600)));
            n.pad.a = true;
            assert!(practice.poll(&n, ms(2700)) && practice.at == at);
        }
        n.pad.a = false;
        assert!(practice.poll(&n, ms(2800)));
        n.pad.a = true;
        assert!(!practice.poll(&n, ms(2900)));
    }

    #[test]
    fn a_step_that_was_gone_back_to_waits_to_be_done_again() {
        if !start::tests::in_headset() {
            return;
        }
        let t0 = Instant::now();
        let clock = std::cell::Cell::new(0);
        let poll = |practice: &mut Practice, n: &Now, ms: u64| {
            (0..ms / 100).all(|_| {
                clock.set(clock.get() + 100);
                practice.poll(n, t0 + Duration::from_millis(clock.get()))
            })
        };
        let mut practice = Practice::new(Course::All);
        let mut n = Now { play: true, foot: true, ..Now::default() };
        n.pad.left_y = 1.0;
        assert!(poll(&mut practice, &n, 3000) && practice.at == 1);
        let back = |practice: &mut Practice, n: &mut Now| {
            (n.pad.left_grip, n.pad.right_grip, n.pad.b) = (true, true, true);
            assert!(poll(practice, n, 300));
            (n.pad.left_grip, n.pad.right_grip, n.pad.b) = (false, false, false);
        };
        back(&mut practice, &mut n);
        // Still walking: that is no answer to it.
        assert!(poll(&mut practice, &n, 4000) && practice.at == 0 && practice.done.is_none());
        n.pad.left_y = 0.0;
        assert!(poll(&mut practice, &n, 200));
        n.pad.left_y = 1.0;
        assert!(poll(&mut practice, &n, 3000) && practice.at == 1);
        // There is nothing before the first one, and in the air B is the aircraft's.
        back(&mut practice, &mut n);
        back(&mut practice, &mut n);
        assert_eq!(practice.at, 0);
        practice.at = 1;
        n.air = true;
        back(&mut practice, &mut n);
        assert_eq!(practice.at, 1);
    }

    /// The lessons with guns: each waits for its gun, and counts from when it began.
    #[test]
    fn a_lesson_waits_for_its_gun_and_counts_anew() {
        if !start::tests::in_headset() {
            return;
        }
        (vr::set_button_layout(1), vr::set_manual_reload(1), vr::set_holsters(2), vr::set_rifle_scope(3));
        (vr::set_bolt_by_hand(2), vr::set_shotgun_pump(1), vr::set_phone_hand(0));
        let all = tour(Course::All).unwrap();
        assert!(all.iter().all(|s| s.at.is_some()) && all.iter().all(|s| s.with.is_none() || matches!(s.at, Some(Scene::Guns | Scene::Water))));
        assert!(!all.iter().any(|s| s.does.starts_with("Talks")));
        let places = |all: &[Step]| {
            let mut all: Vec<_> = all.iter().filter_map(|s| s.at).collect();
            all.dedup();
            all
        };
        assert_eq!(places(&all), [Scene::Beach, Scene::Guns, Scene::Water, Scene::Store, Scene::Street, Scene::Beach]);
        let flying = tour(Course::Flying).unwrap();
        assert_eq!(places(&flying), [Scene::Airfield, Scene::High, Scene::Runway]);
        assert!(flying.iter().all(|s| s.at.is_some()) && flying.iter().find(|s| s.at == Some(Scene::High)).is_some_and(|s| s.on == JUMP));
        // Without the places themselves: the rest is the same.
        let mut practice = Practice { steps: tour(Course::Weapons).unwrap(), ..Practice::new(Course::Weapons) };
        start::tests::draw_panel(&practice.panel(None), "practice-guns");
        // An arm reaches for the place a step is about.
        for (name, says) in [("hip", "Your pistol goes"), ("across", "Reach across"), ("shoulder", "Long guns"), ("pocket", "Hold it: a new magazine")] {
            let at = practice.steps.iter().position(|s| s.does.starts_with(says)).unwrap();
            start::tests::draw_panel(&Practice { at, steps: tour(Course::Weapons).unwrap(), ..Practice::new(Course::Weapons) }.panel(None), &format!("practice-{name}"));
        }
        let t0 = Instant::now();
        let clock = std::cell::Cell::new(0);
        let mut n = Now { play: true, foot: true, armed: true, did: [7; 8], shots: 40, ..Now::default() };
        let mut kinds = Vec::new();
        let mut last = false;
        while !last {
            let at = practice.at;
            // Whether that was the last of them.
            let go = |practice: &mut Practice, n: &Now| {
                (0..50).any(|_| {
                    clock.set(clock.get() + 100);
                    practice.at == at && !practice.poll(n, t0 + Duration::from_millis(clock.get()))
                })
            };
            let (with, does) = (practice.steps[at].with, practice.steps[at].does);
            // Nothing done: it stays. (Put away and taken out are two of them.)
            let away = ["Your pistol goes", "Long guns", "Reach across"].iter().any(|t| does.starts_with(t));
            if with.is_some() || away {
                let ended = go(&mut practice, &n);
                assert!(practice.at == at && !ended, "{does}");
            }
            if let Some(kind) = with.filter(|k| !kinds.contains(k)) {
                assert!(takes(practice.steps[at].on) || !outing::GUNS.iter().any(|g| g.0 == kind), "{kind:?}");
                kinds.push(kind);
            }
            n.kind = if away { None } else { kinds.last().copied() };
            n.shots += 3;
            (n.did, n.scope, n.glasses, n.pad.left_grip) = (n.did.map(|d| d + 1), true, true, true);
            (n.wheel, n.pad.right_x) = (true, 1.0);
            n.armed = !away;
            last = go(&mut practice, &n);
            (n.scope, n.glasses, n.pad.left_grip, n.armed) = (false, false, false, true);
            (n.wheel, n.pad.right_x) = (false, 0.0);
            assert!(last || practice.at == at + 1, "{does}");
        }
        assert!(kinds.iter().take(7).copied().eq(outing::GUNS.map(|g| g.0)), "{kinds:?}");
        assert_eq!(kinds[7..], [Tool::Thrown, Tool::Glasses]);
    }

    /// Any of the guns can be the first.
    #[test]
    fn a_lesson_begins_with_the_gun_that_was_taken() {
        if !start::tests::in_headset() {
            return;
        }
        (vr::set_button_layout(1), vr::set_manual_reload(1));
        for course in [Course::Weapons, Course::All] {
            let mut practice = Practice::new(course);
            practice.steps = tour(course).unwrap();
            let all = practice.steps.len();
            practice.at = practice.steps.iter().position(|s| takes(s.on)).unwrap();
            let at = practice.at;
            let says = |p: &Practice| p.steps.iter().filter(|s| takes(s.on)).map(|s| s.does).collect::<Vec<_>>();
            let before = says(&practice);
            let places = |p: &Practice| p.steps.iter().map(|s| s.at).collect::<Vec<_>>();
            let where_to = places(&practice);
            let guns = |p: &Practice| p.steps.iter().filter(|s| takes(s.on)).map(|s| s.with.unwrap()).collect::<Vec<_>>();
            let own = |p: &Practice, kind| p.steps.iter().filter(|s| s.with == Some(kind)).map(|s| s.does).collect::<Vec<_>>();
            let launcher = own(&practice, Tool::Launcher);
            practice.begins_with(Tool::Launcher);
            assert_eq!(guns(&practice), [Tool::Launcher, Tool::Pistol, Tool::Revolver, Tool::Shotgun, Tool::Rifle, Tool::Sniper, Tool::Blade]);
            assert!(says(&practice) == before && practice.steps[at].with == Some(Tool::Launcher) && practice.steps.len() == all);
            // Its own steps follow it, and the last one is still called that.
            assert_eq!(own(&practice, Tool::Launcher)[1..], launcher[1..]);
            assert!(practice.steps[at + 1].with == Some(Tool::Launcher) && takes(practice.steps[at + launcher.len()].on));
            practice.begins_with(Tool::Shotgun);
            assert_eq!(guns(&practice)[..2], [Tool::Shotgun, Tool::Launcher]);
            // The places stay one after the other.
            assert_eq!(places(&practice), where_to);
            practice.at += 1;
            practice.begins_with(Tool::Rifle);
            assert_eq!(guns(&practice)[0], Tool::Shotgun);
        }
    }

    /// What both layouts have to tell, whatever else is set.
    #[test]
    fn both_button_layouts_are_told_in_full() {
        if !start::tests::in_headset() {
            return;
        }
        every_way(|| {
            let (by_hand, by_steering) = (vr::one_job_per_hand(), vr::hand_steering() != 0);
            let keys = all_keys();
            let on = |does: &str| keys.iter().filter(|k| k.does == does).map(|k| k.on).collect::<Vec<_>>();
            assert_eq!(on("Weapon wheel"), if by_hand { vec!["Hold right grip + right stick"] } else { vec!["Hold left grip + right stick"] });
            assert_eq!([on("Weapon wheel, driving").len(), on("Shoot, driving").len(), on("Phone, driving").len()], [usize::from(by_hand); 3]);
            assert_eq!(on("Steer by hand").len(), usize::from(by_hand && by_steering));
            assert_eq!(on("Crouch"), [if by_hand { "Right stick click" } else if phone_on_b() { "Hold B" } else { "B" }]);
            assert_eq!(on("Hold with both hands"), [if vr::two_hand_grab() == 0 { "Left trigger at the weapon" } else { "Left hand at the weapon" }]);
            assert_eq!((on("Walk").len(), on("Talk to people").len(), on("Take cover").len(), on("Recenter the view").len()), (1, 1, 1, 1));
            let reload = on(if vr::manual_reload() != 0 { "Reload by hand" } else { "Reload" });
            assert_eq!(reload, [match vr::manual_reload() {
                0 => "X",
                _ if !by_hand => "Right stick click",
                _ => "Left grip at your left pocket",
            }]);
            // No button of one layout in what is told about the other.
            let steps = steps(Course::All);
            for on in keys.iter().map(|k| k.on).chain(steps.iter().map(|s| s.on)) {
                assert!(!on.contains(if by_hand { "Hold left grip + right stick" } else { "Left grip + left stick" }), "{on}");
            }
            let has = |does: &str| steps.iter().filter(|s| s.does.starts_with(does)).count();
            assert_eq!([has("Crouches"), has("Talks"), has("Hits"), has("Recenters")], [1; 4]);
            assert_eq!(has("Opens the map") + has("Opens the game's menu"), 1);
            assert_eq!([has("Drops the magazine"), has("Takes a new magazine"), has("Only when the gun was empty")], [usize::from(vr::manual_reload() != 0); 3]);
            let own = vr::vehicle_hands() != 0;
            assert_eq!((has("Forward or up steers right"), has("Reach for it and close a grip")), (usize::from(by_hand && by_steering && !own), usize::from(by_hand && by_steering && own)));
            assert_eq!((has("Draws your pistol") + has("That draws your weapon"), has("Puts it away")), (usize::from(by_hand && own), usize::from(by_hand && own)));
            assert_eq!(has("Forward drives"), usize::from(by_hand && vr::stick_drives() != 0));
            assert_eq!((has("The phone comes out"), has("Tap it to take out the phone")), (usize::from(by_hand && !phone_on_b()), usize::from(phone_on_b())));
        });
    }

    #[test]
    fn a_magazine_is_taken_when_the_trigger_is_held_and_let_go() {
        if !start::tests::in_headset() {
            return;
        }
        vr::set_manual_reload(1);
        let mut practice = Practice::new(Course::All);
        practice.at = practice.steps.iter().position(|s| s.on.ends_with("at your left pocket")).unwrap();
        let t0 = Instant::now();
        let mut n = Now { play: true, foot: true, armed: true, ..Now::default() };
        assert!(practice.poll(&n, t0) && practice.done.is_none() && practice.blocked(&n).is_some());
        n.pad.left_trigger = 1.0;
        assert!(practice.poll(&n, t0) && practice.done.is_none() && practice.blocked(&n).is_none());
        n.pad.left_trigger = 0.0;
        assert!(practice.poll(&n, t0) && practice.done.is_some());
    }

    #[test]
    fn other_buttons_start_the_practice_again() {
        if !start::tests::in_headset() {
            return;
        }
        let mut s = start::tests::opened(super::super::START_PAGE);
        s.menu.open = false;
        let mut n = Now { play: true, foot: true, ..Now::default() };
        n.pad.active = true;
        vr::set_button_layout(1);
        s.menu.lesson.practice = Some(Practice::new(Course::All));
        s.menu.lesson.practice.as_mut().unwrap().at = 9;
        follow(&mut s, &n, Instant::now());
        assert_eq!(s.menu.lesson.practice.as_ref().unwrap().at, 9);
        vr::set_button_layout(0);
        follow(&mut s, &n, Instant::now());
        let practice = s.menu.lesson.practice.as_ref().unwrap();
        assert_eq!((practice.at, practice.steps.len()), (0, steps(Course::All).len()));
    }

    /// Each key of the keyboard has the controllers' button beside it.
    #[test]
    fn the_keys_of_the_keyboard_show_the_controllers_buttons() {
        if !start::tests::in_headset() {
            return;
        }
        every_way(|| {
            for control in mnk::CONTROLS {
                let on = button(control.key);
                assert!(on.is_some() || matches!(control.key, "SwitchShoulder" | "View") || (control.key.starts_with("Dpad") && no_dpad()), "{}", control.key);
                assert!(on.is_none_or(|on| on.len() <= 36), "{}", control.key);
            }
        });
        vr::set_button_layout(1);
        vr::set_phone_hand(0);
        assert_eq!(["LB", "RB", "LS", "DpadUp"].map(|key| button(key).unwrap()), ["Right grip", "Hold right stick click", "Right stick click", "Left grip + left stick up"]);
        vr::set_button_layout(0);
        vr::set_phone_controls(0);
        assert_eq!(["LB", "RB", "LS"].map(|key| button(key).unwrap()), ["Left grip", "Right grip", "B"]);
        assert_eq!(button("View"), None);
    }

    #[test]
    fn the_menu_opens_by_itself_for_a_new_player_once() {
        if !start::tests::in_headset() {
            return;
        }
        let t0 = Instant::now();
        let mut s = start::tests::opened(super::super::START_PAGE);
        s.menu.open = false;
        let mut n = Now { play: true, foot: true, ..Now::default() };
        n.pad.active = true;
        vr::set_controls_learned(0);
        follow(&mut s, &n, t0);
        assert!(!s.menu.open);
        // In play for a moment the menu opens by itself and says how to close it.
        follow(&mut s, &n, t0 + SETTLE);
        assert!(s.menu.open && s.menu.lesson.welcome().is_some());
        start::tests::draw_panel(&start::panel(&s), "first");
        n.menu = true;
        follow(&mut s, &n, t0 + SETTLE + EVERY);
        assert_eq!(vr::controls_learned(), 1);
        // Another way of closing it is told once how it comes back, and holds nobody.
        super::super::close(&mut s);
        assert!(s.menu.open && s.menu.note.is_some());
        super::super::close(&mut s);
        assert!(!s.menu.open && s.menu.lesson.welcome().is_none());
        n.menu = false;
        follow(&mut s, &n, t0 + 2 * SETTLE);
        assert!(!s.menu.open);
        // Its own buttons close it at once.
        vr::set_controls_learned(0);
        s.menu.lesson = Lesson::default();
        follow(&mut s, &n, t0);
        follow(&mut s, &n, t0 + SETTLE);
        assert!(s.menu.open && s.menu.lesson.first);
        super::super::close_with(&mut s, 0);
        assert!(!s.menu.open);
    }
}
