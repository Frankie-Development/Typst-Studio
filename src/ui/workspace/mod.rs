mod editor;
pub(crate) mod files;
pub(crate) mod issues;
mod outline;
mod preview;
mod typst_highlight;

use super::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{CornerRadius, Margin, RichText, Stroke, Vec2};
use studio_ui::{
    semibold,
    widgets::{SplitOrientation, SplitPaneConfig, SplitPaneLayout},
    ThemePalette,
};

impl TypstStudioApp {
    pub(crate) fn render_workspace(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let total_w = ui.available_width().max(400.0);
        let total_h = ui.available_height().max(260.0);

        let split_cfg = SplitPaneConfig {
            orientation: SplitOrientation::Horizontal,
            min_ratio: 0.28,
            max_ratio: 0.72,
            default_ratio: 0.50,
            min_first_px: 260.0,
            min_second_px: 260.0,
            splitter_size: 10.0,
            grip_length: 44.0,
        };

        let mut ratio = self.config.split_ratio;
        let split = SplitPaneLayout::allocate(
            ui,
            pal,
            "typst_workspace_main_split",
            &mut ratio,
            &split_cfg,
            Vec2::new(total_w, total_h),
        );
        split.show_first(ui, |ui, rect| {
            self.render_left_panel(ui, pal, rect.width(), rect.height());
        });
        split.show_second(ui, |ui, rect| {
            self.render_preview_panel(ui, pal, rect.width(), rect.height());
        });
        self.config.split_ratio = ratio;
        if split.response.committed {
            self.config.save();
        }
    }

    fn render_left_panel(&mut self, ui: &mut egui::Ui, pal: &ThemePalette, w: f32, h: f32) {
        egui::Frame::new()
            .fill(pal.surface_card)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                let iw = (w - 24.0).max(200.0);
                let ih = (h - 24.0).max(200.0);
                ui.set_min_size(Vec2::new(iw, ih));
                ui.set_max_size(Vec2::new(iw, ih));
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
