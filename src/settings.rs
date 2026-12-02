//! Persistent settings stored as JSON in %APPDATA%\Purgo.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::Lang;
use crate::memory::Area;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkey {
    pub enabled: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// "A".."Z", "0".."9", "F1".."F12"
    pub key: String,
}

impl Default for Hotkey {
    fn default() -> Self {
        Hotkey { enabled: true, ctrl: true, alt: true, shift: false, win: false, key: "M".into() }
    }
}

impl Hotkey {
    pub fn display(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl { parts.push("Ctrl"); }
        if self.alt { parts.push("Alt"); }
        if self.shift { parts.push("Shift"); }
        if self.win { parts.push("Win"); }
        parts.push(&self.key);
        parts.join(" + ")
    }

    pub fn vk(&self) -> Option<u32> {
        let k = self.key.trim().to_uppercase();
        if k.len() == 1 {
            let c = k.as_bytes()[0];
            if c.is_ascii_uppercase() || c.is_ascii_digit() {
                return Some(c as u32);
            }
        }
        if let Some(n) = k.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
            && (1..=12).contains(&n) {
                return Some(0x70 + n - 1); // VK_F1..
            }
        None
    }

    pub fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }

    pub fn all_keys() -> Vec<String> {
        let mut v: Vec<String> = ('A'..='Z').map(|c| c.to_string()).collect();
        v.extend(('0'..='9').map(|c| c.to_string()));
        v.extend((1..=12).map(|n| format!("F{n}")));
        v
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub areas: Vec<Area>,
    /// Hours between scheduled optimizations, 0 = off.
    pub auto_interval_hours: u32,
    /// Optimize when free physical memory drops below this percentage, 0 = off.
    pub auto_low_memory_pct: u32,
    /// Minimum minutes between two low-memory optimizations (prevents optimize loops).
    pub low_memory_cooldown_min: u32,
    pub hotkey: Hotkey,
    pub exclusions: Vec<String>,
    pub always_on_top: bool,
    pub close_after_optimization: bool,
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub run_on_low_priority: bool,
    pub show_notifications: bool,
    pub optimize_on_middle_click: bool,
    pub tray_show_usage: bool,
    pub tray_warning_level: u32,
    pub tray_danger_level: u32,
    pub show_virtual_memory: bool,
    pub tray_colors: TrayColors,
    pub compact: bool,
    pub theme: Theme,
    pub language: Lang,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TrayColors {
    pub normal: [u8; 3],
    pub warning: [u8; 3],
    pub danger: [u8; 3],
    pub text: [u8; 3],
}

impl Default for TrayColors {
    fn default() -> Self {
        TrayColors { normal: [13, 148, 136], warning: [234, 140, 0], danger: [220, 38, 38], text: [255, 255, 255] }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            areas: vec![
                Area::WorkingSet,
                Area::SystemFileCache,
                Area::ModifiedFileCache,
                Area::ModifiedPageList,
                Area::StandbyListLowPriority,
                Area::CombinedPageList,
                Area::RegistryCache,
            ],
            auto_interval_hours: 0,
            auto_low_memory_pct: 0,
            low_memory_cooldown_min: 5,
            hotkey: Hotkey::default(),
            exclusions: Vec::new(),
            always_on_top: false,
            close_after_optimization: false,
            close_to_tray: true,
            start_minimized: false,
            run_on_low_priority: false,
            show_notifications: true,
            optimize_on_middle_click: true,
            tray_show_usage: true,
            tray_warning_level: 80,
            tray_danger_level: 90,
            show_virtual_memory: true,
            tray_colors: TrayColors::default(),
            compact: false,
            theme: Theme::Dark,
            language: Lang::system_default(),
        }
    }
}

static DATA_DIR_OVERRIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Used by the service (runs as SYSTEM) to share the user's settings folder.
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR_OVERRIDE.set(dir);
}

pub fn data_dir() -> PathBuf {
    let dir = DATA_DIR_OVERRIDE.get().cloned().unwrap_or_else(|| {
        let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        base.join("Purgo")
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

fn path() -> PathBuf {
    settings_path()
}

impl Settings {
    /// Loads settings; a corrupt file is backed up and replaced with defaults instead of crashing.
    pub fn load() -> Settings {
        let p = path();
        let Ok(text) = std::fs::read_to_string(&p) else {
            return Settings::default();
        };
        // Notepad and PowerShell may save UTF-8 with a BOM, which serde_json rejects.
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        match serde_json::from_str::<Settings>(text) {
            Ok(mut s) => {
                s.sanitize();
                s
            }
            Err(e) => {
                crate::log::warn(&format!("settings file is corrupt ({e}); using defaults"));
                let _ = std::fs::rename(&p, p.with_extension("json.bak"));
                Settings::default()
            }
        }
    }

    /// Atomic save: write to a temp file, then rename over the old one.
    pub fn save(&self) {
        let p = path();
        let tmp = p.with_extension("json.tmp");
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&tmp, json).and_then(|_| std::fs::rename(&tmp, &p)) {
                    crate::log::error(&format!("cannot save settings: {e}"));
                }
            }
            Err(e) => crate::log::error(&format!("cannot serialize settings: {e}")),
        }
    }

    pub fn sanitize(&mut self) {
        self.auto_interval_hours = self.auto_interval_hours.min(24);
        self.auto_low_memory_pct = self.auto_low_memory_pct.min(90);
        self.low_memory_cooldown_min = self.low_memory_cooldown_min.clamp(1, 120);
        self.tray_warning_level = self.tray_warning_level.clamp(1, 100);
        self.tray_danger_level = self.tray_danger_level.clamp(self.tray_warning_level, 100);
        let mut seen = std::collections::HashSet::new();
        self.areas.retain(|a| seen.insert(*a));
        let mut seen = std::collections::HashSet::new();
        self.exclusions.retain(|e| !e.trim().is_empty() && seen.insert(crate::memory::normalize_process_name(e)));
        if self.hotkey.vk().is_none() {
            self.hotkey.key = "M".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkey_vk() {
        let mut h = Hotkey::default();
        assert_eq!(h.vk(), Some('M' as u32));
        h.key = "F5".into();
        assert_eq!(h.vk(), Some(0x74));
        h.key = "F13".into();
        assert_eq!(h.vk(), None);
    }

    #[test]
    fn sanitize_fixes_bad_values() {
        let mut s = Settings::default();
        s.tray_warning_level = 95;
        s.tray_danger_level = 50;
        s.auto_interval_hours = 99;
        s.exclusions = vec!["Game.exe".into(), "game".into(), " ".into()];
        s.areas.push(crate::memory::Area::WorkingSet);
        s.sanitize();
        assert!(s.tray_danger_level >= s.tray_warning_level);
        assert_eq!(s.auto_interval_hours, 24);
        assert_eq!(s.exclusions, vec!["Game.exe".to_string()]);
        assert_eq!(s.areas.iter().filter(|a| **a == crate::memory::Area::WorkingSet).count(), 1);
    }

    #[test]
    fn roundtrip_and_partial_json() {
        let s = Settings::default();
        let j = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&j).unwrap(), s);
        // older/partial files still load thanks to #[serde(default)]
        let p: Settings = serde_json::from_str(r#"{"always_on_top": true}"#).unwrap();
        assert!(p.always_on_top);
    }

    #[test]
    fn load_accepts_utf8_bom() {
        let dir = std::env::temp_dir().join(format!("purgo-bom-test-{}", std::process::id()));
        set_data_dir(dir.clone());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "\u{feff}{\"compact\": true}").unwrap();
        assert!(Settings::load().compact);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
