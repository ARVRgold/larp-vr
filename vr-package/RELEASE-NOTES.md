## LARP VR v0.9.38

Thanks to [Rivas1985](https://github.com/Rivas1985) for the performance, adaptive detail and overlay improvements from [LarpCity VR 0.9.361](https://github.com/Rivas1985/larp-vr/tree/fd469b6dca4d3be9616542ca7abab3e32bc2c078).

### Adaptive Crowd & Traffic

In the launcher or **F10**, choose **Off** (default) or a minimum of **70%, 50% or 30%** of your saved density settings. When the real frame rate stays low, the game gradually reduces new pedestrians and vehicles. It restores them slowly as performance recovers. Your density sliders stay unchanged.

Adaptive LOD now waits longer before raising detail again to reduce repeated shifts in scenery. If both settings are enabled, Adaptive LOD acts first. Crowd reduction also works independently with Adaptive LOD off. Both are inactive in Synced Stereo.

### Rendering and overlays

- AER modes can now use **Deferred Command Lists** with per-eye ray-traced lighting. The renderer records the camera for each lighting pass so worker threads can use the correct view. You can turn deferred lists off in the launcher to compare.
- Updated CPU scheduling on systems with up to 16 available logical processors to give rendering workers more time.
- Fixed a black rectangle that could obscure the view and capture controller input during small Kerosene notifications.
- **Native Stereo** still requires direct recording. If F10 prompts you, select Native Stereo in the launcher and restart. Restart after leaving Native Stereo to restore your deferred list preference.

These changes apply to the standard renderer. The nonlinear renderer and existing control defaults are unchanged. No shader cache reset is needed.

### Update or install

**Existing users** can close the game and select **Check Updates > Update to v0.9.38** in the launcher. This installs the complete package.

**New users** can extract the [full Windows ZIP](https://github.com/egaliTechnology/larp-vr/releases/download/v0.9.38/larp-vr-v0.9.38-standalone-win64.zip) to a writable folder, open **LarpVRLauncher.exe** and select their game folder. The separate launcher download contains only the launcher. Game files and the PureDark plugin are separate.

For PureDark AFW, choose **AER + Reconstruction** or **AER + Reconstruction + FrameGen**, then **AFW** under **Reconstruction Framework**. Use **Install AFW** if the plugin is missing. Select **DLSS FrameGen** for frame generation.

### Verification

Offline testing covered adaptive density, launcher settings, stereo HUD projection, Native Hybrid, Alternate DLSS FrameGen, OSR and AFW with DLSS FrameGen. Live headset performance and AMD hardware remain unverified.

[Full changelog](https://github.com/egaliTechnology/larp-vr/compare/v0.9.37...v0.9.38) · [Nonlinear build instructions](https://github.com/egaliTechnology/larp-vr/blob/v0.9.38/vr-package/NONLINEAR.md)
