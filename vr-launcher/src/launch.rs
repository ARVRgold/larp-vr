use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::config::{GAME_EXE, LauncherConfig, data_dir, normalize_game_dir};

fn set_cpu_profile(cmd: &mut Command, cfg: &LauncherConfig) {
    cmd.env("LARP_CORES", if cfg.cpu_cores == 1 { "free" } else { "fast" });
    if (1..=4).contains(&cfg.cpu_workers) {
        cmd.env("LARP_SUBRENDER_WORKERS", (cfg.cpu_workers + 4).to_string());
    } else {
        // Auto lets the runtime size its worker pool from the available cores.
        cmd.env_remove("LARP_SUBRENDER_WORKERS");
    }
}

fn set_dlss_presets(cmd: &mut Command, cfg: &LauncherConfig) {
    let dlss_preset = match cfg.dlss_preset {
        1 => "K",
        2 => "L",
        _ => "M",
    };
    cmd.env("LARP_DLSS_PRESET", dlss_preset);
    cmd.env("LARP_RR_PRESET", match cfg.rr_preset {
        1 => "e",
        2 => "f",
        _ => "auto",
    });
}

fn set_center_scale(cmd: &mut Command, cfg: &LauncherConfig, nonlinear: bool) {
    if nonlinear {
        cmd.env("LARP_MR_SUPERSAMPLE", cfg.nonlinear_center_pct().to_string());
    } else {
        cmd.env_remove("LARP_MR_SUPERSAMPLE");
    }
}

fn find_dxc(runtime: &std::path::Path) -> std::path::PathBuf {
    let bundled = runtime.join("dxc.exe");
    if bundled.is_file() {
        return bundled;
    }
    let kits = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let pinned = kits.join(r"10.0.22621.0\x64\dxc.exe");
    if pinned.is_file() {
        return pinned;
    }
    if let Ok(entries) = std::fs::read_dir(kits) {
        let mut versions: Vec<_> = entries
            .flatten()
            .map(|e| e.path().join(r"x64\dxc.exe"))
            .filter(|p| p.is_file())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return latest;
        }
    }
    bundled
}

use crate::config::NATIVE_STEREO;

/// The preference as is, except in Native Stereo: per-eye RT takes the camera
/// at the title's call and carries it in the list, but the eye offsets of
/// Native Stereo are still read on the thread that records.
fn deferred_lists_for_launch(vr_mode: bool, stereo_mode: i32, preference: i32) -> &'static str {
    if vr_mode && stereo_mode == NATIVE_STEREO {
        return "0";
    }
    match preference {
        1 => "0",
        2 => "auto",
        _ => "1",
    }
}

