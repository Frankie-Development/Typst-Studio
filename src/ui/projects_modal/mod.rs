// SPDX-License-Identifier: GPL-3.0-only

use crate::compiler::universe::{
    spawn_fetch_universe_templates, spawn_fetch_universe_thumb, spawn_prepare_universe_project,
    universe_thumb_path, UniverseInitResult, UniverseTemplate,
};
use crate::models::{AccountKind, Folder, ProjectMeta, ProjectSort};
use crate::storage::{now_unix, WorkspaceStore};
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use std::collections::HashSet;
use std::sync::mpsc::Receiver;
use studio_ui::{
    paint_icon, parse_hex_rgb, semibold,
    widgets::{
        icon_btn, paint_badge, paint_divider, render_context_menu_popup, segmented_control,
        small_accent_btn, small_accent_icon_btn, small_secondary_btn, small_secondary_icon_btn,
        styled_select, styled_singleline_input, truncate_text_to_width, ui_search_input,
        ContextMenuItem, ContextMenuState,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

const ACCOUNT_SWATCHES: &[&str] = &[
    "#3B82F6", "#10B981", "#8B5CF6", "#F59E0B", "#EF4444", "#EC4899", "#06B6D4",
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ProjectCtxAction {
    Open,
    Rename,
    Duplicate,
    Export,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum TemplateSourceTab {
    #[default]
    Local,
    Universe,
}

#[derive(Clone, Debug)]
enum RenameTarget {
    Project(String),
    Folder(String),
}

pub(crate) struct ProjectsModalState {
    pub current_folder_id: Option<String>,
    pub search_query: String,
    pub sort: ProjectSort,
    pub grid_view: bool,

    // Animación swipe hacia la izquierda (0.0 = explorador, 1.0 = configurador nuevo proyecto)
    pub show_create_view: bool,
    pub swipe_t: f32,

    // Formulario de nuevo proyecto (Vista 2 - exclusivo de plantillas)
    pub new_project_name: String,
    pub new_project_main_file: String,
    pub selected_template_id: Option<String>,
    /// Modal secundario de inspección de una plantilla local (vista previa ampliada + metadatos).
    pub preview_template_id: Option<String>,

    // Catálogo de plantillas de Typst Universe (@preview/...)
    pub template_source: TemplateSourceTab,
    pub universe_search: String,
    pub universe_templates: Vec<UniverseTemplate>,
    pub universe_loading: bool,
    pub universe_loaded_once: bool,
    pub universe_error: Option<String>,
    pub universe_index_rx: Option<Receiver<Result<Vec<UniverseTemplate>, String>>>,
    pub universe_thumb_rxs: Vec<Receiver<String>>,
    pub universe_thumb_requested: HashSet<String>,
    pub universe_init_rx: Option<Receiver<Result<UniverseInitResult, String>>>,
    pub universe_creating: bool,
    pub selected_universe_name: Option<String>,
    pub preview_universe_name: Option<String>,

    // Creación rápida de usuario / team en el sidebar
    pub creating_account_kind: Option<AccountKind>,
    pub new_account_name: String,
    pub new_account_color: String,

    // Creación rápida de carpeta
    pub creating_folder: bool,
    pub new_folder_name: String,

    // Renombrado inline y menú contextual
    rename_target: Option<RenameTarget>,
    rename_buf: String,
    ctx_menu: ContextMenuState,
    ctx_project_id: Option<String>,
}

impl Default for ProjectsModalState {
    fn default() -> Self {
        Self {
            current_folder_id: None,
            search_query: String::new(),
            sort: ProjectSort::LastModified,
            grid_view: true,
            show_create_view: false,
            swipe_t: 0.0,
            new_project_name: String::new(),
            new_project_main_file: "main.typ".to_string(),
            selected_template_id: None,
            preview_template_id: None,
            template_source: TemplateSourceTab::Local,
            universe_search: String::new(),
            universe_templates: Vec::new(),
            universe_loading: false,
            universe_loaded_once: false,
            universe_error: None,
            universe_index_rx: None,
            universe_thumb_rxs: Vec::new(),
            universe_thumb_requested: HashSet::new(),
            universe_init_rx: None,
            universe_creating: false,
            selected_universe_name: None,
            preview_universe_name: None,
            creating_account_kind: None,
            new_account_name: String::new(),
            new_account_color: ACCOUNT_SWATCHES[0].to_string(),
            creating_folder: false,
            new_folder_name: String::new(),
            rename_target: None,
            rename_buf: String::new(),
            ctx_menu: ContextMenuState::default(),
            ctx_project_id: None,
        }
    }
}

impl ProjectsModalState {
    pub fn open_create_view(&mut self, template_id: Option<String>) {
        self.show_create_view = true;
        self.new_project_name.clear();
        self.new_project_main_file = "main.typ".to_string();
        self.selected_template_id = template_id;
        self.preview_template_id = None;
        self.preview_universe_name = None;
    }

    pub fn back_to_list(&mut self) {
        self.show_create_view = false;
        self.preview_template_id = None;
        self.preview_universe_name = None;
    }
}

impl TypstStudioApp {
    pub(crate) fn render_projects_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.projects_modal_open {
            return;
        }

        // Animación suave de swipe horizontal
        let target_t = if self.projects_modal.show_create_view {
            1.0_f32
        } else {
            0.0_f32
        };
        let dt = ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        let diff = target_t - self.projects_modal.swipe_t;
        if diff.abs() > 0.002 {
            let step = (dt * 10.0).min(1.0);
            self.projects_modal.swipe_t += diff * step;
            if (target_t - self.projects_modal.swipe_t).abs() <= 0.002 {
                self.projects_modal.swipe_t = target_t;
            }
            ctx.request_repaint();
        } else {
            self.projects_modal.swipe_t = target_t;
        }

        let screen = ctx.content_rect();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.projects_modal.preview_universe_name.is_some() {
                self.projects_modal.preview_universe_name = None;
            } else if self.projects_modal.preview_template_id.is_some() {
                self.projects_modal.preview_template_id = None;
            } else if self.projects_modal.show_create_view {
                self.projects_modal.back_to_list();
            } else if self.projects_modal.creating_account_kind.is_some() {
                self.projects_modal.creating_account_kind = None;
            } else if self.projects_modal.creating_folder {
                self.projects_modal.creating_folder = false;
            } else if self.projects_modal.rename_target.is_some() {
                self.projects_modal.rename_target = None;
            } else {
                self.projects_modal_open = false;
                return;
            }
        }

        let card_id = Id::unique("typst_projects_modal_card");
        let card_layer = egui::LayerId::new(egui::Order::Foreground, card_id);

        // Backdrop oscuro
        egui::Area::new(Id::unique("typst_projects_modal_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(145));
                if resp.clicked() {
                    self.projects_modal_open = false;
                }
            });

        // Garantizar siempre que la tarjeta del modal quede por encima de su backdrop
        // (en egui, hacer clic en el backdrop promueve su Area al frente de Order::Foreground).
        ctx.move_to_top(card_layer);

        if !self.projects_modal_open {
            return;
        }

        let modal_w = (screen.width() - 64.0).clamp(700.0, 1020.0);
        let modal_h = (screen.height() - 64.0).clamp(480.0, 680.0);
        let modal_pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - modal_h * 0.5).round(),
        );

        let mut close_modal = false;

        egui::Area::new(card_id)
            .order(egui::Order::Foreground)
            .fixed_pos(modal_pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::ZERO)
                    .shadow(egui::Shadow {
                        offset: [0, 12],
                        blur: 32,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal.is_dark { 150 } else { 55 }),
                    })
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(modal_w, modal_h));
                        ui.set_max_size(Vec2::new(modal_w, modal_h));

                        let sidebar_w = 236.0;
                        let right_w = (modal_w - sidebar_w - 1.0).max(400.0);

                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;

                            // Columna izquierda: Usuarios locales y Teams
                            ui.allocate_ui_with_layout(
                                Vec2::new(sidebar_w, modal_h),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    self.render_accounts_sidebar(ui, pal, sidebar_w, modal_h);
                                },
                            );

                            // Separador vertical
                            let (sep_r, _) =
                                ui.allocate_exact_size(Vec2::new(1.0, modal_h), Sense::hover());
                            ui.painter().rect_filled(sep_r, CornerRadius::ZERO, pal.outline);

                            // Columna derecha: Explorador de proyectos + Swipe a Configurador
                            ui.allocate_ui_with_layout(
                                Vec2::new(right_w, modal_h),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    if self.render_projects_right_column(
                                        ui,
                                        ctx,
                                        pal,
                                        right_w,
                                        modal_h,
                                    ) {
                                        close_modal = true;
                                    }
                                },
                            );
                        });
                    });
            });

        // Menú contextual de clic derecho sobre proyectos
        let is_es = self.config.lang == StudioLang::Es;
        let ctx_items = [
            ContextMenuItem::action(
                ProjectCtxAction::Open,
                Some(Icon::FolderOpen),
                if is_es { "Abrir" } else { "Open" },
            ),
            ContextMenuItem::action(
                ProjectCtxAction::Rename,
                Some(Icon::Pencil),
                if is_es { "Renombrar" } else { "Rename" },
            ),
            ContextMenuItem::action(
                ProjectCtxAction::Duplicate,
                Some(Icon::Copy),
                if is_es { "Duplicar" } else { "Duplicate" },
            ),
            ContextMenuItem::action(
                ProjectCtxAction::Export,
                Some(Icon::Download),
                if is_es {
                    "Exportar proyecto..."
                } else {
                    "Export project..."
                },
            ),
            ContextMenuItem::Separator,
            ContextMenuItem::danger(
                ProjectCtxAction::Delete,
                Some(Icon::Trash2),
                if is_es { "Eliminar" } else { "Delete" },
            ),
        ];
        if let Some(act) = render_context_menu_popup(
            ctx,
            pal,
            "typst_project_ctx",
            &mut self.projects_modal.ctx_menu,
            &ctx_items,
        )
            && let Some(pid) = self.projects_modal.ctx_project_id.clone() {
                match act {
                    ProjectCtxAction::Open => {
                        self.open_project(&pid);
                        close_modal = true;
                    }
                    ProjectCtxAction::Rename => {
                        if let Some(p) = self.account_index.projects.iter().find(|p| p.id == pid) {
                            self.projects_modal.rename_buf = p.name.clone();
                            self.projects_modal.rename_target = Some(RenameTarget::Project(pid));
                        }
                    }
                    ProjectCtxAction::Duplicate => {
                        match self.store.duplicate_project(&self.active_account_id, &pid) {
                            Ok(copy) => {
                                self.reload_workspace_data();
                                self.toast.show(
                                    format!("Duplicado: {}", copy.name),
                                    ToastKind::Success,
                                );
                            }
                            Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                        }
                    }
                    ProjectCtxAction::Export => {
                        let proj_name = self
                            .account_index
                            .projects
                            .iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.name.as_str())
                            .unwrap_or("proyecto");
                        let safe_name: String = proj_name
                            .chars()
                            .map(|c| match c {
                                '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
                                _ => c,
                            })
                            .collect();
                        let default_zip = format!(
                            "{}.zip",
                            if safe_name.trim().is_empty() {
                                "proyecto"
                            } else {
                                safe_name.trim()
                            }
                        );
                        if let Some(zip_dest) = rfd::FileDialog::new()
                            .set_title(if is_es {
                                "Exportar proyecto como .zip"
                            } else {
                                "Export project as .zip"
                            })
                            .set_file_name(&default_zip)
                            .add_filter("ZIP", &["zip"])
                            .save_file()
                        {
                            match self.store.export_project_to_zip(
                                &self.active_account_id,
                                &pid,
                                &zip_dest,
                            ) {
                                Ok(out_zip) => {
                                    self.toast.show(
                                        if is_es {
                                            format!("Proyecto exportado: {}", out_zip.display())
                                        } else {
                                            format!("Project exported: {}", out_zip.display())
                                        },
                                        ToastKind::Success,
                                    );
                                }
                                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                            }
                        }
                    }
                    ProjectCtxAction::Delete => {
                        match self.store.delete_project(&self.active_account_id, &pid) {
                            Ok(()) => {
                                if self.active_project_id.as_deref() == Some(pid.as_str()) {
                                    self.active_project_id = None;
                                    self.active_project_name = "Sin proyecto".to_string();
                                    self.active_file_content.clear();
                                }
                                self.reload_workspace_data();
                                self.toast.show(
                                    if is_es {
                                        "Proyecto eliminado"
                                    } else {
                                        "Project deleted"
                                    },
                                    ToastKind::Info,
                                );
                            }
                            Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                        }
                    }
                }
            }

        if self.render_template_preview_modal(ctx, pal) {
            close_modal = true;
        }
        if self.render_universe_template_preview_modal(ctx, pal) {
            close_modal = true;
        }

        if close_modal {
            self.projects_modal.preview_template_id = None;
            self.projects_modal.preview_universe_name = None;
            self.projects_modal_open = false;
        }
    }

    /// Sondea en cada frame los hilos de Typst Universe (índice, miniaturas y creación de proyecto).
    pub(crate) fn poll_universe_tasks(&mut self) {
        if let Some(ref rx) = self.projects_modal.universe_index_rx
            && let Ok(res) = rx.try_recv()
        {
            self.projects_modal.universe_index_rx = None;
            self.projects_modal.universe_loading = false;
            self.projects_modal.universe_loaded_once = true;
            match res {
                Ok(list) => {
                    self.projects_modal.universe_error = None;
                    if self.projects_modal.selected_universe_name.is_none()
                        && let Some(first) = list.first()
                    {
                        self.projects_modal.selected_universe_name = Some(first.name.clone());
                    }
                    self.projects_modal.universe_templates = list;
                }
                Err(err) => {
                    self.projects_modal.universe_error = Some(err);
                }
            }
        }

        let mut remaining = Vec::new();
        for rx in std::mem::take(&mut self.projects_modal.universe_thumb_rxs) {
            match rx.try_recv() {
                Ok(key) => {
                    self.thumb_cache.invalidate(&key);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    remaining.push(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        self.projects_modal.universe_thumb_rxs = remaining;

        if let Some(ref rx) = self.projects_modal.universe_init_rx
            && let Ok(res) = rx.try_recv()
        {
            self.projects_modal.universe_init_rx = None;
            self.projects_modal.universe_creating = false;
            let is_es = self.config.lang == StudioLang::Es;
            match res {
                Ok(init) => {
                    let import_res = self.store.import_project_from_staged_dir(
                        &self.active_account_id,
                        &init.project_name,
                        init.folder_id,
                        &init.staged_dir,
                        &init.entrypoint,
                        init.thumb_path.as_deref(),
                    );
                    let _ = std::fs::remove_dir_all(&init.staged_dir);
                    match import_res {
                        Ok(proj) => {
                            self.reload_workspace_data();
                            self.open_project(&proj.id);
                            self.projects_modal.back_to_list();
                            self.projects_modal_open = false;
                            self.toast.show(
                                if is_es {
                                    format!("Proyecto creado desde Universe: {}", proj.name)
                                } else {
                                    format!("Project created from Universe: {}", proj.name)
                                },
                                ToastKind::Success,
                            );
                        }
                        Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                    }
                }
                Err(err) => {
                    self.toast.show(err, ToastKind::Error);
                }
            }
        }
    }

    fn request_universe_index(&mut self, ctx: &egui::Context, force_refresh: bool) {
        if self.projects_modal.universe_loading {
            return;
        }
        self.projects_modal.universe_loading = true;
        self.projects_modal.universe_error = None;
        let rx = spawn_fetch_universe_templates(
            self.store.root().to_path_buf(),
            force_refresh,
            ctx.clone(),
        );
        self.projects_modal.universe_index_rx = Some(rx);
    }

    fn ensure_universe_thumb_requested(
        &mut self,
        ctx: &egui::Context,
        tpl: &UniverseTemplate,
        small: bool,
    ) {
        if !tpl.has_thumbnail {
            return;
        }
        let key = tpl.thumb_cache_key(small);
        if self.projects_modal.universe_thumb_requested.contains(&key) {
            return;
        }
        let dst = universe_thumb_path(self.store.root(), tpl, small);
        if dst.is_file() {
            self.projects_modal.universe_thumb_requested.insert(key);
            return;
        }
        if self.projects_modal.universe_thumb_rxs.len() >= 6 {
            return;
        }
        self.projects_modal.universe_thumb_requested.insert(key);
        let rx = spawn_fetch_universe_thumb(
            self.store.root().to_path_buf(),
            tpl.clone(),
            small,
            ctx.clone(),
        );
        self.projects_modal.universe_thumb_rxs.push(rx);
    }

    fn start_create_from_universe_template(
        &mut self,
        ctx: &egui::Context,
        tpl: &UniverseTemplate,
    ) {
        if self.projects_modal.universe_creating {
            return;
        }
        let is_es = self.config.lang == StudioLang::Es;
        let name = if self.projects_modal.new_project_name.trim().is_empty() {
            next_available_project_name(
                &self.account_index.projects,
                self.projects_modal.current_folder_id.as_deref(),
                &tpl.name,
            )
        } else {
            self.projects_modal.new_project_name.trim().to_string()
        };
        let folder_opt = self.projects_modal.current_folder_id.clone();
        self.projects_modal.universe_creating = true;
        self.projects_modal.preview_universe_name = None;
        let rx = spawn_prepare_universe_project(
            self.store.root().to_path_buf(),
            tpl.clone(),
            name,
            folder_opt,
            ctx.clone(),
        );
        self.projects_modal.universe_init_rx = Some(rx);
        self.toast.show(
            if is_es {
                format!("Descargando {} de Typst Universe...", tpl.spec_label())
            } else {
                format!("Downloading {} from Typst Universe...", tpl.spec_label())
            },
            ToastKind::Info,
        );
    }

    // -------------------------------------------------------------------------
    // Columna Izquierda: Sidebar de Usuarios Locales y Teams
    // -------------------------------------------------------------------------

    fn render_accounts_sidebar(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        w: f32,
        h: f32,
    ) {
        let is_es = self.config.lang == StudioLang::Es;
        let bg_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(w, h));
        ui.painter().rect_filled(
            bg_rect,
            CornerRadius {
                nw: 12,
                sw: 12,
                ne: 0,
                se: 0,
            },
            pal.surface,
        );

        egui::Frame::new()
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(w - 28.0, h - 28.0));
                ui.set_max_size(Vec2::new(w - 28.0, h - 28.0));
                ui.spacing_mut().item_spacing.y = 8.0;

                // Cabecera
                ui.horizontal(|ui| {
                    let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                    paint_icon(ui.painter(), ic_r.center(), Icon::Layers, 16.0, pal.accent);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(if is_es { "Espacios" } else { "Workspaces" })
                            .font(semibold(14.0))
                            .color(pal.on_surface),
                    );
                });

                paint_divider(ui, pal);

                // Lista desplazable de Usuarios locales y Teams
                let footer_h = if self.projects_modal.creating_account_kind.is_some() {
                    150.0
                } else {
                    76.0
                };
                let list_h = (ui.available_height() - footer_h).max(120.0);

                let mut switch_to: Option<String> = None;

                ScrollArea::vertical()
                    .id_salt("projects_modal_accounts_scroll")
                    .max_height(list_h)
                    .show(ui, |ui| {
                        let inner_w = ui.available_width();
                        let users: Vec<_> = self
                            .accounts
                            .iter()
                            .filter(|a| a.kind == AccountKind::LocalUser)
                            .cloned()
                            .collect();
                        let teams: Vec<_> = self
                            .accounts
                            .iter()
                            .filter(|a| a.kind == AccountKind::Team)
                            .cloned()
                            .collect();

                        ui.label(
                            RichText::new(if is_es { "USUARIOS LOCALES" } else { "LOCAL USERS" })
                                .font(semibold(10.5))
                                .color(pal.on_surface_muted),
                        );
                        ui.add_space(2.0);
                        for acc in &users {
                            let active = acc.id == self.active_account_id;
                            if render_account_row(ui, pal, acc, active, inner_w) {
                                switch_to = Some(acc.id.clone());
                            }
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("TEAMS")
                                    .font(semibold(10.5))
                                    .color(pal.on_surface_muted),
                            );
                            ui.add_space(4.0);
                            paint_badge(
                                ui,
                                "Local",
                                pal.on_surface_muted,
                                pal.surface_elevated,
                                pal.outline,
                            );
                        });
                        ui.add_space(2.0);
                        if teams.is_empty() {
                            ui.label(
                                RichText::new(if is_es {
                                    "Aún no hay teams creados."
                                } else {
                                    "No teams created yet."
                                })
                                .size(11.5)
                                .color(pal.on_surface_muted),
                            );
                        } else {
                            for acc in &teams {
                                let active = acc.id == self.active_account_id;
                                if render_account_row(ui, pal, acc, active, inner_w) {
                                    switch_to = Some(acc.id.clone());
                                }
                            }
                        }
                    });

                if let Some(acc_id) = switch_to
                    && acc_id != self.active_account_id {
                        self.active_account_id = acc_id.clone();
                        self.projects_modal.current_folder_id = None;
                        self.projects_modal.search_query.clear();
                        self.projects_modal.back_to_list();
                        self.reload_workspace_data();
                        self.config.last_account_id = Some(acc_id);
                        self.config.save();
                    }

                ui.add_space(4.0);
                paint_divider(ui, pal);

                // Formulario inline o botones para crear Usuario / Team
                if let Some(kind) = self.projects_modal.creating_account_kind {
                    let title = match (kind, is_es) {
                        (AccountKind::LocalUser, true) => "Nuevo usuario",
                        (AccountKind::LocalUser, false) => "New user",
                        (AccountKind::Team, true) => "Nuevo team",
                        (AccountKind::Team, false) => "New team",
                    };
                    ui.label(RichText::new(title).font(semibold(12.0)).color(pal.on_surface));
                    let inner_w = ui.available_width();
                    let te = styled_singleline_input(
                        ui,
                        pal,
                        &mut self.projects_modal.new_account_name,
                        inner_w,
                        28.0,
                        if is_es { "Nombre..." } else { "Name..." },
                        false,
                    );

                    // Selector rápido de color
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for &hex in ACCOUNT_SWATCHES {
                            let (cr, cg, cb) = parse_hex_rgb(hex);
                            let col = Color32::from_rgb(cr, cg, cb);
                            let selected = self.projects_modal.new_account_color == hex;
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                            }
                            ui.painter().circle_filled(r.center(), 7.5, col);
                            if selected {
                                ui.painter().circle_stroke(
                                    r.center(),
                                    9.0,
                                    Stroke::new(1.5, pal.on_surface),
                                );
                            }
                            if resp.clicked() {
                                self.projects_modal.new_account_color = hex.to_string();
                            }
                        }
                    });

                    let submit_enter =
                        te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let mut submit_btn = false;
                    let mut cancel_btn = false;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let half = (inner_w - 6.0) * 0.5;
                        if small_accent_btn(
                            ui,
                            pal,
                            if is_es { "Crear" } else { "Create" },
                            half,
                            28.0,
                        ) {
                            submit_btn = true;
                        }
                        if small_secondary_btn(
                            ui,
                            pal,
                            if is_es { "Cancelar" } else { "Cancel" },
                            half,
                            28.0,
                        ) {
                            cancel_btn = true;
                        }
                    });

                    if submit_enter || submit_btn {
                        let name = self.projects_modal.new_account_name.trim().to_string();
                        let color = self.projects_modal.new_account_color.clone();
                        match self.store.create_account(&name, kind, &color) {
                            Ok(acc) => {
                                self.active_account_id = acc.id.clone();
                                self.projects_modal.current_folder_id = None;
                                self.projects_modal.creating_account_kind = None;
                                self.projects_modal.new_account_name.clear();
                                self.reload_workspace_data();
                                self.config.last_account_id = Some(acc.id);
                                self.config.save();
                                self.toast.show(
                                    format!("Creado: {}", acc.name),
                                    ToastKind::Success,
                                );
                            }
                            Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                        }
                    } else if cancel_btn {
                        self.projects_modal.creating_account_kind = None;
                        self.projects_modal.new_account_name.clear();
                    }
                } else {
                    let inner_w = ui.available_width();
                    if small_secondary_icon_btn(
                        ui,
                        pal,
                        Icon::UserPlus,
                        if is_es {
                            "Nuevo usuario"
                        } else {
                            "New user"
                        },
                        inner_w,
                        28.0,
                    ) {
                        self.projects_modal.creating_account_kind = Some(AccountKind::LocalUser);
                        self.projects_modal.new_account_name.clear();
                    }
                    if small_secondary_icon_btn(
                        ui,
                        pal,
                        Icon::Users,
                        if is_es { "Nuevo team" } else { "New team" },
                        inner_w,
                        28.0,
                    ) {
                        self.projects_modal.creating_account_kind = Some(AccountKind::Team);
                        self.projects_modal.new_account_name.clear();
                    }
                }
            });
    }

    // -------------------------------------------------------------------------
    // Columna Derecha: Contenedor con animación Swipe horizontal
    // -------------------------------------------------------------------------

    fn render_projects_right_column(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
        w: f32,
        h: f32,
    ) -> bool {
        let mut close_modal = false;
        let container_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(w, h));
        let _ = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());

        // Curva ease-out cúbica sobre swipe_t
        let t = self.projects_modal.swipe_t.clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        let offset_x = eased * w;

        // Vista 1: Explorador de carpetas y proyectos (usa `new_child` para no expandir el Frame padre)
        if t < 0.999 {
            let v1_rect = Rect::from_min_size(
                Pos2::new((container_rect.left() - offset_x).round(), container_rect.top()),
                Vec2::new(w, h),
            );
            let mut v1_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("projects_modal_swipe_v1")
                    .max_rect(v1_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            v1_ui.set_clip_rect(ui.clip_rect().intersect(container_rect));
            if self.render_projects_browser_view(&mut v1_ui, ctx, pal, w, h) {
                close_modal = true;
            }
        }

        // Vista 2: Configurador de nuevo proyecto + Plantillas (entra desde la derecha)
        if t > 0.001 {
            let v2_rect = Rect::from_min_size(
                Pos2::new(
                    (container_rect.left() + w - offset_x).round(),
                    container_rect.top(),
                ),
                Vec2::new(w, h),
            );
            let mut v2_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("projects_modal_swipe_v2")
                    .max_rect(v2_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            v2_ui.set_clip_rect(ui.clip_rect().intersect(container_rect));
            if self.render_create_project_view(&mut v2_ui, ctx, pal, w, h) {
                close_modal = true;
            }
        }

        close_modal
    }

    // -------------------------------------------------------------------------
    // Vista 1: Explorador de Proyectos y Carpetas (Referencia Imagen 1)
    // -------------------------------------------------------------------------

    fn render_projects_browser_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
        w: f32,
        h: f32,
    ) -> bool {
        let is_es = self.config.lang == StudioLang::Es;
        let mut close_modal = false;

        egui::Frame::new()
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(w - 32.0, h - 32.0));
                ui.set_max_size(Vec2::new(w - 32.0, h - 32.0));
                ui.spacing_mut().item_spacing.y = 10.0;

                // Fila 1: Buscador + botón cerrar modal
                ui.horizontal(|ui| {
                    let search_w = (ui.available_width() - 40.0).clamp(180.0, 320.0);
                    ui_search_input(
                        ui,
                        pal,
                        &mut self.projects_modal.search_query,
                        if is_es {
                            "Buscar en proyectos..."
                        } else {
                            "Search in projects..."
                        },
                        search_w,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_btn(
                            ui,
                            pal,
                            Icon::X,
                            if is_es { "Cerrar" } else { "Close" },
                            false,
                        )
                        .clicked()
                        {
                            close_modal = true;
                        }
                    });
                });

                // Fila 2: Acciones rápidas (Proyecto vacío / Desde plantilla) + Nueva carpeta, Vista, Orden
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if render_quick_action_card(
                        ui,
                        pal,
                        Icon::Plus,
                        if is_es {
                            "Proyecto vacío"
                        } else {
                            "Empty project"
                        },
                        if is_es {
                            "Empezar desde cero"
                        } else {
                            "Start from scratch"
                        },
                        168.0,
                    ) {
                        let base_name = if is_es {
                            "Nuevo documento"
                        } else {
                            "Untitled document"
                        };
                        let name = next_available_project_name(
                            &self.account_index.projects,
                            self.projects_modal.current_folder_id.as_deref(),
                            base_name,
                        );
                        match self.store.create_project(
                            &self.active_account_id,
                            &name,
                            self.projects_modal.current_folder_id.clone(),
                            None,
                            None,
                        ) {
                            Ok(proj) => {
                                self.reload_workspace_data();
                                self.open_project(&proj.id);
                                self.projects_modal.back_to_list();
                                self.toast.show(
                                    if is_es {
                                        format!("Proyecto creado: {}", proj.name)
                                    } else {
                                        format!("Project created: {}", proj.name)
                                    },
                                    ToastKind::Success,
                                );
                                close_modal = true;
                            }
                            Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                        }
                    }

                    let first_tpl = self.templates.first().map(|t| t.id.clone());
                    if render_quick_action_card(
                        ui,
                        pal,
                        Icon::LayoutTemplate,
                        if is_es {
                            "Desde plantilla"
                        } else {
                            "Start from template"
                        },
                        if is_es {
                            "Elige o sube una plantilla"
                        } else {
                            "Pick or upload a template"
                        },
                        182.0,
                    ) {
                        self.queue_missing_template_thumbs();
                        self.projects_modal.open_create_view(first_tpl);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        let sort_val = match self.projects_modal.sort {
                            ProjectSort::LastModified => "modified",
                            ProjectSort::Name => "name",
                            ProjectSort::Created => "created",
                        };
                        let sort_opts = if is_es {
                            [
                                ("modified", "Última modif."),
                                ("name", "Nombre"),
                                ("created", "Creación"),
                            ]
                        } else {
                            [
                                ("modified", "Last modified"),
                                ("name", "Name"),
                                ("created", "Created"),
                            ]
                        };
                        if let Some(chosen) = styled_select(
                            ui,
                            pal,
                            "projects_sort_select",
                            sort_val,
                            &sort_opts,
                            114.0,
                            28.0,
                        ) {
                            self.projects_modal.sort = match chosen.as_str() {
                                "name" => ProjectSort::Name,
                                "created" => ProjectSort::Created,
                                _ => ProjectSort::LastModified,
                            };
                        }

                        if small_secondary_icon_btn(
                            ui,
                            pal,
                            Icon::FolderPlus,
                            if is_es {
                                "Nueva carpeta"
                            } else {
                                "New folder"
                            },
                            114.0,
                            28.0,
                        ) {
                            self.projects_modal.creating_folder =
                                !self.projects_modal.creating_folder;
                            self.projects_modal.new_folder_name.clear();
                        }

                        if small_secondary_icon_btn(
                            ui,
                            pal,
                            Icon::FolderInput,
                            if is_es { "Importar" } else { "Import" },
                            92.0,
                            28.0,
                        ) && let Some(zip_file) = rfd::FileDialog::new()
                            .set_title(if is_es {
                                "Importar proyecto Typst (.zip)"
                            } else {
                                "Import Typst project (.zip)"
                            })
                            .add_filter("ZIP", &["zip"])
                            .pick_file()
                        {
                            match self.store.import_project_from_zip(
                                &self.active_account_id,
                                self.projects_modal.current_folder_id.clone(),
                                &zip_file,
                            ) {
                                Ok(proj) => {
                                    self.reload_workspace_data();
                                    self.open_project(&proj.id);
                                    self.projects_modal.back_to_list();
                                    close_modal = true;
                                    self.toast.show(
                                        if is_es {
                                            format!("Proyecto importado: {}", proj.name)
                                        } else {
                                            format!("Project imported: {}", proj.name)
                                        },
                                        ToastKind::Success,
                                    );
                                }
                                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                            }
                        }
                    });
                });

                // Barra inline para crear nueva carpeta
                if self.projects_modal.creating_folder {
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(Stroke::new(1.0, pal.outline))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let te = styled_singleline_input(
                                    ui,
                                    pal,
                                    &mut self.projects_modal.new_folder_name,
                                    240.0,
                                    28.0,
                                    if is_es {
                                        "Nombre de la carpeta..."
                                    } else {
                                        "Folder name..."
                                    },
                                    false,
                                );
                                let enter = te.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter
                                    || small_accent_btn(
                                        ui,
                                        pal,
                                        if is_es { "Crear" } else { "Create" },
                                        74.0,
                                        28.0,
                                    )
                                {
                                    let name =
                                        self.projects_modal.new_folder_name.trim().to_string();
                                    let parent = self.projects_modal.current_folder_id.clone();
                                    match self.store.create_folder(
                                        &self.active_account_id,
                                        &name,
                                        parent,
                                    ) {
                                        Ok(_) => {
                                            self.projects_modal.creating_folder = false;
                                            self.projects_modal.new_folder_name.clear();
                                            self.reload_workspace_data();
                                        }
                                        Err(e) => {
                                            self.toast.show(e.to_string(), ToastKind::Error);
                                        }
                                    }
                                }
                                if small_secondary_btn(
                                    ui,
                                    pal,
                                    if is_es { "Cancelar" } else { "Cancel" },
                                    78.0,
                                    28.0,
                                ) {
                                    self.projects_modal.creating_folder = false;
                                }
                            });
                        });
                }

                // Barra inline para renombrar proyecto o carpeta
                if let Some(target) = self.projects_modal.rename_target.clone() {
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(Stroke::new(1.0, pal.accent_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                ui.label(
                                    RichText::new(if is_es { "Renombrar:" } else { "Rename:" })
                                        .font(semibold(12.0))
                                        .color(pal.on_surface),
                                );
                                let te = styled_singleline_input(
                                    ui,
                                    pal,
                                    &mut self.projects_modal.rename_buf,
                                    220.0,
                                    28.0,
                                    if is_es { "Nuevo nombre..." } else { "New name..." },
                                    false,
                                );
                                let enter = te.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter
                                    || small_accent_btn(
                                        ui,
                                        pal,
                                        if is_es { "Guardar" } else { "Save" },
                                        76.0,
                                        28.0,
                                    )
                                {
                                    let new_name =
                                        self.projects_modal.rename_buf.trim().to_string();
                                    let res = match target {
                                        RenameTarget::Project(ref pid) => self
                                            .store
                                            .rename_project(
                                                &self.active_account_id,
                                                pid,
                                                &new_name,
                                            )
                                            .map(|p| {
                                                if self.active_project_id.as_deref()
                                                    == Some(p.id.as_str())
                                                {
                                                    self.active_project_name = p.name;
                                                }
                                            }),
                                        RenameTarget::Folder(ref fid) => self
                                            .store
                                            .rename_folder(
                                                &self.active_account_id,
                                                fid,
                                                &new_name,
                                            )
                                            .map(|_| ()),
                                    };
                                    match res {
                                        Ok(()) => {
                                            self.projects_modal.rename_target = None;
                                            self.reload_workspace_data();
                                        }
                                        Err(e) => {
                                            self.toast.show(e.to_string(), ToastKind::Error);
                                        }
                                    }
                                }
                                if small_secondary_btn(
                                    ui,
                                    pal,
                                    if is_es { "Cancelar" } else { "Cancel" },
                                    78.0,
                                    28.0,
                                ) {
                                    self.projects_modal.rename_target = None;
                                }
                            });
                        });
                }

                // Breadcrumbs: Mis Proyectos > Carpeta > Subcarpeta
                let crumbs = WorkspaceStore::folder_breadcrumbs(
                    &self.account_index,
                    self.projects_modal.current_folder_id.as_deref(),
                );
                let mut nav_folder: Option<Option<String>> = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let root_lbl = if is_es { "Mis Proyectos" } else { "My Projects" };
                    let root_resp = ui.add(
                        egui::Label::new(
                            RichText::new(root_lbl)
                                .font(semibold(13.0))
                                .color(if crumbs.is_empty() {
                                    pal.on_surface
                                } else {
                                    pal.on_surface_muted
                                }),
                        )
                        .sense(Sense::click()),
                    );
                    if root_resp.hovered() && !crumbs.is_empty() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if root_resp.clicked() {
                        nav_folder = Some(None);
                    }

                    for (idx, f) in crumbs.iter().enumerate() {
                        ui.label(RichText::new("›").size(14.0).color(pal.on_surface_muted));
                        let is_last = idx + 1 == crumbs.len();
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(&f.name)
                                    .font(semibold(13.0))
                                    .color(if is_last {
                                        pal.on_surface
                                    } else {
                                        pal.on_surface_muted
                                    }),
                            )
                            .sense(Sense::click()),
                        );
                        if resp.hovered() && !is_last {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp.clicked() && !is_last {
                            nav_folder = Some(Some(f.id.clone()));
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if icon_btn(
                            ui,
                            pal,
                            Icon::List,
                            if is_es { "Vista lista" } else { "List view" },
                            !self.projects_modal.grid_view,
                        )
                        .clicked()
                        {
                            self.projects_modal.grid_view = false;
                        }
                        if icon_btn(
                            ui,
                            pal,
                            Icon::LayoutGrid,
                            if is_es {
                                "Vista cuadrícula"
                            } else {
                                "Grid view"
                            },
                            self.projects_modal.grid_view,
                        )
                        .clicked()
                        {
                            self.projects_modal.grid_view = true;
                        }
                    });
                });
                if let Some(target) = nav_folder {
                    self.projects_modal.current_folder_id = target;
                }

                paint_divider(ui, pal);

                // Filtrado de carpetas y proyectos visibles
                let query = self.projects_modal.search_query.trim().to_lowercase();
                let cur_folder = self.projects_modal.current_folder_id.as_deref();

                let folders: Vec<Folder> = self
                    .account_index
                    .folders
                    .iter()
                    .filter(|f| {
                        if query.is_empty() {
                            f.parent_id.as_deref() == cur_folder
                        } else {
                            f.name.to_lowercase().contains(&query)
                        }
                    })
                    .cloned()
                    .collect();

                let mut projects: Vec<ProjectMeta> = self
                    .account_index
                    .projects
                    .iter()
                    .filter(|p| {
                        if query.is_empty() {
                            p.folder_id.as_deref() == cur_folder
                        } else {
                            p.name.to_lowercase().contains(&query)
                        }
                    })
                    .cloned()
                    .collect();
                WorkspaceStore::sort_projects(&mut projects, self.projects_modal.sort);

                let mut enter_folder: Option<String> = None;
                let mut delete_folder_id: Option<String> = None;
                let mut rename_folder: Option<(String, String)> = None;
                let mut open_project_id: Option<String> = None;
                let mut ctx_open: Option<(String, Pos2)> = None;

                ScrollArea::vertical()
                    .id_salt("projects_modal_grid_scroll")
                    .show(ui, |ui| {
                        let avail_w = ui.available_width();

                        if folders.is_empty() && projects.is_empty() {
                            ui.add_space(48.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(if is_es {
                                        "No hay proyectos aquí todavía"
                                    } else {
                                        "No projects here yet"
                                    })
                                    .font(semibold(13.5))
                                    .color(pal.on_surface),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(if is_es {
                                        "Crea un proyecto vacío, usa una plantilla o crea una carpeta para organizar tus documentos."
                                    } else {
                                        "Create an empty project, pick a template, or add a folder to organize your documents."
                                    })
                                    .size(12.0)
                                    .color(pal.on_surface_muted),
                                );
                            });
                            return;
                        }

                        // Carpetas
                        if !folders.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                                for folder in &folders {
                                    let (clicked, rename_req, del_req) =
                                        render_folder_chip(ui, pal, folder);
                                    if clicked {
                                        enter_folder = Some(folder.id.clone());
                                    } else if rename_req {
                                        rename_folder =
                                            Some((folder.id.clone(), folder.name.clone()));
                                    } else if del_req {
                                        delete_folder_id = Some(folder.id.clone());
                                    }
                                }
                            });
                            ui.add_space(10.0);
                        }

                        // Proyectos (Cuadrícula o Lista)
                        if self.projects_modal.grid_view {
                            let gap = 12.0;
                            let min_card_w = 142.0;
                            let cols = ((avail_w + gap) / (min_card_w + gap))
                                .floor()
                                .max(2.0) as usize;
                            let card_w = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32)
                                .floor()
                                .max(120.0);
                            let card_h = (card_w * 1.38).round();

                            for row in projects.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    for proj in row {
                                        let thumb_path = self
                                            .store
                                            .project_thumb_path(&self.active_account_id, &proj.id);
                                        let thumb_info = self
                                            .thumb_cache
                                            .get_or_load(ctx, &proj.id, &thumb_path)
                                            .map(|t| (t.id(), t.resolution_vec2()));
                                        let is_active = self.active_project_id.as_deref()
                                            == Some(proj.id.as_str());
                                        let (clicked, right_click) = render_project_card(
                                            ui, pal, proj, thumb_info, is_active, card_w, card_h,
                                        );
                                        if clicked {
                                            open_project_id = Some(proj.id.clone());
                                        }
                                        if let Some(pos) = right_click {
                                            ctx_open = Some((proj.id.clone(), pos));
                                        }
                                    }
                                });
                                ui.add_space(gap);
                            }
                        } else {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for proj in &projects {
                                let is_active =
                                    self.active_project_id.as_deref() == Some(proj.id.as_str());
                                let (clicked, right_click) =
                                    render_project_list_row(ui, pal, proj, is_active, avail_w);
                                if clicked {
                                    open_project_id = Some(proj.id.clone());
                                }
                                if let Some(pos) = right_click {
                                    ctx_open = Some((proj.id.clone(), pos));
                                }
                            }
                        }
                    });

                if let Some(fid) = enter_folder {
                    self.projects_modal.current_folder_id = Some(fid);
                }
                if let Some((fid, fname)) = rename_folder {
                    self.projects_modal.rename_buf = fname;
                    self.projects_modal.rename_target = Some(RenameTarget::Folder(fid));
                }
                if let Some(fid) = delete_folder_id {
                    match self.store.delete_folder(&self.active_account_id, &fid) {
                        Ok(()) => {
                            if self.projects_modal.current_folder_id.as_deref()
                                == Some(fid.as_str())
                            {
                                self.projects_modal.current_folder_id = None;
                            }
                            self.reload_workspace_data();
                        }
                        Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                    }
                }
                if let Some(pid) = open_project_id {
                    self.open_project(&pid);
                    close_modal = true;
                }
                if let Some((pid, pos)) = ctx_open {
                    self.projects_modal.ctx_project_id = Some(pid);
                    self.projects_modal.ctx_menu.open_at(pos);
                }
            });

        close_modal
    }

    // -------------------------------------------------------------------------
    // Vista 2 (Swipe izquierda): Configurar Nuevo Proyecto y Plantillas
    // -------------------------------------------------------------------------

    fn render_create_project_view(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
        w: f32,
        h: f32,
    ) -> bool {
        let is_es = self.config.lang == StudioLang::Es;
        let mut close_modal = false;

        egui::Frame::new()
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(w - 32.0, h - 32.0));
                ui.set_max_size(Vec2::new(w - 32.0, h - 32.0));
                ui.spacing_mut().item_spacing.y = 10.0;

                // Cabecera con botón Volver (swipe inverso)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if small_secondary_icon_btn(
                        ui,
                        pal,
                        Icon::ArrowLeft,
                        if is_es { "Volver" } else { "Back" },
                        86.0,
                        28.0,
                    ) {
                        self.projects_modal.back_to_list();
                    }
                    ui.label(
                        RichText::new(if is_es {
                            "Crear desde plantilla"
                        } else {
                            "Create from template"
                        })
                        .font(semibold(14.5))
                        .color(pal.on_surface),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_btn(
                            ui,
                            pal,
                            Icon::X,
                            if is_es { "Cerrar" } else { "Close" },
                            false,
                        )
                        .clicked()
                        {
                            close_modal = true;
                        }
                    });
                });

                paint_divider(ui, pal);

                // Campos de configuración: Nombre + Archivo principal + Carpeta destino
                let avail_w = ui.available_width();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    let name_w = (avail_w * 0.62).max(200.0);
                    let main_w = (avail_w - name_w - 12.0).max(120.0);

                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(if is_es {
                                "Nombre del proyecto"
                            } else {
                                "Project name"
                            })
                            .font(semibold(12.0))
                            .color(pal.on_surface),
                        );
                        styled_singleline_input(
                            ui,
                            pal,
                            &mut self.projects_modal.new_project_name,
                            name_w,
                            30.0,
                            if is_es {
                                "Ej. Carta Poder, Informe Q4..."
                            } else {
                                "e.g. Report, Thesis..."
                            },
                            false,
                        );
                    });

                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(if is_es {
                                "Archivo principal"
                            } else {
                                "Main file"
                            })
                            .font(semibold(12.0))
                            .color(pal.on_surface),
                        );
                        styled_singleline_input(
                            ui,
                            pal,
                            &mut self.projects_modal.new_project_main_file,
                            main_w,
                            30.0,
                            "main.typ",
                            true,
                        );
                    });
                });

                // Sección Plantillas: pestañas Locales | Typst Universe + acciones derechas
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let src_opts = if is_es {
                        [
                            (TemplateSourceTab::Local, Some(Icon::Folder), "Locales"),
                            (TemplateSourceTab::Universe, Some(Icon::Globe), "Typst Universe"),
                        ]
                    } else {
                        [
                            (TemplateSourceTab::Local, Some(Icon::Folder), "Local"),
                            (TemplateSourceTab::Universe, Some(Icon::Globe), "Typst Universe"),
                        ]
                    };
                    let prev_src = self.projects_modal.template_source;
                    let _ = segmented_control(
                        ui,
                        pal,
                        &src_opts,
                        &mut self.projects_modal.template_source,
                        236.0,
                        28.0,
                    );
                    if self.projects_modal.template_source == TemplateSourceTab::Universe
                        && (prev_src != TemplateSourceTab::Universe
                            || (!self.projects_modal.universe_loaded_once
                                && !self.projects_modal.universe_loading))
                    {
                        self.request_universe_index(ctx, false);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        match self.projects_modal.template_source {
                            TemplateSourceTab::Local => {
                                if small_secondary_icon_btn(
                                    ui,
                                    pal,
                                    Icon::FolderUp,
                                    if is_es {
                                        "Subir carpeta"
                                    } else {
                                        "Upload folder"
                                    },
                                    116.0,
                                    28.0,
                                )
                                    && let Some(dir) = rfd::FileDialog::new()
                                        .set_title(if is_es {
                                            "Seleccionar carpeta de plantilla Typst"
                                        } else {
                                            "Select Typst template folder"
                                        })
                                        .pick_folder()
                                {
                                    let tpl_name = dir
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("Plantilla")
                                        .to_string();
                                    match self.store.import_template_from_dir(
                                        &tpl_name,
                                        "Plantilla importada desde carpeta",
                                        "Personalizada",
                                        &dir,
                                        None,
                                    ) {
                                        Ok(tpl) => {
                                            self.projects_modal.selected_template_id =
                                                Some(tpl.id.clone());
                                            self.reload_workspace_data();
                                            self.queue_missing_template_thumbs();
                                            self.toast.show(
                                                format!("Plantilla agregada: {}", tpl.name),
                                                ToastKind::Success,
                                            );
                                        }
                                        Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                                    }
                                }

                                if small_secondary_icon_btn(
                                    ui,
                                    pal,
                                    Icon::Upload,
                                    if is_es { "Subir .typ" } else { "Upload .typ" },
                                    100.0,
                                    28.0,
                                )
                                    && let Some(file) = rfd::FileDialog::new()
                                        .set_title(if is_es {
                                            "Seleccionar archivo .typ como plantilla"
                                        } else {
                                            "Select .typ template file"
                                        })
                                        .add_filter("Typst", &["typ"])
                                        .pick_file()
                                {
                                    let tpl_name = file
                                        .file_stem()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("Plantilla")
                                        .to_string();
                                    match self.store.import_template_from_file(
                                        &tpl_name,
                                        "Plantilla importada desde archivo .typ",
                                        "Personalizada",
                                        &file,
                                    ) {
                                        Ok(tpl) => {
                                            self.projects_modal.selected_template_id =
                                                Some(tpl.id.clone());
                                            self.reload_workspace_data();
                                            self.queue_missing_template_thumbs();
                                            self.toast.show(
                                                format!("Plantilla agregada: {}", tpl.name),
                                                ToastKind::Success,
                                            );
                                        }
                                        Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                                    }
                                }
                            }
                            TemplateSourceTab::Universe => {
                                if icon_btn(
                                    ui,
                                    pal,
                                    Icon::RefreshCw,
                                    if is_es {
                                        "Actualizar catálogo de Typst Universe"
                                    } else {
                                        "Refresh Typst Universe catalog"
                                    },
                                    self.projects_modal.universe_loading,
                                )
                                .clicked()
                                {
                                    self.request_universe_index(ctx, true);
                                }
                                let search_w = (ui.available_width() - 8.0).clamp(130.0, 240.0);
                                ui_search_input(
                                    ui,
                                    pal,
                                    &mut self.projects_modal.universe_search,
                                    if is_es {
                                        "Buscar en Universe..."
                                    } else {
                                        "Search Universe..."
                                    },
                                    search_w,
                                );
                            }
                        }
                    });
                });

                // Galería de plantillas (Locales o Typst Universe, con pie anclado abajo)
                let footer_reserve = 52.0;
                let gallery_h = (ui.available_height() - footer_reserve).max(120.0);
                let mut delete_tpl_id: Option<String> = None;
                let templates_snapshot = self.templates.clone();

                // Asegurar que haya una plantilla local seleccionada si existe alguna
                if self.projects_modal.selected_template_id.is_none()
                    && let Some(first) = templates_snapshot.first()
                {
                    self.projects_modal.selected_template_id = Some(first.id.clone());
                }

                match self.projects_modal.template_source {
                    TemplateSourceTab::Local => {
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), gallery_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("projects_modal_templates_scroll")
                                    .auto_shrink([false, false])
                                    .max_height(gallery_h)
                                    .show(ui, |ui| {
                                        let inner_w = (ui.available_width() - 4.0).max(180.0);
                                        let gap = 10.0;
                                        let cols = if inner_w >= 540.0 { 3 } else { 2 };
                                        let card_w = ((inner_w - gap * (cols as f32 - 1.0))
                                            / cols as f32)
                                            .floor()
                                            .max(160.0);

                                        if templates_snapshot.is_empty() {
                                            ui.add_space(32.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(if is_es {
                                                        "Aún no hay plantillas disponibles"
                                                    } else {
                                                        "No templates available yet"
                                                    })
                                                    .font(semibold(13.0))
                                                    .color(pal.on_surface),
                                                );
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(if is_es {
                                                        "Sube un archivo .typ o una carpeta para agregar tu primera plantilla."
                                                    } else {
                                                        "Upload a .typ file or folder to add your first template."
                                                    })
                                                    .size(11.5)
                                                    .color(pal.on_surface_muted),
                                                );
                                            });
                                            return;
                                        }

                                        for row in templates_snapshot.chunks(cols) {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = gap;
                                                for tpl in row {
                                                    let selected = self
                                                        .projects_modal
                                                        .selected_template_id
                                                        .as_deref()
                                                        == Some(tpl.id.as_str());
                                                    let thumb_path =
                                                        self.store.template_thumb_path(&tpl.id);
                                                    let thumb_key = format!("tpl_{}", tpl.id);
                                                    let thumb_info = self
                                                        .thumb_cache
                                                        .get_or_load(ctx, &thumb_key, &thumb_path)
                                                        .map(|t| (t.id(), t.resolution_vec2()));
                                                    let (clicked, del) =
                                                        render_template_option_card(
                                                            ui,
                                                            pal,
                                                            &tpl.name,
                                                            &tpl.description,
                                                            &tpl.category,
                                                            thumb_info,
                                                            selected,
                                                            !tpl.is_builtin,
                                                            card_w,
                                                            is_es,
                                                        );
                                                    if clicked {
                                                        self.projects_modal.selected_template_id =
                                                            Some(tpl.id.clone());
                                                        self.projects_modal.preview_template_id =
                                                            Some(tpl.id.clone());
                                                    }
                                                    if del {
                                                        delete_tpl_id = Some(tpl.id.clone());
                                                    }
                                                }
                                            });
                                            ui.add_space(gap);
                                        }
                                    });
                            },
                        );
                    }
                    TemplateSourceTab::Universe => {
                        let q = self.projects_modal.universe_search.trim().to_lowercase();
                        let filtered: Vec<UniverseTemplate> = self
                            .projects_modal
                            .universe_templates
                            .iter()
                            .filter(|t| {
                                if q.is_empty() {
                                    return true;
                                }
                                t.name.to_lowercase().contains(&q)
                                    || t.description.to_lowercase().contains(&q)
                                    || t.categories.iter().any(|c| c.to_lowercase().contains(&q))
                            })
                            .take(60)
                            .cloned()
                            .collect();

                        let mut to_request_thumbs: Vec<UniverseTemplate> = Vec::new();
                        let mut clicked_uni: Option<String> = None;
                        let mut retry_universe = false;

                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), gallery_h),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ScrollArea::vertical()
                                    .id_salt("projects_modal_universe_scroll")
                                    .auto_shrink([false, false])
                                    .max_height(gallery_h)
                                    .show(ui, |ui| {
                                        let inner_w = (ui.available_width() - 4.0).max(180.0);
                                        let gap = 10.0;
                                        let cols = if inner_w >= 540.0 { 3 } else { 2 };
                                        let card_w = ((inner_w - gap * (cols as f32 - 1.0))
                                            / cols as f32)
                                            .floor()
                                            .max(160.0);

                                        if self.projects_modal.universe_loading
                                            && self.projects_modal.universe_templates.is_empty()
                                        {
                                            ui.add_space(40.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(if is_es {
                                                        "Conectando con Typst Universe..."
                                                    } else {
                                                        "Connecting to Typst Universe..."
                                                    })
                                                    .font(semibold(13.0))
                                                    .color(pal.on_surface),
                                                );
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new(if is_es {
                                                        "Descargando el índice oficial de plantillas (@preview)."
                                                    } else {
                                                        "Downloading official template index (@preview)."
                                                    })
                                                    .size(11.5)
                                                    .color(pal.on_surface_muted),
                                                );
                                            });
                                            return;
                                        }

                                        if let Some(ref err) = self.projects_modal.universe_error
                                            && self.projects_modal.universe_templates.is_empty()
                                        {
                                            ui.add_space(32.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(err)
                                                        .size(12.0)
                                                        .color(pal.red_disconnect),
                                                );
                                                ui.add_space(8.0);
                                                if small_secondary_btn(
                                                    ui,
                                                    pal,
                                                    if is_es { "Reintentar" } else { "Retry" },
                                                    96.0,
                                                    28.0,
                                                ) {
                                                    retry_universe = true;
                                                }
                                            });
                                            return;
                                        }

                                        if filtered.is_empty() {
                                            ui.add_space(36.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    RichText::new(if is_es {
                                                        "No se encontraron plantillas con ese filtro"
                                                    } else {
                                                        "No templates matched that filter"
                                                    })
                                                    .font(semibold(12.5))
                                                    .color(pal.on_surface_muted),
                                                );
                                            });
                                            return;
                                        }

                                        for row in filtered.chunks(cols) {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = gap;
                                                for tpl in row {
                                                    let selected = self
                                                        .projects_modal
                                                        .selected_universe_name
                                                        .as_deref()
                                                        == Some(tpl.name.as_str());
                                                    let thumb_path = universe_thumb_path(
                                                        self.store.root(),
                                                        tpl,
                                                        true,
                                                    );
                                                    let thumb_key = tpl.thumb_cache_key(true);
                                                    let thumb_info = self
                                                        .thumb_cache
                                                        .get_or_load(ctx, &thumb_key, &thumb_path)
                                                        .map(|t| (t.id(), t.resolution_vec2()));
                                                    if thumb_info.is_none() && tpl.has_thumbnail {
                                                        to_request_thumbs.push(tpl.clone());
                                                    }
                                                    let (clicked, _) =
                                                        render_template_option_card(
                                                            ui,
                                                            pal,
                                                            &tpl.name,
                                                            &tpl.description,
                                                            tpl.primary_category(),
                                                            thumb_info,
                                                            selected,
                                                            false,
                                                            card_w,
                                                            is_es,
                                                        );
                                                    if clicked {
                                                        clicked_uni = Some(tpl.name.clone());
                                                    }
                                                }
                                            });
                                            ui.add_space(gap);
                                        }
                                    });
                            },
                        );

                        if retry_universe {
                            self.request_universe_index(ctx, true);
                        }
                        for tpl in to_request_thumbs {
                            self.ensure_universe_thumb_requested(ctx, &tpl, true);
                        }
                        if let Some(name) = clicked_uni {
                            self.projects_modal.selected_universe_name = Some(name.clone());
                            self.projects_modal.preview_universe_name = Some(name);
                        }
                    }
                }

                if let Some(tid) = delete_tpl_id {
                    match self.store.delete_template(&tid) {
                        Ok(()) => {
                            if self.projects_modal.selected_template_id.as_deref()
                                == Some(tid.as_str())
                            {
                                self.projects_modal.selected_template_id = None;
                            }
                            if self.projects_modal.preview_template_id.as_deref()
                                == Some(tid.as_str())
                            {
                                self.projects_modal.preview_template_id = None;
                            }
                            self.reload_workspace_data();
                        }
                        Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                    }
                }

                paint_divider(ui, pal);

                // Footer anclado al fondo: Carpeta + Cancelar + Crear proyecto
                ui.horizontal(|ui| {
                    let folder_lbl = self
                        .projects_modal
                        .current_folder_id
                        .as_deref()
                        .and_then(|fid| self.account_index.folders.iter().find(|f| f.id == fid))
                        .map(|f| f.name.as_str())
                        .unwrap_or(if is_es { "Raíz" } else { "Root" });
                    ui.label(
                        RichText::new(format!(
                            "{}: {folder_lbl}",
                            if is_es { "Carpeta" } else { "Folder" }
                        ))
                        .size(11.5)
                        .color(pal.on_surface_muted),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let create_lbl = if self.projects_modal.universe_creating {
                            if is_es {
                                "Descargando..."
                            } else {
                                "Downloading..."
                            }
                        } else if is_es {
                            "Crear proyecto"
                        } else {
                            "Create project"
                        };
                        if small_accent_icon_btn(ui, pal, Icon::Plus, create_lbl, 134.0, 30.0)
                            && !self.projects_modal.universe_creating
                        {
                            match self.projects_modal.template_source {
                                TemplateSourceTab::Local => {
                                    let name =
                                        if self.projects_modal.new_project_name.trim().is_empty() {
                                            if is_es {
                                                "Nuevo documento".to_string()
                                            } else {
                                                "Untitled document".to_string()
                                            }
                                        } else {
                                            self.projects_modal.new_project_name.trim().to_string()
                                        };
                                    let main_f = self.projects_modal.new_project_main_file.trim();
                                    let main_opt = if main_f.is_empty() {
                                        None
                                    } else {
                                        Some(main_f)
                                    };
                                    let tpl_opt =
                                        self.projects_modal.selected_template_id.as_deref();
                                    let folder_opt = self.projects_modal.current_folder_id.clone();

                                    match self.store.create_project(
                                        &self.active_account_id,
                                        &name,
                                        folder_opt,
                                        main_opt,
                                        tpl_opt,
                                    ) {
                                        Ok(proj) => {
                                            self.reload_workspace_data();
                                            self.open_project(&proj.id);
                                            self.projects_modal.back_to_list();
                                            self.toast.show(
                                                format!("Proyecto creado: {}", proj.name),
                                                ToastKind::Success,
                                            );
                                            close_modal = true;
                                        }
                                        Err(e) => {
                                            self.toast.show(e.to_string(), ToastKind::Error)
                                        }
                                    }
                                }
                                TemplateSourceTab::Universe => {
                                    if let Some(tpl) = self
                                        .projects_modal
                                        .selected_universe_name
                                        .as_deref()
                                        .and_then(|n| {
                                            self.projects_modal
                                                .universe_templates
                                                .iter()
                                                .find(|t| t.name == n)
                                        })
                                        .cloned()
                                    {
                                        self.start_create_from_universe_template(ctx, &tpl);
                                    } else {
                                        self.toast.show(
                                            if is_es {
                                                "Selecciona una plantilla de Typst Universe"
                                            } else {
                                                "Select a Typst Universe template"
                                            },
                                            ToastKind::Info,
                                        );
                                    }
                                }
                            }
                        }

                        if small_secondary_btn(
                            ui,
                            pal,
                            if is_es { "Cancelar" } else { "Cancel" },
                            88.0,
                            30.0,
                        ) {
                            self.projects_modal.back_to_list();
                        }
                    });
                });
            });

        close_modal
    }

    fn render_template_preview_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) -> bool {
        let Some(tpl_id) = self.projects_modal.preview_template_id.clone() else {
            return false;
        };
        let Some(tpl) = self.templates.iter().find(|t| t.id == tpl_id).cloned() else {
            self.projects_modal.preview_template_id = None;
            return false;
        };

        let is_es = self.config.lang == StudioLang::Es;
        let screen = ctx.content_rect();
        let mut close_preview = false;
        let mut create_from_preview = false;

        let tpl_card_id = Id::unique("typst_template_preview_card");
        let tpl_card_layer = egui::LayerId::new(egui::Order::Tooltip, tpl_card_id);

        // Backdrop secundario encima del modal de Espacios
        egui::Area::new(Id::unique("typst_template_preview_backdrop"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(135));
                if resp.clicked() {
                    close_preview = true;
                }
            });
        ctx.move_to_top(tpl_card_layer);

        let modal_w = (screen.width() - 96.0).clamp(520.0, 760.0);
        let modal_h = (screen.height() - 96.0).clamp(400.0, 580.0);
        let modal_pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - modal_h * 0.5).round(),
        );

        let thumb_path = self.store.template_thumb_path(&tpl.id);
        let thumb_key = format!("tpl_{}", tpl.id);
        let thumb_info = self
            .thumb_cache
            .get_or_load(ctx, &thumb_key, &thumb_path)
            .map(|t| (t.id(), t.resolution_vec2()));

        egui::Area::new(tpl_card_id)
            .order(egui::Order::Tooltip)
            .fixed_pos(modal_pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.accent_border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16))
                    .shadow(egui::Shadow {
                        offset: [0, 14],
                        blur: 36,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal.is_dark { 170 } else { 65 }),
                    })
                    .show(ui, |ui| {
                        let iw = modal_w - 32.0;
                        let ih = modal_h - 32.0;
                        ui.set_min_size(Vec2::new(iw, ih));
                        ui.set_max_size(Vec2::new(iw, ih));
                        ui.spacing_mut().item_spacing.y = 10.0;

                        // Cabecera
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&tpl.name)
                                    .font(semibold(15.0))
                                    .color(pal.on_surface),
                            );
                            paint_badge(
                                ui,
                                &tpl.category,
                                pal.accent_on_soft,
                                pal.accent_soft,
                                pal.accent_border,
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_btn(
                                    ui,
                                    pal,
                                    Icon::X,
                                    if is_es { "Cerrar" } else { "Close" },
                                    false,
                                )
                                .clicked()
                                {
                                    close_preview = true;
                                }
                            });
                        });

                        paint_divider(ui, pal);

                        // Cuerpo: vista previa grande a la izquierda + información a la derecha
                        let footer_h = 46.0;
                        let body_h = (ui.available_height() - footer_h).max(180.0);
                        let preview_w = (iw * 0.56).floor().max(220.0);
                        let info_w = (iw - preview_w - 14.0).max(160.0);

                        ui.allocate_ui_with_layout(
                            Vec2::new(iw, body_h),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 14.0;

                                // Contenedor de vista previa con proporción real (`contain`)
                                let (pr, _) = ui.allocate_exact_size(
                                    Vec2::new(preview_w, body_h),
                                    Sense::hover(),
                                );
                                ui.painter().rect(
                                    pr,
                                    CornerRadius::same(10),
                                    pal.surface,
                                    Stroke::new(1.0, pal.outline),
                                    StrokeKind::Inside,
                                );
                                if let Some((tex, sz)) = thumb_info {
                                    paint_contained_page_thumb(ui.painter(), pr.shrink(12.0), tex, sz, pal);
                                } else {
                                    ui.painter().text(
                                        pr.center(),
                                        egui::Align2::CENTER_CENTER,
                                        if is_es {
                                            "Generando vista previa..."
                                        } else {
                                            "Rendering preview..."
                                        },
                                        FontId::proportional(12.0),
                                        pal.on_surface_muted,
                                    );
                                }

                                // Columna de metadatos
                                ui.allocate_ui_with_layout(
                                    Vec2::new(info_w, body_h),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 8.0;
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Descripción"
                                            } else {
                                                "Description"
                                            })
                                            .font(semibold(12.0))
                                            .color(pal.on_surface),
                                        );
                                        ui.label(
                                            RichText::new(if tpl.description.trim().is_empty() {
                                                if is_es {
                                                    "Sin descripción."
                                                } else {
                                                    "No description."
                                                }
                                            } else {
                                                tpl.description.as_str()
                                            })
                                            .size(12.0)
                                            .color(pal.on_surface_muted),
                                        );

                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Archivo principal"
                                            } else {
                                                "Main file"
                                            })
                                            .font(semibold(12.0))
                                            .color(pal.on_surface),
                                        );
                                        ui.label(
                                            RichText::new(&tpl.main_file)
                                                .font(FontId::monospace(11.5))
                                                .color(pal.accent_on_soft),
                                        );

                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Origen"
                                            } else {
                                                "Source"
                                            })
                                            .font(semibold(12.0))
                                            .color(pal.on_surface),
                                        );
                                        ui.label(
                                            RichText::new(if tpl.is_builtin {
                                                if is_es {
                                                    "Integrada en Typst Studio"
                                                } else {
                                                    "Built into Typst Studio"
                                                }
                                            } else if is_es {
                                                "Plantilla personalizada local"
                                            } else {
                                                "Local custom template"
                                            })
                                            .size(11.5)
                                            .color(pal.on_surface_muted),
                                        );
                                    },
                                );
                            },
                        );

                        paint_divider(ui, pal);

                        // Footer anclado abajo
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if small_accent_icon_btn(
                                    ui,
                                    pal,
                                    Icon::Plus,
                                    if is_es {
                                        "Usar esta plantilla"
                                    } else {
                                        "Use this template"
                                    },
                                    150.0,
                                    30.0,
                                ) {
                                    create_from_preview = true;
                                }
                                if small_secondary_btn(
                                    ui,
                                    pal,
                                    if is_es { "Cerrar" } else { "Close" },
                                    84.0,
                                    30.0,
                                ) {
                                    close_preview = true;
                                }
                            });
                        });
                    });
            });

        if create_from_preview {
            let name = if self.projects_modal.new_project_name.trim().is_empty() {
                next_available_project_name(
                    &self.account_index.projects,
                    self.projects_modal.current_folder_id.as_deref(),
                    &tpl.name,
                )
            } else {
                self.projects_modal.new_project_name.trim().to_string()
            };
            let main_f = self.projects_modal.new_project_main_file.trim();
            let main_opt = if main_f.is_empty() || main_f == "main.typ" {
                None
            } else {
                Some(main_f)
            };
            match self.store.create_project(
                &self.active_account_id,
                &name,
                self.projects_modal.current_folder_id.clone(),
                main_opt,
                Some(&tpl.id),
            ) {
                Ok(proj) => {
                    self.reload_workspace_data();
                    self.open_project(&proj.id);
                    self.projects_modal.back_to_list();
                    self.toast.show(
                        if is_es {
                            format!("Proyecto creado: {}", proj.name)
                        } else {
                            format!("Project created: {}", proj.name)
                        },
                        ToastKind::Success,
                    );
                    return true;
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }

        if close_preview {
            self.projects_modal.preview_template_id = None;
        }
        false
    }

    fn render_universe_template_preview_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) -> bool {
        let Some(uni_name) = self.projects_modal.preview_universe_name.clone() else {
            return false;
        };
        let Some(tpl) = self
            .projects_modal
            .universe_templates
            .iter()
            .find(|t| t.name == uni_name)
            .cloned()
        else {
            self.projects_modal.preview_universe_name = None;
            return false;
        };

        // Solicitar versión grande de la miniatura si aún no está en caché
        if tpl.has_thumbnail {
            self.ensure_universe_thumb_requested(ctx, &tpl, false);
        }

        let is_es = self.config.lang == StudioLang::Es;
        let screen = ctx.content_rect();
        let mut close_preview = false;
        let mut create_from_uni = false;

        let uni_card_id = Id::unique("typst_uni_preview_card");
        let uni_card_layer = egui::LayerId::new(egui::Order::Tooltip, uni_card_id);

        egui::Area::new(Id::unique("typst_uni_preview_backdrop"))
            .order(egui::Order::Tooltip)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, CornerRadius::ZERO, Color32::from_black_alpha(135));
                if resp.clicked() {
                    close_preview = true;
                }
            });
        ctx.move_to_top(uni_card_layer);

        let modal_w = (screen.width() - 96.0).clamp(520.0, 760.0);
        let modal_h = (screen.height() - 96.0).clamp(400.0, 580.0);
        let modal_pos = Pos2::new(
            (screen.center().x - modal_w * 0.5).round(),
            (screen.center().y - modal_h * 0.5).round(),
        );

        let large_path = universe_thumb_path(self.store.root(), &tpl, false);
        let large_key = tpl.thumb_cache_key(false);
        let thumb_info = self
            .thumb_cache
            .get_or_load(ctx, &large_key, &large_path)
            .map(|t| (t.id(), t.resolution_vec2()))
            .or_else(|| {
                let small_path = universe_thumb_path(self.store.root(), &tpl, true);
                let small_key = tpl.thumb_cache_key(true);
                self.thumb_cache
                    .get_or_load(ctx, &small_key, &small_path)
                    .map(|t| (t.id(), t.resolution_vec2()))
            });

        egui::Area::new(uni_card_id)
            .order(egui::Order::Tooltip)
            .fixed_pos(modal_pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.accent_border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::same(16))
                    .shadow(egui::Shadow {
                        offset: [0, 14],
                        blur: 36,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal.is_dark { 170 } else { 65 }),
                    })
                    .show(ui, |ui| {
                        let iw = modal_w - 32.0;
                        let ih = modal_h - 32.0;
                        ui.set_min_size(Vec2::new(iw, ih));
                        ui.set_max_size(Vec2::new(iw, ih));
                        ui.spacing_mut().item_spacing.y = 10.0;

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&tpl.name)
                                    .font(semibold(15.0))
                                    .color(pal.on_surface),
                            );
                            paint_badge(
                                ui,
                                &format!("v{}", tpl.version),
                                pal.accent_on_soft,
                                pal.accent_soft,
                                pal.accent_border,
                            );
                            paint_badge(
                                ui,
                                tpl.primary_category(),
                                pal.on_surface_muted,
                                pal.surface_elevated,
                                pal.outline,
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if icon_btn(
                                    ui,
                                    pal,
                                    Icon::X,
                                    if is_es { "Cerrar" } else { "Close" },
                                    false,
                                )
                                .clicked()
                                {
                                    close_preview = true;
                                }
                            });
                        });

                        paint_divider(ui, pal);

                        let footer_h = 46.0;
                        let body_h = (ui.available_height() - footer_h).max(180.0);
                        let preview_w = (iw * 0.56).floor().max(220.0);
                        let info_w = (iw - preview_w - 14.0).max(160.0);

                        ui.allocate_ui_with_layout(
                            Vec2::new(iw, body_h),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 14.0;

                                let (pr, _) = ui.allocate_exact_size(
                                    Vec2::new(preview_w, body_h),
                                    Sense::hover(),
                                );
                                ui.painter().rect(
                                    pr,
                                    CornerRadius::same(10),
                                    pal.surface,
                                    Stroke::new(1.0, pal.outline),
                                    StrokeKind::Inside,
                                );
                                if let Some((tex, sz)) = thumb_info {
                                    paint_contained_page_thumb(
                                        ui.painter(),
                                        pr.shrink(12.0),
                                        tex,
                                        sz,
                                        pal,
                                    );
                                } else {
                                    ui.painter().text(
                                        pr.center(),
                                        egui::Align2::CENTER_CENTER,
                                        if tpl.has_thumbnail {
                                            if is_es {
                                                "Cargando vista previa..."
                                            } else {
                                                "Loading preview..."
                                            }
                                        } else if is_es {
                                            "Sin miniatura"
                                        } else {
                                            "No thumbnail"
                                        },
                                        FontId::proportional(12.0),
                                        pal.on_surface_muted,
                                    );
                                }

                                ui.allocate_ui_with_layout(
                                    Vec2::new(info_w, body_h),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.y = 7.0;
                                        ui.label(
                                            RichText::new("Typst Universe")
                                                .font(semibold(11.5))
                                                .color(pal.accent),
                                        );
                                        ui.label(
                                            RichText::new(tpl.spec_label())
                                                .font(FontId::monospace(11.5))
                                                .color(pal.on_surface),
                                        );

                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Descripción"
                                            } else {
                                                "Description"
                                            })
                                            .font(semibold(12.0))
                                            .color(pal.on_surface),
                                        );
                                        ui.label(
                                            RichText::new(if tpl.description.trim().is_empty() {
                                                if is_es {
                                                    "Sin descripción."
                                                } else {
                                                    "No description."
                                                }
                                            } else {
                                                tpl.description.as_str()
                                            })
                                            .size(12.0)
                                            .color(pal.on_surface_muted),
                                        );

                                        if !tpl.authors.is_empty() {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(if is_es {
                                                    "Autores"
                                                } else {
                                                    "Authors"
                                                })
                                                .font(semibold(12.0))
                                                .color(pal.on_surface),
                                            );
                                            let authors_clean: Vec<String> = tpl
                                                .authors
                                                .iter()
                                                .map(|a| {
                                                    a.split('<')
                                                        .next()
                                                        .unwrap_or(a)
                                                        .trim()
                                                        .to_string()
                                                })
                                                .collect();
                                            ui.label(
                                                RichText::new(authors_clean.join(", "))
                                                    .size(11.5)
                                                    .color(pal.on_surface_muted),
                                            );
                                        }

                                        if let Some(ref lic) = tpl.license {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(format!(
                                                    "{}: {lic}",
                                                    if is_es { "Licencia" } else { "License" }
                                                ))
                                                .size(11.0)
                                                .color(pal.on_surface_muted),
                                            );
                                        }
                                    },
                                );
                            },
                        );

                        paint_divider(ui, pal);

                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if small_accent_icon_btn(
                                    ui,
                                    pal,
                                    Icon::Download,
                                    if self.projects_modal.universe_creating {
                                        if is_es {
                                            "Descargando..."
                                        } else {
                                            "Downloading..."
                                        }
                                    } else if is_es {
                                        "Usar esta plantilla"
                                    } else {
                                        "Use this template"
                                    },
                                    154.0,
                                    30.0,
                                ) && !self.projects_modal.universe_creating
                                {
                                    create_from_uni = true;
                                }
                                if small_secondary_btn(
                                    ui,
                                    pal,
                                    if is_es { "Cerrar" } else { "Close" },
                                    84.0,
                                    30.0,
                                ) {
                                    close_preview = true;
                                }
                            });
                        });
                    });
            });

        if create_from_uni {
            self.start_create_from_universe_template(ctx, &tpl);
            return false;
        }
        if close_preview {
            self.projects_modal.preview_universe_name = None;
        }
        false
    }
}

