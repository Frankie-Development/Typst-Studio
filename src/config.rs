// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use studio_ui::{
    SidebarOverflowMode, StudioLang, ThemeSettings, UpdateInstallMode, WindowChromeStyle,
    WindowPlacement,
};

/// Motor de compilación Typst embebido en el ejecutable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypstEngine {
    /// Motor oficial de Typst 0.15.1 (crates.io).
    #[default]
    Official,
    /// Fork de HectorZaGa (rama `image-blend-modes`, soporte de blend modes en imágenes).
    Fork,
}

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
    /// Carpeta personalizada donde se guardan las cuentas, proyectos y versiones.
    /// Si es `None`, se usa la ubicación heredada (si existe y es escribible) o
    /// `%USERPROFILE%\Documents\Typst Studio`.
    #[serde(default)]
    pub projects_dir: Option<String>,
    /// Motor de compilación Typst activo (`Official` o `Fork`).
    #[serde(default)]
    pub typst_engine: TypstEngine,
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
            projects_dir: None,
            typst_engine: TypstEngine::Official,
        }
    }
}

fn is_dir_writable(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(format!(".typst_studio_probe_{}", std::process::id()));
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn user_app_data_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.trim().is_empty()
        {
            return PathBuf::from(appdata).join("Typst Studio");
        }
        if let Ok(profile) = std::env::var("USERPROFILE")
            && !profile.trim().is_empty()
        {
            return PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("Typst Studio");
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("typst-studio");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home).join(".config").join("typst-studio");
        }
    }
    PathBuf::from(".")
}

impl AppConfig {
    pub fn exe_dir() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// Directorio para `config.json` y `updater_state.json`.
    /// Respeta instalaciones portables previas si la carpeta del ejecutable ya contiene datos
    /// y tiene permisos de escritura; en instalaciones de sistema (`Program Files`) usa `%APPDATA%\Typst Studio`
    /// para evitar errores `os error 5 (Acceso denegado)`.
    pub fn base_dir() -> PathBuf {
        let exe = Self::exe_dir();
        let has_legacy = exe.join("config.json").is_file() || exe.join("workspace_data").is_dir();
        if has_legacy && is_dir_writable(&exe) {
            return exe;
        }
        let dir = user_app_data_dir();
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// Ruta por defecto de proyectos para nuevas instalaciones (`%USERPROFILE%\Documents\Typst Studio`).
    pub fn default_projects_dir() -> PathBuf {
        #[cfg(windows)]
        {
            if let Ok(profile) = std::env::var("USERPROFILE")
                && !profile.trim().is_empty()
            {
                return PathBuf::from(profile)
                    .join("Documents")
                    .join("Typst Studio");
            }
        }
        #[cfg(not(windows))]
        {
            if let Ok(home) = std::env::var("HOME")
                && !home.trim().is_empty()
            {
                return PathBuf::from(home).join("Documents").join("Typst Studio");
            }
        }
        Self::base_dir().join("workspace_data")
    }

    /// Ruta heredada (`<exe_dir>/workspace_data`) si existe y tiene permisos de escritura.
    pub fn legacy_projects_dir() -> Option<PathBuf> {
        let legacy = Self::exe_dir().join("workspace_data");
        if legacy.is_dir() && is_dir_writable(&legacy) {
            Some(legacy)
        } else {
            None
        }
    }

    /// Resuelve la carpeta efectiva de proyectos respetando:
    /// 1. Ruta personalizada guardada en `config.json`.
    /// 2. Ubicación heredada (`<exe_dir>/workspace_data`) si existe y es escribible.
    /// 3. `%USERPROFILE%\Documents\Typst Studio` por defecto.
    pub fn resolved_projects_dir(&self) -> PathBuf {
        if let Some(ref custom) = self.projects_dir {
            let trimmed = custom.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        if let Some(legacy) = Self::legacy_projects_dir() {
            return legacy;
        }
        Self::default_projects_dir()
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
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}