/// Ensures `openxr_loader.dll` is present in `install_dir` (and mirrored to
/// `darner-native\` and `enginehook\` if those subfolders exist). First checks
/// local SteamVR / System32 locations across drives, and falls back to
/// auto-downloading the official Khronos `OpenXR.Loader` NuGet package.
fn ensure_openxr_loader(install_dir: &Path) -> Option<PathBuf> {
    let dest = install_dir.join("openxr_loader.dll");
    if !dest.is_file() {
        let mut found: Option<PathBuf> = None;
        // 1. Check common local SteamVR / System32 paths across drives C..H.
        let sys32 = PathBuf::from(r"C:\Windows\System32\openxr_loader.dll");
        if sys32.is_file() {
            found = Some(sys32);
        }
        if found.is_none() {
            'drives: for drive in ['C', 'D', 'E', 'F', 'G', 'H'] {
                for rel in [
                    r"Program Files (x86)\Steam\steamapps\common\SteamVR\bin\win64\openxr_loader.dll",
                    r"Program Files\Steam\steamapps\common\SteamVR\bin\win64\openxr_loader.dll",
                    r"Steam\steamapps\common\SteamVR\bin\win64\openxr_loader.dll",
                    r"SteamLibrary\steamapps\common\SteamVR\bin\win64\openxr_loader.dll",
                    r"Games\Steam\steamapps\common\SteamVR\bin\win64\openxr_loader.dll",
                ] {
                    let cand = PathBuf::from(format!("{drive}:\\{rel}"));
                    if cand.is_file() {
                        found = Some(cand);
                        break 'drives;
                    }
                }
            }
        }
        if let Some(src) = found {
            let _ = std::fs::copy(&src, &dest);
        } else {
            // 2. Auto-download official Khronos OpenXR.Loader NuGet package.
            let tmp_dir = std::env::temp_dir().join("larp_vr_openxr_loader");
            let _ = std::fs::create_dir_all(&tmp_dir);
            let zip_path = tmp_dir.join("openxr_loader.zip");
            let dl_ok = Command::new("curl.exe")
                .args([
                    "-sSL",
                    "--connect-timeout",
                    "10",
                    "--max-time",
                    "30",
                    "-o",
                    &zip_path.to_string_lossy(),
                    "https://www.nuget.org/api/v2/package/OpenXR.Loader",
                ])
                .status()
                .is_ok_and(|s| s.success());
            if dl_ok && zip_path.is_file() {
                let _ = Command::new("tar.exe")
                    .args([
                        "-xf",
                        &zip_path.to_string_lossy(),
                        "-C",
                        &tmp_dir.to_string_lossy(),
                        "native/x64/release/bin/openxr_loader.dll",
                    ])
                    .status();
                let extracted = tmp_dir.join("native/x64/release/bin/openxr_loader.dll");
                if extracted.is_file() {
                    let _ = std::fs::copy(&extracted, &dest);
                }
            }
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
    }
    if dest.is_file() {
        for sub in ["darner-native", "enginehook"] {
            let sub_dir = install_dir.join(sub);
            if sub_dir.is_dir() {
                let sub_dll = sub_dir.join("openxr_loader.dll");
                if !sub_dll.is_file() {
                    let _ = std::fs::copy(&dest, &sub_dll);
                }
            }
        }
        Some(dest)
    } else {
        None
    }
}

/// Links `target_saves` (Darner Native or EngineHook's saves folder) via an NTFS
/// directory junction to `%LOCALAPPDATA%\larp\data\7952987A\saves` so all three
/// VR runners (Standard, Darner Native, EngineHook) share one save location.
/// Never deletes existing user saves: if `target_saves` has files and the shared
/// folder is empty, migrates them; if both have files, renames `target_saves` to
/// `saves_backup_pre_sync` before linking.
fn ensure_shared_saves(target_saves: &Path) {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

    let shared = crate::config::local_app_data_larp()
        .join("data")
        .join("7952987A")
        .join("saves");
    if std::fs::create_dir_all(&shared).is_err() {
        return;
    }
    if target_saves == shared {
        return;
    }
    if let Ok(meta) = std::fs::symlink_metadata(target_saves) {
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return; // Already a junction / symlink.
        }
        let target_empty = std::fs::read_dir(target_saves)
            .map(|mut it| it.next().is_none())
            .unwrap_or(false);
        if target_empty {
            let _ = std::fs::remove_dir(target_saves);
        } else {
            let shared_empty = std::fs::read_dir(&shared)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false);
            if shared_empty {
                // Migrate existing saves into the shared folder before linking.
                if let Ok(entries) = std::fs::read_dir(target_saves) {
                    for entry in entries.flatten() {
                        let dst = shared.join(entry.file_name());
                        let _ = std::fs::rename(entry.path(), dst);
                    }
                }
                let _ = std::fs::remove_dir(target_saves);
            } else {
                // Both have saves: keep a non-destructive backup beside it.
                let mut bak = target_saves.with_file_name("saves_backup_pre_sync");
                if bak.exists() {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    bak = target_saves.with_file_name(format!("saves_backup_pre_sync_{ts}"));
                }
                if std::fs::rename(target_saves, &bak).is_err() {
                    return;
                }
            }
        }
    }
    if let Some(parent) = target_saves.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = Command::new("cmd.exe")
        .args([
            "/C",
            "mklink",
            "/J",
            &target_saves.to_string_lossy(),
            &shared.to_string_lossy(),
        ])
        .status();
}

