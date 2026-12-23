mod options;
mod projects_modal;
mod shell;
mod workspace;

use crate::config::AppConfig;
use crate::models::{Account, AccountIndex, ProjectMeta, TemplateMeta};
use crate::storage::thumbs::ThumbnailCache;
use crate::storage::WorkspaceStore;
use crate::APP_TITLE;
use eframe::egui;
use egui::{Margin, Stroke, Vec2};
use projects_modal::ProjectsModalState;
use studio_ui::{
    apply_egui_visuals, apply_win32_dwm_to_title, handle_window_resize_edges, render_toast_overlay,
    set_window_chrome_style, setup_fonts, sync_ui_visuals, OptionsWindowState, SidebarState,
    ThemePalette, ToastState,
};

/// Los 4 modos exclusivos del sidebar lateral (panel izquierdo intercambiable).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum WorkspaceMode {
    Editor,
    Files,
    Outline,
    Issues,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OptionsTab {
    Appearance,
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
    pub(crate) thumb_cache: ThumbnailCache,

    pub(crate) active_mode: WorkspaceMode,
    pub(crate) sidebar: SidebarState,
    pub(crate) options_win: OptionsWindowState,
    pub(crate) options_tab: OptionsTab,
    pub(crate) projects_modal_open: bool,
    pub(crate) projects_modal: ProjectsModalState,
    pub(crate) toast: ToastState,

    // Estado base del workspace
    pub(crate) active_project_name: String,
    pub(crate) active_file_name: String,
    pub(crate) preview_fit_width: bool,
    pub(crate) preview_zoom: f32,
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

        let store = WorkspaceStore::default_location();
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

        let initial_project: Option<ProjectMeta> = config
            .last_project_id
            .as_ref()
            .and_then(|pid| account_index.projects.iter().find(|p| &p.id == pid))
            .or_else(|| account_index.projects.first())
            .cloned();

        let (active_project_id, active_project_name, active_file_name, active_file_content) =
            if let Some(proj) = initial_project {
                let text = store
                    .read_project_file_text(&active_account_id, &proj.id, &proj.main_file)
                    .unwrap_or_default();
                (Some(proj.id), proj.name, proj.main_file, text)
            } else {
                (
                    None,
                    "Sin proyecto".to_string(),
                    "main.typ".to_string(),
                    String::new(),
                )
            };

        let open_projects_on_start = active_project_id.is_none();

        config.last_account_id = if active_account_id.is_empty() {
            None
        } else {
            Some(active_account_id.clone())
        };
        config.last_project_id = active_project_id.clone();

        let options_sidebar_compact = config.options_sidebar_compact;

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
            thumb_cache: ThumbnailCache::default(),
            active_mode: WorkspaceMode::Editor,
            sidebar: SidebarState::default(),
            options_win: OptionsWindowState::with_sidebar_compact(options_sidebar_compact),
            options_tab: OptionsTab::Appearance,
            projects_modal_open: open_projects_on_start,
            projects_modal: ProjectsModalState::default(),
            toast: ToastState::default(),
            active_project_name,
            active_file_name,
            preview_fit_width: true,
            preview_zoom: 1.0,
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

    pub(crate) fn open_project(&mut self, project_id: &str) {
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
            self.config.last_account_id = Some(self.active_account_id.clone());
            self.config.last_project_id = Some(proj.id);
            self.config.save();
        }
    }

    fn render_secondary_windows(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        self.render_options_window(ctx, pal);
        self.render_projects_modal(ctx, pal);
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
        self.config.save();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.config.window.capture_from_ctx(&ctx);
        set_window_chrome_style(&ctx, self.config.chrome_style);
        let pal = ThemePalette::from_theme_settings(&self.config.theme);
        if self.last_palette != Some(pal) {
            apply_egui_visuals(&ctx, &pal);
            self.last_palette = Some(pal);
        }
        let dwm_key = (pal.is_dark, pal.surface, pal.outline);
        if self.last_dwm_key != Some(dwm_key) {
            apply_win32_dwm_to_title(APP_TITLE, &pal);
            self.last_dwm_key = Some(dwm_key);
        }

        handle_window_resize_edges(&ctx);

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
                self.render_shell_body(ui, &ctx, &pal, body_rect);
                render_toast_overlay(&ctx, &pal, &mut self.toast, body_rect);
            });

        self.render_secondary_windows(&ctx, &pal);
    }
}
