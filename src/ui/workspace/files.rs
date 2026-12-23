use crate::models::ProjectFileEntry;
use crate::ui::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use std::collections::{BTreeMap, HashSet};
use studio_ui::{
    paint_icon, semibold,
    widgets::{
        file_tree_icon, flatten_guided_tree, guided_tree_root_header, guided_tree_row, icon_btn,
        paint_badge, paint_divider, small_accent_btn, small_secondary_btn, styled_singleline_input,
        truncate_text_to_width, GuidedTreeActionBtn, GuidedTreeNode, GuidedTreeRow,
        GuidedTreeRowAction,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

#[derive(Default)]
pub(crate) struct ProjectFilesUiState {
    pub current_dir: String,
    pub expanded_dirs: HashSet<String>,
    pub creating_file: bool,
    pub creating_dir: bool,
    pub create_name_buf: String,
    pub rename_target: Option<String>,
    pub rename_buf: String,
}

impl ProjectFilesUiState {
    pub fn reset_for_project(&mut self) {
        self.current_dir.clear();
        self.expanded_dirs.clear();
        self.creating_file = false;
        self.creating_dir = false;
        self.create_name_buf.clear();
        self.rename_target = None;
        self.rename_buf.clear();
    }
}

impl TypstStudioApp {
    pub(crate) fn render_files_mode(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;

        // Barra superior del modo Archivos: toggle ocultar/mostrar árbol + acciones + lista/cuadrícula
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let tree_tip = if self.files_show_tree {
                if is_es {
                    "Ocultar panel de árbol"
                } else {
                    "Hide tree panel"
                }
            } else if is_es {
                "Mostrar panel de árbol"
            } else {
                "Show tree panel"
            };
            let tree_icon = if self.files_show_tree {
                Icon::PanelLeftClose
            } else {
                Icon::PanelLeftOpen
            };
            if icon_btn(ui, pal, tree_icon, tree_tip, self.files_show_tree).clicked() {
                self.files_show_tree = !self.files_show_tree;
            }

            ui.label(
                RichText::new(if is_es {
                    "Archivos del proyecto"
                } else {
                    "Project files"
                })
                .font(semibold(13.5))
                .color(pal.on_surface),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_btn(
                    ui,
                    pal,
                    Icon::LayoutGrid,
                    if is_es {
                        "Vista en cuadrícula"
                    } else {
                        "Grid view"
                    },
                    self.files_grid_view,
                )
                .clicked()
                {
                    self.files_grid_view = true;
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::List,
                    if is_es { "Vista en lista" } else { "List view" },
                    !self.files_grid_view,
                )
                .clicked()
                {
                    self.files_grid_view = false;
                }

                if self.active_project_id.is_some() {
                    ui.add_space(4.0);
                    if icon_btn(
                        ui,
                        pal,
                        Icon::Upload,
                        if is_es {
                            "Importar archivo o imagen"
                        } else {
                            "Import file or image"
                        },
                        false,
                    )
                    .clicked()
                    {
                        self.import_external_file_into_project();
                    }
                    if icon_btn(
                        ui,
                        pal,
                        Icon::FolderPlus,
                        if is_es { "Nueva carpeta" } else { "New folder" },
                        self.files_ui.creating_dir,
                    )
                    .clicked()
                    {
                        self.files_ui.creating_dir = !self.files_ui.creating_dir;
                        self.files_ui.creating_file = false;
                        self.files_ui.create_name_buf.clear();
                    }
                    if icon_btn(
                        ui,
                        pal,
                        Icon::FilePlus,
                        if is_es {
                            "Nuevo archivo .typ"
                        } else {
                            "New .typ file"
                        },
                        self.files_ui.creating_file,
                    )
                    .clicked()
                    {
                        self.files_ui.creating_file = !self.files_ui.creating_file;
                        self.files_ui.creating_dir = false;
                        self.files_ui.create_name_buf.clear();
                    }
                }
            });
        });

        paint_divider(ui, pal);

        let Some(proj_id) = self.active_project_id.clone() else {
            self.render_placeholder_body(
                ui,
                pal,
                if is_es {
                    "Ningún proyecto abierto"
                } else {
                    "No project open"
                },
                if is_es {
                    "Abre un proyecto para explorar y gestionar sus archivos y carpetas."
                } else {
                    "Open a project to browse and manage its files and folders."
                },
            );
            return;
        };

        // Barra inline para crear archivo o carpeta
        if self.files_ui.creating_file || self.files_ui.creating_dir {
            let is_dir = self.files_ui.creating_dir;
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let hint = if is_dir {
                            if is_es {
                                "Nombre de carpeta (ej. imagenes)"
                            } else {
                                "Folder name (e.g. images)"
                            }
                        } else if is_es {
                            "Nombre de archivo (ej. capitulo1.typ)"
                        } else {
                            "File name (e.g. chapter1.typ)"
                        };
                        let input_w = (ui.available_width() - 166.0).max(120.0);
                        let te = styled_singleline_input(
                            ui,
                            pal,
                            &mut self.files_ui.create_name_buf,
                            input_w,
                            26.0,
                            hint,
                            true,
                        );
                        let enter =
                            te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter
                            || small_accent_btn(
                                ui,
                                pal,
                                if is_es { "Crear" } else { "Create" },
                                72.0,
                                26.0,
                            )
                        {
                            let raw = self.files_ui.create_name_buf.trim().to_string();
                            if !raw.is_empty() {
                                let name = if !is_dir && !raw.contains('.') {
                                    format!("{raw}.typ")
                                } else {
                                    raw
                                };
                                let rel = if self.files_ui.current_dir.is_empty() {
                                    name
                                } else {
                                    format!("{}/{name}", self.files_ui.current_dir)
                                };
                                let res = if is_dir {
                                    self.store.create_project_subdir(
                                        &self.active_account_id,
                                        &proj_id,
                                        &rel,
                                    )
                                } else {
                                    self.store
                                        .write_project_file_text(
                                            &self.active_account_id,
                                            &proj_id,
                                            &rel,
                                            "",
                                        )
                                        .map(|()| {
                                            self.open_project_file(&rel);
                                        })
                                };
                                match res {
                                    Ok(()) => {
                                        self.files_ui.creating_file = false;
                                        self.files_ui.creating_dir = false;
                                        self.files_ui.create_name_buf.clear();
                                        if !self.files_ui.current_dir.is_empty() {
                                            self.files_ui
                                                .expanded_dirs
                                                .insert(self.files_ui.current_dir.clone());
                                        }
                                        self.schedule_compile(false);
                                    }
                                    Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                                }
                            }
                        }
                        if small_secondary_btn(
                            ui,
                            pal,
                            if is_es { "Cancelar" } else { "Cancel" },
                            76.0,
                            26.0,
                        ) {
                            self.files_ui.creating_file = false;
                            self.files_ui.creating_dir = false;
                        }
                    });
                });
        }

        // Barra inline para renombrar entrada
        if let Some(old_rel) = self.files_ui.rename_target.clone() {
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let input_w = (ui.available_width() - 166.0).max(120.0);
                        let te = styled_singleline_input(
                            ui,
                            pal,
                            &mut self.files_ui.rename_buf,
                            input_w,
                            26.0,
                            if is_es { "Nuevo nombre..." } else { "New name..." },
                            true,
                        );
                        let enter =
                            te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter
                            || small_accent_btn(
                                ui,
                                pal,
                                if is_es { "Guardar" } else { "Save" },
                                72.0,
                                26.0,
                            )
                        {
                            let new_name = self.files_ui.rename_buf.trim().to_string();
                            match self.store.rename_project_entry(
                                &self.active_account_id,
                                &proj_id,
                                &old_rel,
                                &new_name,
                            ) {
                                Ok(new_rel) => {
                                    if self.active_file_name == old_rel {
                                        self.active_file_name = new_rel.clone();
                                    }
                                    if self.current_project_main_file() == old_rel {
                                        let _ = self.store.set_project_main_file(
                                            &self.active_account_id,
                                            &proj_id,
                                            &new_rel,
                                        );
                                        self.reload_workspace_data();
                                    }
                                    self.files_ui.rename_target = None;
                                    self.schedule_compile(false);
                                }
                                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                            }
                        }
                        if small_secondary_btn(
                            ui,
                            pal,
                            if is_es { "Cancelar" } else { "Cancel" },
                            76.0,
                            26.0,
                        ) {
                            self.files_ui.rename_target = None;
                        }
                    });
                });
        }

        // Lectura de entradas del árbol completo y de la carpeta actual
        let all_entries = self
            .store
            .list_project_tree(&self.active_account_id, &proj_id)
            .unwrap_or_default();
        let current_entries = self
            .store
            .list_project_entries(&self.active_account_id, &proj_id, &self.files_ui.current_dir)
            .unwrap_or_default();
        let main_file = self.current_project_main_file();

        let avail = ui.available_size();
        let total_w = avail.x.max(200.0);
        let total_h = avail.y.max(140.0);
        let gap = 8.0;

        let mut open_file_req: Option<String> = None;
        let mut nav_dir_req: Option<String> = None;
        let mut set_main_req: Option<String> = None;
        let mut rename_req: Option<(String, String)> = None;
        let mut delete_req: Option<String> = None;

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;

            // Subpanel izquierdo (ocultable): Explorador tipo árbol (studio-ui guided_tree)
            if self.files_show_tree {
                let tree_w = (total_w * 0.42).clamp(155.0, 250.0);
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        let iw = (tree_w - 16.0).max(120.0);
                        let ih = (total_h - 16.0).max(100.0);
                        ui.set_min_size(Vec2::new(iw, ih));
                        ui.set_max_size(Vec2::new(iw, ih));

                        // Raíz del proyecto clickeable para volver al nivel raíz
                        let root_resp = ui
                            .scope(|ui| {
                                guided_tree_root_header(ui, pal, &self.active_project_name);
                            })
                            .response
                            .interact(Sense::click());
                        if root_resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if root_resp.clicked() {
                            nav_dir_req = Some(String::new());
                        }

                        paint_divider(ui, pal);

                        let nodes = build_guided_nodes(&all_entries);
                        let flat = flatten_guided_tree(&nodes, &self.files_ui.expanded_dirs);

                        ScrollArea::vertical()
                            .id_salt("typst_project_tree_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                for row in &flat {
                                    let is_selected_dir =
                                        row.is_dir && self.files_ui.current_dir == row.id;
                                    let is_open_file =
                                        !row.is_dir && self.active_file_name == row.id;

                                    let primary_btn = if row.is_dir {
                                        Some(GuidedTreeActionBtn::new(
                                            Icon::FolderOpen,
                                            if is_selected_dir {
                                                pal.accent
                                            } else {
                                                pal.on_surface_muted
                                            },
                                            if is_es { "Abrir carpeta" } else { "Open folder" },
                                        ))
                                    } else {
                                        Some(GuidedTreeActionBtn::new(
                                            Icon::Code,
                                            if is_open_file {
                                                pal.accent
                                            } else {
                                                pal.on_surface_muted
                                            },
                                            if is_es {
                                                "Abrir en editor"
                                            } else {
                                                "Open in editor"
                                            },
                                        ))
                                    };

                                    let gt_row = GuidedTreeRow {
                                        name: &row.name,
                                        is_dir: row.is_dir,
                                        has_children: row.has_children,
                                        expanded: row.expanded,
                                        depth: row.depth,
                                        is_last: row.is_last,
                                        ancestor_has_next: &row.ancestor_has_next,
                                        dimmed: false,
                                        strikethrough: false,
                                        right_action: primary_btn,
                                        secondary_right_action: None,
                                    };

                                    match guided_tree_row(ui, pal, ("ptree", &row.id), &gt_row) {
                                        GuidedTreeRowAction::ToggleExpand => {
                                            if self.files_ui.expanded_dirs.contains(&row.id) {
                                                self.files_ui.expanded_dirs.remove(&row.id);
                                            } else {
                                                self.files_ui.expanded_dirs.insert(row.id.clone());
                                            }
                                            nav_dir_req = Some(row.id.clone());
                                        }
                                        GuidedTreeRowAction::PrimaryRight => {
                                            if row.is_dir {
                                                self.files_ui.expanded_dirs.insert(row.id.clone());
                                                nav_dir_req = Some(row.id.clone());
                                            } else {
                                                open_file_req = Some(row.id.clone());
                                            }
                                        }
                                        GuidedTreeRowAction::SecondaryRight
                                        | GuidedTreeRowAction::None => {}
                                    }
                                }
                            });
                    });
            }

            // Subpanel derecho: Contenido de la carpeta actual (Lista o Cuadrícula)
            let right_w = if self.files_show_tree {
                let tree_w = (total_w * 0.42).clamp(155.0, 250.0);
                (total_w - tree_w - gap).max(160.0)
            } else {
                total_w
            };

            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.outline))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    let iw = (right_w - 20.0).max(140.0);
                    let ih = (total_h - 20.0).max(100.0);
                    ui.set_min_size(Vec2::new(iw, ih));
                    ui.set_max_size(Vec2::new(iw, ih));
                    ui.spacing_mut().item_spacing.y = 8.0;

                    // Breadcrumbs dentro del proyecto
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let root_r = ui.add(
                            egui::Label::new(
                                RichText::new(&self.active_project_name)
                                    .font(semibold(12.0))
                                    .color(if self.files_ui.current_dir.is_empty() {
                                        pal.on_surface
                                    } else {
                                        pal.on_surface_muted
                                    }),
                            )
                            .sense(Sense::click()),
                        );
                        if root_r.hovered() && !self.files_ui.current_dir.is_empty() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if root_r.clicked() {
                            nav_dir_req = Some(String::new());
                        }

                        if !self.files_ui.current_dir.is_empty() {
                            let mut acc = String::new();
                            let parts: Vec<&str> = self.files_ui.current_dir.split('/').collect();
                            for (i, part) in parts.iter().enumerate() {
                                if !acc.is_empty() {
                                    acc.push('/');
                                }
                                acc.push_str(part);
                                let is_last = i + 1 == parts.len();
                                ui.label(RichText::new("›").size(13.0).color(pal.on_surface_muted));
                                let resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(*part)
                                            .font(semibold(12.0))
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
                                    nav_dir_req = Some(acc.clone());
                                }
                            }
                        }
                    });

                    paint_divider(ui, pal);

                    ScrollArea::vertical()
                        .id_salt("typst_project_files_list_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let list_w = ui.available_width();
                            if current_entries.is_empty() {
                                ui.add_space(28.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(if is_es {
                                            "Carpeta vacía"
                                        } else {
                                            "Empty folder"
                                        })
                                        .size(12.0)
                                        .color(pal.on_surface_muted),
                                    );
                                });
                                return;
                            }

                            if self.files_grid_view {
                                let gap_g = 8.0;
                                let min_tile = 104.0;
                                let cols = ((list_w + gap_g) / (min_tile + gap_g))
                                    .floor()
                                    .max(2.0) as usize;
                                let tile_w = ((list_w - gap_g * (cols as f32 - 1.0))
                                    / cols as f32)
                                    .floor()
                                    .max(88.0);

                                for row in current_entries.chunks(cols) {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = gap_g;
                                        for entry in row {
                                            let is_main = entry.rel_path == main_file;
                                            let is_open = entry.rel_path == self.active_file_name;
                                            let (open_it, ren_it, del_it) = render_file_grid_tile(
                                                ui, pal, entry, is_main, is_open, tile_w,
                                            );
                                            if open_it {
                                                if entry.is_dir {
                                                    nav_dir_req = Some(entry.rel_path.clone());
                                                } else {
                                                    open_file_req = Some(entry.rel_path.clone());
                                                }
                                            } else if ren_it {
                                                rename_req = Some((
                                                    entry.rel_path.clone(),
                                                    entry.name.clone(),
                                                ));
                                            } else if del_it {
                                                delete_req = Some(entry.rel_path.clone());
                                            }
                                        }
                                    });
                                    ui.add_space(gap_g);
                                }
                            } else {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                for entry in &current_entries {
                                    let is_main = entry.rel_path == main_file;
                                    let is_open = entry.rel_path == self.active_file_name;
                                    let (open_it, main_it, ren_it, del_it) = render_file_list_row(
                                        ui, pal, entry, is_main, is_open, list_w, is_es,
                                    );
                                    if open_it {
                                        if entry.is_dir {
                                            nav_dir_req = Some(entry.rel_path.clone());
                                        } else {
                                            open_file_req = Some(entry.rel_path.clone());
                                        }
                                    } else if main_it {
                                        set_main_req = Some(entry.rel_path.clone());
                                    } else if ren_it {
                                        rename_req =
                                            Some((entry.rel_path.clone(), entry.name.clone()));
                                    } else if del_it {
                                        delete_req = Some(entry.rel_path.clone());
                                    }
                                }
                            }
                        });
                });
        });

        // Procesar acciones pendientes fuera del borrow de la UI
        if let Some(dir) = nav_dir_req {
            self.files_ui.current_dir = dir;
        }
        if let Some(rel) = open_file_req {
            if is_text_editable_file(&rel) {
                self.open_project_file(&rel);
                self.active_mode = WorkspaceMode::Editor;
            } else {
                self.toast.show(
                    if is_es {
                        format!("Recurso del proyecto: {rel} (úsalo con #image(\"{rel}\"))")
                    } else {
                        format!("Project asset: {rel} (use with #image(\"{rel}\"))")
                    },
                    ToastKind::Info,
                );
            }
        }
        if let Some(rel) = set_main_req {
            match self
                .store
                .set_project_main_file(&self.active_account_id, &proj_id, &rel)
            {
                Ok(()) => {
                    self.reload_workspace_data();
                    self.schedule_compile(true);
                    self.toast.show(
                        if is_es {
                            format!("Archivo principal: {rel}")
                        } else {
                            format!("Main file: {rel}")
                        },
                        ToastKind::Success,
                    );
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }
        if let Some((rel, name)) = rename_req {
            self.files_ui.rename_buf = name;
            self.files_ui.rename_target = Some(rel);
        }
        if let Some(rel) = delete_req {
            if rel == main_file {
                self.toast.show(
                    if is_es {
                        "No puedes eliminar el archivo principal activo."
                    } else {
                        "Cannot delete the active main file."
                    },
                    ToastKind::Error,
                );
            } else {
                match self
                    .store
                    .delete_project_entry(&self.active_account_id, &proj_id, &rel)
                {
                    Ok(()) => {
                        if self.active_file_name == rel {
                            self.open_project_file(&main_file);
                        }
                        self.schedule_compile(false);
                        self.toast.show(
                            if is_es {
                                format!("Eliminado: {rel}")
                            } else {
                                format!("Deleted: {rel}")
                            },
                            ToastKind::Info,
                        );
                    }
                    Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                }
            }
        }
    }

    fn import_external_file_into_project(&mut self) {
        let Some(proj_id) = self.active_project_id.clone() else {
            return;
        };
        let is_es = self.config.lang == StudioLang::Es;
        if let Some(paths) = rfd::FileDialog::new()
            .set_title(if is_es {
                "Importar archivos al proyecto"
            } else {
                "Import files into project"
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
                self.schedule_compile(false);
                self.toast.show(
                    if is_es {
                        format!("{imported} archivo(s) importado(s)")
                    } else {
                        format!("{imported} file(s) imported")
                    },
                    ToastKind::Success,
                );
            }
        }
    }
}

