//! VIVR runs only under the LARP bridge, never through its standalone host.
use crate::{updater, vivr_config};
use anyhow::{Context, Result, bail, ensure};
use ring::digest::{SHA256, digest};
use semver::Version;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

pub const MODE: i32 = 3;
pub const VERSION: &str = "0.9.198";
const BRIDGE: &[u8] = include_bytes!("../assets/vivr_larp.bin");
const BUNDLED: &[u8] = include_bytes!("../assets/vivr_stock.bin");
const GAME: &str = "9d907b0825dd074a0bea51aecad98d3924e0b5448d79a253970f45d836902d23";

const MARKER: &str = "larp-vivr.txt";
const FILES: &[&str] = &[
    "vivr_host.dll",
    "vivr.dll",
    "vivr.toml",
    "LICENSE",
    "THIRD_PARTY.md",
    MARKER,
];

fn hash(data: &[u8]) -> String {
    digest(&SHA256, data)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn folder(root: &Path) -> PathBuf {
    root.join("vivr-controls")
}
fn version(raw: &str) -> Result<Version> {
    let v = Version::parse(raw)?;
    ensure!(
        v.pre.is_empty() && v.build.is_empty() && v.to_string() == raw,
        "Expected a stable VIVR release"
    );
    Ok(v)
}

fn identity(version: &str, game_hash: &str) -> String {
    format!("LARP VIVR {version}\n{}\n{game_hash}\n", hash(BRIDGE))
}

pub fn installed(root: &Path) -> bool {
    folder(root).join(MARKER).is_file()
}

pub fn installed_version(root: &Path) -> Option<Version> {
    let data = fs::read_to_string(folder(root).join(MARKER)).ok()?;
    version(data.lines().next()?.strip_prefix("LARP VIVR ")?).ok()
}

pub fn current(root: &Path) -> bool {
    let dir = folder(root);
    fs::read_to_string(dir.join(MARKER))
        .is_ok_and(|s| s.lines().nth(1) == Some(hash(BRIDGE).as_str()))
        && FILES.iter().all(|name| dir.join(name).is_file())
        && validate(&dir).is_ok()
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    prerelease: bool,
    draft: bool,
    assets: Vec<Asset>,
}
#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn package(v: &str, size: u64, checksum: &str) -> Result<updater::ReleaseInfo> {
    ensure!(
        version(v)? >= version(VERSION)?,
        "VIVR version predates this bridge"
    );
    ensure!(
        (1..=128 * 1024 * 1024).contains(&size),
        "Unexpected VIVR archive size"
    );
    ensure!(
        checksum.len() == 64 && checksum.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid VIVR SHA-256"
    );
    let name = format!("gta6-vr-v{v}.zip");
    Ok(updater::ReleaseInfo {
        tag: v.into(),
        title: String::new(),
        notes: String::new(),
        download_url: format!(
            "https://github.com/vilaherba-design/gta6-vr/releases/download/v{v}/{name}"
        ),
        asset_name: name,
        size_bytes: size,
        sha256: std::array::from_fn(|i| {
            u8::from_str_radix(&checksum[2 * i..2 * i + 2], 16).unwrap()
        }),
    })
}

fn select_release(r: Release, requested: Option<&str>) -> Result<updater::ReleaseInfo> {
    ensure!(!r.draft && !r.prerelease, "VIVR release is not stable");
    let v = r.tag_name.strip_prefix('v').context("Invalid VIVR tag")?;
    ensure!(
        requested.is_none_or(|want| want == v),
        "VIVR release tag changed"
    );
    let asset = r
        .assets
        .iter()
        .find(|a| a.name == format!("gta6-vr-v{v}.zip"))
        .context("Missing VIVR Windows ZIP")?;
    let checksum = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .context("GitHub did not provide a VIVR SHA-256")?;
    package(v, asset.size, checksum)
}

