// SPDX-License-Identifier: GPL-3.0-only

//! Cliente ligero para **Typst Universe** (`@preview/...`) apoyado en `typst-kit`:
//! - Usa `UniversePackages` y `SystemDownloader` para obtener el índice oficial y cachearlo localmente.
//! - Filtra y ordena paquetes con plantilla (`template`), manteniendo la última versión por paquete.
//! - Descarga miniaturas `.webp` bajo demanda en `workspace_data/universe_cache/thumbs/`.
//! - Inicializa un proyecto local copiando la carpeta `template.path` desde `SystemPackages::obtain`.

use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime};
use typst_kit::downloader::{Downloader, SystemDownloader};
use typst_kit::packages::{SystemPackages, UniversePackages};
use typst_syntax::package::{PackageSpec, PackageVersion};

const INDEX_CACHE_TTL_SECS: u64 = 6 * 3600;

#[derive(Clone, Debug)]
pub struct UniverseTemplate {
    pub name: String,
    pub version: String,
    pub description: String,
    pub authors: Vec<String>,
    pub categories: Vec<String>,
    pub license: Option<String>,
    pub template_path: String,
    pub entrypoint: String,
    pub has_thumbnail: bool,
}

impl UniverseTemplate {
    pub fn spec_label(&self) -> String {
        format!("@{}/{}:{}", UniversePackages::NAMESPACE, self.name, self.version)
    }

    pub fn primary_category(&self) -> &str {
        self.categories
            .first()
            .map(String::as_str)
            .unwrap_or("Universe")
    }

    pub fn thumb_cache_key(&self, small: bool) -> String {
        if small {
            format!("uni_s_{}_{}", self.name, self.version)
        } else {
            format!("uni_l_{}_{}", self.name, self.version)
        }
    }

    pub fn thumb_file_name(&self, small: bool) -> String {
        if small {
            format!("{}-{}-small.webp", self.name, self.version)
        } else {
            format!("{}-{}.webp", self.name, self.version)
        }
    }
}

#[derive(Deserialize)]
struct RawUniversePackage {
    name: String,
    version: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    authors: Vec<String>,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default)]
    template: Option<RawUniverseTemplate>,
}

#[derive(Deserialize)]
struct RawUniverseTemplate {
    path: String,
    entrypoint: String,
    #[serde(default)]
    thumbnail: Option<String>,
}

pub fn user_agent() -> String {
    format!("typst-studio/{}", env!("CARGO_PKG_VERSION"))
}

fn registry_base_url() -> String {
    let uni = UniversePackages::new(SystemDownloader::new(user_agent()));
    format!("{}/{}", uni.url().trim_end_matches('/'), UniversePackages::NAMESPACE)
}

pub fn universe_cache_dir(workspace_root: &Path) -> PathBuf {
    workspace_root.join("universe_cache")
}

pub fn universe_thumb_path(workspace_root: &Path, tpl: &UniverseTemplate, small: bool) -> PathBuf {
    universe_cache_dir(workspace_root)
        .join("thumbs")
        .join(tpl.thumb_file_name(small))
}

/// Descarga (o lee de caché) el catálogo de plantillas oficiales de Typst Universe en hilo secundario.
pub fn spawn_fetch_universe_templates(
    workspace_root: PathBuf,
    force_refresh: bool,
    repaint_ctx: egui::Context,
) -> Receiver<Result<Vec<UniverseTemplate>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("typst-universe-index".to_string())
        .spawn(move || {
            let res = fetch_universe_templates_blocking(&workspace_root, force_refresh);
            let _ = tx.send(res);
            repaint_ctx.request_repaint();
        })
        .expect("No se pudo iniciar el hilo de Typst Universe");
    rx
}