pub fn launch_game(cfg: &LauncherConfig, vr_mode: bool) -> Result<std::process::Child> {
    let openxr_loader = if vr_mode {
        ensure_openxr_loader(&cfg.install_dir)
    } else {
        None
    };

    if vr_mode && cfg.stereo_mode == crate::config::ENGINE_HOOK {
        let game_dir = normalize_game_dir(&cfg.game_dir);
        let game_exe = game_dir.join(GAME_EXE);
        if !game_exe.is_file() {
            bail!("{GAME_EXE} not found in {}. Select your game folder first.", game_dir.display());
        }
        let runtime = cfg.install_dir.join("enginehook");
        let eh_exe = runtime.join("enginehook.exe");
        if !eh_exe.is_file() {
            bail!("EngineHook VR runtime missing at {}.", eh_exe.display());
        }
        // Automatically mirror ofxr_ofa.dll into enginehook\ if missing.
        let eh_ofa = runtime.join("ofxr_ofa.dll");
        let root_ofa = cfg.install_dir.join("ofxr_ofa.dll");
        if !eh_ofa.is_file() && root_ofa.is_file() {
            let _ = std::fs::copy(&root_ofa, &eh_ofa);
        }
        ensure_shared_saves(&runtime.join("data").join("saves").join("7952987A").join("saves"));
        cfg.save_for_mode(vr_mode).context("Failed to save settings before launch")?;
        let vr_res = cfg.vr_resolution.trim();
        let eh_res = if vr_res.is_empty() || vr_res.eq_ignore_ascii_case("auto") {
            "auto"
        } else {
            vr_res
        };
        let dlss_quality = match cfg.upscaler_mode {
            1 => "dlaa",
            2 => "77",
            3 => "quality",
            4 => "balanced",
            5 => "performance",
            6 => "33",
            _ => "quality",
        };
        let mut cmd = Command::new(&eh_exe);
        cmd.current_dir(&runtime)
            .args(["run"])
            .arg(&game_exe)
            .arg("--execute")
            .env("LARP_VR", "1")
            .env("LARP_VR_RESOLUTION", eh_res)
            .env("LARP_VR_AUTO_SCALE_PCT", cfg.vr_auto_scale_pct.clamp(1, 100).to_string())
            .env("LARP_DLSS_QUALITY", dlss_quality)
            .env("LARP_EH_TEXTURE_DETAIL", [0, 100, 90, 80, 75, 70, 60, 50][cfg.eh_texture_detail.clamp(0, 7) as usize].to_string());
        if let Some(ref loader) = openxr_loader {
            cmd.env("LARP_OPENXR_LOADER", loader);
        }
        set_dlss_presets(&mut cmd, cfg);
        let child = cmd
            .spawn()
            .with_context(|| format!("Failed to launch {}", eh_exe.display()))?;
        return Ok(child);
    }

    if vr_mode && cfg.stereo_mode == crate::config::DARNER_NATIVE {
        let game_dir = normalize_game_dir(&cfg.game_dir);
        let game_exe = game_dir.join(GAME_EXE);
        if !game_exe.is_file() {
            bail!("{GAME_EXE} not found in {}. Select your game folder first.", game_dir.display());
        }
        let runtime = cfg.install_dir.join("darner-native");
        let tool = runtime.join("darner-native.exe");
        let dll = runtime.join("darner_native.dll");
        let pc_exe = runtime.join("game_pc.exe");
        let render_pack = runtime.join("render.pack");
        for path in [&tool, &dll] {
            if !path.is_file() {
                bail!("Darner Native VR component missing at {}.", path.display());
            }
        }
        // Automatically mirror D3D12\ Agility SDK into darner-native\ if missing.
        let nl_d3d12 = runtime.join("D3D12");
        let root_d3d12 = cfg.install_dir.join("D3D12");
        if !nl_d3d12.join("D3D12Core.dll").is_file() && root_d3d12.is_dir() {
            let _ = std::fs::create_dir_all(&nl_d3d12);
            if let Ok(entries) = std::fs::read_dir(&root_d3d12) {
                for entry in entries.flatten() {
                    let dst = nl_d3d12.join(entry.file_name());
                    if entry.path().is_file() && !dst.is_file() {
                        let _ = std::fs::copy(entry.path(), dst);
                    }
                }
            }
        }
        // Automatically mirror ofxr_ofa.dll into darner-native\ if missing.
        let nl_ofa = runtime.join("ofxr_ofa.dll");
        let root_ofa = cfg.install_dir.join("ofxr_ofa.dll");
        if !nl_ofa.is_file() && root_ofa.is_file() {
            let _ = std::fs::copy(&root_ofa, &nl_ofa);
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let darner_saves = PathBuf::from(local)
                .join("darner")
                .join("data")
                .join("7952987A")
                .join("saves");
            ensure_shared_saves(&darner_saves);
        }
        if !render_pack.is_file() {
            let gen_exe = runtime.join("darner-pack-gen.exe");
            if !gen_exe.is_file() {
                let status = Command::new("curl.exe")
                    .args([
                        "-sSL",
                        "-o",
                        &gen_exe.to_string_lossy(),
                        "https://git.gtahub.st/TrustNo1/Darner/releases/download/v2026.12.27.01/darner.exe",
                    ])
                    .status()
                    .context("Failed to download Darner pack generator")?;
                if !status.success() || !gen_exe.is_file() {
                    bail!("render.pack is missing and downloading the Darner generator failed.");
                }
            }
            // Start Darner's one-time render.pack generator so the user sees its progress window.
            let _ = Command::new(&gen_exe)
                .current_dir(&runtime)
                .arg("run")
                .arg(&game_exe)
                .spawn();
            bail!("Generating darner-native\\render.pack for the first time. Wait for the Darner window to finish, copy native\\render.pack into darner-native\\, then click Launch VR again.");
        }
        if !pc_exe.is_file() {
            let status = Command::new(&tool)
                .current_dir(&runtime)
                .args(["pc-program"])
                .arg(&game_exe)
                .arg(&pc_exe)
                .arg("v0.9.42")
                .status()
                .context("Failed to run darner-native.exe pc-program")?;
            if !status.success() {
                bail!("darner-native.exe pc-program failed (exit {status}).");
            }
        }
        cfg.save_for_mode(vr_mode).context("Failed to save settings before launch")?;
        let sharpen = format!("{:.2}", (cfg.sharpness_pct as f32 / 100.0).clamp(0.0, 1.0));
        apply_darner_vr_settings(&sharpen);
        let mut cmd = Command::new(&pc_exe);
        let vr_res = cfg.vr_resolution.trim();
        let darner_res = if vr_res.is_empty() || vr_res.eq_ignore_ascii_case("auto") {
            "auto"
        } else {
            vr_res
        };
        let darner_upscaler = match cfg.upscaler {
            1 => "dlss",
            2 => "fsr",
            3 => "off",
            _ => "dlss",
        };
        let darner_scale = match cfg.upscaler_mode {
            1 => "native",
            2 => "ultra quality",
            3 => "quality",
            4 => "balanced",
            5 => "performance",
            6 => "ultra performance",
            _ => "quality",
        };
        cmd.current_dir(&runtime)
            .env("DARNER_GAME_DIR", &game_dir)
            .env("LARP_VR", "1")
            .env("LARP_VR_RESOLUTION", darner_res)
            .env("LARP_VR_AUTO_SCALE_PCT", cfg.vr_auto_scale_pct.clamp(1, 100).to_string())
            .env("DARNER_FRAME_RATE", "1000")
            .env("DARNER_UPSCALER", darner_upscaler)
            .env("DARNER_UPSCALER_SCALE", darner_scale)
            .env("DARNER_MENU_FRAMEGEN", "0")
            .env("DARNER_FRAME_GENERATION", "off")
            .env("DARNER_MENU_FPS", "0")
            .env("DARNER_SKIP_BINK", "all")
            .env("DARNER_SKIP_START", "1")
            .env("DARNER_NO_DOF", "1")
            .env("DARNER_NO_VIGNETTE", "1")
            .env("DARNER_NO_AIM_VIGNETTE", "1")
            .env("DARNER_NO_LENS_FLARE", "1")
            .env("DARNER_NO_HEAT_HAZE", "1")
            .env("DARNER_SHARPEN", &sharpen)
            .env("RUST_LOG", "info");
        let dlss_dir = cfg.install_dir.join("dlss");
        if dlss_dir.is_dir() {
            cmd.env("LARP_DLSS_PATH", &dlss_dir)
                .env("DARNER_DLSS_PATH", &dlss_dir);
        }
        let fsr_dir = cfg.install_dir.join("fsr");
        if fsr_dir.is_dir() {
            cmd.env("LARP_FSR_PATH", &fsr_dir)
                .env("DARNER_FSR_PATH", &fsr_dir);
        }
        if let Some(ref loader) = openxr_loader {
            cmd.env("LARP_OPENXR_LOADER", loader);
        }
        return cmd.spawn().with_context(|| format!("Failed to start {}", pc_exe.display()));
    }
    let nonlinear = vr_mode && cfg.stereo_mode == 8;
    let runtime = if nonlinear { cfg.install_dir.join("nonlinear") } else { cfg.install_dir.clone() };
    let larp_exe = runtime.join("larp.exe");
    let dxc = find_dxc(&runtime);
    if nonlinear {
        if cfg.upscaler != 1 || !(20..=85).contains(&cfg.foveated_dlss_pct) || cfg.vrs_mode != 0 || cfg.foveal_scale_index != 0 {
            bail!("Nonlinear AFW requires NVIDIA DLSS, Cheeky foveated DLSS enabled (20-85%), VRS off and the default foveal render scale.");
        }
        // Install-PureDark-AFW.cmd verifies the plugin before staging both copies.
        let nl_pd = runtime.join("PDAFWPlugin.dll");
        for path in [larp_exe.clone(), dxc.clone(), nl_pd,
            runtime.join("lights/48e74d16cbfa45e3.dxil"), runtime.join("lights/48e74d16cbfa45e3.key"),
            runtime.join("shader-replace/191ecaed66eea3b1.compute.dxil")] {
            if !path.is_file() { bail!("Nonlinear component missing at {}. Select regular AFW or restore the test components.",path.display()); }
        }
    }
    if !larp_exe.is_file() {
        bail!(
            "larp.exe not found in {}. Click Install / Update first.",
            cfg.install_dir.display()
        );
    }
    let game_dir = normalize_game_dir(&cfg.game_dir);
    let game_exe = game_dir.join(GAME_EXE);
    if !game_exe.is_file() {
        bail!(
            "{GAME_EXE} not found in {}. Select your game folder first.",
            game_dir.display()
        );
    }

    let vivr = crate::vivr::prepare(&cfg.install_dir, &runtime,
        vr_mode && cfg.skeletal_ik == crate::vivr::MODE)?;
    cfg.save_for_mode(vr_mode)
        .context("Failed to save settings before launch")?;

    let mut cmd = Command::new(&larp_exe);
    if !nonlinear {
        set_cpu_profile(&mut cmd, cfg);
    }
    cmd.current_dir(&runtime)
        .arg("run")
        .arg(&game_exe)
        .arg("--execute");

    set_center_scale(&mut cmd, cfg, nonlinear);
    // Bundled shaders & upscaler runtimes
    if nonlinear {
        for key in ["LAB","NATIVE_XR","FAST","MIXED","MATCH_CENTER","STOCK_DENSITY","LOGICAL"] {
            cmd.env(format!("LARP_MR_{key}"),"1");
        }
        let outer = match cfg.nonlinear_outer {
            1 => "2",
            2 => "1",
            _ => "3",
        };
        let columns = if cfg.nonlinear_grid == 1 { "0" } else { "1" };
        cmd.env("LARP_MR_COLUMNS", columns)
            .env("LARP_MR_OUTER", outer).env("LARP_MR_STEREO_SCALE","1.00")
            .env("LARP_MR_FAR_MOTION","0").env("LARP_MR_DXC",&dxc)
            .env("LARP_MR_LIGHTS", runtime.join("lights"))
            .env("LARP_MR_GS_CACHE",runtime.join("gs-cache"))
            .env_remove("LARP_MR_CENTER")
            .env_remove("LARP_VR_FAKE_HEAD").env_remove("LARP_TEST_POSE_FILE");
        if cfg.nonlinear_gaze {
            cmd.env("LARP_MR_GAZE", "1");
        } else {
            cmd.env_remove("LARP_MR_GAZE");
        }
    }
    let shader_dir = runtime.join("shader-replace");
    if shader_dir.is_dir() {
        cmd.env("LARP_SHADER_REPLACE", &shader_dir);
    }
    let dlss_dir = cfg.install_dir.join("dlss");
    if dlss_dir.is_dir() {
        cmd.env("LARP_DLSS_PATH", &dlss_dir);
    }
    let fsr_dir = cfg.install_dir.join("fsr");
    if fsr_dir.is_dir() {
        cmd.env("LARP_FSR_PATH", &fsr_dir);
    }

    let data_dir = data_dir();
    cmd.env("LARP_DATA_DIR", &data_dir);
    cmd.env("LARP_TITLE_WATCHDOG", "0");
    if std::env::var_os("RUST_LOG").is_none_or(|v| v.is_empty()) {
        cmd.env("RUST_LOG", "warn,larp_gpu::vr=info");
    }

    if vr_mode {
        if !nonlinear && cfg.level_recenter { cmd.env("LARP_LEVEL_RECENTER", "1"); }
        if !nonlinear && cfg.pitched_yaw { cmd.env("LARP_PITCHED_YAW", "1"); }
        if !nonlinear && cfg.osr_cabin { cmd.env("LARP_OSR_CABIN", "1"); }
        cmd.env("LARP_VR", "1");
        if let Some(ref loader) = openxr_loader {
            cmd.env("LARP_OPENXR_LOADER", loader);
        }
        cmd.env("LARP_VR_HEAD", "1");
        cmd.env("LARP_VR_MAX_EYE", "auto");
        cmd.env("LARP_VR_FOV", "auto");
        cmd.env("LARP_VR_AUTO_SCALE_PCT", cfg.vr_auto_scale_pct.clamp(1, 100).to_string());
        cmd.env("LARP_VR_ROOMSTEP", if cfg.roomstep { "1" } else { "0" });
        cmd.env(
            "LARP_VR_VEH_TILT",
            format!("{:.2}", cfg.veh_tilt_pct as f32 / 100.0),
        );
        if cfg.pose_export {
            cmd.env("LARP_VR_POSE_EXPORT", "1");
        }
    } else {
        cmd.env("LARP_VR", "0");
    }

    cmd.env("LARP_DEFER_LISTS", deferred_lists_for_launch(vr_mode, cfg.stereo_mode, cfg.defer_lists));

    let mip_bias = match cfg.mip_bias {
        1 => "auto",
        2 => "-1.0",
        3 => "-1.5",
        4 => "-2.0",
        5 => "off",
        _ => "auto-soft",
    };
    cmd.env("LARP_MIP_BIAS", mip_bias);

    let ram_trim = match cfg.ram_trim {
        1 => "1",
        2 => "0",
        _ => "auto",
    };
    cmd.env("LARP_RAM_TRIM", ram_trim);

    cmd.env("LARP_ANISOTROPY", "16");

    set_dlss_presets(&mut cmd, cfg);

    // Enable mimalloc 2 MB Large OS Pages on systems with > 16 GiB RAM (safe fallback if
    // SeLockMemoryPrivilege is not granted; adapted from larp-more-better v0.8.0).
    if system_ram_gb() > 16 && std::env::var_os("MIMALLOC_ALLOW_LARGE_OS_PAGES").is_none() {
        cmd.env("MIMALLOC_ALLOW_LARGE_OS_PAGES", "1");
    }

    if cfg.skip_intro {
        cmd.arg("--").arg("-skipToIIS");
    }

    crate::vivr::activate(&mut cmd, vivr.as_deref());
    if let Some(dir) = vivr.as_deref() {
        crate::vivr::sync_view(dir, cfg.vfov, cfg.handling[5] != 0).context("Synchronizing VIVR camera and aim dot")?;
        cmd.env("LARP_VIVR_PREVIOUS_AIM", if cfg.motion_controls { "1" } else { "0" });
    }
    cmd.spawn()
        .with_context(|| format!("Failed to start {}", larp_exe.display()))
}