fn fetch(requested: Option<&str>) -> Result<updater::ReleaseInfo> {
    let endpoint = match requested {
        None => "latest".to_string(),
        Some(v) => format!("tags/v{}", version(v)?),
    };
    let url = format!("https://api.github.com/repos/vilaherba-design/gta6-vr/releases/{endpoint}");
    let mut response = ureq::get(&url)
        .header("User-Agent", "larp-vr-launcher/0.1")
        .header("Accept", "application/vnd.github+json")
        .call()?;
    select_release(response.body_mut().read_json()?, requested)
}

pub fn latest() -> Result<String> {
    Ok(fetch(None)?.tag)
}

pub fn target(root: &Path, latest: &str) -> Version {
    let base = version(VERSION).unwrap();
    let installed = installed_version(root).unwrap_or_else(|| base.clone());
    installed
        .max(version(latest).unwrap_or_else(|_| base.clone()))
        .max(base)
}

// Check the game mod without loading it. A change to VIper's link ABI or
// removal of the LARP view and pose interfaces requires a new bridge.
fn compatible(bytes: &[u8]) -> Result<()> {
    use object::{Object, ObjectSection, read::pe::PeFile64};
    let pe = PeFile64::parse(bytes)?;
    ensure!(
        pe.architecture() == object::Architecture::X86_64,
        "Expected x64 VIVR"
    );
    let table = pe.export_table()?.context("Missing VIper exports")?;
    let mut action = false;
    let mut hook = false;
    let mut link = false;
    for (ptr, index) in table.name_iter() {
        let address = table.address_by_index(index)?;
        if address == 0 || table.is_forward(address) {
            continue;
        }
        match table.name_from_pointer(ptr)? {
            b"viper_queue_action" => action = true,
            b"viper_input_hook" => hook = true,
            b"VIPER_LINK" => {
                let addr = pe
                    .relative_address_base()
                    .checked_add(u64::from(address))
                    .context("Invalid VIper address")?;
                let header = pe
                    .sections()
                    .find_map(|s| s.data_range(addr, 16).ok().flatten());
                link = header == Some(&b"VIPRLNK1\x02\0\0\0\0\0\0\0"[..]);
            }
            _ => {}
        }
    }
    ensure!(
        hook && link,
        "Incompatible VIper bridge. Check for a LARP update."
    );
    ensure!(
        action && bytes.windows(7).any(|w| w == b"aim_dot"),
        "VIVR lacks the Aim Dot action interface. Existing installation unchanged."
    );
    for key in [
        "larpvr_view",
        "own_menu",
        "ViperVrPose",
        "ViperVrHands",
        "VRP1",
        "VRH1",
        "VRG1",
    ] {
        ensure!(
            bytes.windows(key.len()).any(|w| w == key.as_bytes()),
            "Missing VIVR interface {key}. Check for a LARP update."
        );
    }
    Ok(())
}

fn check_managed(dir: &Path) -> Result<()> {
    ensure!(
        !dir.is_symlink() && fs::read_to_string(dir.join(MARKER))?.starts_with("LARP VIVR "),
        "Unrecognized VIVR folder. Preserve it and move it out of the install directory first."
    );
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        ensure!(
            entry.file_type()?.is_file()
                && (FILES.contains(&name.as_ref()) || name.ends_with(".log")),
            "Unexpected file in vivr-controls: {name}. Move it out before continuing."
        );
    }
    Ok(())
}

fn validate(dir: &Path) -> Result<()> {
    check_managed(dir)?;
    let marker = fs::read_to_string(dir.join(MARKER))?;
    let v = marker
        .lines()
        .next()
        .and_then(|s| s.strip_prefix("LARP VIVR "))
        .context("Bad VIVR version")?;
    let expected = if v == VERSION {
        GAME
    } else {
        ensure!(version(v)? > version(VERSION)?, "Update VIVR from Controls");
        marker.lines().nth(2).context("Missing VIVR digest")?
    };
    ensure!(
        fs::read(dir.join("vivr_host.dll"))? == BRIDGE
            && hash(&fs::read(dir.join("vivr.dll"))?) == expected,
        "VIVR files differ from the supported build. Repair VIVR from Controls."
    );
    let settings = fs::read_to_string(dir.join("vivr.toml"))?;
    ensure!(
        settings.len() <= 4096 && vivr_config::configure(&settings) == settings,
        "VIVR config is too large or incompatible. Repair VIVR from Controls."
    );
    Ok(())
}

