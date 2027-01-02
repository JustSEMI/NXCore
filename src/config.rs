use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CONFIG_VERSION: u32 = 2;
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn atomic_write(target: &Path, body: &str) -> Result<(), String> {
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return Err(format!("failed to create data folder: {err}"));
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let tmp = target.with_file_name(format!(".{name}.{nanos}.{seq}.tmp"));
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(body.as_bytes())?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("failed to write {}: {err}", tmp.display()));
    }
    if let Err(err) = fs::rename(&tmp, target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("failed to replace {}: {err}", target.display()));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Id,
}

impl Lang {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Id => "id",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match parse_toml_string(raw).to_ascii_lowercase().as_str() {
            "en" | "english" => Some(Self::En),
            "id" | "indonesian" => Some(Self::Id),
            _ => None,
        }
    }
}

pub const fn tr<'a>(lang: Lang, en: &'a str, id: &'a str) -> &'a str {
    match lang {
        Lang::En => en,
        Lang::Id => id,
    }
}

fn parse_toml_string(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        unescape_toml_string(&trimmed[1..trimmed.len() - 1])
    } else if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        // TOML literal strings do not interpret backslash escapes.
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn escape_toml_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn unescape_toml_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct CoreConfig {
    pub config_version: u32,
    pub lang: Lang,
    pub prefix: String,
    pub join_welcome: bool,
    pub vars_enabled: bool,
    pub vars_refresh_ticks: u64,
    pub timezone_offset_hours: i32,
    pub timezone_label: String,
    pub gui_preserve_cursor: bool,
    pub gui_open_guard_ticks: u64,
    pub gui_click_cooldown_ms: u64,
    pub placeholders: BTreeMap<String, String>,
}

impl Default for CoreConfig {
    fn default() -> Self {
        let mut placeholders = BTreeMap::new();
        placeholders.insert("server_name".to_string(), "My Server".to_string());
        placeholders.insert("tagline".to_string(), "Survival".to_string());
        placeholders.insert("server_ip".to_string(), "play.example.com".to_string());
        Self {
            config_version: CONFIG_VERSION,
            lang: Lang::En,
            prefix: "[NX]".to_string(),
            join_welcome: false,
            vars_enabled: true,
            vars_refresh_ticks: 20,
            timezone_offset_hours: 0,
            timezone_label: "UTC".to_string(),
            gui_preserve_cursor: true,
            gui_open_guard_ticks: 3,
            gui_click_cooldown_ms: 80,
            placeholders,
        }
    }
}

const CONFIG_HEADER: &str = r#"#  _   ___  ______
# | \ | \ \/ / ___|___  _ __ ___
# |  \| |\  / |   / _ \| '__/ _ \
# | |\  |/  \ |__| (_) | | |  __/
# |_| \_/_/\_\____\___/|_|  \___|
#
# Shared base plugin and dynamic variable engine for the NX suite on Pumpkin 0.3.1+
# Author: JustSEMI
# Reload: /nx reload
"#;

impl CoreConfig {
    pub fn to_toml(&self) -> String {
        let mut custom_lines = String::new();
        for (k, v) in &self.placeholders {
            custom_lines.push_str(&format!("{k} = \"{}\"\n", escape_toml_string(v)));
        }
        format!(
            "{CONFIG_HEADER}\n\
             [general]\n\
             config_version = {}\n\
             # Output language for /nx commands: \"en\" or \"id\" (default: \"en\")\n\
             lang = \"{}\"\n\
             # Prefix shown before /nx messages (supports &, &#RRGGBB, <gradient:#A:#B>, <rainbow>)\n\
             prefix = \"{}\"\n\
             # Send a one-line list of active NX modules when a player joins (default: false)\n\
             join_welcome = {}\n\n\
             [vars]\n\
             # Enable the built-in variable engine and /nx vars commands (default: true)\n\
             enabled = {}\n\
             # Refresh interval for built-in %server_*% and %player_*% values in ticks (10..200)\n\
             refresh_ticks = {}\n\
             # UTC offset in hours for %server_time% (-12..14)\n\
             timezone_offset_hours = {}\n\
             # Label appended to %server_time% (for example \"UTC\" or \"WIB\"; leave empty to omit)\n\
             timezone_label = \"{}\"\n\n\
             [gui]\n\
             # Refresh open NX chest GUIs in place so clicks do not reset the cursor to center (default: true)\n\
             preserve_cursor = {}\n\
             # Grace window in ticks to ignore stray close events right after opening a GUI (0..20)\n\
             open_guard_ticks = {}\n\
             # Shared anti-spam click cooldown in milliseconds across NX GUIs (0..1000)\n\
             click_cooldown_ms = {}\n\n\
             [custom_vars]\n\
             # Custom static variables exposed as %nx_<key>% across connected modules\n\
             {custom_lines}",
            self.config_version,
            self.lang.as_str(),
            escape_toml_string(&self.prefix),
            self.join_welcome,
            self.vars_enabled,
            self.vars_refresh_ticks,
            self.timezone_offset_hours,
            escape_toml_string(&self.timezone_label),
            self.gui_preserve_cursor,
            self.gui_open_guard_ticks,
            self.gui_click_cooldown_ms,
        )
    }

