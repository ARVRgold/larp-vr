# LARP VR motion bridge for VIVR 0.9.196

This is a modified build of [vilaherba-design's LARP adapter](https://github.com/vilaherba-design/gta6-vr/tree/f01bf7af590f97a54bd65872495d5c6afb0f9f2e/larpvr). The launcher embeds the compiled adapter in `assets/vivr_larp.bin`. Installing VIVR writes it as `vivr-controls/vivr_host.dll` alongside the upstream `vivr.dll` and the launcher-managed `vivr.toml`.

## Rebuild

Use Windows x64 with Git, Python 3.10+, Rust for x86_64-pc-windows-msvc and the Visual Studio C++ build tools. From the project root run

```powershell
python vr-launcher/vivr-bridge/build.py
cargo build --locked --release --manifest-path vr-launcher/Cargo.toml
```

The first command fetches the pinned revision into a temporary directory, applies `prepare.py` and `controls.rs.in`, checks OpenXR action names against LARP, runs the locked upstream and adapter tests, and checks inactive loads in separate processes. Use `--repository PATH` to build from a local Git mirror, or `--output PATH` to produce a separate test artifact. MSVC may embed different linker timestamps and debug IDs on successive builds.

## Behavior

- The adapter activates only when both `LARP_VR=1` and `VIVR_PUENTE_LARPVR=1` are set. The launcher supplies the adapter directory through `LARP_MODS_DIR` for that process.
- LARP owns OpenXR, stereo, presentation, HUD and frame generation. The adapter uses VIVR's LARP OpenXR action bridge for poses and pad input. The standalone present hooks, rendering modules and second OpenXR session are excluded from the build.
- The bridge reads the new VIVR hand and game flags, supports steering with tracked hands, respects the empty chamber, and passes through input during menus and loss of fresh game data. LARP retains its map and weapon wheel. Standalone scope compositing and interaction rings require the separate VIVR renderer and are unavailable here.
- The game mod requires its supported title build. Leave LARP's F7 first-person override off while VIVR provides its first-person camera. Only the adjacent `vivr.dll` is considered by the adapter. The loader uses VIVR's comment-stripping fallback for the 4096-byte settings block. The log is `vivr-controls/vivr_host.log`.
- The adapter tests use simulated input and DLL load checks. Tracking, in-game camera alignment and device-specific controller behavior still need a headset playtest.

## Attribution

Based on [VIVR](https://github.com/vilaherba-design/gta6-vr/tree/f01bf7af590f97a54bd65872495d5c6afb0f9f2e) by vilaherba-design and contributors, including the LARP bridge and the motion modules from vivr_host 0.5.82. The original bridge crate declares GPL-3.0-or-later. These adapter modifications are offered under the same terms. See the [upstream license](https://github.com/vilaherba-design/gta6-vr/blob/f01bf7af590f97a54bd65872495d5c6afb0f9f2e/LICENSE) and [third-party notices](https://github.com/vilaherba-design/gta6-vr/blob/f01bf7af590f97a54bd65872495d5c6afb0f9f2e/THIRD_PARTY.md), including VIper, windows and openxr-sys. No game files are included.