fn fetch_universe_templates_blocking(
    workspace_root: &Path,
    force_refresh: bool,
) -> Result<Vec<UniverseTemplate>, String> {
    let cache_dir = universe_cache_dir(workspace_root);
    let _ = std::fs::create_dir_all(&cache_dir);
    let index_path = cache_dir.join("index.json");

    let mut raw_bytes: Option<Vec<u8>> = None;

    if !force_refresh
        && let Ok(meta) = std::fs::metadata(&index_path)
        && let Ok(modified) = meta.modified()
        && let Ok(age) = SystemTime::now().duration_since(modified)
        && age < Duration::from_secs(INDEX_CACHE_TTL_SECS)
        && let Ok(bytes) = std::fs::read(&index_path)
    {
        raw_bytes = Some(bytes);
    }

    if raw_bytes.is_none() {
        let index_url = format!("{}/index.json", registry_base_url());
        let downloader = SystemDownloader::new(user_agent());
        match downloader.download(&"universe-index", &index_url) {
            Ok(bytes) => {
                let _ = std::fs::write(&index_path, &bytes);
                raw_bytes = Some(bytes);
            }
            Err(err) => {
                if let Ok(cached) = std::fs::read(&index_path) {
                    raw_bytes = Some(cached);
                } else {
                    return Err(format!("No se pudo conectar con Typst Universe: {err}"));
                }
            }
        }
    }

    let bytes = raw_bytes.ok_or_else(|| "Índice de Typst Universe vacío".to_string())?;
    parse_universe_templates(&bytes)
}

fn parse_universe_templates(bytes: &[u8]) -> Result<Vec<UniverseTemplate>, String> {
    let packages: Vec<RawUniversePackage> =
        serde_json::from_slice(bytes).map_err(|e| format!("Índice de Universe inválido: {e}"))?;

    let mut latest_by_name: HashMap<String, (PackageVersion, UniverseTemplate)> = HashMap::new();
    for pkg in packages {
        let Some(tpl) = pkg.template else {
            continue;
        };
        let Ok(ver) = pkg.version.parse::<PackageVersion>() else {
            continue;
        };
        let entry = UniverseTemplate {
            name: pkg.name.clone(),
            version: pkg.version,
            description: pkg.description.unwrap_or_default(),
            authors: pkg.authors,
            categories: pkg.categories,
            license: pkg.license,
            template_path: tpl.path,
            entrypoint: tpl.entrypoint,
            has_thumbnail: tpl.thumbnail.is_some(),
        };

        let replace = match latest_by_name.get(&pkg.name) {
            Some((prev_ver, _)) => ver > *prev_ver,
            None => true,
        };
        if replace {
            latest_by_name.insert(pkg.name, (ver, entry));
        }
    }

    let mut list: Vec<UniverseTemplate> = latest_by_name.into_values().map(|(_, t)| t).collect();
    list.sort_by_key(|a| a.name.to_lowercase());
    Ok(list)
}

/// Descarga la miniatura `.webp` de una plantilla de Universe al caché local en segundo plano.
pub fn spawn_fetch_universe_thumb(
    workspace_root: PathBuf,
    tpl: UniverseTemplate,
    small: bool,
    repaint_ctx: egui::Context,
) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("typst-universe-thumb".to_string())
        .spawn(move || {
            let key = tpl.thumb_cache_key(small);
            let dst = universe_thumb_path(&workspace_root, &tpl, small);
            if !dst.is_file() {
                if let Some(parent) = dst.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let url = format!(
                    "{}/thumbnails/{}",
                    registry_base_url(),
                    tpl.thumb_file_name(small)
                );
                let downloader = SystemDownloader::new(user_agent());
                if let Ok(bytes) = downloader.download(&key, &url)
                    && !bytes.is_empty()
                {
                    let _ = std::fs::write(&dst, bytes);
                }
            }
            let _ = tx.send(key);
            repaint_ctx.request_repaint();
        })
        .expect("No se pudo iniciar hilo de miniatura Universe");
    rx
}