// The only launcher path that exposes the DLLs to LARP. Never copy them into mods/.
pub fn prepare(root: &Path, runtime: &Path, selected: bool) -> Result<Option<PathBuf>> {
    if !selected {
        return Ok(None);
    }
    ensure!(
        std::env::var_os("LARP_MODS_DIR").is_none_or(|v| v.is_empty()),
        "Custom LARP_MODS_DIR is set. Clear it before using VIVR."
    );
    ensure!(
        !std::env::var_os("LARP_NO_MODS").is_some_and(|s| s == "1"),
        "LARP_NO_MODS disables VIVR."
    );
    for name in [
        "vivr",
        "vivr_host",
        "vivr_hud",
        "viper_vr",
        "viper_vr_host",
        "viper_vr_hud",
    ] {
        ensure!(
            !runtime.join("mods").join(format!("{name}.dll")).exists(),
            "Separate {name}.dll in mods conflicts with VIVR. Move it out first."
        );
    }
    ensure!(current(root), "Install or update VIVR in Controls first.");
    let dir = folder(root);
    Ok(Some(std::path::absolute(dir)?))
}

pub fn sync_view(dir: &Path, vfov: i32, dot: bool) -> Result<()> {
    use std::io::Write;
    let path = dir.join("vivr.toml");
    let old = fs::read_to_string(&path)?;
    let new = vivr_config::configure_view(&old, Some((vfov, dot)));
    if old != new {
        ensure!(new.len() <= 4096, "VIVR camera settings exceed 4096 bytes");
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        tmp.write_all(new.as_bytes())?;
        tmp.persist(path)?;
    }
    Ok(())
}

pub fn activate(cmd: &mut Command, dir: Option<&Path>) {
    cmd.env_remove("VIVR_PUENTE_LARPVR");
    if let Some(dir) = dir {
        cmd.env("LARP_MODS_DIR", dir)
            .env("VIVR_PUENTE_LARPVR", "1")
            .env("VIVR_LOADER", "1")
            .env("VIPER_VR_LOADER", "1");
    }
}

pub fn install(root: &Path, latest: &str, mut progress: impl FnMut(f32, String)) -> Result<()> {
    let v = target(root, latest).to_string();
    let file = if v == VERSION {
        use std::io::{Seek, Write};
        progress(
            0.3,
            format!("Preparing bundled VIVR {v} with F10 Aim Dot..."),
        );
        let mut file = tempfile::tempfile_in(root)?;
        file.write_all(BUNDLED)?;
        file.rewind()?;
        file
    } else {
        let release = fetch(Some(&v))?;
        updater::download_archive(&release, root, progress)?
    };
    stage(root, file, &v)
}

