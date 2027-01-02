// SPDX-License-Identifier: GPL-3.0-only

pub mod fork_backend;
pub mod image_fx;
pub mod python_runner;
pub mod universe;
pub mod world;

use crate::config::TypstEngine;
use crate::models::ImageFxRule;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::thread;

use egui::ColorImage;
use typst::diag::{Severity, SourceDiagnostic};
use typst::utils::Scalar;
use typst::{World, WorldExt};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;
use typst_render::RenderOptions;
use typst_svg::SvgOptions;
use typst_syntax::ast::Heading;
use typst_syntax::{DiagSpanKind, SyntaxKind, SyntaxNode};

use crate::storage::thumbs::write_thumbnail_png;
use world::{SharedCompilerEnv, StudioWorld};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Pdf,
    Png,
    Svg,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypstDiagnostic {
    pub severity: DiagnosticSeverity,
    pub file: Option<String>,
    pub line: Option<usize>,
    pub column: Option<usize>,
    pub message: String,
    pub hints: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineItem {
    pub level: usize,
    pub title: String,
    pub file: String,
    pub line: usize,
}

pub enum WorkerRequest {
    CompilePreview {
        seq: u64,
        engine: TypstEngine,
        root_dir: PathBuf,
        main_file: String,
        overrides: HashMap<String, String>,
        image_fx: BTreeMap<String, ImageFxRule>,
        pixel_per_pt: f32,
        need_raster_pages: bool,
        thumb_path: Option<PathBuf>,
    },
    Export {
        engine: TypstEngine,
        root_dir: PathBuf,
        main_file: String,
        overrides: HashMap<String, String>,
        image_fx: BTreeMap<String, ImageFxRule>,
        format: ExportFormat,
        output_path: PathBuf,
        png_dpi: f32,
    },
    RenderTemplateThumb {
        template_id: String,
        root_dir: PathBuf,
        main_file: String,
        thumb_path: PathBuf,
    },
}

pub enum WorkerResponse {
    FontsReady,
    CompileReady {
        seq: u64,
        svgs: Vec<String>,
        pages: Vec<ColorImage>,
        diagnostics: Vec<TypstDiagnostic>,
        outline: Vec<OutlineItem>,
        elapsed_ms: u128,
        thumb_updated: bool,
    },
    CompileFailed {
        seq: u64,
        diagnostics: Vec<TypstDiagnostic>,
        outline: Vec<OutlineItem>,
        elapsed_ms: u128,
    },
    ExportFinished {
        ok: bool,
        message: String,
    },
    TemplateThumbReady {
        template_id: String,
    },
}

pub struct TypstWorker {
    preview_tx: Sender<WorkerRequest>,
    bg_tx: Sender<WorkerRequest>,
    pub rx: Receiver<WorkerResponse>,
}

impl TypstWorker {
    pub fn spawn(repaint_ctx: egui::Context) -> Self {
        let (preview_tx, preview_rx) = mpsc::channel::<WorkerRequest>();
        let (bg_tx, bg_rx) = mpsc::channel::<WorkerRequest>();
        let (res_tx, res_rx) = mpsc::channel::<WorkerResponse>();

        thread::Builder::new()
            .name("typst-preview-worker".to_string())
            .spawn(move || {
                let env = Arc::new(SharedCompilerEnv::build());
                let fork_env: Arc<OnceLock<Arc<fork_backend::ForkCompilerEnv>>> =
                    Arc::new(OnceLock::new());

                // Hilo secundario independiente para miniaturas de plantillas y exportaciones,
                // evitando que bloqueen nunca la compilación interactiva de la vista previa.
                let bg_env = Arc::clone(&env);
                let bg_fork_env = Arc::clone(&fork_env);
                let bg_res_tx = res_tx.clone();
                let bg_repaint_ctx = repaint_ctx.clone();
                let _ = thread::Builder::new()
                    .name("typst-bg-worker".to_string())
                    .spawn(move || {
                        while let Ok(bg_req) = bg_rx.recv() {
                            handle_request_safe(
                                &bg_env,
                                &bg_fork_env,
                                bg_req,
                                &bg_res_tx,
                                &bg_repaint_ctx,
                            );
                        }
                    });

                let _ = res_tx.send(WorkerResponse::FontsReady);
                repaint_ctx.request_repaint();

                while let Ok(mut req) = preview_rx.recv() {
                    // Si llegaron varias peticiones de compilación mientras compilábamos,
                    // descartamos las intermedias y nos quedamos solo con la más reciente.
                    while let Ok(next) = preview_rx.try_recv() {
                        req = next;
                    }
                    handle_request_safe(&env, &fork_env, req, &res_tx, &repaint_ctx);
                }
            })
            .expect("No se pudo iniciar el hilo del compilador Typst");

        Self {
            preview_tx,
            bg_tx,
            rx: res_rx,
        }
    }

    pub fn send(&self, req: WorkerRequest) -> Result<(), &'static str> {
        let sent = match req {
            WorkerRequest::CompilePreview { .. } => self.preview_tx.send(req),
            WorkerRequest::Export { .. } | WorkerRequest::RenderTemplateThumb { .. } => {
                self.bg_tx.send(req)
            }
        };
        sent.map_err(|_| "El canal del compilador Typst está desconectado")
    }
}