pub fn run_puredark_installer(cfg: &LauncherConfig) -> Result<()> {
    let script = cfg.install_dir.join("Install-PureDark-AFW.cmd");
    if !script.is_file() {
        bail!(
            "Install-PureDark-AFW.cmd not found in {}",
            cfg.install_dir.display()
        );
    }
    Command::new("cmd")
        .current_dir(&cfg.install_dir)
        .args(["/C", "start", "", "cmd", "/C"])
        .arg(&script)
        .spawn()
        .context("Failed to start PureDark AFW installer")?;
    Ok(())
}

pub fn open_path_in_explorer(path: &std::path::Path) {
    let _ = Command::new("explorer").arg(path).spawn();
}

#[cfg(windows)]
fn system_ram_gb() -> u64 {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut ms = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    if unsafe { GlobalMemoryStatusEx(&mut ms) } != 0 {
        ms.ull_total_phys / (1024 * 1024 * 1024)
    } else {
        0
    }
}

#[cfg(not(windows))]
fn system_ram_gb() -> u64 {
    0
}

/// Applies VR-optimal overrides to `%LOCALAPPDATA%\darner\darner-settings.txt`
/// (creating the file if needed and preserving adapter/DLSS/RT choices) so every
/// user gets clean, stutter-free Alternate AER defaults whenever Darner Native is launched.
fn apply_darner_vr_settings(sharpen: &str) {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else { return };
    let dir = std::path::PathBuf::from(base).join("darner");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("darner-settings.txt");
    let existing = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        "# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\n".to_owned()
    });
    let updates: &[(&str, &str)] = &[
        ("DARNER_MENU_FRAMEGEN", "0"),
        ("DARNER_MENU_FPS", "0"),
        ("DARNER_SKIP_BINK", "all"),
        ("DARNER_SKIP_START", "1"),
        ("DARNER_NO_DOF", "1"),
        ("DARNER_NO_VIGNETTE", "1"),
        ("DARNER_NO_AIM_VIGNETTE", "1"),
        ("DARNER_NO_LENS_FLARE", "1"),
        ("DARNER_NO_HEAT_HAZE", "1"),
        ("DARNER_CUTSCENE_BARS", "0"),
        ("DARNER_SHARPEN", sharpen),
    ];
    let mut lines: Vec<String> = existing.lines().map(str::to_owned).collect();
    let mut seen = std::collections::BTreeSet::new();
    for line in &mut lines {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, _)) = trimmed.split_once('=') {
            let key = k.trim();
            if let Some(&(uk, uv)) = updates.iter().find(|&&(uk, _)| uk == key) {
                *line = format!("{uk}={uv}");
                seen.insert(uk);
            }
        }
    }
    for &(uk, uv) in updates {
        if !seen.contains(uk) {
            lines.push(format!("{uk}={uv}"));
        }
    }
    let _ = std::fs::write(&path, lines.join("\n") + "\n");
}

