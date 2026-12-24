use std::fs;
use std::path::{Path, PathBuf};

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
        match strip_quotes(raw).to_ascii_lowercase().as_str() {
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

fn strip_quotes(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    for (idx, ch) in line.char_indices() {
        match ch {
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

fn unescape_toml_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('"') => out.push('"'),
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
    pub lang: Lang,
    pub prefix: String,
    pub join_welcome: bool,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            lang: Lang::En,
            prefix: "[NX]".to_string(),
            join_welcome: false,
        }
    }
}

impl CoreConfig {
    pub fn to_toml(&self) -> String {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            "# NXCore configuration by JustSEMI\n\
             # Run /nx reload after editing this file.\n\
             \n\
             [general]\n\
             # Language: \"en\" (English, default) or \"id\" (Indonesian)\n\
             lang = \"{}\"\n\
             # Suite prefix shown in /nx messages\n\
             prefix = \"{}\"\n\
             # Show a one-line welcome listing active NX modules when players join\n\
             join_welcome = {}\n",
            self.lang.as_str(),
            esc(&self.prefix),
            self.join_welcome,
        )
    }

    pub fn parse_into(&mut self, text: &str) {
        for raw_line in text.lines() {
            let line = strip_inline_comment(raw_line).trim();
            if line.is_empty() || (line.starts_with('[') && line.ends_with(']')) {
                continue;
            }
            let Some((key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let val = raw_val.trim();
            match key {
                "lang" => {
                    if let Some(lang) = Lang::parse(val) {
                        self.lang = lang;
                    }
                }
                "prefix" => {
                    let parsed = unescape_toml_string(&strip_quotes(val));
                    if !parsed.is_empty() && parsed.len() <= 24 {
                        self.prefix = parsed;
                    }
                }
                "join_welcome" => {
                    if let Ok(v) = val.parse::<bool>() {
                        self.join_welcome = v;
                    }
                }
                _ => {}
            }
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
        cfg.parse_into(&content);
    } else {
        fs::write(&path, cfg.to_toml())
            .map_err(|err| format!("failed to write config.toml: {err}"))?;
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
        cfg.parse_into(
            "[general]\n\
             lang = \"id\"\n\
             prefix = \"[NX Suite]\"\n\
             join_welcome = true\n",
        );
        assert_eq!(cfg.lang, Lang::Id);
        assert_eq!(cfg.prefix, "[NX Suite]");
        assert!(cfg.join_welcome);

        let mut reparsed = CoreConfig::default();
        reparsed.parse_into(&cfg.to_toml());
        assert_eq!(reparsed.lang, Lang::Id);
        assert_eq!(reparsed.prefix, "[NX Suite]");
        assert!(reparsed.join_welcome);

        let mut escaped = CoreConfig::default();
        escaped.prefix = "[A\\B\"C]".to_string();
        let mut reparsed_esc = CoreConfig::default();
        reparsed_esc.parse_into(&escaped.to_toml());
        assert_eq!(reparsed_esc.prefix, "[A\\B\"C]");
    }
}
