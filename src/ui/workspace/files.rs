use crate::models::ProjectFileEntry;
use crate::ui::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use studio_ui::{
    paint_icon, semibold,
    widgets::{
        button_group_elevated, file_tree_icon, flatten_guided_tree, guided_tree_row, icon_btn,
        paint_badge, paint_divider, small_accent_btn, small_secondary_btn, styled_singleline_input,
        truncate_text_to_width, ButtonGroupAction, ButtonGroupItem, GuidedTreeActionBtn,
        GuidedTreeNode, GuidedTreeRow, GuidedTreeRowAction, SplitOrientation, SplitPaneConfig,
        SplitPaneLayout,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

pub(crate) struct ProjectFilesUiState {
    pub current_dir: String,
    pub root_expanded: bool,
    pub expanded_dirs: HashSet<String>,
    pub creating_file: bool,
    pub creating_dir: bool,
    pub create_name_buf: String,
    pub rename_target: Option<String>,
    pub rename_buf: String,
    /// Ruta relativa del archivo o carpeta que se está arrastrando internamente.
    pub dragging_rel_path: Option<String>,
    /// Candidato de arrastre en el árbol (evita solapar `Sense::drag()` sobre `guided_tree_row`).
    pub tree_drag_candidate: Option<(String, Pos2)>,
}

impl Default for ProjectFilesUiState {
    fn default() -> Self {
        Self {
            current_dir: String::new(),
            root_expanded: true,
            expanded_dirs: HashSet::new(),
            creating_file: false,
            creating_dir: false,
            create_name_buf: String::new(),
            rename_target: None,
            rename_buf: String::new(),
            dragging_rel_path: None,
            tree_drag_candidate: None,
        }
    }
}

impl ProjectFilesUiState {
    pub fn reset_for_project(&mut self) {
        self.current_dir.clear();
        self.root_expanded = true;
        self.expanded_dirs.clear();
        self.creating_file = false;
        self.creating_dir = false;
        self.create_name_buf.clear();
        self.rename_target = None;
        self.rename_buf.clear();
        self.dragging_rel_path = None;
        self.tree_drag_candidate = None;
    }
}

#[derive(Default)]
struct FilesPanelActions {
    open_file: Option<String>,
    nav_dir: Option<String>,
    set_main: Option<String>,
    rename: Option<(String, String)>,
    delete: Option<String>,
    start_drag: Option<String>,
    /// Mover elemento interno `(src_rel, dest_dir_rel)` (`""` = raíz).
    drop_move: Option<(String, String)>,
    /// Importar archivos del sistema arrastrados sobre una carpeta destino.
    drop_external: Option<(Vec<PathBuf>, String)>,
}

impl TypstStudioApp {
    pub(crate) fn render_files_mode(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;

        // Barra superior del modo Archivos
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
                let view_items = [
                    ButtonGroupItem::icon_active(
                        Icon::List,
                        if is_es { "Vista en lista" } else { "List view" },
                        !self.files_grid_view,
                    ),
                    ButtonGroupItem::icon_active(
                        Icon::LayoutGrid,
                        if is_es {
                            "Vista en cuadrícula"
                        } else {
                            "Grid view"
                        },
                        self.files_grid_view,
                    ),
                ];
                if let ButtonGroupAction::Clicked(idx) =
                    button_group_elevated(ui, pal, "ts_files_view_grp", &view_items, 28.0)
                {
                    self.files_grid_view = idx == 1;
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

        // Entradas del árbol completo y de la carpeta actual
        let all_entries = self
            .store
            .list_project_tree(&self.active_account_id, &proj_id)
            .unwrap_or_default();
        let current_entries = self
            .store
            .list_project_entries(&self.active_account_id, &proj_id, &self.files_ui.current_dir)
            .unwrap_or_default();
        let main_file = self.current_project_main_file();

        // Detección de archivos externos arrastrados desde Windows/OS
        let os_hovering = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let os_dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        let pointer_pos = ui.ctx().input(|i| i.pointer.latest_pos());
        let pointer_released = ui.ctx().input(|i| i.pointer.any_released());

        let avail = ui.available_size();
        let total_w = avail.x.max(200.0);
        let total_h = avail.y.max(140.0);

        let mut actions = FilesPanelActions::default();
        let dragging_now = self.files_ui.dragging_rel_path.clone();

        if self.files_show_tree {
            let split_cfg = SplitPaneConfig {
                orientation: SplitOrientation::Horizontal,
                min_ratio: 0.24,
                max_ratio: 0.65,
                default_ratio: 0.40,
                min_first_px: 165.0,
                min_second_px: 180.0,
                splitter_size: 8.0,
                grip_length: 34.0,
            };
            let mut ratio = self.config.files_split_ratio;
            let split = SplitPaneLayout::allocate(
                ui,
                pal,
                "typst_files_inner_split",
                &mut ratio,
                &split_cfg,
                Vec2::new(total_w, total_h),
            );
            split.show_first(ui, |ui, rect| {
                render_project_tree_pane(
                    ui,
                    pal,
                    &self.active_project_name,
                    &self.active_file_name,
                    &main_file,
                    &all_entries,
                    &mut self.files_ui,
                    rect.size(),
                    is_es,
                    dragging_now.as_deref(),
                    os_hovering,
                    &os_dropped,
                    pointer_pos,
                    pointer_released,
                    &mut actions,
                );
            });
            split.show_second(ui, |ui, rect| {
                render_project_contents_pane(
                    ui,
                    pal,
                    &self.active_project_name,
                    &self.active_file_name,
                    &main_file,
                    &self.files_ui.current_dir,
                    &current_entries,
                    self.files_grid_view,
                    rect.size(),
                    is_es,
                    dragging_now.as_deref(),
                    os_hovering,
                    &os_dropped,
                    pointer_pos,
                    pointer_released,
                    &mut actions,
                );
            });
            self.config.files_split_ratio = ratio;
            if split.response.committed {
                self.config.save();
            }
        } else {
            render_project_contents_pane(
                ui,
                pal,
                &self.active_project_name,
                &self.active_file_name,
                &main_file,
                &self.files_ui.current_dir,
                &current_entries,
                self.files_grid_view,
                Vec2::new(total_w, total_h),
                is_es,
                dragging_now.as_deref(),
                os_hovering,
                &os_dropped,
                pointer_pos,
                pointer_released,
                &mut actions,
            );
        }

        // Fantasma flotante mientras se arrastra un archivo/carpeta interno
        if let Some(ref drag_src) = self.files_ui.dragging_rel_path {
            if let Some(pos) = pointer_pos {
                let short = drag_src
                    .rsplit_once('/')
                    .map(|(_, n)| n)
                    .unwrap_or(drag_src);
                egui::Area::new(Id::unique("typst_file_drag_ghost"))
                    .order(Order::Tooltip)
                    .interactable(false)
                    .fixed_pos(pos + Vec2::new(14.0, 10.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(pal.surface_card)
                            .stroke(Stroke::new(1.2, pal.accent))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                    paint_icon(
                                        ui.painter(),
                                        r.center(),
                                        file_tree_icon(short),
                                        13.0,
                                        pal.accent,
                                    );
                                    ui.label(
                                        RichText::new(short)
                                            .font(FontId::monospace(11.5))
                                            .color(pal.on_surface),
                                    );
                                });
                            });
                    });
                ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            }
        }

        // Actualizar estado de arrastre interno
        if let Some(src) = actions.start_drag {
            self.files_ui.dragging_rel_path = Some(src);
            self.files_ui.tree_drag_candidate = None;
        }
        if let Some((cand_rel, start_pos)) = self.files_ui.tree_drag_candidate.clone() {
            if ui.ctx().input(|i| i.pointer.primary_down()) {
                if let Some(cur) = pointer_pos {
                    if cur.distance(start_pos) >= 5.0 {
                        self.files_ui.dragging_rel_path = Some(cand_rel);
                        self.files_ui.tree_drag_candidate = None;
                    }
                }
            } else {
                self.files_ui.tree_drag_candidate = None;
            }
        }
        if pointer_released {
            self.files_ui.dragging_rel_path = None;
            self.files_ui.tree_drag_candidate = None;
        }

        // Procesar acciones recolectadas
        if let Some((src_rel, dest_dir)) = actions.drop_move {
            match self.store.move_project_entry(
                &self.active_account_id,
                &proj_id,
                &src_rel,
                &dest_dir,
            ) {
                Ok(new_rel) => {
                    if new_rel != src_rel {
                        if self.active_file_name == src_rel {
                            self.active_file_name = new_rel.clone();
                        } else if let Some(rest) =
                            self.active_file_name.strip_prefix(&format!("{src_rel}/"))
                        {
                            self.active_file_name = format!("{new_rel}/{rest}");
                        }
                        if self.current_project_main_file() == src_rel {
                            let _ = self.store.set_project_main_file(
                                &self.active_account_id,
                                &proj_id,
                                &new_rel,
                            );
                            self.reload_workspace_data();
                        }
                        if !dest_dir.is_empty() {
                            self.files_ui.expanded_dirs.insert(dest_dir.clone());
                        }
                        self.schedule_compile(false);
                        self.toast.show(
                            if is_es {
                                format!("Movido a: {new_rel}")
                            } else {
                                format!("Moved to: {new_rel}")
                            },
                            ToastKind::Success,
                        );
                    }
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }

        if let Some((paths, dest_dir)) = actions.drop_external {
            let mut imported = 0usize;
            for src in paths {
                if src.is_file() {
                    match self.store.import_external_file(
                        &self.active_account_id,
                        &proj_id,
                        &dest_dir,
                        &src,
                    ) {
                        Ok(_) => imported += 1,
                        Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                    }
                }
            }
            if imported > 0 {
                if !dest_dir.is_empty() {
                    self.files_ui.expanded_dirs.insert(dest_dir);
                }
                self.schedule_compile(false);
                self.toast.show(
                    if is_es {
                        format!("{imported} archivo(s) importado(s) mediante arrastrar y soltar")
                    } else {
                        format!("{imported} file(s) imported via drag & drop")
                    },
                    ToastKind::Success,
                );
            }
        }

        if let Some(dir) = actions.nav_dir {
            self.files_ui.current_dir = dir;
        }
        if let Some(rel) = actions.open_file {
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
        if let Some(rel) = actions.set_main {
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
        if let Some((rel, name)) = actions.rename {
            self.files_ui.rename_buf = name;
            self.files_ui.rename_target = Some(rel);
        }
        if let Some(rel) = actions.delete {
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
                        if self.files_ui.current_dir == rel
                            || self.files_ui.current_dir.starts_with(&format!("{rel}/"))
                        {
                            self.files_ui.current_dir.clear();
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

// =============================================================================
// Subpanel izquierdo: Árbol con líneas conectoras y acciones (studio-ui) + Drag & Drop
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_project_tree_pane(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    project_name: &str,
    active_file: &str,
    main_file: &str,
    all_entries: &[ProjectFileEntry],
    files_ui: &mut ProjectFilesUiState,
    size: Vec2,
    is_es: bool,
    dragging_rel: Option<&str>,
    os_hovering: bool,
    os_dropped: &[PathBuf],
    pointer_pos: Option<Pos2>,
    pointer_released: bool,
    actions: &mut FilesPanelActions,
) {
    let pane_rect = Rect::from_min_size(ui.cursor().min, size);
    let pointer_in_pane = pointer_pos.is_some_and(|p| pane_rect.contains(p));
    let frame_border = if (os_hovering || dragging_rel.is_some()) && pointer_in_pane {
        pal.accent
    } else {
        pal.outline
    };

    // Contenedor estándar del "Árbol con líneas conectoras y acciones" de studio-ui (pal.terminal_bg)
    egui::Frame::new()
        .fill(pal.terminal_bg)
        .stroke(Stroke::new(1.0, frame_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let inner = ui.available_size();
            let iw = inner.x.max(80.0);
            let ih = inner.y.max(80.0);
            ui.set_min_size(Vec2::new(iw, ih));
            ui.set_max_size(Vec2::new(iw, ih));

            let nodes = build_guided_nodes(all_entries);
            let flat = flatten_guided_tree(&nodes, &files_ui.expanded_dirs);

            let mut dropped_on_specific_dir = false;

            ScrollArea::vertical()
                .id_salt("typst_project_guided_tree_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 0.0;

                    // Cabecera raíz del árbol ("<Proyecto>/") — expandible/contraíble y sin marco
                    let root_title = format!("{project_name}/");
                    let has_root_children = !nodes.is_empty();
                    let (root_rect, root_resp) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width().max(80.0), 26.0),
                        Sense::click(),
                    );
                    if root_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        ui.painter().rect_filled(
                            root_rect,
                            CornerRadius::same(6),
                            pal.surface_elevated,
                        );
                    }
                    let mut rx = root_rect.left() + 4.0;
                    if has_root_children {
                        paint_icon(
                            ui.painter(),
                            Pos2::new(root_rect.left() + 10.0, root_rect.center().y),
                            if files_ui.root_expanded {
                                Icon::ChevronDown
                            } else {
                                Icon::ChevronRight
                            },
                            13.0,
                            pal.on_surface_muted,
                        );
                        rx = root_rect.left() + 18.0;
                    }
                    paint_icon(
                        ui.painter(),
                        Pos2::new(rx + 7.0, root_rect.center().y),
                        if files_ui.root_expanded {
                            Icon::FolderOpen
                        } else {
                            Icon::Folder
                        },
                        14.5,
                        pal.accent,
                    );
                    let root_font = FontId::monospace(12.0);
                    let root_text_x = rx + 20.0;
                    let root_max_w = (root_rect.right() - root_text_x - 6.0).max(24.0);
                    let root_shown = truncate_text_to_width(
                        ui.painter(),
                        &root_title,
                        root_font.clone(),
                        root_max_w,
                    );
                    ui.painter().text(
                        Pos2::new(root_text_x, root_rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        root_shown,
                        root_font,
                        pal.on_surface,
                    );
                    if root_resp.clicked() {
                        let clicked_chevron = has_root_children
                            && root_resp
                                .interact_pointer_pos()
                                .is_some_and(|p| p.x <= root_rect.left() + 20.0);
                        if clicked_chevron || files_ui.current_dir.is_empty() {
                            if has_root_children {
                                files_ui.root_expanded = !files_ui.root_expanded;
                            }
                        } else {
                            files_ui.root_expanded = true;
                            actions.nav_dir = Some(String::new());
                        }
                    }

                    // Destino de drop en la raíz del proyecto
                    if pointer_pos.is_some_and(|p| root_rect.contains(p)) {
                        if let Some(src) = dragging_rel {
                            ui.painter().rect(
                                root_rect,
                                CornerRadius::same(6),
                                pal.accent_soft,
                                Stroke::new(1.2, pal.accent),
                                StrokeKind::Inside,
                            );
                            if pointer_released {
                                files_ui.root_expanded = true;
                                actions.drop_move = Some((src.to_string(), String::new()));
                                dropped_on_specific_dir = true;
                            }
                        } else if !os_dropped.is_empty() {
                            files_ui.root_expanded = true;
                            actions.drop_external = Some((os_dropped.to_vec(), String::new()));
                            dropped_on_specific_dir = true;
                        }
                    }

                    // Filas del árbol con líneas conectoras y acciones (solo si la raíz está expandida)
                    if files_ui.root_expanded {
                        for row in &flat {
                            let row_top = ui.cursor().min;
                            let is_open_file = !row.is_dir && active_file == row.id;
                            let is_main = !row.is_dir && main_file == row.id;
                            let is_selected_dir = row.is_dir && files_ui.current_dir == row.id;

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
                                    if is_main { Icon::Star } else { Icon::Code },
                                    if is_main {
                                        pal.amber_pause
                                    } else if is_open_file {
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
                                dimmed: dragging_rel == Some(row.id.as_str()),
                                strikethrough: false,
                                right_action: primary_btn,
                                secondary_right_action: None,
                            };

                            let act = guided_tree_row(ui, pal, ("ptree", &row.id), &gt_row);
                            let row_rect = Rect::from_min_size(
                                row_top,
                                Vec2::new(ui.available_width(), 26.0),
                            );

                            // Arrastre interno sin interceptar clics ni hover de `guided_tree_row`
                            if dragging_rel.is_none()
                                && ui.ctx().input(|i| i.pointer.primary_pressed())
                            {
                                if let Some(press_pos) = pointer_pos {
                                    let drag_zone = Rect::from_min_max(
                                        row_rect.min,
                                        Pos2::new(
                                            (row_rect.right() - 28.0).max(row_rect.left()),
                                            row_rect.bottom(),
                                        ),
                                    );
                                    if drag_zone.contains(press_pos) {
                                        files_ui.tree_drag_candidate =
                                            Some((row.id.clone(), press_pos));
                                    }
                                }
                            }

                            // Destino de drop sobre una carpeta del árbol
                            if row.is_dir && pointer_pos.is_some_and(|p| row_rect.contains(p)) {
                                if let Some(src) = dragging_rel {
                                    if src != row.id {
                                        ui.painter().rect(
                                            row_rect,
                                            CornerRadius::same(6),
                                            pal.accent_soft,
                                            Stroke::new(1.2, pal.accent),
                                            StrokeKind::Inside,
                                        );
                                        if pointer_released {
                                            actions.drop_move =
                                                Some((src.to_string(), row.id.clone()));
                                            dropped_on_specific_dir = true;
                                        }
                                    }
                                } else if os_hovering {
                                    ui.painter().rect(
                                        row_rect,
                                        CornerRadius::same(6),
                                        pal.accent_soft,
                                        Stroke::new(1.2, pal.accent),
                                        StrokeKind::Inside,
                                    );
                                }
                                if !os_dropped.is_empty() {
                                    actions.drop_external =
                                        Some((os_dropped.to_vec(), row.id.clone()));
                                    dropped_on_specific_dir = true;
                                }
                            }

                            match act {
                                GuidedTreeRowAction::ToggleExpand => {
                                    if files_ui.expanded_dirs.contains(&row.id) {
                                        files_ui.expanded_dirs.remove(&row.id);
                                    } else {
                                        files_ui.expanded_dirs.insert(row.id.clone());
                                    }
                                    actions.nav_dir = Some(row.id.clone());
                                }
                                GuidedTreeRowAction::Select | GuidedTreeRowAction::PrimaryRight => {
                                    if row.is_dir {
                                        if row.has_children {
                                            files_ui.expanded_dirs.insert(row.id.clone());
                                        }
                                        actions.nav_dir = Some(row.id.clone());
                                    } else {
                                        actions.open_file = Some(row.id.clone());
                                    }
                                }
                                GuidedTreeRowAction::SecondaryRight
                                | GuidedTreeRowAction::None => {}
                            }
                        }
                    }
                });

            // Si se soltaron archivos del OS en el espacio vacío del panel del árbol, importar en raíz
            if !dropped_on_specific_dir && pointer_in_pane && !os_dropped.is_empty() {
                actions.drop_external = Some((os_dropped.to_vec(), files_ui.current_dir.clone()));
            }
        });
}

// =============================================================================
// Subpanel derecho: Contenido de la carpeta actual (Lista o Cuadrícula) + Drag & Drop
// =============================================================================

#[allow(clippy::too_many_arguments)]
fn render_project_contents_pane(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    project_name: &str,
    active_file: &str,
    main_file: &str,
    current_dir: &str,
    current_entries: &[ProjectFileEntry],
    grid_view: bool,
    size: Vec2,
    is_es: bool,
    dragging_rel: Option<&str>,
    os_hovering: bool,
    os_dropped: &[PathBuf],
    pointer_pos: Option<Pos2>,
    pointer_released: bool,
    actions: &mut FilesPanelActions,
) {
    let pane_rect = Rect::from_min_size(ui.cursor().min, size);
    let pointer_in_pane = pointer_pos.is_some_and(|p| pane_rect.contains(p));
    let frame_border = if (os_hovering || dragging_rel.is_some()) && pointer_in_pane {
        pal.accent
    } else {
        pal.outline
    };

    egui::Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, frame_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            let inner = ui.available_size();
            let iw = inner.x.max(80.0);
            let ih = inner.y.max(80.0);
            ui.set_min_size(Vec2::new(iw, ih));
            ui.set_max_size(Vec2::new(iw, ih));

            // Layout vertical estricto para evitar herencias horizontales
            ui.vertical(|ui| {
                ui.set_width(iw);
                ui.spacing_mut().item_spacing.y = 8.0;

                // Breadcrumbs dentro del proyecto
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let root_r = ui.add(
                        egui::Label::new(
                            RichText::new(project_name)
                                .font(semibold(12.0))
                                .color(if current_dir.is_empty() {
                                    pal.on_surface
                                } else {
                                    pal.on_surface_muted
                                }),
                        )
                        .sense(Sense::click()),
                    );
                    if root_r.hovered() && !current_dir.is_empty() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if root_r.clicked() {
                        actions.nav_dir = Some(String::new());
                    }

                    if !current_dir.is_empty() {
                        let mut acc = String::new();
                        let parts: Vec<&str> = current_dir.split('/').collect();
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
                                actions.nav_dir = Some(acc.clone());
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} {}",
                                current_entries.len(),
                                if is_es { "elem." } else { "items" }
                            ))
                            .size(11.0)
                            .color(pal.on_surface_muted),
                        );
                    });
                });

                paint_divider(ui, pal);

                if os_hovering && pointer_in_pane {
                    egui::Frame::new()
                        .fill(pal.accent_soft)
                        .stroke(Stroke::new(1.0, pal.accent_border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width().max(60.0));
                            ui.label(
                                RichText::new(if is_es {
                                    "Suelta aquí los archivos para importarlos a esta carpeta"
                                } else {
                                    "Drop files here to import them into this folder"
                                })
                                .font(semibold(11.5))
                                .color(pal.accent_on_soft),
                            );
                        });
                }

                let mut dropped_on_folder_item = false;

                ScrollArea::vertical()
                    .id_salt("typst_project_files_list_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let list_w = (ui.available_width() - 4.0).max(120.0);
                        ui.set_width(list_w);

                        if current_entries.is_empty() {
                            ui.add_space(28.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new(if is_es {
                                        "Carpeta vacía"
                                    } else {
                                        "Empty folder"
                                    })
                                    .font(semibold(12.5))
                                    .color(pal.on_surface),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(if is_es {
                                        "Arrastra archivos aquí o usa los botones superiores para crear o importar."
                                    } else {
                                        "Drag files here or use the top buttons to create or import."
                                    })
                                    .size(11.5)
                                    .color(pal.on_surface_muted),
                                );
                            });
                            return;
                        }

                        if grid_view {
                            let gap_g = 10.0;
                            let min_tile = 108.0;
                            let cols = ((list_w + gap_g) / (min_tile + gap_g))
                                .floor()
                                .max(1.0) as usize;
                            let tile_w = ((list_w - gap_g * (cols.saturating_sub(1) as f32))
                                / cols as f32)
                                .floor()
                                .clamp(92.0, 180.0);

                            for row in current_entries.chunks(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap_g;
                                    for entry in row {
                                        let is_main = entry.rel_path == main_file;
                                        let is_open = entry.rel_path == active_file;
                                        let res = render_file_grid_tile(
                                            ui,
                                            pal,
                                            entry,
                                            is_main,
                                            is_open,
                                            tile_w,
                                            dragging_rel,
                                            pointer_pos,
                                            pointer_released,
                                        );
                                        if res.drag_started {
                                            actions.start_drag = Some(entry.rel_path.clone());
                                        }
                                        if let Some(src) = res.dropped_src {
                                            actions.drop_move =
                                                Some((src, entry.rel_path.clone()));
                                            dropped_on_folder_item = true;
                                        }
                                        if res.open {
                                            if entry.is_dir {
                                                actions.nav_dir = Some(entry.rel_path.clone());
                                            } else {
                                                actions.open_file = Some(entry.rel_path.clone());
                                            }
                                        } else if res.rename {
                                            actions.rename = Some((
                                                entry.rel_path.clone(),
                                                entry.name.clone(),
                                            ));
                                        } else if res.delete {
                                            actions.delete = Some(entry.rel_path.clone());
                                        }
                                    }
                                });
                                ui.add_space(gap_g);
                            }
                        } else {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for entry in current_entries {
                                let is_main = entry.rel_path == main_file;
                                let is_open = entry.rel_path == active_file;
                                let res = render_file_list_row(
                                    ui,
                                    pal,
                                    entry,
                                    is_main,
                                    is_open,
                                    list_w,
                                    is_es,
                                    dragging_rel,
                                    pointer_pos,
                                    pointer_released,
                                );
                                if res.drag_started {
                                    actions.start_drag = Some(entry.rel_path.clone());
                                }
                                if let Some(src) = res.dropped_src {
                                    actions.drop_move = Some((src, entry.rel_path.clone()));
                                    dropped_on_folder_item = true;
                                }
                                if res.open {
                                    if entry.is_dir {
                                        actions.nav_dir = Some(entry.rel_path.clone());
                                    } else {
                                        actions.open_file = Some(entry.rel_path.clone());
                                    }
                                } else if res.set_main {
                                    actions.set_main = Some(entry.rel_path.clone());
                                } else if res.rename {
                                    actions.rename =
                                        Some((entry.rel_path.clone(), entry.name.clone()));
                                } else if res.delete {
                                    actions.delete = Some(entry.rel_path.clone());
                                }
                            }
                        }
                    });

                // Si se soltaron archivos externos sobre el panel derecho, importar en `current_dir`
                if !dropped_on_folder_item && pointer_in_pane && !os_dropped.is_empty() {
                    actions.drop_external = Some((os_dropped.to_vec(), current_dir.to_string()));
                }
                // Si se soltó un archivo interno sobre el fondo del panel derecho, moverlo a `current_dir`
                if !dropped_on_folder_item && pointer_in_pane && pointer_released {
                    if let Some(src) = dragging_rel {
                        actions.drop_move = Some((src.to_string(), current_dir.to_string()));
                    }
                }
            });
        });
}

