mod preview;

use super::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{
    Align, CornerRadius, CursorIcon, FontId, Layout, Margin, RichText, ScrollArea, Sense, Stroke,
    Vec2,
};
use studio_ui::{
    semibold,
    widgets::{icon_btn, paint_divider},
    Icon, StudioLang, ThemePalette,
};

impl TypstStudioApp {
    pub(crate) fn render_workspace(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let total_w = ui.available_width().max(400.0);
        let total_h = ui.available_height().max(260.0);
        let splitter_w = 10.0;
        let usable_w = (total_w - splitter_w).max(200.0);

        let ratio = self.config.split_ratio.clamp(0.28, 0.72);
        let left_w = (usable_w * ratio).round().clamp(260.0, usable_w - 260.0);
        let right_w = (usable_w - left_w).max(240.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Panel izquierdo (dinámico según los 4 modos del sidebar)
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, total_h),
                Layout::top_down(Align::Min),
                |ui| {
                    self.render_left_panel(ui, pal, left_w, total_h);
                },
            );

            // Divisor vertical arrastrable (doble clic restablece a 50/50)
            let (split_rect, split_resp) =
                ui.allocate_exact_size(Vec2::new(splitter_w, total_h), Sense::click_and_drag());
            if split_resp.hovered() || split_resp.dragged() {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            }
            if split_resp.double_clicked() {
                self.config.split_ratio = 0.50;
                self.config.save();
            } else if split_resp.dragged() {
                let delta = split_resp.drag_delta().x;
                self.config.split_ratio = ((left_w + delta) / usable_w).clamp(0.28, 0.72);
            } else if split_resp.drag_stopped() {
                self.config.save();
            }

            let grip_color = if split_resp.dragged() {
                pal.accent
            } else if split_resp.hovered() {
                pal.on_surface_muted
            } else {
                pal.outline
            };
            let cx = split_rect.center().x.round();
            let cy = split_rect.center().y;
            ui.painter().line_segment(
                [egui::pos2(cx, cy - 22.0), egui::pos2(cx, cy + 22.0)],
                Stroke::new(2.0, grip_color),
            );