fn stage(root: &Path, file: fs::File, v: &str) -> Result<()> {
    ensure!(target(root, v).to_string() == v, "Won't downgrade VIVR");
    let dir = folder(root);
    let tmp = tempfile::tempdir_in(root)?;
    let next = tmp.path().join("new");
    fs::create_dir(&next)?;
    let mut zip = zip::ZipArchive::new(file)?;
    for (src, dst) in [
        ("mods/vivr.dll", "vivr.dll"),
        ("mods/vivr.toml", "vivr.toml"),
        ("LICENSE", "LICENSE"),
        ("THIRD_PARTY.md", "THIRD_PARTY.md"),
    ] {
        let mut entry = zip.by_name(&format!("gta6-vr-v{v}/{src}"))?;
        ensure!(entry.size() <= 8_388_608, "Invalid VIVR payload size");
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        fs::write(next.join(dst), data)?;
    }
    fs::write(next.join("vivr_host.dll"), BRIDGE)?;
    let game = fs::read(next.join("vivr.dll"))?;
    compatible(&game)?;
    let digest = hash(&game);
    fs::write(next.join(MARKER), identity(v, &digest))?;
    let old = dir.join("vivr.toml");
    let original = if old.is_file() {
        old
    } else {
        next.join("vivr.toml")
    };
    let cfg = crate::config::LauncherConfig::load();
    let config = vivr_config::configure_view(
        &fs::read_to_string(original)?,
        Some((cfg.vfov, cfg.handling[5] != 0)),
    );
    ensure!(
        config.len() <= 4096,
        "VIVR needs a settings file of at most 4096 bytes."
    );
    fs::write(next.join("vivr.toml"), config)?;
    validate(&next)?;
    let backup = root.join("vivr-controls.previous");
    if dir.exists() {
        check_managed(&dir)?;
        ensure!(
            !backup.exists(),
            "Move vivr-controls.previous aside before updating."
        );
        fs::rename(&dir, &backup).context("Close the game before updating VIVR")?;
        if let Err(e) = fs::rename(&next, &dir) {
            fs::rename(&backup, &dir)
                .context("Previous VIVR files remain in vivr-controls.previous")?;
            bail!("VIVR update rolled back: {e}");
        }
        // Remove only our managed files. Keep user logs across updates.
        for entry in fs::read_dir(&backup)? {
            let entry = entry?;
            if entry.path().extension().is_some_and(|v| v == "log") {
                fs::rename(entry.path(), dir.join(entry.file_name()))?;
            }
        }
        for name in FILES {
            let path = backup.join(name);
            if path.is_file() {
                fs::remove_file(path)?;
            }
        }
        fs::remove_dir(backup)?;
    } else {
        fs::rename(next, dir)?;
    }
    Ok(())
}

