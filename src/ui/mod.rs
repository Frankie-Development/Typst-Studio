// SPDX-License-Identifier: GPL-3.0-only

mod options;
mod pdf_webview;
mod projects_modal;
mod shell;
mod tabs;

use crate::compiler::{
    python_runner::{spawn_python_script, PythonRunResult},
    OutlineItem, TypstDiagnostic, TypstWorker, WorkerRequest, WorkerResponse,
};
use crate::config::AppConfig;
use crate::models::{Account, AccountIndex, ImageFxRule, TemplateMeta};
use crate::storage::thumbs::ThumbnailCache;
use crate::storage::WorkspaceStore;
use crate::APP_TITLE;
use eframe::egui;
use egui::{Margin, Rect, Stroke, TextureHandle, TextureOptions, Vec2};
use pdf_webview::{PreviewWebViewHost, WebViewEvent};
use projects_modal::ProjectsModalState;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use studio_ui::{
    apply_egui_visuals, apply_win32_dwm_to_title, handle_window_resize_edges, render_toast_overlay,
    set_window_chrome_style, setup_fonts, sync_ui_visuals,
    widgets::{
        code_editor_id, handle_code_undo_redo_shortcuts, CodeUndoHistory, ContextMenuState,
    },
    AppUpdater, OptionsWindowState, SidebarState, StudioLang, ThemePalette, ToastKind, ToastState,
    UpdateChannel, UpdatePollNotice, UpdaterConfig,
};
use tabs::workspace::editor::EditorSearchState;
use tabs::workspace::files::ProjectFilesUiState;
use tabs::workspace::issues::IssuesFilter;
use tabs::workspace::versions::VersionsUiState;

const COMPILE_DEBOUNCE_MS: u64 = 180;
const AUTOSAVE_DEBOUNCE_MS: u64 = 900;

/// Los 5 modos exclusivos del sidebar lateral (panel izquierdo intercambiable).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WorkspaceMode {
    Editor,
    Files,
    Outline,
    Issues,
    Versions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OptionsTab {
    Appearance,
    Settings,
    About,
}

pub struct TypstStudioApp {
    pub(crate) config: AppConfig,
    last_palette: Option<ThemePalette>,
    last_dwm_key: Option<(bool, egui::Color32, egui::Color32)>,

    // Almacenamiento y estado de cuentas/proyectos/plantillas
    pub(crate) store: WorkspaceStore,
    pub(crate) accounts: Vec<Account>,
    pub(crate) active_account_id: String,
    pub(crate) account_index: AccountIndex,
    pub(crate) templates: Vec<TemplateMeta>,
    pub(crate) active_project_id: Option<String>,
    pub(crate) active_file_content: String,
    pub(crate) active_file_dirty: bool,
    pub(crate) last_edit_at: Option<Instant>,
    pub(crate) thumb_cache: ThumbnailCache,

    // Motor embebido Typst + vista previa vectorial WebView2
    pub(crate) compiler_worker: TypstWorker,
    pub(crate) compiler_fonts_ready: bool,
    pub(crate) compile_seq: u64,
    pub(crate) pending_compile_at: Option<Instant>,
    pub(crate) preview_compiling: bool,
    pub(crate) compile_started_at: Option<Instant>,
    pub(crate) preview_has_errors: bool,
    pub(crate) last_compile_ms: u128,
    pub(crate) preview_webview: PreviewWebViewHost,
    pub(crate) webview_available: bool,
    pub(crate) preview_svgs: Vec<String>,
    pub(crate) preview_svg_seq: u64,
    pub(crate) preview_viewport_rect: Option<Rect>,
    pub(crate) preview_textures: Vec<TextureHandle>,
    pub(crate) preview_dark_textures: Vec<TextureHandle>,
    pub(crate) preview_invert_textures: Vec<TextureHandle>,
    pub(crate) diagnostics: Vec<TypstDiagnostic>,
    pub(crate) outline_items: Vec<OutlineItem>,
    pub(crate) exporting: bool,
    pub(crate) python_running: bool,
    pub(crate) python_rx: Option<Receiver<PythonRunResult>>,
    pub(crate) python_last_output: Option<PythonRunResult>,