#[cfg(test)]
mod tests {
    use super::{NATIVE_STEREO, deferred_lists_for_launch, set_center_scale, Command, LauncherConfig};

    #[test]
    fn cpu_profiles_set_concrete_defaults_and_restore_auto_workers() {
        let mut cfg = LauncherConfig::default();
        let mut cmd = Command::new("larp.exe");
        for (index, workers) in [(0, None), (1, Some("5")), (2, Some("6")), (3, Some("7")), (4, Some("8")), (0, None)] {
            cfg.cpu_workers = index;
            for cores in 0..=1 {
                cfg.cpu_cores = cores;
                super::set_cpu_profile(&mut cmd, &cfg);
                let vars = cmd.get_envs().collect::<Vec<_>>();
                assert_eq!(vars.len(), 2);
                assert!(vars.contains(&("LARP_SUBRENDER_WORKERS".as_ref(), workers.map(|w| w.as_ref()))));
                let mode = if cores == 0 { "fast" } else { "free" };
                assert!(vars.contains(&("LARP_CORES".as_ref(), Some(mode.as_ref()))));
            }
        }
    }

    #[test]
    fn rr_preset_does_not_override_super_resolution() {
        let mut cfg = LauncherConfig::default();
        for (sr, model) in [(0, "M"), (1, "K"), (2, "L")] {
            cfg.dlss_preset = sr;
            for (rr, preset) in [(0, "auto"), (1, "e"), (2, "f"), (-1, "auto")] {
                cfg.rr_preset = rr;
                let mut cmd = Command::new("larp.exe");
                super::set_dlss_presets(&mut cmd, &cfg);
                let vars = cmd.get_envs().collect::<Vec<_>>();
                assert!(vars.contains(&("LARP_DLSS_PRESET".as_ref(), Some(model.as_ref()))));
                assert!(vars.contains(&("LARP_RR_PRESET".as_ref(), Some(preset.as_ref()))));
            }
        }
    }