pub fn remove(root: &Path) -> Result<()> {
    let dir = folder(root);
    check_managed(&dir)?;
    let backup = tempfile::Builder::new()
        .prefix("vivr-backup-")
        .tempdir_in(root)?;
    let saved = backup.keep();
    fs::rename(&dir, saved.join("files")).context("Close the game before removing VIVR")?;
    let files = saved.join("files");
    for name in FILES {
        if *name != "vivr.toml" && files.join(name).is_file() {
            fs::remove_file(files.join(name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_updates_are_numeric_and_never_downgrade() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = folder(root);
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join(MARKER), identity("0.9.999", GAME)).unwrap();
        assert_eq!(target(root, "0.9.1000").to_string(), "0.9.1000");
        for older in ["", VERSION, "0.9.1000-rc.1", "1.0.0+dev", "../bad"] {
            assert_eq!(target(root, older).to_string(), "0.9.999");
        }
        let release = |pre, sha: &str| Release {
            tag_name: "v0.9.199".into(),
            draft: false,
            prerelease: pre,
            assets: vec![Asset {
                name: "gta6-vr-v0.9.199.zip".into(),
                size: 100,
                digest: Some(format!("sha256:{sha}")),
            }],
        };
        assert!(select_release(release(true, GAME), None).is_err());
        assert!(select_release(release(false, "invalid"), None).is_err());
        assert_eq!(
            select_release(release(false, GAME), None).unwrap().tag,
            "0.9.199"
        );
    }

    fn simulated_update(dir: &Path, v: &str, valid: bool) -> fs::File {
        use std::io::{Seek, Write};
        let mut zip = zip::ZipWriter::new(tempfile::tempfile().unwrap());
        for file in ["vivr.dll", "vivr.toml", "LICENSE", "THIRD_PARTY.md"] {
            let prefix = if file.starts_with("vivr.") {
                "mods/"
            } else {
                ""
            };
            zip.start_file(
                format!("gta6-vr-v{v}/{prefix}{file}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            let mut data = fs::read(dir.join(file)).unwrap();
            if !valid && file == "vivr.dll" {
                // Model a future VIper ABI 3 package with the same filenames
                // and configuration keys as the current release.
                let header = b"VIPRLNK1\x02\0\0\0\0\0\0\0";
                let offset = data
                    .windows(header.len())
                    .position(|w| w == header)
                    .unwrap();
                data[offset + 8] = 3;
            }
            if v == "0.9.200" && file == "vivr.dll" {
                let key = b"viper_queue_action";
                let pos = data.windows(key.len()).position(|w| w == key).unwrap();
                data[pos] = b'x';
            }
            zip.write_all(&data).unwrap();
        }
        let mut file = zip.finish().unwrap();
        file.rewind().unwrap();
        file
    }

    #[test]
    fn default_leaves_mod_path_and_rendering_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mut cmd = Command::new("larp.exe");
        cmd.env("LARP_VR_ROOMSTEP", "1")
            .env("LARP_MODS_DIR", "other");
        activate(
            &mut cmd,
            prepare(dir.path(), dir.path(), false).unwrap().as_deref(),
        );
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "LARP_MODS_DIR" && v.unwrap() == "other")
        );
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "LARP_VR_ROOMSTEP" && v.unwrap() == "1")
        );
        assert!(prepare(dir.path(), dir.path(), true).is_err());
        assert!(!installed(dir.path()));
    }

    #[test]
    fn verified_install_repair_and_uninstall() {
        // Slint binds to one UI thread per process. Keep this window independent
        // of the launcher settings and calibration tests.
        const CHILD: &str = "LARP_TEST_VIVR_INSTALL";
        if std::env::var_os(CHILD).is_none() {
            let isolated = tempfile::tempdir().unwrap();
            let output = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    std::thread::current().name().unwrap(),
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("LOCALAPPDATA", isolated.path())
                .env("LARP_DATA_DIR", isolated.path().join("larp"))
                .env_remove("LARP_MODS_DIR")
                .env_remove("LARP_NO_MODS")
                .output()
                .unwrap();
            assert!(
                output.status.success()
                    && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = folder(root);
        fs::create_dir(root.join("mods")).unwrap();
        fs::write(root.join("mods/Kerosene.asi"), b"preserve").unwrap();
        install(root, VERSION, |_, _| {}).unwrap();
        assert_eq!(hash(&fs::read(dir.join("vivr.dll")).unwrap()), GAME);
        assert!(
            fs::read_to_string(dir.join("vivr.toml"))
                .unwrap()
                .contains("aim_dot = \"auto\"")
        );
        let selected = prepare(root, root, true).unwrap().unwrap();
        let mut cmd = Command::new("larp.exe");
        activate(&mut cmd, Some(&selected));
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "VIVR_PUENTE_LARPVR" && v.unwrap() == "1")
        );
        assert!(
            cmd.get_envs()
                .any(|(k, v)| k == "LARP_MODS_DIR" && v.unwrap() == dir)
        );
        assert!(!dir.join("vivr_hud.dll").exists());
        assert!(prepare(root, root, false).unwrap().is_none());
        fs::write(dir.join("extra.dll"), b"unexpected").unwrap();
        assert!(prepare(root, root, true).is_err());
        assert!(remove(root).is_err());
        fs::remove_file(dir.join("extra.dll")).unwrap();
        fs::write(dir.join("vivr.dll"), b"corrupt").unwrap();
        assert!(prepare(root, root, true).is_err());
        fs::write(dir.join("vivr.toml"), "[mod]\nsnap_turn = 45\n").unwrap();
        install(root, VERSION, |_, _| {}).unwrap();
        assert!(
            fs::read_to_string(dir.join("vivr.toml"))
                .unwrap()
                .contains("snap_turn = 45")
        );
        assert!(prepare(root, root, true).is_ok());
        let ui = crate::MainWindow::new().unwrap();
        ui.set_vivr_latest(VERSION.into());
        crate::show_vivr(&ui, root);
        assert!(ui.get_vivr_current());
        ui.set_vivr_latest("0.9.199".into());
        crate::show_vivr(&ui, root);
        assert!(!ui.get_vivr_current());
        assert_eq!(ui.get_vivr_target().as_str(), "0.9.199");
        let missing_action = simulated_update(&dir, "0.9.200", true);
        assert!(
            stage(root, missing_action, "0.9.200")
                .unwrap_err()
                .to_string()
                .contains("Aim Dot")
        );
        assert_eq!(hash(&fs::read(dir.join("vivr.dll")).unwrap()), GAME);
        let bad = simulated_update(&dir, "0.9.199", false);
        assert!(stage(root, bad, "0.9.199").is_err());
        assert!(prepare(root, root, true).is_ok());
        assert_eq!(installed_version(root).unwrap().to_string(), VERSION);
        let prefs = crate::config::local_app_data_larp();
        fs::create_dir_all(&prefs).unwrap();
        fs::write(prefs.join("vr_settings.ini"), "aim_dot = 0\nvfov = 85\n").unwrap();
        fs::write(dir.join("vivr_host.log"), "keep").unwrap();
        install(root, VERSION, |_, _| {}).unwrap();
        assert_eq!(hash(&fs::read(dir.join("vivr.dll")).unwrap()), GAME);
        assert!(
            fs::read_to_string(dir.join("vivr.toml"))
                .unwrap()
                .contains("aim_dot = \"off\"")
        );
        let good = simulated_update(&dir, "0.9.199", true);
        stage(root, good, "0.9.199").unwrap();
        let updated = fs::read_to_string(dir.join("vivr.toml")).unwrap();
        assert!(updated.contains("aim_dot = \"off\"") && updated.contains("fov = 85\n"));
        assert_eq!(
            fs::read_to_string(dir.join("vivr_host.log")).unwrap(),
            "keep"
        );
        crate::show_vivr(&ui, root);
        assert!(ui.get_vivr_current());
        assert_eq!(installed_version(root).unwrap().to_string(), "0.9.199");
        assert!(prepare(root, root, true).is_ok());
        assert!(
            fs::read_to_string(dir.join("vivr.toml"))
                .unwrap()
                .contains("snap_turn = 45")
        );
        fs::write(root.join("mods/vivr_host.dll"), b"conflict").unwrap();
        assert!(prepare(root, root, true).is_err());
        remove(root).unwrap();
        assert!(!installed(root));
        assert_eq!(
            fs::read(root.join("mods/Kerosene.asi")).unwrap(),
            b"preserve"
        );
    }
}

#[cfg(test)]
#[test]
#[ignore = "downloads a real upstream release into a temporary staging directory"]
fn upstream_release_works_without_custom_dll() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let release = fetch(None).unwrap();
    let exact = fetch(Some(&release.tag)).unwrap();
    assert_eq!(release.sha256, exact.sha256);
    let file = updater::download_archive(&exact, root, |_, _| {}).unwrap();
    stage(root, file, &release.tag).unwrap();
    let dir = folder(root);
    assert!(current(root));
    assert_eq!(fs::read(dir.join("vivr_host.dll")).unwrap(), BRIDGE);
    if release.tag == VERSION {
        assert_eq!(hash(&fs::read(dir.join("vivr.dll")).unwrap()), GAME);
    }
    sync_view(&dir, 80, false).unwrap();
    assert!(
        fs::read_to_string(dir.join("vivr.toml"))
            .unwrap()
            .contains("aim_dot = \"off\"")
    );
    sync_view(&dir, 80, true).unwrap();
    assert!(
        fs::read_to_string(dir.join("vivr.toml"))
            .unwrap()
            .contains("aim_dot = \"auto\"")
    );
}