    pub fn parse_into(&mut self, text: &str) {
        let mut section = String::new();
        let mut seen_custom = false;
        let mut parsed_custom = BTreeMap::new();
        for raw_line in text.lines() {
            let line = strip_inline_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_ascii_lowercase();
                if section == "custom_vars" {
                    seen_custom = true;
                }
                continue;
            }
            let Some((key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = raw_val.trim();
            if section == "custom_vars" {
                let norm = key.to_ascii_lowercase();
                if !norm.is_empty()
                    && norm.len() <= 32
                    && norm
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                    && parsed_custom.len() < 64
                {
                    parsed_custom.insert(norm, parse_toml_string(val));
                }
                continue;
            }
            match (section.as_str(), key) {
                ("general" | "", "config_version") => {
                    if let Ok(v) = val.parse::<u32>() {
                        self.config_version = v;
                    }
                }
                ("general" | "", "lang") => {
                    if let Some(lang) = Lang::parse(val) {
                        self.lang = lang;
                    }
                }
                ("general" | "", "prefix") => {
                    let parsed = parse_toml_string(val);
                    if !parsed.is_empty() && parsed.len() <= 128 {
                        self.prefix = parsed;
                    }
                }
                ("general" | "", "join_welcome") => {
                    if let Ok(v) = val.parse::<bool>() {
                        self.join_welcome = v;
                    }
                }
                ("vars", "enabled") => {
                    if let Ok(v) = val.parse::<bool>() {
                        self.vars_enabled = v;
                    }
                }
                ("vars", "refresh_ticks") => {
                    if let Ok(v) = val.parse::<u64>() {
                        self.vars_refresh_ticks = v.clamp(10, 200);
                    }
                }
                ("vars", "timezone_offset_hours") => {
                    if let Ok(v) = val.parse::<i32>() {
                        self.timezone_offset_hours = v.clamp(-12, 14);
                    }
                }
                ("vars", "timezone_label") => {
                    let parsed = parse_toml_string(val);
                    if parsed.len() <= 16 {
                        self.timezone_label = parsed;
                    }
                }
                ("gui", "preserve_cursor") => {
                    if let Ok(v) = val.parse::<bool>() {
                        self.gui_preserve_cursor = v;
                    }
                }
                ("gui", "open_guard_ticks") => {
                    if let Ok(v) = val.parse::<u64>() {
                        self.gui_open_guard_ticks = v.clamp(0, 20);
                    }
                }
                ("gui", "click_cooldown_ms") => {
                    if let Ok(v) = val.parse::<u64>() {
                        self.gui_click_cooldown_ms = v.clamp(0, 1000);
                    }
                }
                _ => {}
            }
        }
        if seen_custom {
            self.placeholders = parsed_custom;
        }
    }
}

pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("config.toml")
}