fn is_text_editable_file(rel: &str) -> bool {
    let ext = rel
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "typ" | "txt" | "md" | "bib" | "json" | "yaml" | "yml" | "toml" | "csv" | "xml" | "svg"
    )
}

fn build_guided_nodes(entries: &[ProjectFileEntry]) -> Vec<GuidedTreeNode> {
    let mut children_by_parent: BTreeMap<String, Vec<&ProjectFileEntry>> = BTreeMap::new();
    for e in entries {
        let parent = e
            .rel_path
            .rsplit_once('/')
            .map(|(p, _)| p.to_string())
            .unwrap_or_default();
        children_by_parent.entry(parent).or_default().push(e);
    }
    build_nodes_rec("", &children_by_parent)
}

fn build_nodes_rec(
    parent: &str,
    map: &BTreeMap<String, Vec<&ProjectFileEntry>>,
) -> Vec<GuidedTreeNode> {
    let Some(list) = map.get(parent) else {
        return Vec::new();
    };
    list.iter()
        .map(|e| {
            if e.is_dir {
                GuidedTreeNode::dir(&e.rel_path, &e.name, build_nodes_rec(&e.rel_path, map))
            } else {
                GuidedTreeNode::file(&e.rel_path, &e.name)
            }
        })
        .collect()
}