    #[test]
    fn center_scale_is_only_passed_to_nonlinear() {
        let mut cfg = LauncherConfig::default();
        let mut cmd = Command::new("larp.exe");
        for (index, value) in [(0, "100"), (1, "125"), (2, "150"), (3, "175"), (4, "100"), (-1, "100")] {
            cfg.nonlinear_center_index = index;
            set_center_scale(&mut cmd, &cfg, true);
            assert_eq!(cmd.get_envs().next(), Some(("LARP_MR_SUPERSAMPLE".as_ref(), Some(value.as_ref()))));
            set_center_scale(&mut cmd, &cfg, false);
            assert_eq!(cmd.get_envs().next(), Some(("LARP_MR_SUPERSAMPLE".as_ref(), None)));
        }
    }

    #[test]
    fn only_native_stereo_overrides_the_deferred_lists_preference() {
        for (preference, saved) in [(0, "1"), (1, "0"), (2, "auto")] {
            for mode in 0..NATIVE_STEREO {
                assert_eq!(deferred_lists_for_launch(true, mode, preference), saved);
            }
            assert_eq!(deferred_lists_for_launch(true, NATIVE_STEREO, preference), "0");
            assert_eq!(deferred_lists_for_launch(false, NATIVE_STEREO, preference), saved);
        }
    }
}