/// Resultado de inicializar un proyecto descargando una plantilla de Typst Universe.
pub struct UniverseInitResult {
    pub project_name: String,
    pub folder_id: Option<String>,
    pub entrypoint: String,
    pub staged_dir: PathBuf,
    pub thumb_path: Option<PathBuf>,
}

/// Descarga el paquete `@preview/<name>:<version>` usando `SystemPackages`, copia su carpeta
/// `template.path` a un directorio temporal listo para importarse como proyecto y devuelve el resultado.
pub fn spawn_prepare_universe_project(
    workspace_root: PathBuf,
    tpl: UniverseTemplate,
    project_name: String,
    folder_id: Option<String>,
    repaint_ctx: egui::Context,
) -> Receiver<Result<UniverseInitResult, String>> {
    let (tx, rx) = mpsc::channel();
    thread::Builder::new()
        .name("typst-universe-init".to_string())
        .spawn(move || {
            let res = prepare_universe_project_blocking(
                &workspace_root,
                &tpl,
                project_name,
                folder_id,
            );
            let _ = tx.send(res);
            repaint_ctx.request_repaint();
        })
        .expect("No se pudo iniciar hilo de inicialización Universe");
    rx
}

fn prepare_universe_project_blocking(
    workspace_root: &Path,
    tpl: &UniverseTemplate,
    project_name: String,
    folder_id: Option<String>,
) -> Result<UniverseInitResult, String> {
    let ver: PackageVersion = tpl
        .version
        .parse()
        .map_err(|e| format!("Versión inválida '{}': {e}", tpl.version))?;
    let spec = PackageSpec {
        namespace: UniversePackages::NAMESPACE.into(),
        name: tpl.name.clone().into(),
        version: ver,
    };

    let pkgs = SystemPackages::new(SystemDownloader::new(user_agent()));
    let root = pkgs
        .obtain(&spec)
        .map_err(|e| format!("No se pudo descargar {}: {e:?}", tpl.spec_label()))?;

    let tpl_src = if tpl.template_path.trim().is_empty() || tpl.template_path.trim() == "." {
        root.path().to_path_buf()
    } else {
        root.path().join(tpl.template_path.trim_start_matches('/'))
    };
    if !tpl_src.is_dir() {
        return Err(format!(
            "La plantilla '{}' no contiene la carpeta '{}'.",
            tpl.name, tpl.template_path
        ));
    }

    let staged_dir = std::env::temp_dir().join(format!(
        "typst_studio_uni_{}_{}",
        tpl.name,
        crate::storage::generate_id("stage")
    ));
    copy_dir_all(&tpl_src, &staged_dir)
        .map_err(|e| format!("No se pudieron copiar los archivos de la plantilla: {e}"))?;

    let small_thumb = universe_thumb_path(workspace_root, tpl, true);
    let large_thumb = universe_thumb_path(workspace_root, tpl, false);
    let thumb_path = if large_thumb.is_file() {
        Some(large_thumb)
    } else if small_thumb.is_file() {
        Some(small_thumb)
    } else {
        None
    };

    Ok(UniverseInitResult {
        project_name,
        folder_id,
        entrypoint: tpl.entrypoint.trim_start_matches('/').to_string(),
        staged_dir,
        thumb_path,
    })
}

fn copy_dir_all(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_universe_keeps_latest_template_version() {
        let sample = br#"[
            {"name":"charged-ieee","version":"0.1.2","description":"IEEE old","categories":["paper"],"template":{"path":"template","entrypoint":"main.typ"}},
            {"name":"charged-ieee","version":"0.1.4","description":"IEEE new","categories":["paper"],"template":{"path":"template","entrypoint":"main.typ","thumbnail":"thumb.png"}},
            {"name":"cetz","version":"0.3.2","description":"Drawing lib","categories":["visualization"]}
        ]"#;
        let list = parse_universe_templates(sample).expect("parse ok");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "charged-ieee");
        assert_eq!(list[0].version, "0.1.4");
        assert!(list[0].has_thumbnail);
    }
}