    // Estado de los paneles del workspace
    pub(crate) active_mode: WorkspaceMode,
    pub(crate) sidebar: SidebarState,
    pub(crate) options_win: OptionsWindowState,
    pub(crate) options_tab: OptionsTab,
    pub(crate) import_menu: ContextMenuState,
    pub(crate) projects_modal_open: bool,
    pub(crate) projects_modal: ProjectsModalState,
    pub(crate) editor_search: EditorSearchState,
    pub(crate) files_ui: ProjectFilesUiState,
    pub(crate) issues_filter: IssuesFilter,
    pub(crate) versions_ui: VersionsUiState,
    pub(crate) pending_jump_line: Option<(usize, usize)>,
    pub(crate) code_undo: CodeUndoHistory,
    pub(crate) toast: ToastState,
    pub(crate) updater: AppUpdater,

    // Estado visual del workspace
    pub(crate) active_project_name: String,
    pub(crate) active_file_name: String,
    pub(crate) preview_fit_mode: studio_ui::widgets::ZoomFitMode,
    pub(crate) preview_zoom: f32,
    pub(crate) preview_scroll: Vec2,
    pub(crate) preview_panning: bool,
    pub(crate) files_show_tree: bool,
    pub(crate) files_grid_view: bool,
    pub(crate) issues_count: usize,
}

