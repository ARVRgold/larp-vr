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
            if area.eq_ignore_ascii_case("mod")
                && MANAGED.iter().any(|(k, _)| name.eq_ignore_ascii_case(k))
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
    let settings: Vec<_> = MANAGED.iter().map(|(k, v)| format!("{k} = {v}")).collect();
    lines.splice(insert..insert, settings.iter().map(String::as_str));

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