// =============================================================================
// Sub-widgets del Modal de Proyectos
// =============================================================================

fn render_account_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    acc: &crate::models::Account,
    active: bool,
    w: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let (fill, stroke) = if active {
        (pal.accent_soft, Stroke::new(1.0, pal.accent_border))
    } else if resp.hovered() {
        (pal.surface_elevated, Stroke::new(1.0, pal.outline))
    } else {
        (Color32::TRANSPARENT, Stroke::NONE)
    };
    ui.painter()
        .rect(r, CornerRadius::same(8), fill, stroke, StrokeKind::Inside);

    // Avatar circular con iniciales
    let (ar, ag, ab) = parse_hex_rgb(&acc.color_hex);
    let avatar_col = Color32::from_rgb(ar, ag, ab);
    let av_center = Pos2::new(r.left() + 20.0, r.center().y);
    ui.painter().circle_filled(av_center, 12.0, avatar_col);
    let init_gal = ui.painter().layout_no_wrap(
        acc.initials(),
        FontId::proportional(10.5),
        Color32::WHITE,
    );
    ui.painter().galley(
        Pos2::new(
            (av_center.x - init_gal.size().x * 0.5).round(),
            (av_center.y - init_gal.size().y * 0.5).round(),
        ),
        init_gal,
        Color32::WHITE,
    );

    let text_x = r.left() + 40.0;
    let max_text_w = (r.right() - text_x - 24.0).max(40.0);
    let name_font = if active {
        semibold(12.5)
    } else {
        FontId::proportional(12.5)
    };
    let label = truncate_text_to_width(ui.painter(), &acc.name, name_font.clone(), max_text_w);
    let fg = if active {
        pal.accent_on_soft
    } else {
        pal.on_surface
    };
    let gal = ui.painter().layout_no_wrap(label, name_font, fg);
    ui.painter().galley(
        Pos2::new(text_x, (r.center().y - gal.size().y * 0.5).round()),
        gal,
        fg,
    );

    let kind_icon = match acc.kind {
        AccountKind::LocalUser => Icon::User,
        AccountKind::Team => Icon::Users,
    };
    paint_icon(
        ui.painter(),
        Pos2::new(r.right() - 14.0, r.center().y),
        kind_icon,
        13.0,
        if active {
            pal.accent_on_soft
        } else {
            pal.on_surface_muted
        },
    );

    resp.clicked()
}

