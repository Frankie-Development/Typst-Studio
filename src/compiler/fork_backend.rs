// SPDX-License-Identifier: GPL-3.0-only

//! Backend embebido del fork `HectorZaGa/typst` (rama `image-blend-modes`),
//! compilado en paralelo con el motor oficial para alternar en vivo dentro del mismo `.exe`.

use super::image_fx::ImageFxCache;
use super::universe::user_agent;
use super::world::normalize_vpath;
use super::{
    extract_outline_from_text, DiagnosticSeverity, ExportFormat, OutlineItem, TypstDiagnostic,
    WorkerResponse,
};
use crate::models::ImageFxRule;
use crate::storage::thumbs::write_thumbnail_png;
use egui::ColorImage;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use typst_fork::diag::{FileError, FileResult, Severity, SourceDiagnostic};
use typst_fork::foundations::{Bytes, Datetime, Duration};
use typst_fork::model::Document;
use typst_fork::text::{Font, FontBook};
use typst_fork::utils::{LazyHash, Scalar};
use typst_fork::{Library, LibraryExt, World, WorldExt};
use typst_kit_fork::datetime::Time;
use typst_kit_fork::downloader::SystemDownloader;
use typst_kit_fork::fonts::FontStore;
use typst_kit_fork::packages::SystemPackages;
use typst_layout_fork::PagedDocument;
use typst_pdf_fork::PdfOptions;
use typst_render_fork::{PngFormat, PngFormatOptions, RenderOptions};
use typst_svg_fork::SvgOptions;
use typst_syntax_fork::{DiagSpanKind, FileId, RootedPath, Source, VirtualPath, VirtualRoot};

pub struct ForkCompilerEnv {
    pub library: LazyHash<Library>,
    pub fonts: FontStore,
    pub image_fx_cache: ImageFxCache,
    pub packages: SystemPackages,
}

impl ForkCompilerEnv {
    pub fn build() -> Self {
        let mut fonts = FontStore::new();
        fonts.extend(typst_kit_fork::fonts::system());
        fonts.extend(typst_kit_fork::fonts::embedded());
        let library = Library::builder([
            typst_pdf_fork::FORMAT,
            typst_svg_fork::FORMAT,
            typst_render_fork::FORMAT,
        ])
        .build();
        Self {
            library: LazyHash::new(library),
            fonts,
            image_fx_cache: ImageFxCache::default(),
            packages: SystemPackages::new(SystemDownloader::new(user_agent())),
        }
    }
}

pub struct ForkStudioWorld {
    env: Arc<ForkCompilerEnv>,
    root_dir: PathBuf,
    main_id: FileId,
    overrides: HashMap<String, String>,
    image_fx: BTreeMap<String, ImageFxRule>,
    time: Time,
}