impl TypstStudioApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        setup_fonts(&cc.egui_ctx);
        let mut config = AppConfig::load();
        let pal = ThemePalette::from_theme_settings(&config.theme);
        apply_egui_visuals(&cc.egui_ctx, &pal);

        let compiler_worker = TypstWorker::spawn(cc.egui_ctx.clone());

        let store = WorkspaceStore::new(config.resolved_projects_dir());
        let _ = store.ensure_initialized();
        let accounts = store.load_accounts();
        let active_account_id = config
            .last_account_id
            .as_ref()
            .filter(|id| accounts.iter().any(|a| &a.id == *id))
            .cloned()
            .or_else(|| accounts.first().map(|a| a.id.clone()))
            .unwrap_or_default();

        let account_index = if active_account_id.is_empty() {
            AccountIndex::default()
        } else {
            store.load_account_index(&active_account_id)
        };
        let templates = store.load_templates();

        // Al iniciar siempre arranca vacío (sin código ni vista previa) y abre el modal de Espacios.
        let active_project_id: Option<String> = None;
        let active_project_name = if config.lang == StudioLang::Es {
            "Sin proyecto"
        } else {
            "No project"
        }
        .to_string();
        let active_file_name = String::new();
        let active_file_content = String::new();

        let open_projects_on_start = true;
        let pending_compile_at = None;

        config.last_account_id = if active_account_id.is_empty() {
            None
        } else {
            Some(active_account_id.clone())
        };

        let options_sidebar_compact = config.options_sidebar_compact;
        let code_undo = CodeUndoHistory::new(&active_file_content);
        let mut updater = AppUpdater::new(UpdaterConfig {
            owner: "Frankie-Devs".to_string(),
            repo: "Typst-Studio".to_string(),
            current_version: env!("CARGO_PKG_VERSION").to_string(),
            channel: UpdateChannel::Stable,
            snooze_hours: 24,
            show_modal_on_startup: true,
            state_file_path: AppConfig::updater_state_path(),
        })
        .with_repo_id(1_511_630_028)
        .with_install_mode(config.update_install_mode);
        updater.start_background_check(&cc.egui_ctx, false);

        Self {
            config,
            last_palette: Some(pal),
            last_dwm_key: None,
            store,
            accounts,
            active_account_id,
            account_index,
            templates,
            active_project_id,
            active_file_content,
            active_file_dirty: false,
            last_edit_at: None,
            thumb_cache: ThumbnailCache::default(),
            compiler_worker,
            compiler_fonts_ready: false,
            compile_seq: 0,
            pending_compile_at,
            preview_compiling: false,
            compile_started_at: None,
            preview_has_errors: false,
            last_compile_ms: 0,
            preview_webview: PreviewWebViewHost::default(),
            webview_available: cfg!(windows),
            preview_svgs: Vec::new(),
            preview_svg_seq: 0,
            preview_viewport_rect: None,
            preview_textures: Vec::new(),
            preview_dark_textures: Vec::new(),
            preview_invert_textures: Vec::new(),
            diagnostics: Vec::new(),
            outline_items: Vec::new(),
            exporting: false,
            python_running: false,
            python_rx: None,
            python_last_output: None,
            active_mode: WorkspaceMode::Editor,
            sidebar: SidebarState::default(),
            options_win: OptionsWindowState::with_sidebar_compact(options_sidebar_compact),
            options_tab: OptionsTab::Appearance,
            import_menu: ContextMenuState::default(),
            projects_modal_open: open_projects_on_start,
            projects_modal: ProjectsModalState::default(),
            editor_search: EditorSearchState::default(),
            files_ui: ProjectFilesUiState::default(),
            issues_filter: IssuesFilter::All,
            versions_ui: VersionsUiState::default(),
            pending_jump_line: None,
            code_undo,
            toast: ToastState::default(),
            updater,
            active_project_name,
            active_file_name,
            preview_fit_mode: studio_ui::widgets::ZoomFitMode::FitWidth,
            preview_zoom: 1.0,
            preview_scroll: Vec2::ZERO,
            preview_panning: false,
            files_show_tree: true,
            files_grid_view: false,
            issues_count: 0,
        }
    }

    pub(crate) fn reload_workspace_data(&mut self) {
        self.accounts = self.store.load_accounts();
        if !self.accounts.iter().any(|a| a.id == self.active_account_id) {
            self.active_account_id = self
                .accounts
                .first()
                .map(|a| a.id.clone())
                .unwrap_or_default();
        }
        self.account_index = if self.active_account_id.is_empty() {
            AccountIndex::default()
        } else {
            self.store.load_account_index(&self.active_account_id)
        };
        self.templates = self.store.load_templates();
    }

    pub(crate) fn switch_projects_root(&mut self, new_root: std::path::PathBuf) {
        self.save_active_file(false);
        let new_store = WorkspaceStore::new(new_root);
        if let Err(err) = new_store.ensure_initialized() {
            self.toast.show(err.to_string(), ToastKind::Error);
            return;
        }
        self.store = new_store;
        self.active_project_id = None;
        self.active_project_name = if self.config.lang == StudioLang::Es {
            "Sin proyecto"
        } else {
            "No project"
        }
        .to_string();
        self.active_file_name.clear();
        self.active_file_content.clear();
        self.active_file_dirty = false;
        self.preview_svgs.clear();
        self.preview_svg_seq = self.preview_svg_seq.wrapping_add(1);
        self.preview_textures.clear();
        self.preview_dark_textures.clear();
        self.preview_invert_textures.clear();
        self.diagnostics.clear();
        self.outline_items.clear();
        self.issues_count = 0;
        self.projects_modal.current_folder_id = None;
        self.reload_workspace_data();
        self.toast.show(
            if self.config.lang == StudioLang::Es {
                format!("Ubicación de proyectos actualizada: {}", self.store.root().display())
            } else {
                format!("Projects folder updated: {}", self.store.root().display())
            },
            ToastKind::Success,
        );
    }

    pub(crate) fn open_project(&mut self, project_id: &str) {
        self.save_active_file(false);
        if let Some(proj) = self
            .account_index
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .cloned()
        {
            let text = self
                .store
                .read_project_file_text(&self.active_account_id, &proj.id, &proj.main_file)
                .unwrap_or_default();
            self.active_project_id = Some(proj.id.clone());
            self.active_project_name = proj.name;
            self.active_file_name = proj.main_file;
            self.active_file_content = text;
            self.code_undo.reset(&self.active_file_content);
            self.active_file_dirty = false;
            self.last_edit_at = None;
            self.files_ui.reset_for_project();
            self.versions_ui.reset_for_project();
            self.ensure_versions_refreshed();
            self.editor_search.close();
            self.python_last_output = None;
            self.pending_jump_line = None;
            self.preview_svgs.clear();
            self.preview_svg_seq = self.preview_svg_seq.wrapping_add(1);
            self.preview_textures.clear();
            self.preview_dark_textures.clear();
            self.preview_invert_textures.clear();
            self.preview_scroll = Vec2::ZERO;
            self.diagnostics.clear();
            self.outline_items.clear();
            self.issues_count = 0;
            self.preview_has_errors = false;

            self.config.last_account_id = Some(self.active_account_id.clone());
            self.config.last_project_id = Some(proj.id);
            self.config.save();

            self.schedule_compile(true);
        }
    }

    /// Cambia el archivo abierto en el editor dentro del proyecto activo,
    /// guardando cambios previos antes de cargar el nuevo archivo.
    pub(crate) fn open_project_file(&mut self, rel_path: &str) {
        let Some(proj_id) = self.active_project_id.clone() else {
            return;
        };
        if self.active_file_name == rel_path {
            return;
        }
        self.save_active_file(false);
        match self
            .store
            .read_project_file_text(&self.active_account_id, &proj_id, rel_path)
        {
            Ok(text) => {
                self.active_file_name = rel_path.to_string();
                self.active_file_content = text;
                self.code_undo.reset(&self.active_file_content);
                self.active_file_dirty = false;
                self.last_edit_at = None;
                self.pending_jump_line = None;
            }
            Err(e) => {
                self.toast.show(e.to_string(), ToastKind::Error);
            }
        }
    }

    pub(crate) fn current_project_main_file(&self) -> String {
        self.active_project_id
            .as_deref()
            .and_then(|pid| self.account_index.projects.iter().find(|p| p.id == pid))
            .map(|p| p.main_file.clone())
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| self.active_file_name.clone())
    }

    pub(crate) fn current_compiler_overrides(&self) -> HashMap<String, String> {
        let mut map = HashMap::new();
        if !self.active_file_name.trim().is_empty() {
            map.insert(
                self.active_file_name.clone(),
                self.active_file_content.clone(),
            );
        }
        map
    }

    pub(crate) fn current_project_image_fx(&self) -> BTreeMap<String, ImageFxRule> {
        self.active_project_id
            .as_deref()
            .and_then(|pid| self.account_index.projects.iter().find(|p| p.id == pid))
            .map(|p| p.image_fx.clone())
            .unwrap_or_default()
    }

    pub(crate) fn schedule_compile(&mut self, immediate: bool) {
        if self.active_project_id.is_none() {
            return;
        }
        let target = if immediate {
            Instant::now()
        } else {
            Instant::now() + Duration::from_millis(COMPILE_DEBOUNCE_MS)
        };
        self.pending_compile_at = Some(target);
    }

    pub(crate) fn mark_active_file_modified(&mut self) {
        self.active_file_dirty = true;
        self.last_edit_at = Some(Instant::now());
        self.schedule_compile(false);
    }

    pub(crate) fn save_active_file(&mut self, manual_save: bool) {
        let Some(proj_id) = self.active_project_id.clone() else {
            return;
        };
        let is_es = self.config.lang == StudioLang::Es;
        let mut wrote_disk = false;

        if self.active_file_dirty {
            match self.store.write_project_file_text(
                &self.active_account_id,
                &proj_id,
                &self.active_file_name,
                &self.active_file_content,
            ) {
                Ok(()) => {
                    self.active_file_dirty = false;
                    self.last_edit_at = None;
                    self.versions_ui.invalidate();
                    wrote_disk = true;
                }
                Err(e) => {
                    if manual_save {
                        self.toast.show(e.to_string(), ToastKind::Error);
                    }
                    return;
                }
            }
        }

        if !manual_save {
            if wrote_disk {
                self.ensure_versions_refreshed();
            }
            return;
        }

        // Guardado manual: además de persistir en disco, registra una versión si hay cambios frente a HEAD.
        let status = self
            .store
            .working_tree_status(&self.active_account_id, &proj_id)
            .ok();

        if let Some(st) = status
            && st.has_changes()
        {
            let author = self
                .accounts
                .iter()
                .find(|a| a.id == self.active_account_id)
                .map(|a| a.name.clone())
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| "Local".to_string());
            let focus_file = if !self.active_file_name.trim().is_empty() {
                self.active_file_name.as_str()
            } else {
                st.changes
                    .first()
                    .map(|c| c.rel_path.as_str())
                    .unwrap_or("main.typ")
            };
            let msg = if st.changes.len() <= 1 {
                if is_es {
                    format!("Guardado · {focus_file}")
                } else {
                    format!("Saved · {focus_file}")
                }
            } else {
                let extra = st.changes.len() - 1;
                if is_es {
                    format!("Guardado · {focus_file} (+{extra} más)")
                } else {
                    format!("Saved · {focus_file} (+{extra} more)")
                }
            };

            match self
                .store
                .create_version_commit(&self.active_account_id, &proj_id, &msg, &author)
            {
                Ok(commit) => {
                    self.versions_ui.invalidate();
                    self.ensure_versions_refreshed();
                    self.toast.show(
                        if is_es {
                            format!(
                                "Guardado · versión #{} creada",
                                commit.short_id()
                            )
                        } else {
                            format!(
                                "Saved · version #{} created",
                                commit.short_id()
                            )
                        },
                        ToastKind::Success,
                    );
                }
                Err(e) => {
                    self.toast.show(
                        if is_es {
                            format!("Guardado en disco (versión omitida: {e})")
                        } else {
                            format!("Saved to disk (version skipped: {e})")
                        },
                        ToastKind::Info,
                    );
                }
            }
        } else if wrote_disk {
            self.toast.show(
                if is_es {
                    format!("Guardado: {}", self.active_file_name)
                } else {
                    format!("Saved: {}", self.active_file_name)
                },
                ToastKind::Success,
            );
        } else {
            self.toast.show(
                if is_es {
                    "Guardado · sin cambios nuevos desde la última versión"
                } else {
                    "Saved · no new changes since last version"
                },
                ToastKind::Info,
            );
        }
    }

    fn dispatch_compile_now(&mut self) {
        let Some(ref proj_id) = self.active_project_id else {
            return;
        };
        self.compile_seq = self.compile_seq.wrapping_add(1);
        self.preview_compiling = true;
        self.compile_started_at = Some(Instant::now());
        let root_dir = self
            .store
            .project_files_dir(&self.active_account_id, proj_id);
        let thumb_path = Some(
            self.store
                .project_thumb_path(&self.active_account_id, proj_id),
        );
        let main_file = self.current_project_main_file();
        let overrides = self.current_compiler_overrides();
        let image_fx = self.current_project_image_fx();

        if self
            .compiler_worker
            .send(WorkerRequest::CompilePreview {
                seq: self.compile_seq,
                engine: self.config.typst_engine,
                root_dir,
                main_file: main_file.clone(),
                overrides,
                image_fx,
                pixel_per_pt: 2.0,
                need_raster_pages: !self.webview_available,
                thumb_path,
            })
            .is_err()
        {
            self.preview_compiling = false;
            self.compile_started_at = None;
            self.preview_has_errors = true;
            let is_es = self.config.lang == StudioLang::Es;
            let msg = if is_es {
                "El hilo compilador de Typst se detuvo inesperadamente."
            } else {
                "The Typst compiler worker stopped unexpectedly."
            };
            self.diagnostics = vec![TypstDiagnostic {
                severity: crate::compiler::DiagnosticSeverity::Error,
                file: Some(main_file),
                line: None,
                column: None,
                message: msg.to_string(),
                hints: Vec::new(),
            }];
            self.issues_count = 1;
            self.toast.show(msg, ToastKind::Error);
        }
    }

    fn poll_compiler(&mut self, ctx: &egui::Context) {
        if self.active_file_dirty
            && let Some(edited) = self.last_edit_at {
                let elapsed = edited.elapsed();
                if elapsed >= Duration::from_millis(AUTOSAVE_DEBOUNCE_MS) {
                    self.save_active_file(false);
                } else {
                    ctx.request_repaint_after(
                        Duration::from_millis(AUTOSAVE_DEBOUNCE_MS) - elapsed,
                    );
                }
            }

        if let Some(when) = self.pending_compile_at
            && self.compiler_fonts_ready {
                let now = Instant::now();
                if now >= when {
                    self.pending_compile_at = None;
                    self.dispatch_compile_now();
                } else {
                    ctx.request_repaint_after(when - now);
                }
            }

        loop {
            let resp = match self.compiler_worker.rx.try_recv() {
                Ok(resp) => resp,
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    if self.preview_compiling || self.exporting {
                        self.preview_compiling = false;
                        self.compile_started_at = None;
                        self.exporting = false;
                        self.preview_has_errors = true;
                        let is_es = self.config.lang == StudioLang::Es;
                        let msg = if is_es {
                            "El hilo compilador de Typst se desconectó."
                        } else {
                            "The Typst compiler worker disconnected."
                        };
                        self.toast.show(msg, ToastKind::Error);
                    }
                    break;
                }
            };
            match resp {
                WorkerResponse::FontsReady => {
                    self.compiler_fonts_ready = true;
                    if self.active_project_id.is_some() {
                        self.pending_compile_at = None;
                        self.dispatch_compile_now();
                    }
                    self.queue_missing_template_thumbs();
                }
                WorkerResponse::CompileReady {
                    seq,
                    svgs,
                    pages,
                    diagnostics,
                    outline,
                    elapsed_ms,
                    thumb_updated,
                } => {
                    if seq < self.compile_seq {
                        continue;
                    }
                    self.preview_compiling = false;
                    self.compile_started_at = None;
                    self.preview_has_errors = false;
                    self.last_compile_ms = elapsed_ms;
                    self.issues_count = diagnostics.len();
                    self.diagnostics = diagnostics;
                    self.outline_items = outline;

                    self.preview_svgs = svgs;
                    self.preview_svg_seq = self.preview_svg_seq.wrapping_add(1);

                    if !pages.is_empty() {
                        let mut light_tex = Vec::with_capacity(pages.len());
                        let mut dark_tex = Vec::with_capacity(pages.len());
                        let mut invert_tex = Vec::with_capacity(pages.len());
                        for (idx, img) in pages.into_iter().enumerate() {
                            let dark_img = studio_ui::widgets::dark_page_preserve_images(&img);
                            let invert_img = studio_ui::widgets::invert_page_full(&img);
                            light_tex.push(ctx.load_texture(
                                format!("typst_page_light_{seq}_{idx}"),
                                img,
                                TextureOptions::LINEAR,
                            ));
                            dark_tex.push(ctx.load_texture(
                                format!("typst_page_dark_{seq}_{idx}"),
                                dark_img,
                                TextureOptions::LINEAR,
                            ));
                            invert_tex.push(ctx.load_texture(
                                format!("typst_page_invert_{seq}_{idx}"),
                                invert_img,
                                TextureOptions::LINEAR,
                            ));
                        }
                        self.preview_textures = light_tex;
                        self.preview_dark_textures = dark_tex;
                        self.preview_invert_textures = invert_tex;
                    } else if self.webview_available {
                        self.preview_textures.clear();
                        self.preview_dark_textures.clear();
                        self.preview_invert_textures.clear();
                    }

                    if thumb_updated
                        && let Some(ref pid) = self.active_project_id {
                            self.thumb_cache.invalidate(pid);
                        }
                }
                WorkerResponse::CompileFailed {
                    seq,
                    diagnostics,
                    outline,
                    elapsed_ms,
                } => {
                    if seq < self.compile_seq {
                        continue;
                    }
                    self.preview_compiling = false;
                    self.compile_started_at = None;
                    self.preview_has_errors = true;
                    self.last_compile_ms = elapsed_ms;
                    self.issues_count = diagnostics.len();
                    self.diagnostics = diagnostics;
                    self.outline_items = outline;
                }
                WorkerResponse::ExportFinished { ok, message } => {
                    self.exporting = false;
                    self.toast.show(
                        message,
                        if ok {
                            ToastKind::Success
                        } else {
                            ToastKind::Error
                        },
                    );
                }
                WorkerResponse::TemplateThumbReady { template_id } => {
                    self.thumb_cache.invalidate(&format!("tpl_{template_id}"));
                }
            }
        }
    }

    pub(crate) fn queue_missing_template_thumbs(&mut self) {
        if !self.compiler_fonts_ready {
            return;
        }
        for tpl in &self.templates {
            let thumb_path = self.store.template_thumb_path(&tpl.id);
            if !thumb_path.is_file() {
                let root_dir = self.store.template_files_dir(&tpl.id);
                let _ = self
                    .compiler_worker
                    .send(WorkerRequest::RenderTemplateThumb {
                        template_id: tpl.id.clone(),
                        root_dir,
                        main_file: tpl.main_file.clone(),
                        thumb_path,
                    });
            }
        }
    }

    fn poll_webview_events(&mut self, ctx: &egui::Context) {
        let events = self.preview_webview.drain_events();
        if events.is_empty() {
            return;
        }
        let ed_id = code_editor_id("typst_main_code_editor");
        for ev in events {
            match ev {
                WebViewEvent::PreviewInteracted => {
                    ctx.memory_mut(|m| {
                        if let Some(id) = m.focused() {
                            m.surrender_focus(id);
                        }
                    });
                }
                WebViewEvent::ZoomChanged(z) => {
                    self.preview_fit_mode = studio_ui::widgets::ZoomFitMode::Custom;
                    self.preview_zoom = z.clamp(0.25, 4.0);
                }
                WebViewEvent::Undo => {
                    if self.active_project_id.is_some() && !self.projects_modal_open
                        && let Some(cursor_opt) = self.code_undo.undo(&mut self.active_file_content)
                        {
                            sync_editor_cursor(ctx, ed_id, &self.active_file_content, cursor_opt);
                            self.mark_active_file_modified();
                        }
                }
                WebViewEvent::Redo => {
                    if self.active_project_id.is_some() && !self.projects_modal_open
                        && let Some(cursor_opt) = self.code_undo.redo(&mut self.active_file_content)
                        {
                            sync_editor_cursor(ctx, ed_id, &self.active_file_content, cursor_opt);
                            self.mark_active_file_modified();
                        }
                }
                WebViewEvent::Save => {
                    self.save_active_file(true);
                }
                WebViewEvent::Find => {
                    if self.active_project_id.is_some() && !self.projects_modal_open {
                        self.active_mode = WorkspaceMode::Editor;
                        self.editor_search.open_and_focus();
                    }
                }
                WebViewEvent::ToggleProjects => {
                    self.projects_modal_open = !self.projects_modal_open;
                }
            }
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        // Deshacer / Rehacer (Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y) sin necesidad de hacer clic en el código
        if self.active_project_id.is_some() && !self.projects_modal_open {
            let ed_id = code_editor_id("typst_main_code_editor");
            if handle_code_undo_redo_shortcuts(
                ctx,
                ed_id,
                &mut self.active_file_content,
                &mut self.code_undo,
                true,
            ) {
                self.mark_active_file_modified();
            }
        }

        let (save, find, toggle_projects, zoom_in, zoom_out, zoom_reset) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            (
                ctrl && i.key_pressed(egui::Key::S),
                ctrl && i.key_pressed(egui::Key::F),
                ctrl && i.key_pressed(egui::Key::P),
                ctrl && (i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)),
                ctrl && i.key_pressed(egui::Key::Minus),
                ctrl && i.key_pressed(egui::Key::Num0),
            )
        });
        if save {
            self.save_active_file(true);
        }
        if find && self.active_project_id.is_some() && !self.projects_modal_open {
            self.active_mode = WorkspaceMode::Editor;
            self.editor_search.open_and_focus();
        }
        if toggle_projects {
            self.projects_modal_open = !self.projects_modal_open;
        }
        if zoom_in {
            self.preview_fit_mode = studio_ui::widgets::ZoomFitMode::Custom;
            self.preview_zoom = (self.preview_zoom + 0.15).clamp(0.25, 4.0);
        }
        if zoom_out {
            self.preview_fit_mode = studio_ui::widgets::ZoomFitMode::Custom;
            self.preview_zoom = (self.preview_zoom - 0.15).clamp(0.25, 4.0);
        }
        if zoom_reset {
            self.preview_fit_mode = studio_ui::widgets::ZoomFitMode::FitWidth;
            self.preview_zoom = 1.0;
            self.preview_scroll = Vec2::ZERO;
        }
    }

    pub(crate) fn run_python_script_in_project(&mut self, ctx: &egui::Context, script_rel: &str) {
        if self.python_running {
            return;
        }
        let Some(proj_id) = self.active_project_id.clone() else {
            return;
        };
        // Guardar cambios pendientes antes de ejecutar el script
        self.save_active_file(false);
        let root_dir = self
            .store
            .project_files_dir(&self.active_account_id, &proj_id);
        let rx = spawn_python_script(root_dir, script_rel.to_string(), ctx.clone());
        self.python_rx = Some(rx);
        self.python_running = true;
        let is_es = self.config.lang == StudioLang::Es;
        self.toast.show(
            if is_es {
                format!("Ejecutando {script_rel}...")
            } else {
                format!("Running {script_rel}...")
            },
            ToastKind::Info,
        );
    }

    fn poll_python_runner(&mut self) {
        let finished = if let Some(ref rx) = self.python_rx {
            rx.try_recv().ok()
        } else {
            None
        };
        if let Some(res) = finished {
            self.python_rx = None;
            self.python_running = false;
            self.versions_ui.invalidate();
            self.schedule_compile(true);
            let is_es = self.config.lang == StudioLang::Es;
            if res.ok {
                self.toast.show(
                    if is_es {
                        format!(
                            "Python completado: {} ({} ms)",
                            res.script_rel, res.elapsed_ms
                        )
                    } else {
                        format!(
                            "Python finished: {} ({} ms)",
                            res.script_rel, res.elapsed_ms
                        )
                    },
                    ToastKind::Success,
                );
            } else {
                let reason = res
                    .stderr
                    .lines()
                    .last()
                    .unwrap_or("Error al ejecutar script")
                    .to_string();
                self.toast.show(
                    format!("{}: {reason}", res.script_rel),
                    ToastKind::Error,
                );
            }
            if !res.ok || !res.stdout.is_empty() || !res.stderr.is_empty() {
                self.python_last_output = Some(res);
            } else {
                self.python_last_output = None;
            }
        }
    }

    fn render_secondary_windows(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        self.render_import_titlebar_menu(ctx, pal);
        self.render_options_window(ctx, pal);
        self.render_projects_modal(ctx, pal);
        self.updater
            .render_modal(ctx, pal, APP_TITLE, self.config.lang);
    }
}