fn render_quick_action_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: Icon,
    title: &str,
    subtitle: &str,
    w: f32,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 48.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if resp.hovered() {
        pal.surface_elevated
    } else {
        pal.surface
    };
    let border = if resp.hovered() {
        pal.accent_border
    } else {
        pal.outline
    };
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    paint_icon(
        ui.painter(),
        Pos2::new(r.left() + 18.0, r.center().y),
        icon,
        16.0,
        pal.accent,
    );

    let tx = r.left() + 34.0;
    let t_gal = ui
        .painter()
        .layout_no_wrap(title.to_string(), semibold(12.0), pal.on_surface);
    let s_gal = ui.painter().layout_no_wrap(
        subtitle.to_string(),
        FontId::proportional(10.5),
        pal.on_surface_muted,
    );
    ui.painter()
        .galley(Pos2::new(tx, r.top() + 8.0), t_gal, pal.on_surface);
    ui.painter().galley(
        Pos2::new(tx, r.top() + 25.0),
        s_gal,
        pal.on_surface_muted,
    );

    resp.clicked()
}

fn render_folder_chip(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    folder: &Folder,
) -> (bool, bool, bool) {
    let mut clicked = false;
    let mut rename_req = false;
    let mut del_req = false;

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.outline))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (ic_r, ic_resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                paint_icon(ui.painter(), ic_r.center(), Icon::Folder, 15.0, pal.accent);
                let lbl_resp = ui.add(
                    egui::Label::new(
                        RichText::new(&folder.name)
                            .font(semibold(12.0))
                            .color(pal.on_surface),
                    )
                    .sense(Sense::click()),
                );
                if ic_resp.hovered() || lbl_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if ic_resp.clicked() || lbl_resp.clicked() {
                    clicked = true;
                }

                let (ren_r, ren_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                if ren_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                paint_icon(
                    ui.painter(),
                    ren_r.center(),
                    Icon::Pencil,
                    12.0,
                    if ren_resp.hovered() {
                        pal.on_surface
                    } else {
                        pal.on_surface_muted
                    },
                );
                if ren_resp.clicked() {
                    rename_req = true;
                }

                let (del_r, del_resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                if del_resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                paint_icon(
                    ui.painter(),
                    del_r.center(),
                    Icon::Trash2,
                    12.0,
                    if del_resp.hovered() {
                        pal.red_disconnect
                    } else {
                        pal.on_surface_muted
                    },
                );
                if del_resp.clicked() {
                    del_req = true;
                }
            });
        });

    (clicked, rename_req, del_req)
}

