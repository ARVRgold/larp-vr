## LARP VR v0.9.37

Thanks to [RaymondLuxuryYacht-RLY](https://github.com/egaliTechnology/larp-vr/pull/43) for the OpenXR HUD and [Tigermaster](https://github.com/tig3rmast3r) for the [stereo shadow fix](https://github.com/egaliTechnology/larp-vr/pull/46) and [frame generation improvements](https://github.com/egaliTechnology/larp-vr/pull/47).

### Sharper menus and independent aiming

The standard renderer now displays the HUD, menus, map and Photo Studio on a separate OpenXR layer two meters away. Moving the HUD leaves the gamepad reticle aligned with the camera. The 3D Aim HUD can still place it at target depth, and motion controls retain their Aim Dot. Set `LARP_VR_HUD_QUAD=0` before launch to use the previous HUD rendering path.

### Native Stereo and Alternate AER

- Fixed an issue where directional shadows could make the right eye darker at certain viewing angles in Native Stereo.
- Hybrid now reads depth from the game's depth/stencil buffer and uses motion from the matching eye. DLSS FrameGen keeps separate histories for each eye and corrects motion scaling during turns.
- Choose output in the launcher or **F10 > VR**. Native Stereo offers **1×** or **Hybrid** and **DLSS FrameGen** at **2×, 3× or 4×**. Alternate AER offers **2× or 4× per eye**. At 2× it fills the missing eye. At 4× it also inserts a stereo pair between updates.
- Existing Alternate OFA profiles switch to Hybrid. Choose 25% or 50% optical flow resolution for Hybrid. Direct DLSS FrameGen requires DLSS Super Resolution. Higher multipliers require Multi Frame Generation support. The optional third-party unlocker is not included.

The updated provider builds on [OFXR-Bridge](https://github.com/tig3rmast3r/OFXR-Bridge) and contributions from [djules75](https://github.com/djules75/OFXR-Bridge) and [elliotttate](https://github.com/elliotttate/OFXR-Bridge). The nonlinear renderer is unchanged.

### Update or install

**Existing users** can close the game and select **Check Updates > Update to v0.9.37** in the launcher. This installs the complete package.

**New users** can extract the [full Windows ZIP](https://github.com/egaliTechnology/larp-vr/releases/download/v0.9.37/larp-vr-v0.9.37-standalone-win64.zip) to a writable folder, open **LarpVRLauncher.exe** and select their game folder. The separate launcher download contains only the launcher. Game files and the PureDark plugin are separate.

For PureDark AFW, choose **AER + Reconstruction** or **AER + Reconstruction + FrameGen**, then **AFW** under **Reconstruction Framework**. Use **Install AFW** if the plugin is missing. Select **DLSS FrameGen** for frame generation.

### Verification

Offline RTX 5080 tests covered Alternate DLSS FrameGen at 2× and 4×, Native Hybrid, stereo reticle projection, AFW with DLSS FrameGen and OSR. Live headset and AMD testing remain outstanding. Two existing resolution tests and four legacy shader-cache checks remain unresolved.

[Full changelog](https://github.com/egaliTechnology/larp-vr/compare/v0.9.36...v0.9.37) · [Nonlinear build instructions](https://github.com/egaliTechnology/larp-vr/blob/v0.9.37/vr-package/NONLINEAR.md)
