## LARP VR v0.9.39

### Native Stereo FPS counter

Both performance overlays now count a complete left and right eye pair as one rendered frame in Native Stereo. For example, 48 eye renders per second now appear as 24 native FPS. The output counter still measures distinct stereo images submitted to OpenXR, including generated frames. Frame times and low FPS readings also use the stereo pair rate.

This changes the readings only. Rendering speed and frame generation are unchanged.

### F10 settings and launcher sync

Leave the launcher open while you play. When the game exits, the launcher refreshes shared settings such as Native Stereo output, resolution, DLSS quality and Adaptive Crowd & Traffic. It checks again before saving or launching, so an older launcher value no longer overwrites a newer F10 change.

If you edited the same setting in both places, your pending launcher edit takes priority. Launcher-only clarity settings also survive F10 rewriting the settings file.

### Update or install

**Existing users** can close the game and select **Check Updates > Update to v0.9.39** in the launcher. This installs the complete package.

**New users** can extract the [full Windows ZIP](https://github.com/egaliTechnology/larp-vr/releases/download/v0.9.39/larp-vr-v0.9.39-standalone-win64.zip) to a writable folder, open **LarpVRLauncher.exe** and select their game folder. The separate launcher download contains only the launcher. Game files and the PureDark plugin are separate.

For PureDark AFW, choose **AER + Reconstruction** or **AER + Reconstruction + FrameGen**, then **AFW** under **Reconstruction Framework**. Use **Install AFW** if the plugin is missing. Select **DLSS FrameGen** for frame generation.

### Verification

Automated tests covered both overlays at Native Stereo 1× through 4×, menus, and a simulated game exit with pending launcher edits. The fixes have not been verified in a live headset session.

[Full changelog](https://github.com/egaliTechnology/larp-vr/compare/v0.9.38...v0.9.39) · [Nonlinear build instructions](https://github.com/egaliTechnology/larp-vr/blob/v0.9.39/vr-package/NONLINEAR.md)