fn fit_rect_contain(bounds: Rect, content_size: Vec2) -> Rect {
    if content_size.x <= 0.0 || content_size.y <= 0.0 || !bounds.is_positive() {
        return bounds;
    }
    let scale = (bounds.width() / content_size.x).min(bounds.height() / content_size.y);
    let fitted = Vec2::new(
        (content_size.x * scale).max(1.0),
        (content_size.y * scale).max(1.0),
    );
    Rect::from_center_size(bounds.center(), fitted)
}

fn paint_contained_page_thumb(
    painter: &egui::Painter,
    bounds: Rect,
    tex: egui::TextureId,
    tex_size: Vec2,
    pal: &ThemePalette,
) {
    let page_rect = fit_rect_contain(bounds, tex_size);
    painter.rect_filled(page_rect, CornerRadius::same(3), Color32::WHITE);
    painter.image(
        tex,
        page_rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    painter.rect_stroke(
        page_rect,
        CornerRadius::same(3),
        Stroke::new(
            1.0,
            if pal.is_dark {
                Color32::from_black_alpha(90)
            } else {
                Color32::from_black_alpha(35)
            },
        ),
        StrokeKind::Outside,
    );
}

fn next_available_project_name(
    projects: &[ProjectMeta],
    folder_id: Option<&str>,
    base: &str,
) -> String {
    let exists = |candidate: &str| {
        projects.iter().any(|p| {
            p.folder_id.as_deref() == folder_id && p.name.eq_ignore_ascii_case(candidate)
        })
    };
    if !exists(base) {
        return base.to_string();
    }
    for n in 2..=999 {
        let cand = format!("{base} {n}");
        if !exists(&cand) {
            return cand;
        }
    }
    base.to_string()
}

fn render_project_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    proj: &ProjectMeta,
    thumb_info: Option<(egui::TextureId, Vec2)>,
    is_active: bool,
    w: f32,
    h: f32,
) -> (bool, Option<Pos2>) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let thumb_h = (h - 36.0).max(80.0);
    let thumb_rect = Rect::from_min_size(r.min, Vec2::new(w, thumb_h));

    let border = if is_active {
        Stroke::new(1.5, pal.accent)
    } else if resp.hovered() {
        Stroke::new(1.0, pal.accent_border)
    } else {
        Stroke::new(1.0, pal.outline)
    };
    let card_bg = if thumb_info.is_some() {
        pal.surface
    } else {
        Color32::from_rgb(248, 249, 251)
    };
    ui.painter().rect(
        thumb_rect,
        CornerRadius::same(8),
        card_bg,
        border,
        StrokeKind::Inside,
    );

    if let Some((tex, sz)) = thumb_info {
        paint_contained_page_thumb(ui.painter(), thumb_rect.shrink(6.0), tex, sz, pal);
    } else {
        // Placeholder limpio de página Typst
        let inner = thumb_rect.shrink(14.0);
        let title_gal = ui.painter().layout(
            proj.name.clone(),
            semibold(11.0),
            Color32::from_rgb(35, 40, 50),
            inner.width(),
        );
        ui.painter()
            .galley(inner.min, title_gal, Color32::from_rgb(35, 40, 50));

        let line_col = Color32::from_rgb(212, 218, 226);
        let mut y = inner.top() + 34.0;
        let widths = [1.0, 0.92, 0.85, 0.96, 0.68, 0.88];
        for frac in widths {
            if y + 6.0 > inner.bottom() {
                break;
            }
            let lr = Rect::from_min_size(Pos2::new(inner.left(), y), Vec2::new(inner.width() * frac, 4.0));
            ui.painter().rect_filled(lr, CornerRadius::same(2), line_col);
            y += 11.0;
        }
    }

    // Título debajo de la hoja
    let name_font = semibold(12.0);
    let short_name = truncate_text_to_width(ui.painter(), &proj.name, name_font.clone(), w - 4.0);
    let gal = ui.painter().layout_no_wrap(short_name, name_font, pal.on_surface);
    ui.painter().galley(
        Pos2::new(
            (r.center().x - gal.size().x * 0.5).round(),
            thumb_rect.bottom() + 6.0,
        ),
        gal,
        pal.on_surface,
    );

    let rel_time = format_relative_time(proj.updated_unix);
    let time_gal = ui.painter().layout_no_wrap(
        rel_time,
        FontId::proportional(10.0),
        pal.on_surface_muted,
    );
    ui.painter().galley(
        Pos2::new(
            (r.center().x - time_gal.size().x * 0.5).round(),
            thumb_rect.bottom() + 21.0,
        ),
        time_gal,
        pal.on_surface_muted,
    );

    let right_click = if resp.secondary_clicked() {
        resp.interact_pointer_pos()
    } else {
        None
    };

    (resp.clicked(), right_click)
}

