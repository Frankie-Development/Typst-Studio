// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use studio_ui::{
    SidebarOverflowMode, StudioLang, ThemeSettings, UpdateInstallMode, WindowChromeStyle,
    WindowPlacement,
};

fn default_update_install_mode() -> UpdateInstallMode {
    UpdateInstallMode::BackgroundOnExit
}

fn default_split_ratio() -> f32 {
    0.50
}

fn default_files_split_ratio() -> f32 {
    0.40
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub theme: ThemeSettings,
    #[serde(default = "StudioLang::from_system")]
    pub lang: StudioLang,
    #[serde(default)]
    pub chrome_style: WindowChromeStyle,
    #[serde(default)]
    pub sidebar_overflow_mode: SidebarOverflowMode,
    #[serde(default)]
    pub options_sidebar_compact: bool,
    #[serde(default)]
    pub window: WindowPlacement,
    #[serde(default = "default_split_ratio")]
    pub split_ratio: f32,
    #[serde(default = "default_files_split_ratio")]
    pub files_split_ratio: f32,
    #[serde(default)]
    pub editor_word_wrap: bool,
    #[serde(default)]
    pub preview_page_mode: studio_ui::widgets::DocumentPreviewMode,
    #[serde(default)]
    pub last_account_id: Option<String>,
    #[serde(default)]
    pub last_project_id: Option<String>,
    #[serde(default = "default_update_install_mode")]
    pub update_install_mode: UpdateInstallMode,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeSettings::default(),
            lang: StudioLang::from_system(),
            chrome_style: WindowChromeStyle::Auto,
            sidebar_overflow_mode: SidebarOverflowMode::Chevrons,
            options_sidebar_compact: false,
            window: WindowPlacement::default(),
            split_ratio: default_split_ratio(),
            files_split_ratio: default_files_split_ratio(),
            editor_word_wrap: false,
            preview_page_mode: studio_ui::widgets::DocumentPreviewMode::Light,
            last_account_id: None,
            last_project_id: None,
            update_install_mode: default_update_install_mode(),
        }
    }
}

impl AppConfig {
    pub fn base_dir() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn config_path() -> PathBuf {
        Self::base_dir().join("config.json")
    }

    pub fn updater_state_path() -> PathBuf {
        Self::base_dir().join("updater_state.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(cfg) = serde_json::from_str::<Self>(&raw)
        {
            return cfg;
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}
