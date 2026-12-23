use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Uz,
    En,
    Ru,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub language: Language,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            language: Language::Uz,
        }
    }
}

pub fn settings_file_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    base.join("system_manager").join("settings.conf")
}

pub fn load_settings() -> AppSettings {
    load_settings_at(&settings_file_path())
}

pub fn load_settings_at(path: &Path) -> AppSettings {
    let mut settings = AppSettings::default();
    let Ok(content) = fs::read_to_string(path) else {
        return settings;
    };

    for line in content.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        match k.trim() {
            "theme" => {
                settings.theme = match v.trim() {
                    "light" => ThemeMode::Light,
                    _ => ThemeMode::Dark,
                };
            }
            "language" => {
                settings.language = match v.trim() {
                    "uz" => Language::Uz,
                    "ru" => Language::Ru,
                    _ => Language::En,
                };
            }
            _ => {}
        }
    }
    settings
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    save_settings_at(&settings_file_path(), settings)
}

pub fn save_settings_at(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {}", e))?;
    }
    let theme_str = match settings.theme {
        ThemeMode::Dark => "dark",
        ThemeMode::Light => "light",
    };
    let lang_str = match settings.language {
        Language::Uz => "uz",
        Language::En => "en",
        Language::Ru => "ru",
    };
    let body = format!("theme={}\nlanguage={}\n", theme_str, lang_str);
    fs::write(path, body).map_err(|e| format!("Failed to save settings: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_settings_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("sysmgr_set_{}.conf", std::process::id()));
        let _ = fs::remove_file(&tmp);

        let s = AppSettings {
            theme: ThemeMode::Light,
            language: Language::Ru,
        };
        save_settings_at(&tmp, &s).unwrap();
        let loaded = load_settings_at(&tmp);
        assert_eq!(loaded, s);

        let _ = fs::remove_file(&tmp);
    }
}