fn render_project_list_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    proj: &ProjectMeta,
    is_active: bool,
    w: f32,
) -> (bool, Option<Pos2>) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if is_active {
        pal.accent_soft
    } else if resp.hovered() {
        pal.surface_elevated
    } else {
        pal.surface
    };
    let border = if is_active {
        pal.accent_border
    } else {
        pal.outline
    };
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        fill,
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );

    paint_icon(
        ui.painter(),
        Pos2::new(r.left() + 18.0, r.center().y),
        Icon::FileText,
        15.0,
        pal.accent,
    );

    let title_gal = ui
        .painter()
        .layout_no_wrap(proj.name.clone(), semibold(12.5), pal.on_surface);
    ui.painter().galley(
        Pos2::new(r.left() + 36.0, (r.center().y - title_gal.size().y * 0.5).round()),
        title_gal,
        pal.on_surface,
    );

    let meta_str = format!("{} · {}", proj.main_file, format_relative_time(proj.updated_unix));
    let meta_gal = ui.painter().layout_no_wrap(
        meta_str,
        FontId::proportional(11.0),
        pal.on_surface_muted,
    );
    ui.painter().galley(
        Pos2::new(
            r.right() - meta_gal.size().x - 14.0,
            (r.center().y - meta_gal.size().y * 0.5).round(),
        ),
        meta_gal,
        pal.on_surface_muted,
    );

    let right_click = if resp.secondary_clicked() {
        resp.interact_pointer_pos()
    } else {
        None
    };

    (resp.clicked(), right_click)
}