impl eframe::App for TypstStudioApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        self.last_palette
            .unwrap_or_else(|| ThemePalette::from_theme_settings(&self.config.theme))
            .surface
            .to_normalized_gamma_f32()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_active_file(false);
        self.config.save();
        self.updater.apply_pending_on_exit();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_compiler(&ctx);
        self.poll_python_runner();
        self.poll_universe_tasks();
        self.poll_webview_events(&ctx);
        self.handle_global_shortcuts(&ctx);

        if let Some(notice) = self.updater.poll() {
            let is_es = self.config.lang == StudioLang::Es;
            match notice {
                UpdatePollNotice::UpToDate => {
                    self.toast.show(
                        if is_es {
                            "Typst Studio está actualizado"
                        } else {
                            "Typst Studio is up to date"
                        },
                        ToastKind::Success,
                    );
                }
                UpdatePollNotice::UpdateFound(ver) => {
                    self.toast.show(
                        if is_es {
                            format!("Nueva versión disponible: v{ver}")
                        } else {
                            format!("New version available: v{ver}")
                        },
                        ToastKind::Info,
                    );
                }
                UpdatePollNotice::Error(err) => {
                    self.toast.show(err, ToastKind::Error);
                }
            }
        }

        self.config.window.capture_from_ctx(&ctx);
        set_window_chrome_style(&ctx, self.config.chrome_style);
        let pal = ThemePalette::from_theme_settings(&self.config.theme);
        if self.last_palette != Some(pal) {
            self.preview_webview
                .apply_theme_now(pal.surface, pal.outline_variant);
            apply_egui_visuals(&ctx, &pal);
            self.last_palette = Some(pal);
        }
        let dwm_key = (pal.is_dark, pal.surface, pal.outline);
        if self.last_dwm_key != Some(dwm_key) {
            apply_win32_dwm_to_title(APP_TITLE, &pal);
            self.last_dwm_key = Some(dwm_key);
        }

        handle_window_resize_edges(&ctx);

        if self
            .updater
            .render_startup_splash(ui, &pal, APP_TITLE, self.config.lang)
        {
            return;
        }

        self.preview_viewport_rect = None;
        let mut body_rect_captured = Rect::NOTHING;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .inner_margin(Margin::ZERO),
            )
            .show(ui, |ui| {
                sync_ui_visuals(ui, &pal);
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing = Vec2::ZERO;

                self.render_shell_titlebar(ui, &ctx, &pal);
                let body_rect = ui.available_rect_before_wrap();
                body_rect_captured = body_rect;
                self.render_shell_body(ui, &ctx, &pal, body_rect);
            });

        self.render_secondary_windows(&ctx, &pal);

        // Sincronizar WebView2 vectorial (se oculta ante cualquier modal, menú contextual o ventana minimizada)
        let is_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        let has_overlay_open = self.projects_modal_open
            || self.options_win.open
            || self.import_menu.open
            || self.files_ui.ctx_menu.open
            || self.files_ui.fx_popover.is_some()
            || self.editor_search.py_menu.open
            || self.updater.inner.modal.open;
        let should_show_wv = self.webview_available
            && !self.preview_svgs.is_empty()
            && self.preview_viewport_rect.is_some()
            && !has_overlay_open
            && !is_minimized;

        self.preview_webview.sync(
            frame,
            &ctx,
            should_show_wv,
            self.preview_viewport_rect,
            &self.preview_svgs,
            self.preview_svg_seq,
            pal.surface,
            pal.outline_variant,
            self.preview_zoom,
            self.preview_fit_mode,
            self.config.preview_page_mode,
        );

        // Enrutar avisos (toast) dentro del WebView2 cuando está visible para que no queden tapados
        self.toast.poll(&ctx);
        let toast_handled_by_wv = should_show_wv && self.preview_webview.is_svg_visible();
        if toast_handled_by_wv {
            let payload = self.toast.active.as_ref().map(|(msg, kind, _, _)| {
                let (bg, border, fg) = match kind {
                    ToastKind::Error => (pal.red_soft, pal.red_border, pal.red_disconnect),
                    ToastKind::Success => (pal.surface_card, pal.led_green, pal.on_surface),
                    ToastKind::Info => (pal.surface_card, pal.accent_border, pal.on_surface),
                };
                (msg.as_str(), bg, border, fg)
            });
            self.preview_webview.sync_toast(payload);
        } else if body_rect_captured.is_positive() {
            render_toast_overlay(&ctx, &pal, &mut self.toast, body_rect_captured);
        }

        // Si WebView2 falló al inicializar en este equipo, activar fallback rasterizado automáticamente
        if self.webview_available && self.preview_webview.init_failed() {
            self.webview_available = false;
            self.schedule_compile(true);
        }
    }
}

fn sync_editor_cursor(
    ctx: &egui::Context,
    editor_id: egui::Id,
    text: &str,
    cursor_opt: Option<usize>,
) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id) {
        let max_chars = text.chars().count();
        let idx = cursor_opt.unwrap_or(max_chars).min(max_chars);
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(idx),
            )));
        state.store(ctx, editor_id);
    }
}
