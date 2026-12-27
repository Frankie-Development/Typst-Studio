use super::{TypstStudioApp, WorkspaceMode};
use crate::{APP_ICONS, APP_TITLE};
use eframe::egui;
use egui::{Align, Layout, Margin, Pos2, Rect};
use studio_ui::{
    effective_sidebar_collapsed_width, render_sidebar_overlay, render_titlebar, Icon,
    SidebarConfig, SidebarItem, StudioLang, ThemePalette, TitleBarAction, TitleBarConfig,
    TitleBarExtraBtn, TitleBarLogo, TitleBarPill,
};

impl TypstStudioApp {
    pub(crate) fn render_shell_titlebar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        let is_es = self.config.lang == StudioLang::Es;
        let extra_btns = [TitleBarExtraBtn::new(
            Icon::FolderOpen,
            if is_es {
                "Proyectos y documentos"
            } else {
                "Projects & documents"
            },
        )
        .active(self.projects_modal_open)];

        let ver_pill = format!("v{}", env!("CARGO_PKG_VERSION"));
        let logo = APP_ICONS
            .map(|set| set.titlebar_logo(ctx, "typst_studio_logo", Icon::FileText))
            .unwrap_or(TitleBarLogo::Lucide(Icon::FileText));

        match render_titlebar(
            ui,
            ctx,
            pal,
            &TitleBarConfig {
                title: APP_TITLE,
                logo,
                pills: &[
                    TitleBarPill::label(&self.active_project_name),
                    TitleBarPill::version(&ver_pill),
                ],
                extra_buttons: &extra_btns,
                update_button: self.updater.titlebar_button(self.config.lang),
                show_maximize: true,
                show_settings_btn: true,
                lang: self.config.lang,
            },
        ) {
            TitleBarAction::OpenUpdate => self.updater.open_modal(),
            TitleBarAction::OpenSettings => self.options_win.open(),
            TitleBarAction::Close => self.config.save(),
            TitleBarAction::Extra(0) => {
                self.projects_modal_open = !self.projects_modal_open;
            }
            _ => {}
        }
    }

    pub(crate) fn render_shell_body(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
        body_rect: Rect,
    ) {
        let sb_cfg = SidebarConfig {
            overflow_mode: self.config.sidebar_overflow_mode,
            ..SidebarConfig::default()
        };
        let sb_left_w = effective_sidebar_collapsed_width(&sb_cfg, &self.sidebar);
        let content_rect = Rect::from_min_max(
            Pos2::new(
                (body_rect.left() + sb_left_w).min(body_rect.right()),
                body_rect.top(),
            ),
            body_rect.max,
        );

        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(content_rect)
                .layout(Layout::top_down(Align::Min)),
            |ui| {
                ui.set_clip_rect(content_rect);
                egui::Frame::new()
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        self.render_workspace(ui, pal);
                    });
            },
        );

        let is_es = self.config.lang == StudioLang::Es;
        let issue_dot = if self.preview_has_errors {
            Some(pal.red_disconnect)
        } else if self.issues_count > 0 {
            Some(pal.amber_pause)
        } else {
            None
        };

        let versions_dot = if self.active_project_id.is_some()
            && (self.active_file_dirty || self.versions_ui.status.has_changes())
        {
            Some(pal.accent)
        } else {
            None
        };

        // Sidebar restringido exclusivamente a los 5 botones del workspace
        let items = [
            SidebarItem::lucide(WorkspaceMode::Editor, Icon::Code, "Editor", None),
            SidebarItem::lucide(
                WorkspaceMode::Files,
                Icon::FolderTree,
                if is_es { "Archivos" } else { "Files" },
                None,
            ),
            SidebarItem::lucide(
                WorkspaceMode::Outline,
                Icon::ListTree,
                if is_es { "Esquema" } else { "Outline" },
                None,
            ),
            SidebarItem::lucide(
                WorkspaceMode::Issues,
                Icon::TriangleAlert,
                if is_es {
                    "Problemas y sugerencias"
                } else {
                    "Issues & suggestions"
                },
                issue_dot,
            ),
            SidebarItem::lucide(
                WorkspaceMode::Versions,
                Icon::GitBranch,
                if is_es { "Versiones" } else { "Versions" },
                versions_dot,
            ),
        ];

        if let Some(mode) = render_sidebar_overlay(
            ctx,
            pal,
            body_rect,
            &mut self.sidebar,
            &sb_cfg,
            &items,
            self.active_mode,
        ) {
            if mode == WorkspaceMode::Versions && self.active_mode != WorkspaceMode::Versions {
                self.versions_ui.invalidate();
            }
            self.active_mode = mode;
        }
    }
}