fn render_file_list_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    entry: &ProjectFileEntry,
    is_main: bool,
    is_open: bool,
    w: f32,
    is_es: bool,
) -> (bool, bool, bool, bool) {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click());
    let hovered = ui.rect_contains_pointer(r);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let bg = if is_open {
        pal.accent_soft
    } else if hovered {
        pal.surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    let border = if is_open {
        Stroke::new(1.0, pal.accent_border)
    } else {
        Stroke::NONE
    };
    if bg != Color32::TRANSPARENT || border != Stroke::NONE {
        ui.painter()
            .rect(r, CornerRadius::same(7), bg, border, StrokeKind::Inside);
    }

    let icon = if entry.is_dir {
        Icon::Folder
    } else {
        file_tree_icon(&entry.name)
    };
    let ic_col = if entry.is_dir || is_open {
        pal.accent
    } else {
        pal.on_surface_muted
    };
    paint_icon(
        ui.painter(),
        Pos2::new(r.left() + 16.0, r.center().y),
        icon,
        15.0,
        ic_col,
    );

    // Botones de acción a la derecha (estrella main, renombrar, eliminar)
    let mut main_clicked = false;
    let mut ren_clicked = false;
    let mut del_clicked = false;

    let del_r = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(22.0));
    let ren_r = Rect::from_center_size(Pos2::new(r.right() - 38.0, r.center().y), Vec2::splat(22.0));
    let star_r = Rect::from_center_size(Pos2::new(r.right() - 62.0, r.center().y), Vec2::splat(22.0));

    let del_resp = ui.interact(del_r, ui.scope_id().with(("fl_del", &entry.rel_path)), Sense::click());
    let ren_resp = ui.interact(ren_r, ui.scope_id().with(("fl_ren", &entry.rel_path)), Sense::click());

    if hovered {
        paint_icon(
            ui.painter(),
            ren_r.center(),
            Icon::Pencil,
            12.5,
            if ren_resp.hovered() {
                pal.on_surface
            } else {
                pal.on_surface_muted
            },
        );
        paint_icon(
            ui.painter(),
            del_r.center(),
            Icon::Trash2,
            12.5,
            if del_resp.hovered() {
                pal.red_disconnect
            } else {
                pal.on_surface_muted
            },
        );
    }
    if ren_resp.clicked() {
        ren_clicked = true;
    }
    if del_resp.clicked() {
        del_clicked = true;
    }

    let mut right_limit = r.right() - 56.0;
    if entry.is_typst() {
        let star_resp = ui
            .interact(
                star_r,
                ui.scope_id().with(("fl_main", &entry.rel_path)),
                Sense::click(),
            )
            .on_hover_text(if is_es {
                "Establecer como archivo principal"
            } else {
                "Set as main file"
            });
        if is_main || hovered {
            paint_icon(
                ui.painter(),
                star_r.center(),
                Icon::Star,
                12.5,
                if is_main {
                    pal.amber_pause
                } else if star_resp.hovered() {
                    pal.on_surface
                } else {
                    pal.on_surface_muted
                },
            );
        }
        if star_resp.clicked() && !is_main {
            main_clicked = true;
        }
        right_limit = r.right() - 78.0;
    }

    // Nombre del archivo o carpeta
    let name_x = r.left() + 32.0;
    let max_name_w = (right_limit - name_x - if is_main { 46.0 } else { 8.0 }).max(40.0);
    let font = FontId::monospace(12.0);
    let shown = truncate_text_to_width(ui.painter(), &entry.name, font.clone(), max_name_w);
    let gal = ui.painter().layout_no_wrap(shown, font, pal.on_surface);
    let text_right = name_x + gal.size().x;
    ui.painter().galley(
        Pos2::new(name_x, (r.center().y - gal.size().y * 0.5).round()),
        gal,
        pal.on_surface,
    );

    if is_main {
        let badge_rect = Rect::from_min_size(
            Pos2::new(text_right + 8.0, r.center().y - 9.0),
            Vec2::new(38.0, 18.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(badge_rect), |ui| {
            paint_badge(ui, "main", pal.accent_on_soft, pal.accent_soft, pal.accent_border);
        });
    }

    let open_clicked = resp.clicked() && !main_clicked && !ren_clicked && !del_clicked;
    (open_clicked, main_clicked, ren_clicked, del_clicked)
}

