// SPDX-License-Identifier: GPL-3.0-only

use super::{TypstStudioApp, WorkspaceMode};
use crate::{APP_ICONS, APP_TITLE};
use eframe::egui;
use egui::{Align, Layout, Margin, Pos2, Rect};
use studio_ui::{
    effective_sidebar_collapsed_width, render_sidebar_overlay, render_titlebar,
    widgets::{render_context_menu_popup, ContextMenuItem},
    Icon, SidebarConfig, SidebarItem, StudioLang, ThemePalette, TitleBarAction, TitleBarConfig,
    TitleBarExtraBtn, TitleBarLogo, TitleBarPill, ToastKind,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ImportMenuAction {
    SingleTypProject,
    MultiFilesProject,
    FolderProject,
    FilesIntoActive,
    FolderIntoActive,
}

impl TypstStudioApp {
    pub(crate) fn render_shell_titlebar(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        let is_es = self.config.lang == StudioLang::Es;
        let has_project = self.active_project_id.is_some();

        let has_uncommitted = has_project
            && (self.active_file_dirty || self.versions_ui.status.has_changes());

        let save_tip = if !has_project {
            if is_es {
                "Guardar (ningún proyecto abierto)"
            } else {
                "Save (no project open)"
            }
        } else if has_uncommitted {
            if is_es {
                "Guardar y crear versión (Ctrl+S)"
            } else {
                "Save & create version (Ctrl+S)"
            }
        } else if is_es {
            "Guardar y registrar versión (Ctrl+S)"
        } else {
            "Save & record version (Ctrl+S)"
        };

        let extra_btns = [
            TitleBarExtraBtn::new(
                Icon::House,
                if is_es {
                    "Inicio · Proyectos y espacios (Ctrl+P)"
                } else {
                    "Home · Projects & workspaces (Ctrl+P)"
                },
            )
            .active(self.projects_modal_open),
            TitleBarExtraBtn::new(
                Icon::FolderOpen,
                if is_es {
                    "Importar archivo(s) .typ o carpeta"
                } else {
                    "Import .typ file(s) or folder"
                },
            )
            .active(self.import_menu.open),
            TitleBarExtraBtn::new(Icon::Save, save_tip)
                .active(has_uncommitted)
                .dot(if has_uncommitted {
                    Some(pal.amber_pause)
                } else {
                    None
                }),
        ];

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
                self.import_menu.close();
                self.projects_modal_open = !self.projects_modal_open;
            }
            TitleBarAction::Extra(1) => {
                if self.import_menu.open {
                    self.import_menu.close();
                } else {
                    let screen = ctx.content_rect();
                    let anchor_x = ctx
                        .pointer_latest_pos()
                        .map(|p| (p.x - 110.0).clamp(screen.left() + 8.0, screen.right() - 250.0))
                        .unwrap_or((screen.right() - 280.0).max(screen.left() + 8.0));
                    self.import_menu
                        .open_at(Pos2::new(anchor_x, screen.top() + 48.0));
                }
            }
            TitleBarAction::Extra(2) => {
                if has_project {
                    self.save_active_file(true);
                } else {
                    self.toast.show(
                        if is_es {
                            "Abre o crea un proyecto para guardar"
                        } else {
                            "Open or create a project to save"
                        },
                        ToastKind::Info,
                    );
                }
            }
            _ => {}
        }
    }

    pub(crate) fn render_import_titlebar_menu(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.import_menu.open {
            return;
        }
        let is_es = self.config.lang == StudioLang::Es;
        let has_project = self.active_project_id.is_some();

        let mut items = vec![
            ContextMenuItem::action(
                ImportMenuAction::SingleTypProject,
                Some(Icon::FileText),
                if is_es {
                    "Importar archivo .typ..."
                } else {
                    "Import .typ file..."
                },
            ),
            ContextMenuItem::action(
                ImportMenuAction::MultiFilesProject,
                Some(Icon::Files),
                if is_es {
                    "Importar varios archivos como proyecto..."
                } else {
                    "Import multiple files as project..."
                },
            ),
            ContextMenuItem::action(
                ImportMenuAction::FolderProject,
                Some(Icon::FolderInput),
                if is_es {
                    "Importar carpeta como proyecto..."
                } else {
                    "Import folder as project..."
                },
            ),
        ];

        if has_project {
            items.push(ContextMenuItem::Separator);
            items.push(ContextMenuItem::action(
                ImportMenuAction::FilesIntoActive,
                Some(Icon::FileUp),
                if is_es {
                    "Añadir archivo(s) al proyecto actual..."
                } else {
                    "Add file(s) to current project..."
                },
            ));
            items.push(ContextMenuItem::action(
                ImportMenuAction::FolderIntoActive,
                Some(Icon::FolderPlus),
                if is_es {
                    "Añadir carpeta al proyecto actual..."
                } else {
                    "Add folder to current project..."
                },
            ));
        }

        if let Some(act) = render_context_menu_popup(
            ctx,
            pal,
            "typst_titlebar_import_menu",
            &mut self.import_menu,
            &items,
        ) {
            match act {
                ImportMenuAction::SingleTypProject => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title(if is_es {
                            "Importar archivo .typ"
                        } else {
                            "Import .typ file"
                        })
                        .add_filter("Typst", &["typ"])
                        .pick_file()
                    {
                        self.import_files_as_new_project(&[path]);
                    }
                }
                ImportMenuAction::MultiFilesProject => {
                    if let Some(paths) = rfd::FileDialog::new()
                        .set_title(if is_es {
                            "Seleccionar archivos para el nuevo proyecto"
                        } else {
                            "Select files for new project"
                        })
                        .pick_files()
                    {
                        self.import_files_as_new_project(&paths);
                    }
                }
                ImportMenuAction::FolderProject => {
                    if let Some(dir) = rfd::FileDialog::new()
                        .set_title(if is_es {
                            "Importar carpeta como proyecto Typst"
                        } else {
                            "Import folder as Typst project"
                        })
                        .pick_folder()
                    {
                        match self.store.import_project_from_dir(
                            &self.active_account_id,
                            self.projects_modal.current_folder_id.clone(),
                            &dir,
                        ) {
                            Ok(proj) => {
                                self.reload_workspace_data();
                                self.open_project(&proj.id);
                                self.projects_modal_open = false;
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
                }
                ImportMenuAction::FilesIntoActive => {
                    if let Some(proj_id) = self.active_project_id.clone()
                        && let Some(paths) = rfd::FileDialog::new()
                            .set_title(if is_es {
                                "Añadir archivos al proyecto actual"
                            } else {
                                "Add files to current project"
                            })
                            .pick_files()
                    {
                        let mut imported = 0usize;
                        for src in paths {
                            match self.store.import_external_file(
                                &self.active_account_id,
                                &proj_id,
                                &self.files_ui.current_dir,
                                &src,
                            ) {
                                Ok(_) => imported += 1,
                                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                            }
                        }
                        if imported > 0 {
                            self.versions_ui.invalidate();
                            self.schedule_compile(false);
                            self.toast.show(
                                if is_es {
                                    format!("{imported} archivo(s) añadido(s) al proyecto")
                                } else {
                                    format!("{imported} file(s) added to project")
                                },
                                ToastKind::Success,
                            );
                        }
                    }
                }
                ImportMenuAction::FolderIntoActive => {
                    if let Some(proj_id) = self.active_project_id.clone()
                        && let Some(dir) = rfd::FileDialog::new()
                            .set_title(if is_es {
                                "Añadir carpeta al proyecto actual"
                            } else {
                                "Add folder to current project"
                            })
                            .pick_folder()
                    {
                        match self.store.import_external_dir(
                            &self.active_account_id,
                            &proj_id,
                            &self.files_ui.current_dir,
                            &dir,
                        ) {
                            Ok(rel) => {
                                self.versions_ui.invalidate();
                                self.schedule_compile(false);
                                self.toast.show(
                                    if is_es {
                                        format!("Carpeta importada: {rel}")
                                    } else {
                                        format!("Folder imported: {rel}")
                                    },
                                    ToastKind::Success,
                                );
                            }
                            Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                        }
                    }
                }
            }
        }
    }

    fn import_files_as_new_project(&mut self, paths: &[std::path::PathBuf]) {
        let is_es = self.config.lang == StudioLang::Es;
        match self.store.import_project_from_files(
            &self.active_account_id,
            self.projects_modal.current_folder_id.clone(),
            paths,
        ) {
            Ok(proj) => {
                self.reload_workspace_data();
                self.open_project(&proj.id);
                self.projects_modal_open = false;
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
