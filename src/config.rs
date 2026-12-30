//! ~/.config/calcpad/config.toml

use crate::engine::format::NumberFormat;
use crate::storage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    Dark,
    Light,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub theme: ThemeChoice,
    pub font_size: f32,
    /// Path to a .ttf or .otf file; empty for the built-in font.
    pub font_file: String,
    pub always_on_top: bool,
    pub show_sidebar: bool,
    /// Download exchange rates.
    pub fetch_rates: bool,
    pub disabled_plugins: Vec<String>,
    pub numbers: NumberFormat,
    pub colors: Colors,
    /// name = "definition", e.g. sprint = "2 weeks"
    pub units: BTreeMap<String, String>,
}

/// Overrides for the theme's colours, as "#rrggbb".
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colors {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
}

pub const FONT_SIZES: std::ops::RangeInclusive<f32> = 9.0..=40.0;

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: ThemeChoice::Dark,
            font_size: 16.0,
            font_file: String::new(),
            always_on_top: false,
            show_sidebar: true,
            fetch_rates: true,
            disabled_plugins: Vec::new(),
            numbers: NumberFormat::default(),
            colors: Colors::default(),
            units: BTreeMap::new(),
        }
    }
}

impl Config {
    /// Falls back to defaults when the file is unreadable, and says why.
    /// The bad file is copied to config.toml.bak so saving settings can't lose it.
    pub fn load(dir: &Path) -> (Config, Option<String>) {
        let path = dir.join("config.toml");
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Config::default(), None),
            Err(e) => return (Config::default(), Some(format!("Can't read config.toml: {e}"))),
        };
        match toml::from_str::<Config>(&text) {
            Ok(mut c) => {
                c.font_size = if c.font_size.is_finite() { c.font_size.clamp(*FONT_SIZES.start(), *FONT_SIZES.end()) } else { 16.0 };
                (c, None)
            }
            Err(e) => {
                let _ = std::fs::copy(&path, dir.join("config.toml.bak"));
                let message = format!("config.toml has an error, using defaults (copy kept as config.toml.bak): {}", e.message());
                (Config::default(), Some(message))
            }
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        storage::write_atomic(&dir.join("config.toml"), &text).map_err(|e| format!("Can't save settings: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_corrupt_file() {
        let dir = std::env::temp_dir().join(format!("calcpad-config-{}", std::process::id()));
        assert_eq!(Config::load(&dir), (Config::default(), None));
        let mut c = Config { font_size: 20.0, ..Default::default() };
        c.units.insert("sprint".into(), "2 weeks".into());
        c.colors.accent = Some("#ff8800".into());
        c.save(&dir).unwrap();
        assert_eq!(Config::load(&dir), (c, None));
        std::fs::write(dir.join("config.toml"), "font_size = [broken").unwrap();
        let (c, error) = Config::load(&dir);
        assert_eq!(c, Config::default());
        assert!(error.is_some() && dir.join("config.toml.bak").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