            // Panel derecho (fijo — Vista previa en tiempo real)
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, total_h),
                Layout::top_down(Align::Min),
                |ui| {
                    self.render_preview_panel(ui, pal, right_w, total_h);
                },
            );
        });
    }

    fn render_left_panel(&mut self, ui: &mut egui::Ui, pal: &ThemePalette, w: f32, h: f32) {
        let is_es = self.config.lang == StudioLang::Es;
        egui::Frame::new()
            .fill(pal.surface_card)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new((w - 24.0).max(200.0), (h - 24.0).max(200.0)));
                ui.set_max_size(Vec2::new((w - 24.0).max(200.0), (h - 24.0).max(200.0)));
                ui.spacing_mut().item_spacing.y = 8.0;

                match self.active_mode {
                    WorkspaceMode::Editor => {
                        ui.horizontal(|ui| {
                            let dirty_mark = if self.active_file_dirty { " •" } else { "" };
                            ui.label(
                                RichText::new(format!("{}{dirty_mark}", self.active_file_name))
                                    .font(semibold(13.5))
                                    .color(pal.on_surface),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new("Typst")
                                        .size(11.5)
                                        .color(pal.on_surface_muted),
                                );
                            });
                        });
                        paint_divider(ui, pal);

                        if self.active_project_id.is_none() {
                            self.render_placeholder_body(
                                ui,
                                pal,
                                if is_es {
                                    "Abre o crea un proyecto"
                                } else {
                                    "Open or create a project"
                                },
                                if is_es {
                                    "Selecciona un proyecto en el gestor para comenzar a editar código Typst en tiempo real."
                                } else {
                                    "Pick a project in the manager to start editing Typst code in real time."
                                },
                            );
                        } else {
                            let avail = ui.available_size();
                            egui::Frame::new()
                                .fill(pal.surface)
                                .stroke(Stroke::new(1.0, pal.outline))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::same(8))
                                .show(ui, |ui| {
                                    let inner_w = (avail.x - 16.0).max(160.0);
                                    let inner_h = (avail.y - 16.0).max(120.0);
                                    ui.set_min_size(Vec2::new(inner_w, inner_h));
                                    ui.set_max_size(Vec2::new(inner_w, inner_h));

                                    ScrollArea::vertical()
                                        .id_salt("typst_editor_scroll")
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            let resp = ui.add_sized(
                                                Vec2::new(
                                                    (inner_w - 8.0).max(120.0),
                                                    inner_h,
                                                ),
                                                egui::TextEdit::multiline(
                                                    &mut self.active_file_content,
                                                )
                                                .font(FontId::monospace(13.0))
                                                .code_editor()
                                                .frame(egui::Frame::NONE)
                                                .lock_focus(true),
                                            );
                                            if resp.changed() {
                                                self.mark_active_file_modified();
                                            }
                                        });
                                });
                        }
                    }
                    WorkspaceMode::Files => {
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
                            if icon_btn(ui, pal, tree_icon, tree_tip, self.files_show_tree)
                                .clicked()
                            {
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
                            });
                        });
                        paint_divider(ui, pal);
                        self.render_placeholder_body(
                            ui,
                            pal,
                            if is_es {
                                "Explorador de archivos del proyecto (Fase 5)"
                            } else {
                                "Project File Explorer (Phase 5)"
                            },
                            if is_es {
                                "Árbol ocultable a la izquierda + vista en filas o cuadrícula a la derecha para archivos y carpetas del proyecto."
                            } else {
                                "Collapsible tree on the left + list or grid view on the right for project files and folders."
                            },
                        );
                    }
                    WorkspaceMode::Outline => {
                        ui.label(
                            RichText::new(if is_es {
                                "Esquema del documento"
                            } else {
                                "Document outline"
                            })
                            .font(semibold(13.5))
                            .color(pal.on_surface),
                        );
                        paint_divider(ui, pal);
                        let outline_desc = if is_es {
                            format!(
                                "{} encabezado(s) detectado(s). La navegación con salto de línea se integra en la Fase 5.",
                                self.outline_items.len()
                            )
                        } else {
                            format!(
                                "{} heading(s) detected. Jump-to-line navigation arrives in Phase 5.",
                                self.outline_items.len()
                            )
                        };
                        self.render_placeholder_body(
                            ui,
                            pal,
                            if is_es {
                                "Esquema / Outline (Fase 5)"
                            } else {
                                "Outline (Phase 5)"
                            },
                            &outline_desc,
                        );
                    }
                    WorkspaceMode::Issues => {
                        ui.label(
                            RichText::new(if is_es {
                                "Problemas y sugerencias"
                            } else {
                                "Issues & suggestions"
                            })
                            .font(semibold(13.5))
                            .color(pal.on_surface),
                        );
                        paint_divider(ui, pal);
                        let issues_desc = if is_es {
                            format!(
                                "{} problema(s) / advertencia(s) detectado(s). El panel interactivo completo se integra en la Fase 5.",
                                self.diagnostics.len()
                            )
                        } else {
                            format!(
                                "{} issue(s) / warning(s) detected. Full interactive panel arrives in Phase 5.",
                                self.diagnostics.len()
                            )
                        };
                        self.render_placeholder_body(
                            ui,
                            pal,
                            if is_es {
                                "Diagnósticos de Typst (Fase 5)"
                            } else {
                                "Typst Diagnostics (Phase 5)"
                            },
                            &issues_desc,
                        );
                    }
                }
            });
    }

    fn render_placeholder_body(
        &self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        title: &str,
        desc: &str,
    ) {
        let avail = ui.available_size();
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(
                    (avail.x - 32.0).max(160.0),
                    (avail.y - 32.0).max(120.0),
                ));
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(title)
                                .font(semibold(13.5))
                                .color(pal.on_surface),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(desc)
                                .size(12.0)
                                .color(pal.on_surface_muted),
                        );
                    });
                });
            });
    }
}
