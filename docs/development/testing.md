# Verification

Start with a failure that distinguishes the original behavior from the proposed fix. Write down the observed result and an unaffected case. Preserve evidence even when the narrow reproduction is temporary. Keep durable regression coverage for likely recurrences, data loss, queue ordering, compatibility and other high-consequence failures. Use deterministic clocks and synchronization for races.

From the repository root in PowerShell, choose the checks that exercise the affected paths.

| Change | Check |
| --- | --- |
| One runtime area | `cargo test --locked -p larp-gpu --lib tile_copy_tests` is an example. Confirm the filter actually runs tests in the target checkout. |
| Runtime and CLI | `.\scripts\check.ps1 -Scope Runtime` |
| Launcher | `.\scripts\check.ps1 -Scope Launcher` installs locked dependencies, runs frontend tests and builds the UI before Tauri tests. |
| Packaging | `.\scripts\tests\build-release.ps1` uses temporary fixtures. |
| Agent workflows | `node --test scripts/tests/pr-*.test.mjs evals/*.test.mjs` with Node 24. See [agent evaluations](../../evals/README.md). |
| Integrated candidate | `.\scripts\check.ps1` plus packaging and any relevant hardware checks. |

Use the pinned toolchain and locked dependencies. Add `--offline` when dependencies are available. Keep separate Cargo targets per checkout. Check warnings, ignored tests and the actual binary identity. Check new files separately from tracked diffs.

For a user-facing change walk the real interaction when authorized. Test keyboard, focus, persistence, localized layout and the next action after the change. Use an isolated test profile. For saves, preserve the previous committed version across injected failure and shutdown. For hardware-specific work, report adapters exercised and the limitations of synthetic tests.

To see the player's own body in VR from outside, start with `LARP_VR_OUTSIDE=<file>`. While the file holds five numbers, "right ahead up" in metres and "yaw pitch" in degrees, the view stands that far from the eyes. The body stays where the headset and hands have it.

A build with `--features test-tools` has weapons, vehicles and switches against danger in the headset's menu, to try things out, and nothing hurts the player in a run started with `LARP_NO_DAMAGE=1`. Never publish such a build.

For a rifle's scope (*Rifle Scope*), check both ways to open it. Raised to the eye, the round window is where the rifle points: turn the rifle and the window and its picture go with it, turn the head and it stays. Opened with the left grip or the trigger, the window is in the middle of the view with a level horizon, and only its picture follows the rifle. Both eyes have the same picture, with the cross infinitely far away. A shot lands on the cross at every zoom. `vr.log` has a line `scope open=` for each time it opens or closes, with the eye's distance from the rear lens.

For reloading by hand (*Manual Reload*), empty a pistol, a rifle, a bolt-action rifle, a revolver and a shotgun, each with every choice. A bolt-action rifle drops its empty magazine when the bolt is drawn, and fires only after the bolt was drawn again behind the new one. A semi-automatic rifle never asks for a bolt. `vr.log` has a line `reload` for each step.

For the menu in the world (*This Menu*), open it on foot, at the wheel and over the title's own menu, where it is a flat screen. The world goes on around it and nothing the hands do there reaches the game: no shot, no fist, no reload, no threat. The spot is where the controller points. Look away for a second and it comes after you; walk a step and it stays.

In Native Stereo, check that an effect has depth: freeze a scene, take both eyes, and compare how far it is moved between them with the ground beside it. No offset at all means both eyes have the same picture of it. Programs that rebuild a point from the depth buffer need the eye's own origin in the title's constants. `LARP_EYE_LISTS=11,1,81` names the draw lists that get it, and an empty value none, for comparison. Meshes keep the origin between the eyes, because their places are stored relative to it. A program that lights a mesh from its own place, as glass does, needs the sun's shadow constants from there too: `LARP_MESH_SHADOW_LISTS=13` names the draw lists that get those, and the log then says which lists ask for them.

A pixel program can do the same for one material alone (beds of leaves on the ground did). Its mesh is right then and the list has to stay as it is: only that program gets the eye's origin, by its hash (`REBUILD` in `own_origin.rs`).

For *Late Hands*, hold a hand and a weapon close to a wall, a dashboard and a table and move them fast: what they come close to stays where it is, and nothing of the background shows between the fingers and the grip.

For the pictures between two real ones, look at the mirrors while driving past trees. `mirror_frames = 2` in `vr_settings.ini` tints what is taken from the real picture there, 0 leaves the mirrors as the rest is made.

Those pictures come from the title's own motion and depth (`between.rs`). `exact_frames = 3` marks each pixel by where it is from: green the newest real picture, blue the one before, red neither. 4 does the same for the pictures ahead of the newest one. Red should be rare between two pictures. Look beside things that rush past close by, such as a pillar of the car with trees behind it. `exact_frames = 0` goes back to the search by the optical flow, which also takes over after 20 pairs without motion.

A reviewer should be able to reproduce the claim from the PR alone. Include commands, before and after observations, evidence and a short account of what was not tested.
