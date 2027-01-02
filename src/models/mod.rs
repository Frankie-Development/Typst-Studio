// SPDX-License-Identifier: GPL-3.0-only

#![allow(dead_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    LocalUser,
    Team,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeamRole {
    Owner,
    Editor,
    Viewer,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamMember {
    pub id: String,
    pub name: String,
    pub role: TeamRole,
    #[serde(default)]
    pub email: Option<String>,
}

/// Espacio de trabajo de un usuario local o un Team (preparado para futura sincronización).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    #[serde(default = "default_account_color")]
    pub color_hex: String,
    #[serde(default)]
    pub icon_name: Option<String>,
    #[serde(default)]
    pub members: Vec<TeamMember>,
    #[serde(default)]
    pub sync_id: Option<String>,
    pub created_unix: u64,
}

fn default_account_color() -> String {
    "#3B82F6".to_string()
}

impl Account {
    pub fn initials(&self) -> String {
        let mut chars = self
            .name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        if chars.is_empty() {
            chars.push('?');
        }
        chars
    }
}

/// Carpeta virtual para organizar proyectos dentro de una cuenta o team.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub created_unix: u64,
    pub updated_unix: u64,
}

/// Efecto no destructivo aplicado en tiempo de compilación sobre una imagen del proyecto.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ImageFxRule {
    /// Convierte fondo blanco/claro a alfa real equivalente a Multiply.
    RemoveWhiteBg {
        #[serde(default = "default_white_threshold")]
        threshold: u8,
        #[serde(default = "default_trim_transparent")]
        trim: bool,
    },
    /// Hornea opacidad real en el canal alfa (0..=100 %) para marcas de agua.
    Watermark {
        #[serde(default = "default_watermark_opacity")]
        opacity_pct: u8,
        #[serde(default = "default_remove_white_watermark")]
        remove_white_bg: bool,
        #[serde(default = "default_white_threshold")]
        threshold: u8,
    },
}

fn default_white_threshold() -> u8 {
    235
}

fn default_trim_transparent() -> bool {
    true
}

fn default_watermark_opacity() -> u8 {
    8
}

fn default_remove_white_watermark() -> bool {
    true
}

impl ImageFxRule {
    pub fn default_remove_white() -> Self {
        Self::RemoveWhiteBg {
            threshold: default_white_threshold(),
            trim: default_trim_transparent(),
        }
    }

    pub fn default_watermark() -> Self {
        Self::Watermark {
            opacity_pct: default_watermark_opacity(),
            remove_white_bg: default_remove_white_watermark(),
            threshold: 245,
        }
    }

    pub fn short_badge(&self) -> String {
        match self {
            Self::RemoveWhiteBg { .. } => "fx".to_string(),
            Self::Watermark { opacity_pct, .. } => format!("{opacity_pct}%"),
        }
    }
}

/// Metadatos de un proyecto Typst multifichero.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMeta {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default = "default_main_file")]
    pub main_file: String,
    #[serde(default)]
    pub template_id: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub image_fx: BTreeMap<String, ImageFxRule>,
    pub created_unix: u64,
    pub updated_unix: u64,
}

fn default_main_file() -> String {
    "main.typ".to_string()
}

/// Índice persistido por cada usuario o team (`accounts/<id>/index.json`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountIndex {
    #[serde(default)]
    pub folders: Vec<Folder>,
    #[serde(default)]
    pub projects: Vec<ProjectMeta>,
}

/// Entrada de archivo o subcarpeta dentro de `projects/<id>/files/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectFileEntry {
    /// Ruta relativa normalizada con `/` respecto a la raíz del proyecto.
    pub rel_path: String,
    pub name: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub modified_unix: u64,
}

impl ProjectFileEntry {
    pub fn is_typst(&self) -> bool {
        !self.is_dir
            && self
                .name
                .rsplit_once('.')
                .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("typ"))
    }
}

/// Metadatos de una plantilla reutilizable almacenada en `templates/index.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateMeta {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_template_category")]
    pub category: String,
    #[serde(default = "default_main_file")]
    pub main_file: String,
    #[serde(default)]
    pub is_builtin: bool,
    pub created_unix: u64,
}

fn default_template_category() -> String {
    "General".to_string()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectSort {
    #[default]
    LastModified,
    Name,
    Created,
}