fn panic_payload_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Pánico interno inesperado en el compilador Typst".to_string()
    }
}

fn handle_request_safe(
    env: &Arc<SharedCompilerEnv>,
    fork_env: &Arc<OnceLock<Arc<fork_backend::ForkCompilerEnv>>>,
    req: WorkerRequest,
    res_tx: &Sender<WorkerResponse>,
    repaint_ctx: &egui::Context,
) {
    enum PanicFallback {
        Preview {
            seq: u64,
            main_file: String,
            started: std::time::Instant,
        },
        Export,
        Thumb,
    }

    let fallback = match &req {
        WorkerRequest::CompilePreview { seq, main_file, .. } => PanicFallback::Preview {
            seq: *seq,
            main_file: main_file.clone(),
            started: std::time::Instant::now(),
        },
        WorkerRequest::Export { .. } => PanicFallback::Export,
        WorkerRequest::RenderTemplateThumb { .. } => PanicFallback::Thumb,
    };

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        handle_request(env, fork_env, req, res_tx, repaint_ctx);
    }));

    if let Err(payload) = result {
        let msg = panic_payload_message(payload.as_ref());
        match fallback {
            PanicFallback::Preview {
                seq,
                main_file,
                started,
            } => {
                let _ = res_tx.send(WorkerResponse::CompileFailed {
                    seq,
                    diagnostics: vec![TypstDiagnostic {
                        severity: DiagnosticSeverity::Error,
                        file: Some(main_file),
                        line: None,
                        column: None,
                        message: format!("Error interno del compilador: {msg}"),
                        hints: vec![
                            "El hilo compilador se recuperó automáticamente; revisa el documento o los paquetes @preview."
                                .to_string(),
                        ],
                    }],
                    outline: Vec::new(),
                    elapsed_ms: started.elapsed().as_millis(),
                });
                repaint_ctx.request_repaint();
            }
            PanicFallback::Export => {
                let _ = res_tx.send(WorkerResponse::ExportFinished {
                    ok: false,
                    message: format!("Error interno al exportar: {msg}"),
                });
                repaint_ctx.request_repaint();
            }
            PanicFallback::Thumb => {
                eprintln!("[typst-bg-worker] pánico al renderizar miniatura: {msg}");
            }
        }
    }
}

