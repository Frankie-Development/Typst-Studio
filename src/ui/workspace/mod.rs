mod editor;
pub(crate) mod files;
pub(crate) mod issues;
mod outline;
mod preview;
mod typst_highlight;

use super::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{Align, CornerRadius, CursorIcon, Layout, Margin, RichText, Sense, Stroke, Vec2};
use studio_ui::{semibold, ThemePalette};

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
                    WorkspaceMode::Editor => self.render_editor_mode(ui, pal),
                    WorkspaceMode::Files => self.render_files_mode(ui, pal),
                    WorkspaceMode::Outline => self.render_outline_mode(ui, pal),
                    WorkspaceMode::Issues => self.render_issues_mode(ui, pal),
                }
            });
    }

    pub(super) fn render_placeholder_body(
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
