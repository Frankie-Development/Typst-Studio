use crate::ui::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Vec2,
};
use studio_ui::{
    paint_icon, semibold,
    widgets::{paint_divider, truncate_text_to_width},
    Icon, StudioLang, ThemePalette,
};

impl TypstStudioApp {
    pub(crate) fn render_outline_mode(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if is_es {
                    "Esquema del documento"
                } else {
                    "Document outline"
                })
                .font(semibold(13.5))
                .color(pal.on_surface),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}", self.outline_items.len()))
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
                    "Ningún proyecto abierto"
                } else {
                    "No project open"
                },
                if is_es {
                    "Abre un documento Typst para ver su tabla de encabezados."
                } else {
                    "Open a Typst document to inspect its headings."
                },
            );
            return;
        }

        if self.outline_items.is_empty() {
            self.render_placeholder_body(
                ui,
                pal,
                if is_es {
                    "Sin encabezados detectados"
                } else {
                    "No headings detected"
                },
                if is_es {
                    "Usa `= Título`, `== Subtítulo` o `=== Sección` en tu archivo Typst para construir el esquema."
                } else {
                    "Use `= Heading`, `== Subheading` or `=== Section` in your Typst file to populate the outline."
                },
            );
            return;
        }

        let items = self.outline_items.clone();
        let mut jump_target: Option<(String, usize)> = None;

        let avail = ui.available_size();
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(
                    (avail.x - 16.0).max(160.0),
                    (avail.y - 16.0).max(120.0),
                ));
                ui.set_max_size(Vec2::new(
                    (avail.x - 16.0).max(160.0),
                    (avail.y - 16.0).max(120.0),
                ));

                ScrollArea::vertical()
                    .id_salt("typst_outline_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let w = ui.available_width();

                        for item in &items {
                            let indent = ((item.level.saturating_sub(1)) as f32 * 14.0).min(56.0);
                            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 30.0), Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                ui.painter().rect(
                                    r,
                                    CornerRadius::same(6),
                                    pal.surface_elevated,
                                    Stroke::new(1.0, pal.outline),
                                    StrokeKind::Inside,
                                );
                            }

                            let x0 = r.left() + 8.0 + indent;
                            paint_icon(
                                ui.painter(),
                                Pos2::new(x0 + 6.0, r.center().y),
                                if item.level == 1 {
                                    Icon::Hash
                                } else {
                                    Icon::ChevronRight
                                },
                                12.5,
                                if item.level == 1 {
                                    pal.accent
                                } else {
                                    pal.on_surface_muted
                                },
                            );

                            let line_str = format!("L{}", item.line);
                            let line_gal = ui.painter().layout_no_wrap(
                                line_str,
                                FontId::monospace(10.5),
                                pal.on_surface_muted,
                            );
                            let line_x = r.right() - line_gal.size().x - 8.0;

                            let font = if item.level == 1 {
                                semibold(12.5)
                            } else {
                                FontId::proportional(12.0)
                            };
                            let max_title_w = (line_x - (x0 + 20.0) - 8.0).max(40.0);
                            let shown =
                                truncate_text_to_width(ui.painter(), &item.title, font.clone(), max_title_w);
                            let fg = if item.level == 1 {
                                pal.on_surface
                            } else {
                                pal.on_surface_elevated
                            };
                            let gal = ui.painter().layout_no_wrap(shown, font, fg);
                            ui.painter().galley(
                                Pos2::new(x0 + 18.0, (r.center().y - gal.size().y * 0.5).round()),
                                gal,
                                fg,
                            );
                            ui.painter().galley(
                                Pos2::new(line_x, (r.center().y - line_gal.size().y * 0.5).round()),
                                line_gal,
                                Color32::TRANSPARENT,
                            );

                            if resp.clicked() {
                                jump_target = Some((item.file.clone(), item.line));
                            }
                        }
                    });
            });

        if let Some((file, line)) = jump_target {
            if self.active_file_name != file {
                self.open_project_file(&file);
            }
            self.pending_jump_line = Some((line, 1));
            self.active_mode = WorkspaceMode::Editor;
        }
    }
}