#[derive(Default)]
struct FileItemResult {
    open: bool,
    set_main: bool,
    rename: bool,
    delete: bool,
    drag_started: bool,
    dropped_src: Option<String>,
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

fn format_file_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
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

#[allow(clippy::too_many_arguments)]
fn render_file_list_row(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    entry: &ProjectFileEntry,
    is_main: bool,
    is_open: bool,
    w: f32,
    is_es: bool,
    dragging_rel: Option<&str>,
    pointer_pos: Option<Pos2>,
    pointer_released: bool,
) -> FileItemResult {
    let mut out = FileItemResult::default();
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::click_and_drag());
    let hovered = ui.rect_contains_pointer(r);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.drag_started() {
        out.drag_started = true;
    }

    let is_drop_target = entry.is_dir
        && dragging_rel.is_some_and(|s| s != entry.rel_path)
        && pointer_pos.is_some_and(|p| r.contains(p));
    if is_drop_target && pointer_released {
        out.dropped_src = dragging_rel.map(str::to_string);
    }

    let bg = if is_drop_target || is_open {
        pal.accent_soft
    } else if hovered {
        pal.surface_elevated
    } else {
        Color32::TRANSPARENT
    };
    let border = if is_drop_target {
        Stroke::new(1.2, pal.accent)
    } else if is_open {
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

    // Acciones a la derecha (estrella main, renombrar, eliminar)
    let del_r = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(22.0));
    let ren_r = Rect::from_center_size(Pos2::new(r.right() - 38.0, r.center().y), Vec2::splat(22.0));
    let star_r =
        Rect::from_center_size(Pos2::new(r.right() - 62.0, r.center().y), Vec2::splat(22.0));

