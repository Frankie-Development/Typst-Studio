use crate::compiler::{DiagnosticSeverity, TypstDiagnostic};
use crate::ui::{TypstStudioApp, WorkspaceMode};
use eframe::egui;
use egui::{
    Align, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Vec2,
};
use studio_ui::{
    paint_icon, semibold,
    widgets::{paint_badge, paint_divider, segmented_control},
    Icon, StudioLang, ThemePalette,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum IssuesFilter {
    #[default]
    All,
    Errors,
    Warnings,
}

impl TypstStudioApp {
    pub(crate) fn render_issues_mode(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;

        let err_count = self
            .diagnostics
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error)
            .count();
        let warn_count = self
            .diagnostics
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Warning)
            .count();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if is_es {
                    "Problemas y sugerencias"
                } else {
                    "Issues & suggestions"
                })
                .font(semibold(13.5))
                .color(pal.on_surface),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if warn_count > 0 {
                    paint_badge(
                        ui,
                        &format!("{warn_count} warn"),
                        pal.amber_pause,
                        pal.surface_elevated,
                        pal.outline,
                    );
                }
                if err_count > 0 {
                    paint_badge(
                        ui,
                        &format!("{err_count} err"),
                        pal.red_disconnect,
                        pal.red_soft,
                        pal.red_border,
                    );
                }
            });
        });

        let filter_w = ui.available_width();
        let opts = if is_es {
            [
                (IssuesFilter::All, None, "Todos"),
                (IssuesFilter::Errors, Some(Icon::CircleAlert), "Errores"),
                (
                    IssuesFilter::Warnings,
                    Some(Icon::TriangleAlert),
                    "Advertencias",
                ),
            ]
        } else {
            [
                (IssuesFilter::All, None, "All"),
                (IssuesFilter::Errors, Some(Icon::CircleAlert), "Errors"),
                (
                    IssuesFilter::Warnings,
                    Some(Icon::TriangleAlert),
                    "Warnings",
                ),
            ]
        };
        let _ = segmented_control(ui, pal, &opts, &mut self.issues_filter, filter_w, 28.0);

        paint_divider(ui, pal);

        let filtered: Vec<TypstDiagnostic> = self
            .diagnostics
            .iter()
            .filter(|d| match self.issues_filter {
                IssuesFilter::All => true,
                IssuesFilter::Errors => d.severity == DiagnosticSeverity::Error,
                IssuesFilter::Warnings => d.severity == DiagnosticSeverity::Warning,
            })
            .cloned()
            .collect();

        if filtered.is_empty() {
            self.render_placeholder_body(
                ui,
                pal,
                if is_es {
                    "Todo en orden"
                } else {
                    "No issues found"
                },
                if is_es {
                    "No se detectaron errores ni sugerencias para el filtro seleccionado."
                } else {
                    "No errors or suggestions detected for the selected filter."
                },
            );
            return;
        }

        let mut jump_target: Option<(Option<String>, usize, usize)> = None;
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
                    .id_salt("typst_issues_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let card_w = ui.available_width();

                        for diag in &filtered {
                            if render_diagnostic_card(ui, pal, diag, card_w, is_es) {
                                let line = diag.line.unwrap_or(1);
                                let col = diag.column.unwrap_or(1);
                                jump_target = Some((diag.file.clone(), line, col));
                            }
                        }
                    });
            });

        if let Some((file_opt, line, col)) = jump_target {
            if let Some(file) = file_opt {
                if self.active_file_name != file {
                    self.open_project_file(&file);
                }
            }
            self.pending_jump_line = Some((line, col));
            self.active_mode = WorkspaceMode::Editor;
        }
    }
}

fn render_diagnostic_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    diag: &TypstDiagnostic,
    w: f32,
    is_es: bool,
) -> bool {
    let (accent, bg, border, icon, sev_label) = match diag.severity {
        DiagnosticSeverity::Error => (
            pal.red_disconnect,
            pal.red_soft,
            pal.red_border,
            Icon::CircleAlert,
            "Error",
        ),
        DiagnosticSeverity::Warning => (
            pal.amber_pause,
            pal.surface_card,
            pal.outline_variant,
            Icon::TriangleAlert,
            if is_es { "Advertencia" } else { "Warning" },
        ),
    };

    let loc = match (&diag.file, diag.line, diag.column) {
        (Some(f), Some(l), Some(c)) => format!("{f}:{l}:{c}"),
        (Some(f), Some(l), None) => format!("{f}:{l}"),
        (Some(f), None, _) => f.clone(),
        (None, Some(l), _) => format!("L{l}"),
        (None, None, _) => String::new(),
    };

    let resp = egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width((w - 20.0).max(120.0));
            ui.spacing_mut().item_spacing.y = 4.0;

            ui.horizontal(|ui| {
                let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                paint_icon(ui.painter(), ic_r.center(), icon, 14.0, accent);
                ui.label(RichText::new(sev_label).font(semibold(12.0)).color(accent));

                if !loc.is_empty() {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(&loc)
                                .font(FontId::monospace(11.0))
                                .color(pal.on_surface_muted),
                        );
                    });
                }
            });

            ui.label(
                RichText::new(&diag.message)
                    .size(12.0)
                    .color(pal.on_surface),
            );

            for hint in &diag.hints {
                ui.horizontal(|ui| {
                    let (hr, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                    paint_icon(
                        ui.painter(),
                        Pos2::new(hr.center().x, hr.center().y),
                        Icon::Lightbulb,
                        12.0,
                        pal.accent,
                    );
                    ui.label(
                        RichText::new(hint)
                            .size(11.5)
                            .color(pal.on_surface_muted),
                    );
                });
            }
        })
        .response
        .interact(Sense::click());

    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter().rect_stroke(
            resp.rect,
            CornerRadius::same(8),
            Stroke::new(1.2, pal.accent_border),
            StrokeKind::Inside,
        );
    }

    resp.clicked()
}