fn render_file_grid_tile(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    entry: &ProjectFileEntry,
    is_main: bool,
    is_open: bool,
    w: f32,
) -> (bool, bool, bool) {
    let h = 88.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let hovered = ui.rect_contains_pointer(r);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let (fill, stroke) = if is_open {
        (pal.accent_soft, Stroke::new(1.2, pal.accent_border))
    } else if hovered {
        (pal.surface_elevated, Stroke::new(1.0, pal.outline_variant))
    } else {
        (pal.surface_card, Stroke::new(1.0, pal.outline))
    };
    ui.painter()
        .rect(r, CornerRadius::same(8), fill, stroke, StrokeKind::Inside);

    let icon = if entry.is_dir {
        Icon::Folder
    } else {
        file_tree_icon(&entry.name)
    };
    paint_icon(
        ui.painter(),
        Pos2::new(r.center().x, r.top() + 30.0),
        icon,
        24.0,
        if entry.is_dir || is_open {
            pal.accent
        } else {
            pal.on_surface_muted
        },
    );

    if is_main {
        paint_icon(
            ui.painter(),
            Pos2::new(r.left() + 14.0, r.top() + 14.0),
            Icon::Star,
            12.0,
            pal.amber_pause,
        );
    }

    let mut ren_clicked = false;
    let mut del_clicked = false;
    if hovered {
        let del_r = Rect::from_center_size(Pos2::new(r.right() - 12.0, r.top() + 14.0), Vec2::splat(18.0));
        let ren_r = Rect::from_center_size(Pos2::new(r.right() - 32.0, r.top() + 14.0), Vec2::splat(18.0));
        let del_resp = ui.interact(del_r, ui.scope_id().with(("fg_del", &entry.rel_path)), Sense::click());
        let ren_resp = ui.interact(ren_r, ui.scope_id().with(("fg_ren", &entry.rel_path)), Sense::click());

        paint_icon(
            ui.painter(),
            ren_r.center(),
            Icon::Pencil,
            11.0,
            if ren_resp.hovered() {
                pal.on_surface
            } else {
                pal.on_surface_muted
            },
        );
        paint_icon(
            ui.painter(),
            del_r.center(),
            Icon::Trash2,
            11.0,
            if del_resp.hovered() {
                pal.red_disconnect
            } else {
                pal.on_surface_muted
            },
        );
        if ren_resp.clicked() {
            ren_clicked = true;
        }
        if del_resp.clicked() {
            del_clicked = true;
        }
    }

    let font = FontId::monospace(11.0);
    let shown = truncate_text_to_width(ui.painter(), &entry.name, font.clone(), w - 14.0);
    let gal = ui.painter().layout_no_wrap(shown, font, pal.on_surface);
    ui.painter().galley(
        Pos2::new(
            (r.center().x - gal.size().x * 0.5).round(),
            r.bottom() - gal.size().y - 10.0,
        ),
        gal,
        pal.on_surface,
    );

    let open_clicked = resp.clicked() && !ren_clicked && !del_clicked;
    (open_clicked, ren_clicked, del_clicked)
}