impl ForkStudioWorld {
    pub fn new(
        env: Arc<ForkCompilerEnv>,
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

    fn lookup_override(&self, id: FileId) -> Option<&str> {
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

impl World for ForkStudioWorld {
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
                        .map(|b| Bytes::new(b.as_slice().to_vec()))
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

#[allow(clippy::too_many_arguments)]
pub fn compile_preview_fork(
    env: &Arc<ForkCompilerEnv>,
    seq: u64,
    root_dir: PathBuf,
    main_file: String,
    overrides: HashMap<String, String>,
    image_fx: BTreeMap<String, ImageFxRule>,
    pixel_per_pt: f32,
    need_raster_pages: bool,
    thumb_path: Option<PathBuf>,
    res_tx: &Sender<WorkerResponse>,
    repaint_ctx: &egui::Context,
) {
    let started = std::time::Instant::now();
    let world = match ForkStudioWorld::new(
        Arc::clone(env),
        root_dir,
        &main_file,
        overrides,
        image_fx,
    ) {
        Ok(w) => w,
        Err(msg) => {
            let _ = res_tx.send(WorkerResponse::CompileFailed {
                seq,
                diagnostics: vec![TypstDiagnostic {
                    severity: DiagnosticSeverity::Error,
                    file: Some(main_file),
                    line: None,
                    column: None,
                    message: msg,
                    hints: Vec::new(),
                }],
                outline: Vec::new(),
                elapsed_ms: started.elapsed().as_millis(),
            });
            repaint_ctx.request_repaint();
            return;
        }
    };

    let outline = extract_outline_fork(&world, &main_file);
    let warned = typst_fork::compile::<PagedDocument>(&world);
    let mut diagnostics = Vec::new();
    for w in &warned.warnings {
        diagnostics.push(convert_diagnostic_fork(&world, w));
    }

    match warned.output {
        Ok(doc) => {
            let svg_opts = SvgOptions::default();
            let mut svgs = Vec::with_capacity(doc.pages().len());
            let mut pages = if need_raster_pages {
                Vec::with_capacity(doc.pages().len())
            } else {
                Vec::new()
            };
            let raster_opts = RenderOptions {
                render_bleed: false,
                format: PngFormatOptions {
                    ppi: Some(Scalar::new(f64::from(pixel_per_pt.clamp(0.75, 3.0)) * 72.0)),
                },
            }
            .resolve(doc.options().get::<PngFormat>());
            let mut thumb_updated = false;

            for (idx, page) in doc.pages().iter().enumerate() {
                svgs.push(typst_svg_fork::svg(page, &svg_opts));

                if need_raster_pages {
                    let pixmap = typst_render_fork::render(page, &raster_opts);
                    let size = [pixmap.width() as usize, pixmap.height() as usize];
                    pages.push(ColorImage::from_rgba_premultiplied(size, pixmap.data()));
                }

                if idx == 0
                    && let Some(ref tp) = thumb_path
                {
                    let thumb_opts = RenderOptions {
                        render_bleed: false,
                        format: PngFormatOptions {
                            ppi: Some(Scalar::new(0.65 * 72.0)),
                        },
                    }
                    .resolve(doc.options().get::<PngFormat>());
                    let thumb_pix = typst_render_fork::render(page, &thumb_opts);
                    if let Ok(png_bytes) = thumb_pix.encode_png()
                        && write_thumbnail_png(tp, &png_bytes).is_ok()
                    {
                        thumb_updated = true;
                    }
                }
            }

            let _ = res_tx.send(WorkerResponse::CompileReady {
                seq,
                svgs,
                pages,
                diagnostics,
                outline,
                elapsed_ms: started.elapsed().as_millis(),
                thumb_updated,
            });
        }
        Err(errors) => {
            for err in &errors {
                diagnostics.push(convert_diagnostic_fork(&world, err));
            }
            let _ = res_tx.send(WorkerResponse::CompileFailed {
                seq,
                diagnostics,
                outline,
                elapsed_ms: started.elapsed().as_millis(),
            });
        }
    }
    repaint_ctx.request_repaint();
}

#[allow(clippy::too_many_arguments)]
pub fn run_export_fork(
    env: &Arc<ForkCompilerEnv>,
    root_dir: PathBuf,
    main_file: &str,
    overrides: HashMap<String, String>,
    image_fx: BTreeMap<String, ImageFxRule>,
    format: ExportFormat,
    output_path: &Path,
    png_dpi: f32,
) -> Result<String, String> {
    let world = ForkStudioWorld::new(Arc::clone(env), root_dir, main_file, overrides, image_fx)?;
    let warned = typst_fork::compile::<PagedDocument>(&world);
    let doc = warned.output.map_err(|errs| {
        errs.first()
            .map(|e| e.message.to_string())
            .unwrap_or_else(|| "Error de compilación al exportar.".to_string())
    })?;

    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear la carpeta destino: {e}"))?;
    }

    match format {
        ExportFormat::Pdf => {
            let bytes = typst_pdf_fork::pdf(&doc, &PdfOptions::default())
                .output
                .map_err(|errs| {
                    errs.first()
                        .map(|e| e.message.to_string())
                        .unwrap_or_else(|| "Error al generar PDF.".to_string())
                })?;
            std::fs::write(output_path, bytes)
                .map_err(|e| format!("No se pudo escribir el PDF: {e}"))?;
            Ok(format!(
                "PDF exportado ({} pág.): {}",
                doc.pages().len(),
                output_path.display()
            ))
        }
        ExportFormat::Png => {
            let ppi = f64::from(png_dpi.clamp(72.0, 600.0));
            let opts = RenderOptions {
                render_bleed: false,
                format: PngFormatOptions {
                    ppi: Some(Scalar::new(ppi)),
                },
            }
            .resolve(doc.options().get::<PngFormat>());
            let pages = doc.pages();
            if pages.len() <= 1 {
                if let Some(page) = pages.first() {
                    let pix = typst_render_fork::render(page, &opts);
                    let png = pix
                        .encode_png()
                        .map_err(|e| format!("Error al codificar PNG: {e}"))?;
                    std::fs::write(output_path, png)
                        .map_err(|e| format!("No se pudo escribir el PNG: {e}"))?;
                }
                Ok(format!("PNG exportado: {}", output_path.display()))
            } else {
                let stem = output_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("documento");
                let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
                for (i, page) in pages.iter().enumerate() {
                    let pix = typst_render_fork::render(page, &opts);
                    let png = pix
                        .encode_png()
                        .map_err(|e| format!("Error al codificar PNG pág. {}: {e}", i + 1))?;
                    let target = parent.join(format!("{stem}-{}.png", i + 1));
                    std::fs::write(&target, png)
                        .map_err(|e| format!("No se pudo escribir '{}': {e}", target.display()))?;
                }
                Ok(format!(
                    "{} páginas PNG exportadas en {}",
                    pages.len(),
                    parent.display()
                ))
            }
        }
        ExportFormat::Svg => {
            let opts = SvgOptions::default();
            let pages = doc.pages();
            if pages.len() <= 1 {
                if let Some(page) = pages.first() {
                    let svg = typst_svg_fork::svg(page, &opts);
                    std::fs::write(output_path, svg)
                        .map_err(|e| format!("No se pudo escribir el SVG: {e}"))?;
                }
                Ok(format!("SVG exportado: {}", output_path.display()))
            } else {
                let stem = output_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("documento");
                let parent = output_path.parent().unwrap_or_else(|| Path::new("."));
                for (i, page) in pages.iter().enumerate() {
                    let svg = typst_svg_fork::svg(page, &opts);
                    let target = parent.join(format!("{stem}-{}.svg", i + 1));
                    std::fs::write(&target, svg)
                        .map_err(|e| format!("No se pudo escribir '{}': {e}", target.display()))?;
                }
                Ok(format!(
                    "{} páginas SVG exportadas en {}",
                    pages.len(),
                    parent.display()
                ))
            }
        }
    }
}

fn convert_diagnostic_fork(world: &ForkStudioWorld, diag: &SourceDiagnostic) -> TypstDiagnostic {
    let severity = match diag.severity {
        Severity::Error => DiagnosticSeverity::Error,
        Severity::Warning => DiagnosticSeverity::Warning,
    };

    let mut file = None;
    let mut line = None;
    let mut column = None;

    let file_id = match diag.span.get() {
        DiagSpanKind::Detached => None,
        DiagSpanKind::Number { id, .. } | DiagSpanKind::Range { id, .. } => Some(id),
    };

    if let Some(fid) = file_id {
        let rel = fid
            .vpath()
            .get_with_slash()
            .trim_start_matches('/')
            .to_string();
        file = Some(rel);

        if let (Ok(source), Some(range)) = (world.source(fid), world.range(diag.span))
            && let Some((l, c)) = source.lines().byte_to_line_column(range.start)
        {
            line = Some(l + 1);
            column = Some(c + 1);
        }
    }

    let hints = diag.hints.iter().map(|h| h.v.to_string()).collect();

    TypstDiagnostic {
        severity,
        file,
        line,
        column,
        message: diag.message.to_string(),
        hints,
    }
}

fn extract_outline_fork(world: &ForkStudioWorld, main_file: &str) -> Vec<OutlineItem> {
    let Ok(source) = world.source(world.main()) else {
        return Vec::new();
    };
    extract_outline_from_text(main_file, source.text())
}
