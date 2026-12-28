//! Game-side settings for VIVR 0.9.196 with LARP's OpenXR renderer.
//! See https://github.com/vilaherba-design/gta6-vr/tree/v0.9.196/larpvr

const MANAGED: &[(&str, &str)] = &[
    // External view and arms. With own_menu off VIVR follows F10's skeletal_ik.
    ("larpvr_view", "true"),
    ("arms", "true"),
    ("own_menu", "false"),
    ("global_cam", "false"),
    ("alternate_eyes", "false"),
    ("synced_eyes", "false"),
    // Leave pacing, post-processing and ray-tracing settings to LARP.
    ("early_wait", "false"),
    ("sharp", "false"),
    ("postfx", "false"),
    ("rt_ab", "0"),
    // These require the standalone host's viewport and compositor.
    ("scope", "false"),
    ("wheel_3d", "false"),
    ("guides", "false"),
];

/// Prepare a copy for the external mod. Preserve hand calibration, controls,
/// non-rendering options and other sections. The caller checks the final size.
pub fn configure(original: &str) -> String {
    configure_view(original, None)
}

// VIVR OtherView suspends the camera and hands after 600 ms of >4 degrees
// mismatch. Match the title camera FOV that LARP actually writes.
pub fn configure_view(original: &str, view: Option<(i32, bool)>) -> String {
    let mut lines = Vec::new();
    let mut section = "";
    let mut insert = None;
    for raw in original.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if let Some((name, rest)) = line.strip_prefix('[').and_then(|s| s.split_once(']'))
            && (rest.trim().is_empty() || rest.trim_start().starts_with('#'))
        {
            section = name.trim();
            if section.eq_ignore_ascii_case("mod") {
                insert.get_or_insert(lines.len() + 1);
            }
        } else if let Some((key, _)) = line.split_once('=') {
            let key = key.trim();
            // VIper also accepts a fully qualified key before any section.
            let (area, name) = if section.is_empty() {
                key.split_once('.').unwrap_or(("", key))
            } else {
                (section, key)
            };
            if view.is_some() && area.eq_ignore_ascii_case("keys")
                && (name.eq_ignore_ascii_case("aim_dot") || name.eq_ignore_ascii_case("aim_dot_next"))
            {
                continue;
            }
            if area.eq_ignore_ascii_case("mod")
                && (MANAGED.iter().any(|(k, _)| name.eq_ignore_ascii_case(k))
                    || view.is_some() && (name.eq_ignore_ascii_case("fov")
                        || name.eq_ignore_ascii_case("aim_dot")
                        || name.eq_ignore_ascii_case("fov_from_headset")))
            {
                continue;
            }
        }
        lines.push(raw);
    }
    let insert = insert.unwrap_or_else(|| {
        lines.push("[mod]");
        lines.len()
    });
    let mut settings: Vec<_> = MANAGED.iter().map(|(k, v)| format!("{k} = {v}")).collect();
    if let Some((deg, dot)) = view {
        settings.push(format!("aim_dot = \"{}\"", if dot { "auto" } else { "off" }));
        settings.push(format!("fov = {}", deg.clamp(60, 115)));
        settings.push("fov_from_headset = false".to_owned());
    }
    lines.splice(insert..insert, settings.iter().map(String::as_str));

    if view.is_some() {
        // Both native shortcuts change DOT_ON behind the bridge's back.
        // F10 is the single writer while the LARP adapter is active.
        lines.insert(0, "keys.aim_dot_next = \"none\"");
        lines.insert(0, "keys.aim_dot = \"none\"");
    }

    // The upstream template exceeds VIper's 4096-byte configuration block.
    // A '#' inside a quoted value is data, so drop only whole comment lines.
    if lines.iter().map(|l| l.len() + 1).sum::<usize>() > 4096 {
        lines.retain(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'));
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_only_managed_mod_settings() {
        let config = configure(
            "\u{feff}mod.SYNCED_EYES = true\r\n[Mod] # options\r\n\
             global_cam = true\nown_menu = true\nOWN_MENU=false\n\
             snap_turn = 30\narm_length = 0.68\n[other]\nsharp = true\n",
        );
        assert_eq!(config.matches("own_menu").count(), 1);
        assert!(!config.contains("SYNCED_EYES"));
        assert!(!config.contains("global_cam = true"));
        assert!(config.ends_with("snap_turn = 30\narm_length = 0.68\n[other]\nsharp = true\n"));
        assert_eq!(configure(&config), config);
    }

    #[test]
    fn adds_missing_section_and_fits_comment_heavy_templates() {
        let config = configure(&format!(
            "# {}\n[keys]\nreload = 'A # B'\n",
            "x".repeat(5300)
        ));
        assert!(config.starts_with("[keys]\nreload = 'A # B'\n[mod]\n"));
        assert!(config.contains("larpvr_view = true\n"));
        assert!(config.contains("own_menu = false\n"));
        assert!(config.len() <= 4096);
        assert_eq!(configure(&config), config);
    }
}

#[test]
fn external_camera_matches_larp_without_changing_calibration() {
    let source = "mod.fov = 90\n[mod]\nFOV = 95\nfov_from_headset = true\neye_up = 0.07\n[other]\nfov = 75\n";
    let view = configure_view(source, Some((80, true)));
    assert_eq!(view.matches("fov = 80\n").count(), 1);
    assert!(!view.contains("90") && !view.contains("95"));
    assert!(view.contains("fov_from_headset = false\n"));
    assert!(view.ends_with("eye_up = 0.07\n[other]\nfov = 75\n"));
    assert_eq!(configure(&view), view);
    assert_eq!(configure_view(&view, Some((80, true))), view);
    assert!(configure_view(&view, Some((120, true))).contains("fov = 115\n"));
}

#[test]
fn shared_aim_dot_replaces_both_forms_and_preserves_other_sections() {
    let old = "mod.aim_dot = \"off\"\n[mod]\nAIM_DOT = \"off\"\naim_dot_scale = 1.6\n[other]\naim_dot = 2\n";
    let on = configure_view(old, Some((80, true)));
    assert_eq!(on.matches("aim_dot = \"auto\"").count(), 1);
    assert!(!on.contains("off"));
    let off = configure_view(&on, Some((80, false)));
    assert!(!off.contains("auto"));
    assert!(off.contains("aim_dot = \"off\""));
    assert!(off.ends_with("aim_dot_scale = 1.6\n[other]\naim_dot = 2\n"));
    assert_eq!(configure(&off), off);
    assert_eq!(configure_view(&off, Some((80, true))), on);
}

#[test]
fn aim_dot_has_one_writer_without_touching_other_bindings() {
    let cfg = configure_view("[keys]\naim_dot = F5\naim_dot_next = F6\nother = F8\n[mod]\n", Some((80,true)));
    assert!(!cfg.contains("F5") && !cfg.contains("F6"));
    assert!(cfg.contains("other = F8"));
    assert_eq!(cfg, configure_view(&cfg, Some((80,true))));
    assert_eq!(cfg, configure(&cfg));
}
