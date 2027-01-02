# LARP-VR Gold

A fork of **[LARP-VR](https://github.com/egaliTechnology/larp-vr)** in which your hands do the work: reload, steer, fly, paddle, fish, open doors. With a menu you can read in the headset and a practice that shows you every control. Everything else is the work of the original project and the people in the [credits](#credits), and you need the original to use this one.

![The menu's Start and Learn pages](https://raw.githubusercontent.com/ARVRgold/larp-vr/pr-images/fork-menu.jpg)

> **Tried with one setup so far:** Quest 3 over Virtual Desktop, GeForce RTX 5070 Ti, Windows 11. It is made for *Native Stereo*. Other headsets and cards, AMD above all, have not been tried. Please say [how it runs on yours](https://github.com/ARVRgold/larp-vr/issues).

## Get it

**[Download the newest version](https://github.com/ARVRgold/larp-vr/releases/latest)**, or [watch it first](https://www.youtube.com/watch?v=4FlBtMGTG_I) (10 minutes, recorded in the headset). This is how it goes in:

1. Install [LARP-VR](https://github.com/egaliTechnology/larp-vr/releases) v0.9.55 or newer with your own copy of the game, and start it once.
2. Close the game and the launcher. Extract the Gold ZIP into the LARP-VR folder.
3. In the new folder `larp-vr-gold`, double-click **Install Gold.cmd**. Then start the launcher as always.
4. In the game, both grips + X open the menu. **Learn the controls** takes you through them.

It replaces one file, `larp.exe`, and the first time it sets the picture mode and the hands the way this version is made for. Your own settings and the official file are kept. **Back to the official version.cmd** puts them back. Saved games are not touched, and the shader cache stays valid both ways.

## What is different

**Menu and controls**
- **Start page:** the eight things you need most are large buttons at the top, all other settings follow below. Nothing is removed. Point at any setting to read what it does. An X closes the menu.
- **Learn page:** what every button does, and a practice that shows one thing at a time and goes on when you have done it. Pictures of the guns show where your hand goes. It takes you to a lonely beach where six guns and a knife lie in the sand, to the water with a fishing rod, to a store, to a street, and for flying to an airfield and a runway. Your game is saved before and loaded again at the end, so nothing you do there counts.
- **Laser pointer** on the menu, and both grips together stay out of the game while you open it. The laser also works on the game's own menu: point and pull the trigger. The **VR Menu** button under it closes that menu and opens this one.
- **Quest button names** in the game's hints: LG and RG for the grips (*Buttons in the Game's Hints*).
- **One job per hand:** the right hand has the weapons, the left hand the phone, the D-pad and the magazines. A short squeeze of the right grip puts a weapon away, holding it opens the weapon wheel. The right stick click crouches, held it takes cover. *Classic* keeps the earlier buttons, with their own choices for the phone and the D-pad.
- *Phone:* in the left hand, on the left grip and stick, whose click selects as A does, B goes back, and holding the right grip still opens the weapon wheel. The trigger of a gun in the right hand puts the phone away and shoots. Or in the right hand, opened with B.
- *Map:* the left grip and stick choose what it shows, such as weapons, clothes or food.
- **In a car, on a motorcycle or in a boat** your hands are free. Close a grip at the wheel or the handlebar and that hand holds it, turns with it and steers. Push a free hand onto the middle of the wheel to honk. Closed anywhere else, the left one is the phone and the right one the weapon. The left stick drives and steers too, so the right trigger can shoot. On a motorcycle, leaning to the side steers as well (*Lean to Steer*). The view turns to the front when you get in.
- **In a plane or a helicopter** the grips are the controls, wherever your hands are. Right grip: the stick, by tilting your hand. Left grip: the collective of a helicopter, up and down, or the throttle of a plane, forward and back, which stays where you leave it. In a plane where you sit on the left the throttle is between the seats, so the hands change over (*Flying, Hands*). The right stick turns the nose to the side, as do X and B. With both hands on the controls the right trigger shoots and the left one aims. Without a grip the usual buttons fly (*Flying By Hand*).
- **This menu hangs in the world:** the game stays around you while you change a setting, so you see at once what it does. It stays where you opened it and comes after you when you look away (*This Menu*). The first time it opens by itself and tells you how to close it.
- **Weapon wheel:** point at a weapon with a laser from your hand, or use the stick.
- *Holsters:* each weapon has its own place: pistols at the right hip, long guns behind the right shoulder and a second one behind the left, knives and grenades at the left hip and a second one on the chest. Close the right grip there to draw one, on foot and in a vehicle. A grip closed elsewhere draws nothing (*Draw a Weapon: Anywhere* changes that). *Last Weapon* has the right hip and shoulder only.

**Hands and body**
- **Reload by hand:** take a magazine from your left pocket and bring it to the gun, it goes in by itself. B drops one that is not empty. *Manual Reload* chooses how much helps your hand.
- **Loose things** can be picked up, carried and thrown with either hand. So can the goods on shop shelves; what stands on them comes down with them. A small hand marks what is near, and turns pink when you can take it. Whatever the game lets you pick up with Y can be taken by closing the grip next to it, and a gun on the ground the same way. A vending machine is pressed with your fingers.
- **Doors** follow the hand that holds them, and open for one that pushes.
- **Radios:** close the grip on one and its stations stay open. Point at one and pull the trigger, and once more to turn it on. B closes them.
- **People:** with empty hands, close a grip on someone to grab them, and swing the other hand to hit them while you hold them. Someone knocked out is searched with a short squeeze. Keep the grip closed and that arm, leg or shirt stays in your hand: the limp body hangs from it, drags along behind you, and flies when you swing it and let go. *People by Hand* can also carry them on the shoulder instead, the way the game does.
- **A gun pointed at someone threatens them**, without the left trigger (*Pointing Threatens*).
- **Real punches:** hold a trigger and swing. A fist hurts whoever it meets, where it meets them, as much as it is fast, and enough of them knock someone out. An open hand pushes people away. Hold both fists before your face to block. Run into someone and they stagger (*People Stagger*). *Real Punches* turns this off and brings back the game's own punch.
- **Ladders** are climbed hand over hand, and food is eaten at your mouth.
- **Swim with your arms:** pull your hands back towards you and you swim where you look (*Swim With Your Arms*). The left stick still does it, too.
- **Your fingers** do what yours do on the controllers: point, thumb up, open hand, fist. With a gun the index finger lies along it until you touch the trigger.
- **Pistols** are drawn a little larger (*Pistol Size*), and a flick of the wrist spins them on your finger until you squeeze the grip (*Spin Pistols*).
- **Guns lie in the hand** the way the game's own animation holds them. *Gun Grip* brings back the earlier hold.
- **Knives** point forward out of the fist and cut whatever the blade passes, without the trigger (*Knife Grip*, *Real Blades*).
- **Grenades, bottles and knives** fly where your hand points when you pull the trigger and let go. Swing your arm as you let go and they fly that way, faster (*Real Throws*). Without a swing they fly to the crosshair.
- **Fishing by hand:** the rod is in your left hand. Hold the left trigger, swing it forward and let go to cast, farther with a faster swing; turn its crank with your right hand to reel in, and jerk the rod up when a fish bites: one short shake is only a nibble, a bite shakes on and bends the rod. While the fish fights, lean the rod to the other side; reel while it rests. Once it is at your feet the game shows you your catch, and B throws it back (*Real Fishing*).
- **Bolt and pump by hand** feel like yours alone: the controller no longer buzzes a second time for the bolt the game would have worked.
- **Kayak by hand:** close both grips on the paddle, dip a blade and pull it back. Each stroke drives the boat and turns it away from that side; pushed forward it brakes (*Paddle By Hand*). In an inflatable your open hands are the blades: pull them back beside it, or only one to turn.
- **Boats:** the lever beside the wheel works by hand, forward and astern. Y at the wheel stands you up in the boat.
- **Parachute by hand:** close a grip and pull down to open it. Then each closed hand has the handle of a steering line in it: pull the left one to turn left, the right one to turn right, both to brake. The view turns with the parachute (*Parachute By Hand: On, View Stays* keeps it).
- **Binoculars and other tools** also sit as the game holds them. The flashlight shines out of your fist at the thumb, and its light goes where your hand points.
- **The wrist watch stays on the wrist**, with its dial and strap.
- Hands meet the controllers for tall and short characters, the shirt stays in place when a hand comes near, elbows stay on their own side, clothes follow the body, and the player shows again after a scope or binoculars.

- **The crosshair** is drawn at the distance of what the gun points at (*Crosshair*).

**Cars and cutscenes**
- **Mirrors follow your head** and show both eyes the road behind you (*Car Mirrors*). The game aims the one in the middle once, when you get in. They hold together in the pictures made between two real ones.
- **Cutscenes** all round you and as large as life (*True Size*), or on a *Flat Screen*. The game's blur at the edges of its films is left out.

**Picture and delay**, all off at first, Native Stereo only
- *Parallel Drawing* uses more CPU cores for both eyes.
- *Low Input Delay* reads head, hands and sticks later.
- *Head Latency Compensation* draws for where your head will be.
- *Late Head Warp* moves the finished picture to your newest head position, using its depth.
- *Late Hands* does the same for your hands, what they hold and the crosshair: at every refresh of the headset they are where your controllers are now. Without it a hand trails behind by several pictures, and looks doubled while it moves. On at first, works with *Late Head Warp*.
- *FOV: Whole View* draws as much as your headset shows, by the angles it reports, so the edges are no guess. On at first.
- *View Tilt* leaves out sky you cannot see in the headset.
- *Pictures In Between* belongs to *Native Output: Hybrid* and is on at first. The pictures between two drawn ones follow the motion the game itself knows of every pixel, instead of a search for what looks alike: nothing smears beside a roof or a pillar while you drive, and the card has more time to draw. *Ahead, Less Delay* shows each drawn picture at once and carries on from there.
- *Moving Edges* keeps the outlines of moving things clean in those pictures. What comes out from behind something near is taken from your other eye, where that one sees it already, instead of guessed.

**The picture in both eyes**, Native Stereo only
- **Water has depth:** waves, foam and the ground under water used to be the same flat picture in both eyes (*Water and Marks*).
- **Leaves lie on the forest floor** and not above it (the same setting).
- **Marks lie on the ground:** blood, dirt and bullet holes no longer float a little above it (the same setting).
- **Shadows lie on shop windows** instead of hanging in the air halfway to them (the same setting).
- **Spray, sparks, smoke and wind** move once for both eyes, not once for each: the same drops in both, at the game's speed.
- *Monitor Picture* shows the right eye on the desktop, smoothly or twice a second. Smooth costs next to nothing now.
- **NVIDIA Reflex is paused in the headset.** It times the game for the monitor, and held it back by a third while this menu was open or the monitor picture was smooth.

**Start**
- The stereo shader is compiled once, not at every start, and the headset shows how far the shaders are.

The small fixes among these are also offered to the original project as pull requests.

## Build it

You need Rust, the Visual Studio Build Tools and the Windows SDK, and your own copy of the game.

```powershell
cargo build --release -p larp
cargo build --release --manifest-path vr-launcher\Cargo.toml
```

Put `larp.exe` over the one of an installed LARP-VR, and keep a copy of the file you replace. [`vr-package/gold`](vr-package/gold) holds the script that does it with a backup, and the settings it recommends. The launcher built from here is not part of the download; it looks for updates in this fork only.

## How it is made

ARVRgold decides what changes and plays it in the headset. The code of the changes above is written by an AI, Claude in Claude Code. Licence: GPL-3.0-or-later, as the original.

---

*The original README follows.*

# Six VR 0.9.8 — Standalone PCVR Mod

A standalone PCVR (**OpenXR 1.0 + DirectX 12**) stereoscopic VR mod built on **[larp-vr (`egaliTechnology/larp-vr`)](https://github.com/egaliTechnology/larp-vr) v0.9.5**, which runs on **[VODKA (`skuza-oss/vodka` v0.7.3)](https://github.com/skuza-oss/vodka/releases/tag/v0.7.3)** / **[LC (`larp`)](https://github.com/LC/larp)** and was inspired by **[VIVR (`thenayr/vivr`)](https://github.com/thenayr/vivr)**.

**AER + PureDark AFW + DLSS FG** is the default for new profiles. Existing profiles keep their selection. Change it in **F10 → VR → Stereo Projection**. This release builds on [Rivas1985’s v0.9.6 changes](https://github.com/Rivas1985/larp-vr/releases/tag/v0.9.6). See [VR setup and troubleshooting](VR-README.md).

> **No original game files are included.** Supply your own game files (`Game` folder). The core components — `larp.exe`, DirectX 12 Agility SDK, all 4 NVIDIA-signed DLSS DLLs (SR, RR, FG, DLSS 5 NR), AMD FSR 3.1.6, and replacement shaders — are bundled in the standalone release zip.

---



## Experimental VR controls

These controls come from [Rivas1985's LarpCity VR 0.9.340 beta](https://github.com/Rivas1985/larp-vr/tree/larpcity-vr-0.9.340). Both renderers include the same controls. Enable 6DoF motion controls before trying them.

### Weapons in your hands
- **Two-hand grip.** Hold the left trigger near the fore-end: the left hand takes the weapon where it is, also well behind the usual place on a long gun, and steers the barrel. *Left Hand Aiming* says how much of the aim is the left hand's, down to none. Virtual Stock steadies the aim.
- **Manual reload.** Click the right stick to drop the magazine or open the weapon. Take a new load at your belt with the left trigger, push it in, and draw the slide if the chamber is empty.
  - **Revolvers:** all rounds together, or one by one (*Revolver Reload*).
  - **Pump shotguns:** shells one by one, and you work the pump after each shot (*Shotgun Pump*).
  - **Break-open shotguns:** lift the barrels with your left hand to close them.
  - **Bolt-action rifles:** pull the bolt back to drop the empty magazine, and once more behind the new one. If you like, after each shot too (*Rifle Bolt*). Semi-automatic rifles have a slide like the others.
- **Rifle scopes** point where the rifle does, not where your head looks. Raise the scope to your eye, or close the left grip on the front of the rifle (*Rifle Scope*). It enlarges as much as in the game for that rifle; hold the left grip and push the left stick up for the closer view, as the little picture beside the scope says, or choose other steps (*Scope Zoom*). Its cross stays upright, or turns with the rifle (*Scope Crosshair*). Needs One Job Per Hand and Native Stereo.
- **Shots leave the barrel**, so you can aim with the iron sights. The red crosshair sits on what you aim at, for both eyes; under *Crosshair* you can make it larger, smaller or turn it off.
- **Damping** holds back the trembling of your hands in every gun, and follows at once when you turn it quickly (*Weapon Damping*; *Scope Damping* while you look through a scope).
- **Recoil** in your hands, steadier with both (*Weapon Recoil*: Off, Light, Medium, Strong).
- **Finger poses** for 53 weapons.
- **Weapon calibration** (F10 > VR > Weapon Calibration): position and rotation per weapon, for each hand, saved in `weapon_calibration.ini`.
- **Weapons stay still in your hand** while you walk, and no longer stick to the view.

### Your body
- **Shoulders, elbows and forearms** hang on your chest instead of following the game's animation.
- **The torso leans and squats** under the headset, with the feet on the ground (*Body Model*).
- **Crouching for real** works with empty hands too.

### Hands
- **Knives and clubs:** hold the right trigger and swing. The game has no command to throw knives.
- **Both triggers with empty hands** make fists and no longer draw a weapon.

In **F10 > VR**, *Manual Reload*, *Shotgun Pump*, *Shots From Barrel* and *Weapon Recoil* start off. *Body Model* starts on *Old Arms*. Weapon Sync, the Crosshair and Weapon Fingers start on.

### Known limits
- **Only a few weapons are calibrated so far** (9, among them the Duke 556, Kozlov KZ-59, Girardi ES9, Scorpio Akulus, Fortune & Son Gorse 425 and Shrewsbury Drifter). The others may sit a little off, with a finger through the weapon. **You can adjust any weapon yourself in the mod's menu:** hold it, open **F10 > VR > Weapon Calibration**, move it until it fits your hand and choose Save.
- The aim dot is exact at about 15 m and drifts a little at other distances.
- The **nonlinear** renderer has the same changes but has been tested less.
- Magazine and shell positions of some weapons were not checked in the headset.

### Also
- **RTX 50 (Blackwell):** automatic prebuilt ray-tracing compaction is off by default, as in VODKA v0.9.0 (#4149, #4322). `LARP_RT_COMPACT_PREBUILT=1` turns it back on.
- **Distant building windows no longer stay white or flash at night** (#3340; #4360 by `BUZZARDGTA`, design by `Obuk0`). `LARP_WINDOW_FENCE=0` turns the fix off.

## LarpCity VR 0.9.271 (beta, on larp-vr v0.9.27)

- **Kestrel Hybrid: car mirrors and cockpit no longer jump sideways.** With **Disable AFW in Vehicle** On (the default), anything in the car closer than 1.35 m (dashboard, pillars, rear-view and side mirrors) now comes from that eye's own last real view, turned with the head, the same bypass PureDark AFW uses. Projecting the other eye moved a mirror's reflection by the mirror's own disparity, so it alternated left and right every frame.
- **Kestrel Hybrid: distant trees, palms, wires and poles stay intact.** Their depth comes from a buffer coarser than the upscaled image, so pixels of one wire or leaf edge were shifted between the eyes by different whole pixels, which broke wires into dashes and left a flickering fringe around foliage. Where everything around a pixel shifts by under 2.5 px between the eyes, the other eye is now sampled with one smooth shift.
- **Kestrel Hybrid: edges of close-together structures (porch slats, railings, branches) no longer split off.** Where a silhouette crosses a pixel, it now takes the depth of the side whose color it shows, so edge pixels move with their own surface instead of the one behind.
- **F10 > VR Advanced > Kestrel debug view** (diagnosis): "Color paths" tints each Kestrel reconstruction path (red/blue = fringe/hole stretched from the side, magenta/cyan = from the eye's own last frame, green = far smooth shift, yellow = close-range own-eye bypass).
- **Kestrel Hybrid: no more halo ring around poles, balusters and leaves.** The background-fringe fill now only runs on the side of an object that opens into a hole; on the other side the object covers its own edge, and refilling valid background there drew a wobbling outline.
- **Kestrel Hybrid: holes behind close objects (balusters, poles, hands) are filled from the eye's own last real frame** whenever that frame shows the background right there, instead of stretching background from the side.
- **Kestrel Hybrid: the strip behind hands, balusters and leaves comes from that eye's own last real frame** at its real depth (or the nearest background beside a moving hand), instead of background stretched from the side, which flickered as a halo.
- **Kestrel Hybrid no longer freezes the game for ~20 s when selected:** its shaders compile in the background at start and are cached on disk.
- **Cutscenes and menus get DLSS FG in AFW/Hybrid + DLSS FG on cards with 20 GB or more.** v0.9.26 skipped it there to save the VRAM of a third DLSS-G feature, which 16 GB cards need. On 20 GB+ cards it fits, and cutscenes no longer run at a half or third of the refresh with repeated frames.

## New in v0.9.8

- Updated to VODKA v0.7.3 with matching replacement shaders.
- Added experimental Kestrel Hybrid with optional DLSS FG, camera motion prediction and motion-vector-assisted edge correction.
- Added **Disable AFW up close** under **F10 → VR Advanced** for PureDark modes.
- Distributed controller roll through both arm segments, improved tracking across player models and reduced bright specks in the Cheeky periphery.

See the [upgrade instructions and VR guide](VR-README.md) before updating from v0.9.7.

## Changes in 0.9.7

- **Experimental 6DoF Motion Controls** animate both arms in first person. Enable them under **F10 → VR**. Wrist Pitch adjusts hand orientation. Controller Aim remains a separate setting.
- **Held items** follow the wrist through movement and turns. The renderer refreshes the attachment if a newer pose arrives before the draw.
- **Stereo stability** improvements filter small eye spacing fluctuations to reduce unnecessary frame generation resets.
- **VR Advanced** adds adaptive LOD, HUD follow, pacing diagnostics and experimental hybrid edge fill. See the [VR guide](VR-README.md) for setup and [Kestrel Next](https://github.com/niansi12580/kestrel-next) credits.

## Changes in 0.9.6

- **Alternate Frame Warping** with native fallback, motion correction and separate per-eye DLSS frame generation. The original AFW-only mode remains available.
- **More than 30 pairs a second:** with a limit of 60, *More Than 30 Pairs a Second* counts the pair of both eyes as one image instead of two, so a fast card is no longer held at 30.
- **F9 performance display** counts complete pairs in Synced Stereo and measures distinct post-AFW submissions when interpolation is active.

- **Fix: the player crouched when you moved the controllers.** The motion "fist punch" pressed B on every fast hand movement, and B crouches on the default layout. The punch is removed; B now comes only from the controller's own B button.
- **Controller Aim:** with a weapon out in first person, the gun points where the right controller points.
- **Fix: the first-person view slowly drifted a few degrees in yaw from the headset.** A thumb resting on a VR stick briefly counted as a stick turn, and the body's catch-up turn leaked into the view on those frames. Releasing LT also snapped the view to where the gun had turned. Stick turns now need a clear push (on at 30 %, off at 15 %), and the view stays where it was when you release LT.
- **Fix: zoomed cutscenes, an oversized pause menu, and HUD/subtitles outside the headset's view.** larp-vr v0.9.5 runs the ultrawide "any resolution" patches for the VR resolutions, which re-lay the UI and cutscene framing for the headset's aspect and render a larger frame than the headset shows. In VR the resolution goes to the game as asked again, without those patches, as it did up to LC VR 0.9.3 (and larp-vr v0.8.0). The full resolution is kept.
- **HUD centring down to 30 %, default 40 %.** F10 → VR → VR HUD Scale now goes down to 30 % (it stopped at 50 %), pulling the HUD, subtitles and F9 overlay further into the headset's sweet spot. The default is now 40 % (was 68 %).
- **FPS Lock (Refresh Divider)** (F10 → VR Adv, replaces FG Half-Refresh Lock). It locks the game's own frames to the headset's live refresh divided by 2 (default) or 3. The refresh is read from OpenXR at any rate: on a Quest 3, 72/80/90/96/100/120/144 Hz become 36/40/45/48/50/60/72 fps at 1/2, or 24/27/30/32/33/40/48 fps at 1/3. It works in every stereo mode, with or without the mod's frame generation, so it also suits ASW and external 3x frame generation such as OFXR Bridge. In True Stereo (Synced / AER) each game frame is one eye, as in LC VR 0.9.3; the F9 overlay shows the game's frames in every mode. The game's own Frame-rate cap (max 60) still applies on top.
- **Menu & Cutscene Screen** (F10 → VR, default 55°). The title's menus and cutscenes show on a floating screen of a fixed height (30–60°) instead of one sized from the game's FOV. That sizing first showed menus at the 95° gameplay FOV, too close and too big. `Follow Game FOV` keeps the old behaviour. The F10 menu grows with it when it is the larger of the two.
- **New: Aiming Eye** (F10 → VR, default `Right Eye`). In Depth 3D, first person, while you hold LT, one eye sees the game's own camera, so iron sights and red dots line up with the target, like aiming with your dominant eye. `Off` keeps both eyes symmetric. It has no effect in True Stereo (Synced / AER). *(Idea from VIVR.)*
- **New: VR Hand Markers** (F10 → VR, default `Off`; turn it on there). A small sphere is drawn at each tracked controller, plus a 15 cm pointer along the right hand's aim. While your hands move, each headset refresh is re-warped, so turn it off if it costs FPS. *(Idea from VIVR's PS VR2 Sense markers.)*

---


## Quick Start (Standalone — Only the Game Files Needed)

1. Start your PCVR runtime (**SteamVR**, **Virtual Desktop / VDXR**, **Meta/Oculus**, etc.) and connect your headset.
2. Download and extract the latest standalone release ZIP from the [Releases](https://github.com/egaliTechnology/larp-vr/releases) page to any writable folder.
   - No separate LC/VODKA or DLSS DLL downloads are required — everything (including `openxr_loader.dll`, with automatic recovery if missing) is pre-bundled.
3. Double-click **`LarpVRLauncher.exe`**.
   - On first run, browse to your **`Game`** folder (the folder containing `game_scarlett_master.exe`). It is saved automatically to `game_path.txt` and `%LOCALAPPDATA%\larp\game_path.txt` so future launches are 1-click.
   - Choose your stereo / rendering mode (**Standard**, **Darner Native**, or **EngineHook**), resolution, and VR options in the launcher, then click **Launch VR**.
   - *(Optional)* If you use PureDark AFW, you can install it from the launcher (or `Install-PureDark-AFW.cmd`). **OSR**, **Alternate AER (OFA)**, **Darner Native**, and **EngineHook** work out of the box with no extra plugin.

*(For flat-screen play without VR, click **Launch Flat** in `LarpVRLauncher.exe`.)*

---

## Key Features

- **Updated to VODKA v0.7.3** — Radeon GPU support, background save handling, camera controls, sparse alias-pool & streamed texture heap compaction (huge VRAM relief for 8 GB GPUs), GPU compute BC texture detiling, FIFO async submission, aligned DLSS reflection tiles, and DX12 pipeline upgrades.
- **True Stereoscopic PCVR (OpenXR 1.0 + D3D12)** — **AER + PureDark AFW + DLSS FG (default)**, **Synced Sequential**, **Alternating Eye (AER)**, **Halo-Free Depth 3D**, and **Virtual Screen** modes with automatic live OpenXR headset IPD, cutscene letterbox removal, and a streamlined single `FOV` slider (auto 1:1 horizontal FOV).
- **Eye-Tracked Foveated Rendering**:
  - **CheekyFoveated DLSS** (including DLAA fovea + Preset M) — runs DLSS strictly on the eye-tracked foveal subrect with cached per-eye NGX features.
  - **Color-Safe Variable Rate Shading (VRS)** — skips integer Visibility Buffers and motion vectors so there are no shifting peripheral triangles.
  - **Post-Tonemap DLSS 5 Neural Rendering (DLSS-NR)** — runs on the display-referred, HUDless sRGB buffer for accurate colors, eye-tracked foveation, and sharp untouched UI.
- **Smooth VR DLSS Frame Generation & Half-Refresh Lock** — Per-eye GPU-fence-anchored pacing, normalized per-eye reprojected motion vectors in Synced Sequential Stereo, and OXFR-style **FG Half-Refresh Lock** synced to your headset's live OpenXR display period (`36→72` / `45→90` / `60→120`) for zero 3:2 pulldown judder.
- **VR Clean Ray Tracing & Anti-Ghosting** — Disables motion blur by default in VR, automatically applies a 4-frame RT reflection history length in True Stereo (preserving smooth water/glass reflections while cutting cross-eye trails and keeping GI shadows intact; tunable in `F10 → VR Adv`), adds **`VR Clean (RT GI + Refl, Raster Shadows)`** (bypassing all 35 RT shadow shaders), and uses a 0-triangle empty TLAS for clean **`RT Off`**.
- **Per-Eye DLSS-SR & Pass-1 Stereo RT Reuse** — Independent per-eye DLSS-SR temporal histories with motion-vector reprojection in Synced Sequential Stereo, plus Pass-1 RT GI/shadow/reflection reuse to stop stereo shadow jumping and boost Full RT performance.
- **OpenXR Controller Haptics & Configurable D-Pad Modifier** — Full stereo rumble forwarding to VR controllers (`F10 → VR → D-Pad Modifier` chooses between `Thumbrest`, `A + B Touch`, or `Both`).
- **HMD-Matched 1.08:1 Resolutions & Console Profile Toggle** — Dedicated 1.08:1 headset aspect-ratio ladder (default `2688×2496`), adaptive One-Euro micro-jitter smoothing, and `Xbox Series X / Series S` profile toggle.
- **VR Performance Overlay (`F9`) & Time of Day Toggle** — Translucent centered VR performance HUD (with accurate Frame Gen FPS), Morning/Afternoon/Evening/Night quick toggle, and persistent `F10 → VR` settings.

---

## Controls & Shortcuts

### Keyboard & Gamepad
| Action | Keyboard | Xbox / PlayStation (DualSense) |
|---|---|---|
| Open / Close **VR Settings Menu** | `F10` | `View + Menu` (`Create + Options`) or `LB + RB + View` |
| **Recenter** VR View | `F8` | `LB + RB + Y` (`L1 + R1 + Triangle`) |
| Toggle **First / Third Person** | `F7` | `F10 → VR → Camera Perspective` |
| Toggle **Frame Rate Counter** | `F9` | `F10 → VR → Frame Rate Counter` |

### VR Controllers (Quest/Touch, Index, WMR, Vive)
| VR Controller Input | Gamepad Mapping |
|---|---|
| **Left / Right Thumbstick** | Left Stick / Right Stick |
| **Left / Right Stick Click** | `L3` / `R3` |
| **Left / Right Trigger** | `LT` / `RT` (analog). When unarmed on foot with Motion Controls on, hold **RT** (or **both triggers `LT+RT`** for two-handed boxing without drawing a gun) and **swing briskly** to punch, and hold both fists before your face to block. Hold **LT alone** to loot / carry bodies. |
| **Left / Right Grip** | `LB` / `RB` (radial menus / cover — not fists) |
| **Right A / B** | `A` / `B` (`B` also performs standard button melee) |
| **Left X / Y** | `X` / `Y` |
| **Left Menu Button** (or **Left Grip + Right Grip + A**) | `MENU` (Pause / hold for Map — use Grips + A on Steam Link) |
| **Right Thumbrest (or capacitive A+B rest) + Left Stick** | **D-Pad** (Up / Down / Left / Right) |
| **Left Grip + Right Grip + X** | `VIEW` / **Toggle F10 VR Menu** |
| **Left Grip + Right Grip + Y** | **Recenter VR View** |
| **Right Controller on Map Screen** | **Laser Pointer** — point to aim, tap **RT** for waypoint, hold **RT + move** to pan, **Right Stick Y** to zoom |

---

## Building & Packaging from Source

Requires Rust (`rust-toolchain.toml`), Visual Studio Build Tools, and Windows SDK (`dxc.exe`).

```powershell
cargo build --release -p larp
powershell -NoProfile -ExecutionPolicy Bypass -File vr-package\Build-Standalone-Zip.ps1 -Version v0.9.8
```

See [VR-README.md](VR-README.md) for full details, logs, and drop-in update scripts.

---

## Credits
- **[larp-vr (`egaliTechnology/larp-vr`)](https://github.com/egaliTechnology/larp-vr)** — the standalone PCVR project (v0.9.5).
- **[VODKA (`skuza-oss/vodka`)](https://github.com/skuza-oss/vodka/releases/tag/v0.7.3)** & **[LC (`larp`)](https://github.com/LC/larp)** — Xbox Series → PC compatibility layer.
- **[VI-vr-port (`dariulone/VI-vr-port`)](https://git.gtahub.st/dariulone/VI-vr-port)** (GPL-3.0-or-later for the parts used) — skeleton layout and bone names used to find each weapon's grip points, the left hand's pose and grab limits in the two-hand grip, the finger poses of its 53 weapons, the title's ammunition, reload, firing and sound entry points, the body solver (shoulders, elbows, forearm twist, torso and knees, which it shares with the author's MIT-licensed [`dariulone/cyberpunk-vr-port`](https://github.com/dariulone/cyberpunk-vr-port)), how the title records which character carries a weapon, and the reference for the weapon handling work.
- **[cyberpunk-vr-port (`dariulone/cyberpunk-vr-port`)](https://github.com/dariulone/cyberpunk-vr-port)** (MIT) — reading the camera's head pose for the refresh that will show the picture, the bounded, slewed horizon behind Head Latency Compensation, and the ideas of the spinning pistol, of free hands at the wheel and of the left stick as gas.
- **[gta6-vr (`vilaherba-design/gta6-vr`)](https://github.com/vilaherba-design/gta6-vr)** (GPL-3.0-or-later) — picking up things, doors, holsters, ladders and fingers by hand.
- **[VIPER (`viper-community/viper`)](https://github.com/viper-community/viper)** (GPL-3.0-or-later) — names and addresses of the title's commands.
- **[GTADB.ORG landmarks data](https://map.gtadb.org)** ([CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)) — places for testing; their height was measured.
- **[VIVR (`thenayr/vivr`)](https://github.com/thenayr/vivr)** — Depth-based stereo warp architecture and VR design baseline; the aiming-eye and hand-marker ideas in 0.9.6. Thanks also to its forks: [zcoppola/vivr](https://github.com/zcoppola/vivr), [ytc44/vivr](https://github.com/ytc44/vivr), [shehbajdhillon/vivr](https://github.com/shehbajdhillon/vivr), [alxxqzz/vivr](https://github.com/alxxqzz/vivr), [Gaijin81/vivr](https://github.com/Gaijin81/vivr), [esp1esp1/vivr](https://github.com/esp1esp1/vivr), [mattymattmattmatt/VRVI](https://github.com/mattymattmattmatt/VRVI), [mtp-24/vivr](https://github.com/mtp-24/vivr), and [Joehoehoepi/vivr](https://github.com/Joehoehoepi/vivr).
- **[Rivas1985 (`Rivas1985/larp-vr`)](https://github.com/Rivas1985/larp-vr)** — Tunable **RT Stereo History Fix** and **RT Reflection History** (`F10 → VR Adv`) controls and startup reflection-history inspection.
- **[kagian2 (`kagian2/larp-vr`)](https://github.com/kagian2/larp-vr)** — Halo-free epipolar disocclusion search, 2×2 nearest-depth filtering, and adaptive footprint supersampling for Depth 3D stereo warp.
- Everyone who contributed pull requests, translations and bug reports to these projects, and the community behind LC's many forks.

---

## Em português

**LC VR 0.9.8** inclui as alterações de Rivas1985 e usa AER + PureDark AFW + DLSS FG por padrão em novos perfis do larp-vr (que já usa o VODKA v0.7.3). Em relação ao original, ele:

- remove o soco por movimento, que fazia o personagem se abaixar;
- faz a mira pelo controle funcionar só com LT, alinhada ao controle direito cerca de 0,1 s depois de apertar;
- corrige o desvio de alguns graus na visão em primeira pessoa;
- corrige o zoom das cutscenes, o menu de pausa gigante e o HUD e as legendas fora da tela do headset;
- permite reduzir a escala do HUD até 30% (padrão 40%);
- troca o FG Half-Refresh Lock por um limitador de FPS automático: 1/2 (padrão) ou 1/3 da frequência real do headset, em todos os modos, com ou sem frame generation;
- deixa menus e cutscenes numa tela flutuante de tamanho fixo (padrão 55°, ajustável no F10);
- adiciona o **Aiming Eye** (olho dominante na mira, no Depth 3D) e os **marcadores das mãos** (desligados por padrão, opção no F10).

Para atualizar uma pasta antiga, troque o `larp.exe` **e** a pasta `shader-replace` inteira.