    let del_resp = ui.interact(
        del_r,
        ui.scope_id().with(("fl_del", &entry.rel_path)),
        Sense::click(),
    );
    let ren_resp = ui.interact(
        ren_r,
        ui.scope_id().with(("fl_ren", &entry.rel_path)),
        Sense::click(),
    );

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
        out.rename = true;
    }
    if del_resp.clicked() {
        out.delete = true;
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
            out.set_main = true;
        }
        right_limit = r.right() - 78.0;
    }

    // Tamaño discreto a la derecha si no está en hover
    if !hovered && !entry.is_dir {
        let sz_str = format_file_size(entry.size_bytes);
        let sz_gal = ui.painter().layout_no_wrap(
            sz_str,
            FontId::monospace(10.5),
            pal.on_surface_muted,
        );
        let sx = (right_limit - sz_gal.size().x - 6.0).max(r.left() + 120.0);
        ui.painter().galley(
            Pos2::new(sx, (r.center().y - sz_gal.size().y * 0.5).round()),
            sz_gal,
            pal.on_surface_muted,
        );
        right_limit = sx - 8.0;
    }

    // Nombre del archivo o carpeta
    let name_x = r.left() + 34.0;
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
            Vec2::new(40.0, 18.0),
        );
        let mut b_ui = ui.new_child(egui::UiBuilder::new().max_rect(badge_rect));
        paint_badge(
            &mut b_ui,
            "main",
            pal.accent_on_soft,
            pal.accent_soft,
            pal.accent_border,
        );
    }

    if resp.clicked() && !out.set_main && !out.rename && !out.delete {
        out.open = true;
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn render_file_grid_tile(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    entry: &ProjectFileEntry,
    is_main: bool,
    is_open: bool,
    w: f32,
    dragging_rel: Option<&str>,
    pointer_pos: Option<Pos2>,
    pointer_released: bool,
) -> FileItemResult {
    let mut out = FileItemResult::default();
    let h = 92.0;
    let (r, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());
    let hovered = ui.rect_contains_pointer(r);
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if resp.drag_started() {
        out.drag_started = true;
    }

    let is_drop_target = entry.is_dir
        && dragging_rel.is_some_and(|s| s != entry.rel_path)
        && pointer_pos.is_some_and(|p| r.contains(p));
    if is_drop_target && pointer_released {
        out.dropped_src = dragging_rel.map(str::to_string);
    }

    let (fill, stroke) = if is_drop_target {
        (pal.accent_soft, Stroke::new(1.5, pal.accent))
    } else if is_open {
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
        Pos2::new(r.center().x, r.top() + 34.0),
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

    if hovered {
        let del_r =
            Rect::from_center_size(Pos2::new(r.right() - 12.0, r.top() + 14.0), Vec2::splat(18.0));
        let ren_r =
            Rect::from_center_size(Pos2::new(r.right() - 32.0, r.top() + 14.0), Vec2::splat(18.0));
        let del_resp = ui.interact(
            del_r,
            ui.scope_id().with(("fg_del", &entry.rel_path)),
            Sense::click(),
        );
        let ren_resp = ui.interact(
            ren_r,
            ui.scope_id().with(("fg_ren", &entry.rel_path)),
            Sense::click(),
        );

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
            out.rename = true;
        }
        if del_resp.clicked() {
            out.delete = true;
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

    if resp.clicked() && !out.rename && !out.delete {
        out.open = true;
    }
    out
}