#[allow(clippy::too_many_arguments)]
fn render_template_option_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    name: &str,
    description: &str,
    category: &str,
    thumb_info: Option<(egui::TextureId, Vec2)>,
    selected: bool,
    deletable: bool,
    w: f32,
    is_es: bool,
) -> (bool, bool) {
    let h = 196.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let (fill, stroke) = if selected {
        (pal.accent_soft, Stroke::new(1.5, pal.accent))
    } else if resp.hovered() {
        (pal.surface_elevated, Stroke::new(1.0, pal.accent_border))
    } else {
        (pal.surface, Stroke::new(1.0, pal.outline))
    };
    ui.painter()
        .rect(r, CornerRadius::same(10), fill, stroke, StrokeKind::Inside);

    // Zona superior de vista previa en proporción real (`contain`)
    let preview_h = 104.0;
    let preview_rect = Rect::from_min_size(
        Pos2::new(r.left() + 8.0, r.top() + 8.0),
        Vec2::new((w - 16.0).max(40.0), preview_h),
    );
    ui.painter().rect(
        preview_rect,
        CornerRadius::same(7),
        pal.surface_card,
        Stroke::new(1.0, pal.outline),
        StrokeKind::Inside,
    );

    if let Some((tex, sz)) = thumb_info {
        paint_contained_page_thumb(ui.painter(), preview_rect.shrink(5.0), tex, sz, pal);
    } else {
        paint_icon(
            ui.painter(),
            preview_rect.center(),
            Icon::FileCode,
            22.0,
            pal.on_surface_muted,
        );
    }

    // Ícono sutil de vista previa en hover
    if resp.hovered() {
        let eye_r = Rect::from_center_size(
            Pos2::new(preview_rect.right() - 14.0, preview_rect.bottom() - 14.0),
            Vec2::splat(20.0),
        );
        ui.painter().rect_filled(
            eye_r,
            CornerRadius::same(5),
            Color32::from_black_alpha(150),
        );
        paint_icon(ui.painter(), eye_r.center(), Icon::Eye, 11.5, Color32::WHITE);
    }

    // Botón eliminar (solo plantillas personalizadas)
    let mut del_clicked = false;
    if deletable {
        let del_rect = Rect::from_center_size(
            Pos2::new(preview_rect.right() - 13.0, preview_rect.top() + 13.0),
            Vec2::splat(20.0),
        );
        let del_resp =
            ui.interact(del_rect, ui.scope_id().with(("del_tpl", name)), Sense::click());
        if del_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        ui.painter().rect_filled(
            del_rect,
            CornerRadius::same(5),
            if del_resp.hovered() {
                pal.red_soft
            } else {
                Color32::from_black_alpha(130)
            },
        );
        paint_icon(
            ui.painter(),
            del_rect.center(),
            Icon::Trash2,
            11.0,
            if del_resp.hovered() {
                pal.red_disconnect
            } else {
                Color32::WHITE
            },
        );
        if del_resp.clicked() {
            del_clicked = true;
        }
    }

    let info_top = preview_rect.bottom() + 8.0;

    // Título + categoría
    let cat_gal = ui.painter().layout_no_wrap(
        category.to_string(),
        FontId::proportional(9.5),
        pal.on_surface_muted,
    );
    let cat_x = r.right() - cat_gal.size().x - 10.0;
    ui.painter()
        .galley(Pos2::new(cat_x, info_top + 2.0), cat_gal, pal.on_surface_muted);

    let title_font = semibold(12.0);
    let max_title_w = (cat_x - r.left() - 16.0).max(50.0);
    let short_title = truncate_text_to_width(ui.painter(), name, title_font.clone(), max_title_w);
    let t_gal = ui
        .painter()
        .layout_no_wrap(short_title, title_font, pal.on_surface);
    ui.painter()
        .galley(Pos2::new(r.left() + 10.0, info_top), t_gal, pal.on_surface);

    // Descripción (máx. ~2 líneas)
    let desc_text = if description.trim().is_empty() {
        if is_es { "Ver vista previa..." } else { "Inspect template..." }
    } else {
        description
    };
    let desc_gal = ui.painter().layout(
        desc_text.to_string(),
        FontId::proportional(10.5),
        pal.on_surface_muted,
        w - 20.0,
    );
    let desc_clip = Rect::from_min_max(
        Pos2::new(r.left() + 10.0, info_top + 18.0),
        Pos2::new(r.right() - 10.0, r.bottom() - 8.0),
    );
    ui.painter()
        .with_clip_rect(ui.clip_rect().intersect(desc_clip))
        .galley(desc_clip.min, desc_gal, pal.on_surface_muted);

    (resp.clicked() && !del_clicked, del_clicked)
}

fn format_relative_time(updated_unix: u64) -> String {
    let diff = now_unix().saturating_sub(updated_unix);
    if diff < 60 {
        "ahora".to_string()
    } else if diff < 3600 {
        format!("hace {} min", diff / 60)
    } else if diff < 86_400 {
        format!("hace {} h", diff / 3600)
    } else {
        format!("hace {} d", diff / 86_400)
    }
}