pub fn load_or_create_config(data_dir: &Path) -> Result<CoreConfig, String> {
    if !data_dir.as_os_str().is_empty()
        && !data_dir.exists()
        && let Err(err) = fs::create_dir_all(data_dir)
    {
        return Err(format!("failed to create data folder: {err}"));
    }
    let path = config_path(data_dir);
    let mut cfg = CoreConfig::default();
    if path.exists() {
        let content = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read config.toml: {err}"))?;
        cfg.config_version = 0;
        cfg.parse_into(&content);
        if cfg.config_version < CONFIG_VERSION {
            cfg.config_version = CONFIG_VERSION;
            atomic_write(&path, &cfg.to_toml())?;
        }
    } else {
        atomic_write(&path, &cfg.to_toml())?;
    }
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_config_roundtrip() {
        let mut cfg = CoreConfig::default();
        assert_eq!(cfg.lang, Lang::En);
        assert_eq!(cfg.prefix, "[NX]");
        assert!(cfg.vars_enabled);
        cfg.parse_into(
            "[general]\n\
             lang = \"id\"\n\
             prefix = \"[NX Suite]\"\n\
             join_welcome = true\n\
             [vars]\n\
             enabled = true\n\
             refresh_ticks = 5\n\
             timezone_offset_hours = 7\n\
             timezone_label = \"WIB\"\n\
             [custom_vars]\n\
             server_name = \"Demo SMP\"\n\
             discord = \"discord.gg/demo\"\n",
        );
        assert_eq!(cfg.lang, Lang::Id);
        assert_eq!(cfg.prefix, "[NX Suite]");
        assert!(cfg.join_welcome);
        assert_eq!(cfg.vars_refresh_ticks, 10);
        assert_eq!(cfg.timezone_offset_hours, 7);
        assert_eq!(cfg.timezone_label, "WIB");
        assert_eq!(cfg.placeholders.get("server_name").map(String::as_str), Some("Demo SMP"));
        assert_eq!(cfg.placeholders.get("discord").map(String::as_str), Some("discord.gg/demo"));

        let mut reparsed = CoreConfig::default();
        reparsed.parse_into(&cfg.to_toml());
        assert_eq!(reparsed.lang, Lang::Id);
        assert_eq!(reparsed.prefix, "[NX Suite]");
        assert!(reparsed.join_welcome);
        assert_eq!(reparsed.vars_refresh_ticks, 10);
        assert_eq!(reparsed.timezone_offset_hours, 7);
        assert_eq!(reparsed.timezone_label, "WIB");
        assert_eq!(reparsed.config_version, CONFIG_VERSION);
        assert_eq!(reparsed.placeholders.get("discord").map(String::as_str), Some("discord.gg/demo"));

        let mut escaped = CoreConfig::default();
        escaped.prefix = "[A\\B\"C\tD\nE\rF]".to_string();
        let mut reparsed_esc = CoreConfig::default();
        reparsed_esc.parse_into(&escaped.to_toml());
        assert_eq!(reparsed_esc.prefix, "[A\\B\"C\tD\nE\rF]");
    }

    #[test]
    fn strip_comments_and_literal_strings() {
        assert_eq!(
            strip_inline_comment(r##"prefix = "a \"# not comment\"" # real comment"##).trim(),
            r##"prefix = "a \"# not comment\"""##
        );
        assert_eq!(
            strip_inline_comment(r#"prefix = "end\\" # real comment"#).trim(),
            r#"prefix = "end\\""#
        );
        assert_eq!(
            strip_inline_comment(r#"path = 'C:\dir\#keep' # real comment"#).trim(),
            r#"path = 'C:\dir\#keep'"#
        );
        assert_eq!(parse_toml_string(r#"'C:\a\n\t\"b'"#), r#"C:\a\n\t\"b"#);
        assert_eq!(parse_toml_string(r#""line1\nline2\t\r\"\\""#), "line1\nline2\t\r\"\\");

        let mut cfg = CoreConfig::default();
        cfg.parse_into(
            "[general]\n\
             prefix = \"[A \\\"#1\\\"]\" # trailing\n\
             [custom_vars]\n\
             win_path = 'C:\\new\\test'\n",
        );
        assert_eq!(cfg.prefix, "[A \"#1\"]");
        assert_eq!(
            cfg.placeholders.get("win_path").map(String::as_str),
            Some(r"C:\new\test")
        );
    }
}
