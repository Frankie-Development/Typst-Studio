// SPDX-License-Identifier: GPL-3.0-only

use crate::models::{ImageFxRule, ProjectFileEntry};
use crate::ui::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Order, Pos2, RichText,
    Sense, Stroke, Vec2,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use studio_ui::{
    paint_icon, semibold,
    widgets::{
        button_group_elevated, file_tree_icon, icon_btn, live_drag_pointer_pos, paint_divider,
        render_context_menu_popup, render_folder_contents_panel, render_guided_tree_panel,
        small_accent_btn, small_secondary_btn, styled_singleline_input, ButtonGroupAction,
        ButtonGroupItem, ContextMenuItem, ContextMenuState, FolderContentItem,
        FolderContentsConfig, GuidedTreeActionBtn, GuidedTreeNode, GuidedTreePanelConfig,
        GuidedTreePanelState, GuidedTreeRowExtras, SplitOrientation, SplitPaneConfig,
        SplitPaneLayout,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ImageFxPopoverMode {
    RemoveWhiteBg,
    Watermark,
}

#[derive(Clone)]
pub(crate) struct ImageFxPopoverState {
    pub rel_path: String,
    pub pos: Pos2,
    pub mode: ImageFxPopoverMode,
    pub threshold: u8,
    pub trim: bool,
    pub opacity_pct: u8,
    pub remove_white_bg: bool,
}

impl ImageFxPopoverState {
    fn to_rule(&self) -> ImageFxRule {
        match self.mode {
            ImageFxPopoverMode::RemoveWhiteBg => ImageFxRule::RemoveWhiteBg {
                threshold: self.threshold,
                trim: self.trim,
            },
            ImageFxPopoverMode::Watermark => ImageFxRule::Watermark {
                opacity_pct: self.opacity_pct,
                remove_white_bg: self.remove_white_bg,
                threshold: self.threshold,
            },
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FileCtxAction {
    Open,
    RunPython,
    SetMain,
    FxRemoveWhite,
    FxWatermark,
    FxClear,
    Rename,
    Delete,
}

#[derive(Default)]
pub(crate) struct ProjectFilesUiState {
    pub current_dir: String,
    pub tree_state: GuidedTreePanelState,
    pub creating_file: bool,
    pub creating_dir: bool,
    pub create_name_buf: String,
    pub rename_target: Option<String>,
    pub rename_buf: String,
    /// Ruta relativa del archivo o carpeta que se está arrastrando internamente.
    pub dragging_rel_path: Option<String>,
    /// Menú contextual de clic derecho sobre archivos/carpetas.
    pub ctx_menu: ContextMenuState,
    pub ctx_target: Option<String>,
    /// Popover no destructivo de efectos de imagen (Multiply / Marca de agua).
    pub fx_popover: Option<ImageFxPopoverState>,
}

impl ProjectFilesUiState {
    pub fn reset_for_project(&mut self) {
        self.current_dir.clear();
        self.tree_state = GuidedTreePanelState::default();
        self.creating_file = false;
        self.creating_dir = false;
        self.create_name_buf.clear();
        self.rename_target = None;
        self.rename_buf.clear();
        self.dragging_rel_path = None;
        self.ctx_menu.close();
        self.ctx_target = None;
        self.fx_popover = None;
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
    /// Clic derecho `(rel_path, pos)` para abrir el menú contextual.
    context_menu: Option<(String, Pos2)>,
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
                                                .tree_state
                                                .expanded_ids
                                                .insert(self.files_ui.current_dir.clone());
                                        }
                                        self.versions_ui.invalidate();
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
                                    self.versions_ui.invalidate();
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
        let image_fx_map = self.current_project_image_fx();

        let tree_nodes = build_guided_nodes(&all_entries);
        let content_items = build_folder_content_items(
            &current_entries,
            &self.active_file_name,
            &main_file,
            &image_fx_map,
        );

        let avail = ui.available_size();
        let total_w = avail.x.max(200.0);
        let total_h = avail.y.max(140.0);

        let mut actions = FilesPanelActions::default();
        let dragging_now = self.files_ui.dragging_rel_path.clone();
        let pointer_pos = live_drag_pointer_pos(ui.ctx());
        let pointer_released = ui.ctx().input(|i| i.pointer.any_released());

        let drop_title = if is_es {
            "Suelta la imagen"
        } else {
            "Drop image"
        };

        let contents_cfg = FolderContentsConfig {
            root_name: &self.active_project_name,
            current_dir: &self.files_ui.current_dir,
            grid_view: self.files_grid_view,
            lang: self.config.lang,
            allow_drag_drop: true,
            allow_internal_drag: true,
            dragging_id: dragging_now.as_deref(),
            drop_icon: Icon::Image,
            drop_title,
            drop_subtitle: "",
            star_tooltip: if is_es {
                "Establecer como archivo principal"
            } else {
                "Set as main file"
            },
            empty_title: if is_es { "Carpeta vacía" } else { "Empty folder" },
            empty_subtitle: if is_es {
                "Arrastra archivos aquí o usa los botones superiores para crear o importar."
            } else {
                "Drag files here or use the top buttons to create or import."
            },
            force_drop_overlay: false,
            force_folder_drop_id: None,
        };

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

            let current_dir_snap = self.files_ui.current_dir.clone();
            let active_file_snap = self.active_file_name.clone();
            let tree_out = split.show_first(ui, |ui, _rect| {
                let tree_cfg = GuidedTreePanelConfig {
                    root_name: &self.active_project_name,
                    current_dir: &current_dir_snap,
                    allow_drag_drop: true,
                    allow_internal_drag: true,
                    dragging_id: dragging_now.as_deref(),
                    default_drop_dir: &current_dir_snap,
                    drop_icon: Icon::Image,
                    drop_title,
                    drop_subtitle: "",
                    force_drop_overlay: false,
                    force_folder_drop_id: None,
                };
                render_guided_tree_panel(
                    ui,
                    pal,
                    "typst_project_guided_tree",
                    &tree_nodes,
                    &mut self.files_ui.tree_state,
                    &tree_cfg,
                    |row| {
                        let is_open_file = !row.is_dir && active_file_snap == row.id;
                        let is_main = !row.is_dir && main_file == row.id;
                        let is_selected_dir = row.is_dir && current_dir_snap == row.id;
                        let btn = if row.is_dir {
                            GuidedTreeActionBtn::new(
                                Icon::FolderOpen,
                                if is_selected_dir {
                                    pal.accent
                                } else {
                                    pal.on_surface_muted
                                },
                                if is_es { "Abrir carpeta" } else { "Open folder" },
                            )
                        } else {
                            GuidedTreeActionBtn::new(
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
                            )
                        };
                        GuidedTreeRowExtras {
                            right_action: Some(btn),
                            ..Default::default()
                        }
                    },
                )
            });

            let contents_out = split.show_second(ui, |ui, _rect| {
                render_folder_contents_panel(
                    ui,
                    pal,
                    "typst_project_contents",
                    &content_items,
                    &contents_cfg,
                )
            });

            self.config.files_split_ratio = ratio;
            if split.response.committed {
                self.config.save();
            }

            // Consolidar acciones del árbol izquierdo
            if let Some(dir) = tree_out.selected_dir {
                actions.nav_dir = Some(dir);
            }
            if let Some(file) = tree_out.selected_file {
                actions.open_file = Some(file);
            }
            if let Some(id) = tree_out.primary_right_id {
                let is_dir = all_entries.iter().any(|e| e.rel_path == id && e.is_dir);
                if is_dir {
                    self.files_ui.tree_state.expanded_ids.insert(id.clone());
                    actions.nav_dir = Some(id);
                } else {
                    actions.open_file = Some(id);
                }
            }
            if let Some(src) = tree_out.start_drag {
                actions.start_drag = Some(src);
            }
            if let Some(mv) = tree_out.drop_move {
                actions.drop_move = Some(mv);
            }
            if let Some(ext) = tree_out.drop_external {
                actions.drop_external = Some(ext);
            }
            if let Some(ctx_req) = tree_out.context_menu {
                actions.context_menu = Some(ctx_req);
            }

            // Consolidar acciones del panel derecho
            merge_contents_actions(&mut actions, contents_out);
        } else {
            let contents_out = render_folder_contents_panel(
                ui,
                pal,
                "typst_project_contents",
                &content_items,
                &contents_cfg,
            );
            merge_contents_actions(&mut actions, contents_out);
        }

        // Fantasma flotante mientras se arrastra un archivo/carpeta interno
        if let Some(ref drag_src) = self.files_ui.dragging_rel_path
            && let Some(pos) = pointer_pos
        {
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

        // Actualizar estado de arrastre interno
        if let Some(src) = actions.start_drag {
            self.files_ui.dragging_rel_path = Some(src);
        }
        if pointer_released {
            self.files_ui.dragging_rel_path = None;
        }

        // Abrir menú contextual si hubo clic derecho en árbol o panel derecho
        if let Some((rel, pos)) = actions.context_menu {
            self.files_ui.fx_popover = None;
            self.files_ui.ctx_target = Some(rel);
            self.files_ui.ctx_menu.open_at(pos);
        }

        // Renderizar menú contextual de archivos (efectos de imagen no destructivos, Python, etc.)
        if self.files_ui.ctx_menu.open
            && let Some(target_rel) = self.files_ui.ctx_target.clone()
        {
            let target_entry = all_entries.iter().find(|e| e.rel_path == target_rel);
            let is_dir = target_entry.is_some_and(|e| e.is_dir);
            let is_img = !is_dir && is_processable_image(&target_rel);
            let is_py = !is_dir && target_rel.to_ascii_lowercase().ends_with(".py");
            let is_typ = !is_dir && target_rel.to_ascii_lowercase().ends_with(".typ");
            let has_fx = image_fx_map.contains_key(&target_rel);
            let click_pos = self.files_ui.ctx_menu.pos;

            let mut items: Vec<ContextMenuItem<'_, FileCtxAction>> = Vec::new();
            if is_py {
                items.push(ContextMenuItem::action(
                    FileCtxAction::RunPython,
                    Some(Icon::Play),
                    if is_es {
                        "Ejecutar script Python"
                    } else {
                        "Run Python script"
                    },
                ));
            }
            if is_dir || is_text_editable_file(&target_rel) {
                items.push(ContextMenuItem::action(
                    FileCtxAction::Open,
                    Some(if is_dir {
                        Icon::FolderOpen
                    } else {
                        Icon::Code
                    }),
                    if is_dir {
                        if is_es { "Abrir carpeta" } else { "Open folder" }
                    } else if is_es {
                        "Abrir en editor"
                    } else {
                        "Open in editor"
                    },
                ));
            }
            if is_typ && target_rel != main_file {
                items.push(ContextMenuItem::action(
                    FileCtxAction::SetMain,
                    Some(Icon::Star),
                    if is_es {
                        "Establecer como principal"
                    } else {
                        "Set as main file"
                    },
                ));
            }
            if is_img {
                if !items.is_empty() {
                    items.push(ContextMenuItem::Separator);
                }
                items.push(ContextMenuItem::action(
                    FileCtxAction::FxRemoveWhite,
                    Some(Icon::WandSparkles),
                    if is_es {
                        "Quitar fondo blanco (Multiply)..."
                    } else {
                        "Remove white background (Multiply)..."
                    },
                ));
                items.push(ContextMenuItem::action(
                    FileCtxAction::FxWatermark,
                    Some(Icon::Droplet),
                    if is_es {
                        "Crear marca de agua (opacidad %)..."
                    } else {
                        "Create watermark (opacity %)..."
                    },
                ));
                if has_fx {
                    items.push(ContextMenuItem::action(
                        FileCtxAction::FxClear,
                        Some(Icon::RotateCcw),
                        if is_es {
                            "Restaurar imagen original"
                        } else {
                            "Restore original image"
                        },
                    ));
                }
            }

            if !items.is_empty() {
                items.push(ContextMenuItem::Separator);
            }
            items.push(ContextMenuItem::action(
                FileCtxAction::Rename,
                Some(Icon::Pencil),
                if is_es { "Renombrar" } else { "Rename" },
            ));
            items.push(
                ContextMenuItem::danger(
                    FileCtxAction::Delete,
                    Some(Icon::Trash2),
                    if is_es { "Eliminar" } else { "Delete" },
                )
                .enabled(target_rel != main_file),
            );

            if let Some(act) = render_context_menu_popup(
                ui.ctx(),
                pal,
                "typst_files_item_ctx",
                &mut self.files_ui.ctx_menu,
                &items,
            ) {
                match act {
                    FileCtxAction::Open => {
                        if is_dir {
                            actions.nav_dir = Some(target_rel);
                        } else {
                            actions.open_file = Some(target_rel);
                        }
                    }
                    FileCtxAction::RunPython => {
                        self.run_python_script_in_project(ui.ctx(), &target_rel);
                    }
                    FileCtxAction::SetMain => {
                        actions.set_main = Some(target_rel);
                    }
                    FileCtxAction::FxRemoveWhite => {
                        let existing = image_fx_map.get(&target_rel).cloned();
                        let (threshold, trim) = match existing {
                            Some(ImageFxRule::RemoveWhiteBg { threshold, trim }) => {
                                (threshold, trim)
                            }
                            _ => (235, true),
                        };
                        let st = ImageFxPopoverState {
                            rel_path: target_rel.clone(),
                            pos: click_pos,
                            mode: ImageFxPopoverMode::RemoveWhiteBg,
                            threshold,
                            trim,
                            opacity_pct: 8,
                            remove_white_bg: true,
                        };
                        let rule = st.to_rule();
                        self.files_ui.fx_popover = Some(st);
                        self.apply_non_destructive_image_fx(&proj_id, &target_rel, Some(rule));
                    }
                    FileCtxAction::FxWatermark => {
                        let existing = image_fx_map.get(&target_rel).cloned();
                        let (opacity_pct, remove_white_bg, threshold) = match existing {
                            Some(ImageFxRule::Watermark {
                                opacity_pct,
                                remove_white_bg,
                                threshold,
                            }) => (opacity_pct, remove_white_bg, threshold),
                            _ => (8, true, 245),
                        };
                        let st = ImageFxPopoverState {
                            rel_path: target_rel.clone(),
                            pos: click_pos,
                            mode: ImageFxPopoverMode::Watermark,
                            threshold,
                            trim: false,
                            opacity_pct,
                            remove_white_bg,
                        };
                        let rule = st.to_rule();
                        self.files_ui.fx_popover = Some(st);
                        self.apply_non_destructive_image_fx(&proj_id, &target_rel, Some(rule));
                    }
                    FileCtxAction::FxClear => {
                        self.apply_non_destructive_image_fx(&proj_id, &target_rel, None);
                        self.toast.show(
                            if is_es {
                                format!("Imagen restaurada al original: {target_rel}")
                            } else {
                                format!("Image restored to original: {target_rel}")
                            },
                            ToastKind::Info,
                        );
                    }
                    FileCtxAction::Rename => {
                        let short = target_rel
                            .rsplit_once('/')
                            .map(|(_, n)| n)
                            .unwrap_or(&target_rel)
                            .to_string();
                        actions.rename = Some((target_rel, short));
                    }
                    FileCtxAction::Delete => {
                        actions.delete = Some(target_rel);
                    }
                }
            }
        }

        // Popover interactivo para ajustar efectos no destructivos de imagen en vivo
        self.render_image_fx_popover(ui.ctx(), pal, &proj_id, is_es);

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
                            self.files_ui
                                .tree_state
                                .expanded_ids
                                .insert(dest_dir.clone());
                        }
                        self.versions_ui.invalidate();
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
                    self.files_ui.tree_state.expanded_ids.insert(dest_dir);
                }
                self.versions_ui.invalidate();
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
                        self.reload_workspace_data();
                        self.versions_ui.invalidate();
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

    fn apply_non_destructive_image_fx(
        &mut self,
        proj_id: &str,
        rel_path: &str,
        rule: Option<ImageFxRule>,
    ) {
        match self.store.set_project_image_fx(
            &self.active_account_id,
            proj_id,
            rel_path,
            rule,
        ) {
            Ok(()) => {
                self.reload_workspace_data();
                self.schedule_compile(false);
            }
            Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
        }
    }

    fn render_image_fx_popover(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        proj_id: &str,
        is_es: bool,
    ) {
        let Some(mut st) = self.files_ui.fx_popover.clone() else {
            return;
        };

        let screen = ctx.content_rect();
        let pop_w = 278.0;
        let pop_h = match st.mode {
            ImageFxPopoverMode::RemoveWhiteBg => 184.0,
            ImageFxPopoverMode::Watermark => 218.0,
        };
        let pos = Pos2::new(
            st.pos
                .x
                .clamp(screen.left() + 8.0, (screen.right() - pop_w - 8.0).max(8.0)),
            st.pos
                .y
                .clamp(screen.top() + 52.0, (screen.bottom() - pop_h - 8.0).max(52.0)),
        );

        let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut clear_fx = false;
        let mut changed = false;

        let area_resp = egui::Area::new(Id::unique("typst_image_fx_popover"))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(pal.surface_card)
                    .stroke(Stroke::new(1.0, pal.accent_border))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(12))
                    .shadow(egui::Shadow {
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_black_alpha(if pal.is_dark { 145 } else { 45 }),
                    })
                    .show(ui, |ui| {
                        ui.set_width(pop_w - 24.0);
                        ui.spacing_mut().item_spacing.y = 8.0;

                        let short_name = st
                            .rel_path
                            .rsplit_once('/')
                            .map(|(_, n)| n)
                            .unwrap_or(&st.rel_path);
                        let title = match st.mode {
                            ImageFxPopoverMode::RemoveWhiteBg => {
                                if is_es {
                                    "Quitar fondo blanco (Multiply)"
                                } else {
                                    "Remove white bg (Multiply)"
                                }
                            }
                            ImageFxPopoverMode::Watermark => {
                                if is_es {
                                    "Marca de agua (no destructiva)"
                                } else {
                                    "Watermark (non-destructive)"
                                }
                            }
                        };

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .font(semibold(12.0))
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
                                    close = true;
                                }
                            });
                        });

                        ui.label(
                            RichText::new(if is_es {
                                format!("{short_name} · archivo original intacto")
                            } else {
                                format!("{short_name} · original file untouched")
                            })
                            .size(10.5)
                            .color(pal.on_surface_muted),
                        );

                        paint_divider(ui, pal);

                        match st.mode {
                            ImageFxPopoverMode::RemoveWhiteBg => {
                                let mut thr = st.threshold as u32;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if is_es {
                                            "Umbral blanco:"
                                        } else {
                                            "White threshold:"
                                        })
                                        .size(11.5)
                                        .color(pal.on_surface),
                                    );
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut thr, 150..=255)
                                                .clamping(egui::SliderClamping::Always),
                                        )
                                        .changed()
                                    {
                                        st.threshold = thr as u8;
                                        changed = true;
                                    }
                                });
                                if ui
                                    .checkbox(
                                        &mut st.trim,
                                        if is_es {
                                            "Recortar márgenes vacíos"
                                        } else {
                                            "Trim transparent margins"
                                        },
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            }
                            ImageFxPopoverMode::Watermark => {
                                let mut op = st.opacity_pct as u32;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(if is_es {
                                            "Opacidad (%):"
                                        } else {
                                            "Opacity (%):"
                                        })
                                        .size(11.5)
                                        .color(pal.on_surface),
                                    );
                                    if ui
                                        .add(
                                            egui::Slider::new(&mut op, 1..=100)
                                                .suffix("%")
                                                .clamping(egui::SliderClamping::Always),
                                        )
                                        .changed()
                                    {
                                        st.opacity_pct = op as u8;
                                        changed = true;
                                    }
                                });
                                if ui
                                    .checkbox(
                                        &mut st.remove_white_bg,
                                        if is_es {
                                            "Eliminar fondo blanco primero"
                                        } else {
                                            "Remove white background first"
                                        },
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                                if st.remove_white_bg {
                                    let mut thr = st.threshold as u32;
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Umbral:"
                                            } else {
                                                "Threshold:"
                                            })
                                            .size(11.0)
                                            .color(pal.on_surface_muted),
                                        );
                                        if ui
                                            .add(
                                                egui::Slider::new(&mut thr, 150..=255)
                                                    .clamping(egui::SliderClamping::Always),
                                            )
                                            .changed()
                                        {
                                            st.threshold = thr as u8;
                                            changed = true;
                                        }
                                    });
                                }
                            }
                        }

                        paint_divider(ui, pal);

                        ui.horizontal(|ui| {
                            if small_secondary_btn(
                                ui,
                                pal,
                                if is_es { "Restaurar" } else { "Reset" },
                                84.0,
                                26.0,
                            ) {
                                clear_fx = true;
                                close = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if small_accent_btn(
                                    ui,
                                    pal,
                                    if is_es { "Listo" } else { "Done" },
                                    72.0,
                                    26.0,
                                ) {
                                    close = true;
                                }
                            });
                        });
                    });
            });

        // Cerrar al hacer clic fuera del popover
        if !close
            && ctx.input(|i| i.pointer.any_pressed())
            && ctx
                .pointer_interact_pos()
                .is_some_and(|p| !area_resp.response.rect.contains(p))
        {
            close = true;
        }

        if clear_fx {
            self.apply_non_destructive_image_fx(proj_id, &st.rel_path, None);
            self.files_ui.fx_popover = None;
        } else {
            if changed {
                let rule = st.to_rule();
                self.apply_non_destructive_image_fx(proj_id, &st.rel_path, Some(rule));
            }
            if close {
                self.files_ui.fx_popover = None;
            } else {
                self.files_ui.fx_popover = Some(st);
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
                self.versions_ui.invalidate();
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

fn merge_contents_actions(
    actions: &mut FilesPanelActions,
    out: studio_ui::widgets::FolderContentsOutput,
) {
    if out.open_file.is_some() {
        actions.open_file = out.open_file;
    }
    if out.nav_dir.is_some() {
        actions.nav_dir = out.nav_dir;
    }
    if out.set_starred.is_some() {
        actions.set_main = out.set_starred;
    }
    if out.rename.is_some() {
        actions.rename = out.rename;
    }
    if out.delete.is_some() {
        actions.delete = out.delete;
    }
    if out.start_drag.is_some() {
        actions.start_drag = out.start_drag;
    }
    if out.drop_move.is_some() {
        actions.drop_move = out.drop_move;
    }
    if out.drop_external.is_some() {
        actions.drop_external = out.drop_external;
    }
    if out.context_menu.is_some() {
        actions.context_menu = out.context_menu;
    }
}

fn is_processable_image(rel: &str) -> bool {
    let ext = rel
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp")
}

fn is_text_editable_file(rel: &str) -> bool {
    let ext = rel
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "typ" | "py" | "txt" | "md" | "bib" | "json" | "yaml" | "yml" | "toml" | "csv" | "xml" | "svg"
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

fn build_folder_content_items(
    entries: &[ProjectFileEntry],
    active_file: &str,
    main_file: &str,
    image_fx: &BTreeMap<String, ImageFxRule>,
) -> Vec<FolderContentItem> {
    entries
        .iter()
        .map(|e| {
            let mut item = if e.is_dir {
                FolderContentItem::dir(&e.rel_path, &e.name)
            } else {
                FolderContentItem::file(&e.rel_path, &e.name, e.size_bytes)
            };
            item.is_selected = !e.is_dir && e.rel_path == active_file;
            item.is_starred = !e.is_dir && e.rel_path == main_file;
            item.can_star = e.is_typst();
            if item.is_starred {
                item.badge = Some("main".to_string());
            } else if let Some(rule) = image_fx.get(&e.rel_path) {
                item.badge = Some(rule.short_badge());
            }
            item
        })
        .collect()
}
