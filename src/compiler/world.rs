// SPDX-License-Identifier: GPL-3.0-only

use super::image_fx::ImageFxCache;
use super::universe::user_agent;
use crate::models::ImageFxRule;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::datetime::Time;
use typst_kit::downloader::SystemDownloader;
use typst_kit::fonts::FontStore;
use typst_kit::packages::SystemPackages;
use typst_syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};

/// Recursos compartidos entre compilaciones (fuentes del sistema + embebidas, librería estándar,
/// caché de imágenes procesadas de forma no destructiva y gestor de paquetes de Typst Universe).
/// Se construye una sola vez dentro del hilo `TypstWorker` para no bloquear la UI al iniciar.
pub struct SharedCompilerEnv {
    pub library: LazyHash<Library>,
    pub fonts: FontStore,
    pub image_fx_cache: ImageFxCache,
    pub packages: SystemPackages,
}

impl SharedCompilerEnv {
    pub fn build() -> Self {
        let mut fonts = FontStore::new();
        fonts.extend(typst_kit::fonts::system());
        fonts.extend(typst_kit::fonts::embedded());
        Self {
            library: LazyHash::new(Library::default()),
            fonts,
            image_fx_cache: ImageFxCache::default(),
            packages: SystemPackages::new(SystemDownloader::new(user_agent())),
        }
    }
}

/// Implementación de `typst::World` para un proyecto local multifichero de Typst Studio.
/// Soporta buffers en memoria (`overrides`) para vista previa en tiempo real sin obligar
/// a escribir a disco en cada pulsación de tecla, y efectos no destructivos por archivo (`image_fx`).
pub struct StudioWorld {
    env: Arc<SharedCompilerEnv>,
    root_dir: PathBuf,
    main_id: FileId,
    /// Mapa de ruta normalizada (ej. "main.typ" o "secciones/intro.typ") -> texto en memoria.
    overrides: HashMap<String, String>,
    /// Reglas no destructivas por archivo de imagen (`rel_path -> ImageFxRule`).
    image_fx: BTreeMap<String, ImageFxRule>,
    time: Time,
}

impl StudioWorld {
    pub fn new(
        env: Arc<SharedCompilerEnv>,
        root_dir: PathBuf,
        main_rel_path: &str,
        overrides: HashMap<String, String>,
        image_fx: BTreeMap<String, ImageFxRule>,
    ) -> Result<Self, String> {
        let clean_main = normalize_vpath(main_rel_path);
        let vpath = VirtualPath::new(&clean_main)
            .map_err(|e| format!("Ruta de archivo principal inválida '{main_rel_path}': {e:?}"))?;
        let main_id = RootedPath::new(VirtualRoot::Project, vpath).intern();

        let mut norm_overrides = HashMap::with_capacity(overrides.len());
        for (k, v) in overrides {
            norm_overrides.insert(normalize_vpath(&k), v);
        }

        let mut norm_fx = BTreeMap::new();
        for (k, v) in image_fx {
            norm_fx.insert(normalize_vpath(&k), v);
        }

        Ok(Self {
            env,
            root_dir,
            main_id,
            overrides: norm_overrides,
            image_fx: norm_fx,
            time: Time::system(),
        })
    }

    pub fn lookup_override(&self, id: FileId) -> Option<&str> {
        if *id.root() != VirtualRoot::Project {
            return None;
        }
        let key = id
            .vpath()
            .get_with_slash()
            .trim_start_matches('/')
            .to_string();
        self.overrides.get(&key).map(String::as_str)
    }
}

impl World for StudioWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.env.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.env.fonts.book()
    }

    fn main(&self) -> FileId {
        self.main_id
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if let Some(text) = self.lookup_override(id) {
            return Ok(Source::new(id, text.to_string()));
        }

        let bytes = self.file(id)?;
        let text = std::str::from_utf8(bytes.as_slice())
            .map_err(|_| FileError::InvalidUtf8)?
            .trim_start_matches('\u{feff}')
            .to_string();
        Ok(Source::new(id, text))
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(text) = self.lookup_override(id) {
            return Ok(Bytes::from_string(text.to_string()));
        }

        match id.root() {
            VirtualRoot::Project => {
                let path = id
                    .vpath()
                    .realize(&self.root_dir)
                    .map_err(|_| FileError::AccessDenied)?;
                let key = id
                    .vpath()
                    .get_with_slash()
                    .trim_start_matches('/');
                if let Some(rule) = self.image_fx.get(key) {
                    return self
                        .env
                        .image_fx_cache
                        .get_or_process(&path, rule)
                        .map_err(|e| FileError::Other(Some(e.to_string().into())));
                }
                let data = std::fs::read(&path).map_err(|e| FileError::from_io(e, &path))?;
                Ok(Bytes::new(data))
            }
            VirtualRoot::Package(spec) => {
                let root = self
                    .env
                    .packages
                    .obtain(spec)
                    .map_err(FileError::Package)?;
                root.load(id.vpath())
            }
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.env.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.time.today(offset)
    }
}

pub fn normalize_vpath(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_string()
}
