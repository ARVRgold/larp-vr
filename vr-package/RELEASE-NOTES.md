## LARP VR v0.9.41

**Already using VIVR?** After updating LARP, close the game and choose **Update VIVR** or **Repair VIVR** under **Controls** once. This installs the new bridge and keeps your calibration. For a first installation, choose **Install VIVR**, then **Controls → Motion Controls / Arm IK → VIVR (Experimental)** and **Launch VR**.

### VIVR camera and controls

- The standard renderer now recognizes VIVR’s scripted gameplay camera. Brief tracking gaps and camera changes are less likely to switch the headset to a 2D panel and reset stereo history.
- The launcher matches VIVR’s field of view to LARP’s at launch. This addresses a camera mismatch that could make the hands stop following the controllers shortly after closing F10. Relaunch after changing FOV.
- **Aim Dot** in the launcher and F10 controls the same red dot at the weapon’s aim point. It defaults to On. The standard renderer hides the head-directed crosshair during VIVR gameplay. Use Aim Dot instead of the two separate VIVR dot shortcuts, which are disabled in this profile.
- In a standard VIVR session, use **F10 → Camera Perspective → First Person** to return to built-in arms, or **VIVR First Person** to switch back. Allow a few seconds. Returning to standard controls restores the saved controller aim preference and room-step behavior.

### Direct VIVR updates

Thank you to [vilaherba-design](https://github.com/vilaherba-design) for [VIVR](https://github.com/vilaherba-design/gta6-vr) and the original [LARP bridge](https://github.com/vilaherba-design/gta6-vr/tree/f01bf7af590f97a54bd65872495d5c6afb0f9f2e/larpvr).

The launcher includes the official VIVR 0.9.198 game module for offline installation and repair. The [LARP bridge](https://github.com/egaliTechnology/larp-vr/tree/v0.9.41/vr-launcher/vivr-bridge) handles live Aim Dot changes. **Check Updates** looks for stable upstream releases. **Update VIVR** verifies the download and checks the required interfaces before replacing files. Future changes to VIper or its actions may require a bridge update.

VIVR remains experimental and targets game build 1.0.2.1. Keep the standalone VIVR package out of the LARP mods folder. The separate nonlinear runtime is unchanged. With nonlinear, keep LARP first person off with F7 and restart to switch providers. VIVR’s standalone scope, 3D wheel and interaction rings are unavailable. The new bridge passed automated tests with the official download. Live headset confirmation of the latest Aim Dot changes is still pending.

### Performance graph

The compact graph now shows the same per-eye 2× or 4× multiplier as the launcher and F10 for Alternate AER Hybrid and DLSS frame generation. Measured FPS and frame pacing are unchanged.

### Full installation

**Existing users** can close the game and select **Check Updates > Update to v0.9.41** in the launcher. This installs the complete package.

**New users** can extract the [full Windows ZIP](https://github.com/egaliTechnology/larp-vr/releases/download/v0.9.41/larp-vr-v0.9.41-standalone-win64.zip) to a writable folder, open **LarpVRLauncher.exe** and select their game folder. The separate launcher download contains only the launcher. Game files and the PureDark plugin are separate.

For PureDark AFW, choose **AER + Reconstruction** or **AER + Reconstruction + FrameGen**, then **AFW** under **Reconstruction Framework**. Use **Install AFW** if the plugin is missing. Select **DLSS FrameGen** for frame generation.

[Full changelog](https://github.com/egaliTechnology/larp-vr/compare/v0.9.40...v0.9.41) · [Nonlinear build instructions](https://github.com/egaliTechnology/larp-vr/blob/v0.9.41/vr-package/NONLINEAR.md)