fn handle_request(
    env: &Arc<SharedCompilerEnv>,
    fork_env: &Arc<OnceLock<Arc<fork_backend::ForkCompilerEnv>>>,
    req: WorkerRequest,
    res_tx: &Sender<WorkerResponse>,
    repaint_ctx: &egui::Context,
) {
    match req {
        WorkerRequest::CompilePreview {
            seq,
            engine,
            root_dir,
            main_file,
            overrides,
            image_fx,
            pixel_per_pt,
            need_raster_pages,
            thumb_path,
        } => {
            if engine == TypstEngine::Fork {
                let fenv = fork_env.get_or_init(|| Arc::new(fork_backend::ForkCompilerEnv::build()));
                fork_backend::compile_preview_fork(
                    fenv,
                    seq,
                    root_dir,
                    main_file,
                    overrides,
                    image_fx,
                    pixel_per_pt,
                    need_raster_pages,
                    thumb_path,
                    res_tx,
                    repaint_ctx,
                );
                return;
            }
            let started = std::time::Instant::now();
            let world = match StudioWorld::new(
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

            let outline = extract_outline_from_world(&world, &main_file);
            let warned = typst::compile::<PagedDocument>(&world);
            let mut diagnostics = Vec::new();
            for w in &warned.warnings {
                diagnostics.push(convert_diagnostic(&world, w));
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
                        pixel_per_pt: Scalar::new(f64::from(pixel_per_pt.clamp(0.75, 3.0))),
                        render_bleed: false,
                    };
                    let mut thumb_updated = false;

                    for (idx, page) in doc.pages().iter().enumerate() {
                        svgs.push(typst_svg::svg(page, &svg_opts));

                        if need_raster_pages {
                            let pixmap = typst_render::render(page, &raster_opts);
                            let size = [pixmap.width() as usize, pixmap.height() as usize];
                            pages.push(ColorImage::from_rgba_premultiplied(size, pixmap.data()));
                        }

                        if idx == 0
                            && let Some(ref tp) = thumb_path {
                                let thumb_opts = RenderOptions {
                                    pixel_per_pt: Scalar::new(0.65),
                                    render_bleed: false,
                                };
                                let thumb_pix = typst_render::render(page, &thumb_opts);
                                if let Ok(png_bytes) = thumb_pix.encode_png()
                                    && write_thumbnail_png(tp, &png_bytes).is_ok() {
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
                        diagnostics.push(convert_diagnostic(&world, err));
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
        WorkerRequest::Export {
            engine,
            root_dir,
            main_file,
            overrides,
            image_fx,
            format,
            output_path,
            png_dpi,
        } => {
            let result = match engine {
                TypstEngine::Official => run_export(
                    env,
                    root_dir,
                    &main_file,
                    overrides,
                    image_fx,
                    format,
                    &output_path,
                    png_dpi,
                ),
                TypstEngine::Fork => {
                    let fenv =
                        fork_env.get_or_init(|| Arc::new(fork_backend::ForkCompilerEnv::build()));
                    fork_backend::run_export_fork(
                        fenv,
                        root_dir,
                        &main_file,
                        overrides,
                        image_fx,
                        format,
                        &output_path,
                        png_dpi,
                    )
                }
            };
            let (ok, message) = match result {
                Ok(msg) => (true, msg),
                Err(err) => (false, err),
            };
            let _ = res_tx.send(WorkerResponse::ExportFinished { ok, message });
            repaint_ctx.request_repaint();
        }
        WorkerRequest::RenderTemplateThumb {
            template_id,
            root_dir,
            main_file,
            thumb_path,
        } => {
            if let Ok(world) = StudioWorld::new(
                Arc::clone(env),
                root_dir,
                &main_file,
                HashMap::new(),
                BTreeMap::new(),
            ) {
                let warned = typst::compile::<PagedDocument>(&world);
                if let Ok(doc) = warned.output
                    && let Some(page) = doc.pages().first()
                {
                    let opts = RenderOptions {
                        pixel_per_pt: Scalar::new(1.1),
                        render_bleed: false,
                    };
                    let pix = typst_render::render(page, &opts);
                    if let Ok(png_bytes) = pix.encode_png()
                        && write_thumbnail_png(&thumb_path, &png_bytes).is_ok()
                    {
                        let _ = res_tx.send(WorkerResponse::TemplateThumbReady { template_id });
                        repaint_ctx.request_repaint();
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_export(
    env: &Arc<SharedCompilerEnv>,
    root_dir: PathBuf,
    main_file: &str,
    overrides: HashMap<String, String>,
    image_fx: BTreeMap<String, ImageFxRule>,
    format: ExportFormat,
    output_path: &Path,
    png_dpi: f32,
) -> Result<String, String> {
    let world = StudioWorld::new(Arc::clone(env), root_dir, main_file, overrides, image_fx)?;
    let warned = typst::compile::<PagedDocument>(&world);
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
            let bytes = typst_pdf::pdf(&doc, &PdfOptions::default()).map_err(|errs| {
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
            let ppi = (png_dpi.clamp(72.0, 600.0) / 72.0) as f64;
            let opts = RenderOptions {
                pixel_per_pt: Scalar::new(ppi),
                render_bleed: false,
            };
            let pages = doc.pages();
            if pages.len() <= 1 {
                if let Some(page) = pages.first() {
                    let pix = typst_render::render(page, &opts);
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
                    let pix = typst_render::render(page, &opts);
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
                    let svg = typst_svg::svg(page, &opts);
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
                    let svg = typst_svg::svg(page, &opts);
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

fn convert_diagnostic(world: &StudioWorld, diag: &SourceDiagnostic) -> TypstDiagnostic {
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
            && let Some((l, c)) = source.lines().byte_to_line_column(range.start) {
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

/// Extrae el esquema (Outline) desde el árbol sintáctico de Typst para el archivo principal.
pub fn extract_outline_from_world(world: &StudioWorld, main_file: &str) -> Vec<OutlineItem> {
    let Ok(source) = world.source(world.main()) else {
        return Vec::new();
    };
    extract_outline_from_text(main_file, source.text())
}

pub fn extract_outline_from_text(file_rel: &str, text: &str) -> Vec<OutlineItem> {
    let root = typst_syntax::parse(text);
    let lines = typst_syntax::Lines::new(text);
    let mut items = Vec::new();
    collect_headings(&root, 0, text, file_rel, &lines, &mut items);
    items
}

fn collect_headings(
    node: &SyntaxNode,
    offset: usize,
    source_text: &str,
    file_rel: &str,
    lines: &typst_syntax::Lines<&str>,
    out: &mut Vec<OutlineItem>,
) {
    if node.kind() == SyntaxKind::Heading {
        if let Some(heading) = node.cast::<Heading>() {
            let level = heading.depth().get();
            let raw_slice = source_text
                .get(offset..offset.saturating_add(node.len()))
                .unwrap_or("");
            let title = raw_slice
                .trim_start_matches('=')
                .trim()
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .to_string();
            let line = lines.byte_to_line(offset).map(|l| l + 1).unwrap_or(1);
            if !title.is_empty() {
                out.push(OutlineItem {
                    level,
                    title,
                    file: file_rel.to_string(),
                    line,
                });
            }
        }
        return;
    }

    let mut cur = offset;
    for child in node.children() {
        collect_headings(child, cur, source_text, file_rel, lines, out);
        cur += child.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::generate_id;

    fn test_env_embedded() -> Arc<SharedCompilerEnv> {
        let mut fonts = typst_kit::fonts::FontStore::new();
        fonts.extend(typst_kit::fonts::embedded());
        Arc::new(SharedCompilerEnv {
            library: typst::utils::LazyHash::new(<typst::Library as typst::LibraryExt>::default()),
            fonts,
            image_fx_cache: image_fx::ImageFxCache::default(),
            packages: typst_kit::packages::SystemPackages::new(
                typst_kit::downloader::SystemDownloader::new(universe::user_agent()),
            ),
        })
    }

    #[test]
    fn outline_extracts_nested_headings_and_lines() {
        let src = "#set page(paper: \"a4\")\n\n= Introducción\nTexto\n== Arquitectura\n=== Detalles\n";
        let outline = extract_outline_from_text("main.typ", src);
        assert_eq!(outline.len(), 3);
        assert_eq!(outline[0].level, 1);
        assert_eq!(outline[0].title, "Introducción");
        assert_eq!(outline[0].line, 3);
        assert_eq!(outline[1].level, 2);
        assert_eq!(outline[1].title, "Arquitectura");
        assert_eq!(outline[1].line, 5);
        assert_eq!(outline[2].level, 3);
        assert_eq!(outline[2].title, "Detalles");
        assert_eq!(outline[2].line, 6);
    }

    #[test]
    fn embedded_compile_export_and_diagnostics() {
        let env = test_env_embedded();
        let tmp = std::env::temp_dir().join(format!("typst_studio_cmp_{}", generate_id("t")));
        std::fs::create_dir_all(&tmp).expect("create temp dir");

        let mut overrides = HashMap::new();
        overrides.insert(
            "main.typ".to_string(),
            "= Prueba\nHola *Typst Studio*.\n".to_string(),
        );

        let pdf_out = tmp.join("prueba.pdf");
        let png_out = tmp.join("prueba.png");
        let svg_out = tmp.join("prueba.svg");

        run_export(
            &env,
            tmp.clone(),
            "main.typ",
            overrides.clone(),
            BTreeMap::new(),
            ExportFormat::Pdf,
            &pdf_out,
            144.0,
        )
        .expect("export PDF");
        assert!(pdf_out.is_file());
        assert!(std::fs::read(&pdf_out).unwrap().starts_with(b"%PDF"));

        run_export(
            &env,
            tmp.clone(),
            "main.typ",
            overrides.clone(),
            BTreeMap::new(),
            ExportFormat::Png,
            &png_out,
            144.0,
        )
        .expect("export PNG");
        assert!(png_out.is_file());
        assert!(std::fs::read(&png_out).unwrap().starts_with(b"\x89PNG"));

        run_export(
            &env,
            tmp.clone(),
            "main.typ",
            overrides,
            BTreeMap::new(),
            ExportFormat::Svg,
            &svg_out,
            144.0,
        )
        .expect("export SVG");
        assert!(svg_out.is_file());
        assert!(std::fs::read_to_string(&svg_out).unwrap().contains("<svg"));

        // Verificar extracción de diagnóstico con archivo y línea en error de compilación
        let mut bad_overrides = HashMap::new();
        bad_overrides.insert("main.typ".to_string(), "= Ok\n#funcion_inexistente()\n".to_string());
        let world = StudioWorld::new(env, tmp.clone(), "main.typ", bad_overrides, BTreeMap::new())
            .expect("world");
        let warned = typst::compile::<PagedDocument>(&world);
        let errs = warned.output.expect_err("expected compile error");
        let diag = convert_diagnostic(&world, &errs[0]);
        assert_eq!(diag.severity, DiagnosticSeverity::Error);
        assert_eq!(diag.file.as_deref(), Some("main.typ"));
        assert_eq!(diag.line, Some(2));

        let _ = std::fs::remove_dir_all(tmp);
    }
}
