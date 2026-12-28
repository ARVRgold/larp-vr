//! VIVR runs only under the LARP bridge, never through its standalone host.
use crate::{updater, vivr_config};
use anyhow::{Context, Result, bail, ensure};
use ring::digest::{SHA256, digest};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};

pub const MODE: i32 = 3;
pub const VERSION: &str = "0.9.196";
const BRIDGE: &[u8] = include_bytes!("../assets/vivr_larp.bin");
const ARCHIVE: &str = "8d1d3369253b4c9a95ae732b1c6c07a74a6384c56452b5805fca5e1e4a517614";
const GAME: &str = "d84e330d8db07be5fb84ab16d8e8192a01e6ae3e8df5b94814d0c15e45e77fef";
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
fn identity() -> String {
    format!("LARP VIVR {VERSION}\n{}\n", hash(BRIDGE))
}

pub fn installed(root: &Path) -> bool {
    let dir = folder(root);
    dir.join(MARKER).is_file()
}
pub fn current(root: &Path) -> bool {
    let dir = folder(root);
    fs::read_to_string(dir.join(MARKER)).is_ok_and(|s| s == identity())
        && FILES.iter().all(|name| dir.join(name).is_file())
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
    ensure!(
        fs::read(dir.join("vivr_host.dll"))? == BRIDGE
            && hash(&fs::read(dir.join("vivr.dll"))?) == GAME,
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
    validate(&dir)?;
    Ok(Some(std::path::absolute(dir)?))
}

pub fn activate(cmd: &mut Command, dir: Option<&Path>) {
    cmd.env_remove("VIVR_PUENTE_LARPVR");
    if let Some(dir) = dir {
        cmd.env("LARP_MODS_DIR", dir)
            .env("VIVR_PUENTE_LARPVR", "1")
            .env("VIVR_LOADER", "1")
            .env("VIPER_VR_LOADER", "1")
            .env("LARP_VR_ROOMSTEP", "0");
    }
}

pub fn install(root: &Path, progress: impl FnMut(f32, String)) -> Result<()> {
    let name = format!("gta6-vr-v{VERSION}.zip");
    let release = updater::ReleaseInfo {
        tag: format!("VIVR {VERSION}"),
        title: String::new(),
        notes: String::new(),
        download_url: format!(
            "https://github.com/vilaherba-design/gta6-vr/releases/download/v{VERSION}/{name}"
        ),
        asset_name: name,
        size_bytes: 7_778_746,
        sha256: std::array::from_fn(|i| {
            u8::from_str_radix(&ARCHIVE[2 * i..2 * i + 2], 16).unwrap()
        }),
    };
    let file = updater::download_archive(&release, root, progress)?;
    stage(root, file)
}

fn stage(root: &Path, file: fs::File) -> Result<()> {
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
        let mut entry = zip.by_name(&format!("gta6-vr-v{VERSION}/{src}"))?;
        ensure!(entry.size() <= 4_194_304, "Invalid VIVR payload size");
        let mut data = Vec::new();
        entry.read_to_end(&mut data)?;
        fs::write(next.join(dst), data)?;
    }
    fs::write(next.join("vivr_host.dll"), BRIDGE)?;
    fs::write(next.join(MARKER), identity())?;
    let old = dir.join("vivr.toml");
    let original = if old.is_file() {
        old
    } else {
        next.join("vivr.toml")
    };
    let config = vivr_config::configure(&fs::read_to_string(original)?);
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
    #[ignore = "downloads the pinned VIVR release into a temporary directory"]
    fn verified_install_repair_and_uninstall() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let dir = folder(root);
        fs::create_dir(root.join("mods")).unwrap();
        fs::write(root.join("mods/Kerosene.asi"), b"preserve").unwrap();
        install(root, |_, _| {}).unwrap();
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
        install(root, |_, _| {}).unwrap();
        assert!(
            fs::read_to_string(dir.join("vivr.toml"))
                .unwrap()
                .contains("snap_turn = 45")
        );
        assert!(prepare(root, root, true).is_ok());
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
