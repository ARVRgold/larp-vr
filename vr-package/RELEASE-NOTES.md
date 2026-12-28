## LARP VR v0.9.40

Thank you to [vilaherba-design](https://github.com/vilaherba-design) for [VIVR](https://github.com/vilaherba-design/gta6-vr) and the original [LARP VR bridge](https://github.com/vilaherba-design/gta6-vr/tree/f01bf7af590f97a54bd65872495d5c6afb0f9f2e/larpvr).

### Try VIVR motion controls (experimental)

VIVR adds an optional way to control your character, with body holsters, manual reloading, hand gestures and steering with tracked hands. LARP continues to handle OpenXR, stereo rendering, frame generation and the HUD. Installing VIVR leaves your current controls selected.

1. Close the game and open **LarpVRLauncher.exe**. Select **Install VIVR** on the main page. The launcher downloads the game mod separately. An internet connection is required for installation.
2. Open **Controls → Motion Controls / Arm IK** and choose **VIVR (Experimental)**.
3. Select **Launch VR**. Use the launcher each time you want VIVR. **F10** shows **External Mod** while it is selected. You can leave **External Mod Pose Export** off.
4. To switch back, exit the game, choose **On (Built-in IK)** and launch again. **Controls** also offers repair and uninstall. Uninstall backs up the VIVR configuration.

### Updating VIVR

The launcher checks [VIVR releases](https://github.com/vilaherba-design/gta6-vr/releases) at startup and when you click **Check Updates**. When a newer stable package is available, click **Update VIVR**. You can update the game mod independently of LARP. The launcher verifies the download, checks the mod interface and preserves your VIVR settings. A change to that interface may require a newer LARP bridge.

### Compatibility

- The [motion bridge](https://github.com/egaliTechnology/larp-vr/tree/v0.9.40/vr-launcher/vivr-bridge) was built for VIVR 0.9.196 and game build 1.0.2.1. Keep the standalone VIVR package out of the LARP **mods** folder to avoid loading a second renderer.
- VIVR supplies first person. The standard runtime turns off LARP’s first-person override for that session. With the nonlinear renderer, use **F7** to turn LARP first person off if it is active.
- LARP retains its map and weapon wheel. VIVR’s standalone scope view, 3D wheel and interaction rings are unavailable.
- Installation, controller input and rendering were tested offline. Live headset tracking and camera alignment remain unverified.

### Update or install

**Existing users** can close the game and select **Check Updates > Update to v0.9.40** in the launcher. This installs the complete package.

**New users** can extract the [full Windows ZIP](https://github.com/egaliTechnology/larp-vr/releases/download/v0.9.40/larp-vr-v0.9.40-standalone-win64.zip) to a writable folder, open **LarpVRLauncher.exe** and select their game folder. The separate launcher download contains only the launcher. Game files and the PureDark plugin are separate.

For PureDark AFW, choose **AER + Reconstruction** or **AER + Reconstruction + FrameGen**, then **AFW** under **Reconstruction Framework**. Use **Install AFW** if the plugin is missing. Select **DLSS FrameGen** for frame generation.

[Full changelog](https://github.com/egaliTechnology/larp-vr/compare/v0.9.39...v0.9.40) · [Nonlinear build instructions](https://github.com/egaliTechnology/larp-vr/blob/v0.9.40/vr-package/NONLINEAR.md)
