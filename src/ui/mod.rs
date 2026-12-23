mod options;
mod shell;
mod workspace;

use crate::config::AppConfig;
use crate::APP_TITLE;
use eframe::egui;
use egui::{Margin, Stroke, Vec2};
use studio_ui::{
    apply_egui_visuals, apply_win32_dwm_to_title, handle_window_resize_edges,
    render_centered_modal, render_toast_overlay, semibold, set_window_chrome_style, setup_fonts,
    sync_ui_visuals, widgets::small_secondary_btn, Icon, OptionsWindowState, SidebarState,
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

    pub(crate) active_mode: WorkspaceMode,
    pub(crate) sidebar: SidebarState,
    pub(crate) options_win: OptionsWindowState,
    pub(crate) options_tab: OptionsTab,
    pub(crate) projects_modal_open: bool,
    pub(crate) toast: ToastState,

    // Estado base del workspace (se ampliará en las siguientes fases)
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
        let config = AppConfig::load();
        let pal = ThemePalette::from_theme_settings(&config.theme);
        apply_egui_visuals(&cc.egui_ctx, &pal);

        let options_sidebar_compact = config.options_sidebar_compact;

        Self {
            config,
            last_palette: Some(pal),
            last_dwm_key: None,
            active_mode: WorkspaceMode::Editor,
            sidebar: SidebarState::default(),
            options_win: OptionsWindowState::with_sidebar_compact(options_sidebar_compact),
            options_tab: OptionsTab::Appearance,
            projects_modal_open: false,
            toast: ToastState::default(),
            active_project_name: "Sin proyecto".to_string(),
            active_file_name: "main.typ".to_string(),
            preview_fit_width: true,
            preview_zoom: 1.0,
            files_show_tree: true,
            files_grid_view: false,
            issues_count: 0,
        }
    }

    fn render_secondary_windows(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        self.render_options_window(ctx, pal);

        if self.projects_modal_open {
            let mut close_it = false;
            let close_hdr = render_centered_modal(
                ctx,
                pal,
                "projects_modal_placeholder",
                "Proyectos y Documentos",
                Icon::FolderOpen,
                720.0,
                |ui| {
                    ui.label(
                        egui::RichText::new("Modal de Proyectos (Fase 3)")
                            .font(semibold(14.0))
                            .color(pal.on_surface),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "Aquí vivirá el modal de dos columnas (Usuarios/Teams a la izquierda, carpetas y documentos a la derecha) con transición swipe para creación y plantillas.",
                        )
                        .size(12.5)
                        .color(pal.on_surface_muted),
                    );
                    ui.add_space(12.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_secondary_btn(ui, pal, "Cerrar", 84.0, 30.0) {
                            close_it = true;
                        }
                    });
                },
            );
            if close_hdr || close_it {
                self.projects_modal_open = false;
            }
        }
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
