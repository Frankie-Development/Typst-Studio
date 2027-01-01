// SPDX-License-Identifier: GPL-3.0-only

pub(crate) mod editor;
pub(crate) mod files;
pub(crate) mod issues;
mod outline;
mod preview;
mod typst_highlight;
pub(crate) mod versions;

use super::super::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{CornerRadius, Margin, RichText, Stroke, Vec2};
use studio_ui::{
    card_frame, semibold,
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
        split.show_first(ui, |ui, _rect| {
            self.render_left_panel(ui, pal);
        });
        split.show_second(ui, |ui, _rect| {
            self.render_preview_panel(ui, pal);
        });
        self.config.split_ratio = ratio;
        if split.response.committed {
            self.config.save();
        }
    }

    fn render_left_panel(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        card_frame(pal).show(ui, |ui| {
            let inner = ui.available_size();
            let iw = inner.x.max(120.0);
            let ih = inner.y.max(120.0);
            ui.set_min_size(Vec2::new(iw, ih));
            ui.set_max_size(Vec2::new(iw, ih));
            ui.spacing_mut().item_spacing.y = 8.0;

            match self.active_mode {
                WorkspaceMode::Editor => self.render_editor_mode(ui, pal),
                WorkspaceMode::Files => self.render_files_mode(ui, pal),
                WorkspaceMode::Outline => self.render_outline_mode(ui, pal),
                WorkspaceMode::Issues => self.render_issues_mode(ui, pal),
                WorkspaceMode::Versions => self.render_versions_mode(ui, pal),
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
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(16))
            .show(ui, |ui| {
                let inner = ui.available_size();
                let sz = Vec2::new(inner.x.max(80.0), inner.y.max(80.0));
                ui.set_min_size(sz);
                ui.set_max_size(sz);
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
