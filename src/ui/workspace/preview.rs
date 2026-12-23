use crate::compiler::{DiagnosticSeverity, ExportFormat};
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::{
    Align, Color32, CornerRadius, Layout, Margin, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Vec2,
};
use studio_ui::{
    paint_icon, semibold,
    widgets::{
        icon_btn, paint_divider, paint_spinner, paint_status_badge, small_secondary_btn,
        split_accent_btn, SplitButtonAction, SplitMenuItem,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

impl TypstStudioApp {
    pub(crate) fn render_preview_panel(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        w: f32,
        h: f32,
    ) {
        let is_es = self.config.lang == StudioLang::Es;
        let has_project = self.active_project_id.is_some();

        egui::Frame::new()
            .fill(pal.surface_card)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(Margin::same(12))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new((w - 24.0).max(200.0), (h - 24.0).max(200.0)));
                ui.set_max_size(Vec2::new((w - 24.0).max(200.0), (h - 24.0).max(200.0)));
                ui.spacing_mut().item_spacing.y = 8.0;

                // Barra de herramientas de la vista previa (referencia RenderCV Studio)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    if icon_btn(
                        ui,
                        pal,
                        Icon::Minus,
                        if is_es { "Alejar" } else { "Zoom out" },
                        false,
                    )
                    .clicked()
                    {
                        self.preview_fit_width = false;
                        self.preview_zoom = (self.preview_zoom - 0.15).clamp(0.25, 4.0);
                    }

                    let zoom_lbl = if self.preview_fit_width {
                        if is_es {
                            "Ajustar".to_string()
                        } else {
                            "Fit".to_string()
                        }
                    } else {
                        format!("{}%", (self.preview_zoom * 100.0).round() as i32)
                    };
                    if small_secondary_btn(ui, pal, &zoom_lbl, 64.0, 28.0) {
                        self.preview_fit_width = !self.preview_fit_width;
                        self.preview_zoom = 1.0;
                    }

                    if icon_btn(
                        ui,
                        pal,
                        Icon::Plus,
                        if is_es { "Acercar" } else { "Zoom in" },
                        false,
                    )
                    .clicked()
                    {
                        self.preview_fit_width = false;
                        self.preview_zoom = (self.preview_zoom + 0.15).clamp(0.25, 4.0);
                    }

                    let dark_tip = if is_es {
                        "Invertir página en modo oscuro"
                    } else {
                        "Toggle dark page preview"
                    };
                    if icon_btn(
                        ui,
                        pal,
                        Icon::Moon,
                        dark_tip,
                        self.config.preview_dark_page,
                    )
                    .clicked()
                    {
                        self.config.preview_dark_page = !self.config.preview_dark_page;
                        self.config.save();
                    }

                    ui.add_space(4.0);
                    if !self.compiler_fonts_ready {
                        paint_status_badge(
                            ui,
                            if is_es {
                                "Cargando fuentes..."
                            } else {
                                "Loading fonts..."
                            },
                            true,
                            pal,
                        );
                    } else if self.preview_compiling {
                        paint_status_badge(
                            ui,
                            if is_es {
                                "Compilando..."
                            } else {
                                "Compiling..."
                            },
                            true,
                            pal,
                        );
                    } else if self.preview_has_errors {
                        let err_count = self
                            .diagnostics
                            .iter()
                            .filter(|d| d.severity == DiagnosticSeverity::Error)
                            .count();
                        let lbl = if is_es {
                            format!("{err_count} error(es)")
                        } else {
                            format!("{err_count} error(s)")
                        };
                        paint_status_badge(ui, &lbl, false, pal);
                    } else if !self.preview_textures.is_empty() {
                        let n = self.preview_textures.len();
                        let lbl = if is_es {
                            if n == 1 {
                                format!("1 pág. · {} ms", self.last_compile_ms)
                            } else {
                                format!("{n} págs. · {} ms", self.last_compile_ms)
                            }
                        } else if n == 1 {
                            format!("1 page · {} ms", self.last_compile_ms)
                        } else {
                            format!("{n} pages · {} ms", self.last_compile_ms)
                        };
                        paint_status_badge(ui, &lbl, false, pal);
                    }

                    // Botón partido Exportar (PDF por defecto + menú PDF / PNG / SVG)
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let export_items = [
                            SplitMenuItem {
                                icon: Some(Icon::FileText),
                                label: if is_es {
                                    "Exportar como PDF"
                                } else {
                                    "Export as PDF"
                                },
                            },
                            SplitMenuItem {
                                icon: Some(Icon::Image),
                                label: if is_es {
                                    "Exportar como PNG (300 DPI)"
                                } else {
                                    "Export as PNG (300 DPI)"
                                },
                            },
                            SplitMenuItem {
                                icon: Some(Icon::Code),
                                label: if is_es {
                                    "Exportar como SVG"
                                } else {
                                    "Export as SVG"
                                },
                            },
                        ];
                        match split_accent_btn(
                            ui,
                            pal,
                            "typst_preview_export_split",
                            Icon::Download,
                            if is_es { "Exportar" } else { "Export" },
                            &export_items,
                            28.0,
                            has_project && !self.exporting,
                        ) {
                            SplitButtonAction::Primary | SplitButtonAction::MenuItem(0) => {
                                self.trigger_export_dialog(ExportFormat::Pdf);
                            }
                            SplitButtonAction::MenuItem(1) => {
                                self.trigger_export_dialog(ExportFormat::Png);
                            }
                            SplitButtonAction::MenuItem(2) => {
                                self.trigger_export_dialog(ExportFormat::Svg);
                            }
                            SplitButtonAction::MenuItem(_) | SplitButtonAction::None => {}
                        }
                    });
                });

                paint_divider(ui, pal);

                // Canvas de vista previa
                let avail = ui.available_size();
                let canvas_w = avail.x.max(180.0);
                let canvas_h = avail.y.max(160.0);

                let canvas_bg = if pal.is_dark {
                    Color32::from_rgb(20, 22, 27)
                } else {
                    Color32::from_rgb(232, 235, 240)
                };

                egui::Frame::new()
                    .fill(canvas_bg)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let inner_w = (canvas_w - 20.0).max(160.0);
                        let inner_h = (canvas_h - 20.0).max(140.0);
                        ui.set_min_size(Vec2::new(inner_w, inner_h));
                        ui.set_max_size(Vec2::new(inner_w, inner_h));

                        let canvas_rect =
                            Rect::from_min_size(ui.cursor().min, Vec2::new(inner_w, inner_h));

                        // Zoom rápido con Ctrl + rueda o gesto pinch sobre el lienzo
                        if ui.rect_contains_pointer(canvas_rect) {
                            let z_delta = ui.ctx().input(|i| i.zoom_delta());
                            if (z_delta - 1.0).abs() > 0.001 {
                                self.preview_fit_width = false;
                                self.preview_zoom = (self.preview_zoom * z_delta).clamp(0.25, 4.0);
                            }
                        }

                        if !has_project {
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(if is_es {
                                            "Ningún proyecto abierto"
                                        } else {
                                            "No project open"
                                        })
                                        .font(semibold(13.5))
                                        .color(pal.on_surface),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(if is_es {
                                            "Abre o crea un proyecto desde el gestor en la barra superior."
                                        } else {
                                            "Open or create a project from the manager in the titlebar."
                                        })
                                        .size(12.0)
                                        .color(pal.on_surface_muted),
                                    );
                                });
                            });
                            return;
                        }

                        if self.preview_textures.is_empty() {
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    if !self.compiler_fonts_ready || self.preview_compiling {
                                        let (sr, _) = ui
                                            .allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                        paint_spinner(ui, sr.center(), 11.0, 2.2, pal.accent);
                                        ui.ctx().request_repaint();
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(if !self.compiler_fonts_ready {
                                                if is_es {
                                                    "Indexando fuentes del sistema..."
                                                } else {
                                                    "Indexing system fonts..."
                                                }
                                            } else if is_es {
                                                "Compilando documento..."
                                            } else {
                                                "Compiling document..."
                                            })
                                            .size(12.0)
                                            .color(pal.on_surface_muted),
                                        );
                                    } else if let Some(first_err) = self
                                        .diagnostics
                                        .iter()
                                        .find(|d| d.severity == DiagnosticSeverity::Error)
                                    {
                                        let (ir, _) = ui
                                            .allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                        paint_icon(
                                            ui.painter(),
                                            ir.center(),
                                            Icon::CircleAlert,
                                            22.0,
                                            pal.red_disconnect,
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Error de compilación"
                                            } else {
                                                "Compilation error"
                                            })
                                            .font(semibold(13.5))
                                            .color(pal.red_disconnect),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(&first_err.message)
                                                .size(12.0)
                                                .color(pal.on_surface_muted),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Documento vacío"
                                            } else {
                                                "Empty document"
                                            })
                                            .size(12.5)
                                            .color(pal.on_surface_muted),
                                        );
                                    }
                                });
                            });
                            return;
                        }

                        // Renderizado multipágina con scroll vertical y horizontal
                        let textures_ref = if self.config.preview_dark_page
                            && self.preview_dark_textures.len() == self.preview_textures.len()
                        {
                            &self.preview_dark_textures
                        } else {
                            &self.preview_textures
                        };

                        ScrollArea::both()
                            .id_salt("typst_preview_pages_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let viewport_w = (inner_w - 16.0).max(160.0);
                                ui.spacing_mut().item_spacing.y = 14.0;

                                for (idx, tex) in textures_ref.iter().enumerate() {
                                    let raw_sz = tex.resolution_vec2();
                                    let aspect = if raw_sz.x > 0.0 {
                                        raw_sz.y / raw_sz.x
                                    } else {
                                        1.414
                                    };
                                    // A 2.0 px/pt, 100% equivale a 1 pt ~ 1.333 px CSS (aprox. raw / 1.5)
                                    let base_w = (raw_sz.x / 1.5).max(200.0);
                                    let target_w = if self.preview_fit_width {
                                        (viewport_w - 16.0).max(180.0)
                                    } else {
                                        (base_w * self.preview_zoom).clamp(160.0, 2800.0)
                                    };
                                    let target_h = (target_w * aspect).round();

                                    ui.horizontal(|ui| {
                                        let pad_left =
                                            ((viewport_w - target_w) * 0.5).max(0.0).floor();
                                        if pad_left > 0.0 {
                                            ui.add_space(pad_left);
                                        }

                                        let (page_r, _) = ui.allocate_exact_size(
                                            Vec2::new(target_w, target_h),
                                            Sense::hover(),
                                        );

                                        // Sombra sutil de hoja
                                        let shadow_r = page_r.translate(Vec2::new(0.0, 3.0));
                                        ui.painter().rect_filled(
                                            shadow_r,
                                            CornerRadius::same(4),
                                            Color32::from_black_alpha(if pal.is_dark {
                                                90
                                            } else {
                                                28
                                            }),
                                        );

                                        ui.painter().image(
                                            tex.id(),
                                            page_r,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                        ui.painter().rect_stroke(
                                            page_r,
                                            CornerRadius::same(2),
                                            Stroke::new(1.0, pal.outline),
                                            StrokeKind::Inside,
                                        );

                                        // Etiqueta discreta del número de página si hay >1
                                        if textures_ref.len() > 1 {
                                            let badge = format!("{}", idx + 1);
                                            let bg = Color32::from_black_alpha(125);
                                            let b_rect = Rect::from_min_size(
                                                Pos2::new(
                                                    page_r.right() - 28.0,
                                                    page_r.bottom() - 22.0,
                                                ),
                                                Vec2::new(22.0, 16.0),
                                            );
                                            ui.painter().rect_filled(
                                                b_rect,
                                                CornerRadius::same(4),
                                                bg,
                                            );
                                            let gal = ui.painter().layout_no_wrap(
                                                badge,
                                                egui::FontId::proportional(10.0),
                                                Color32::WHITE,
                                            );
                                            ui.painter().galley(
                                                Pos2::new(
                                                    (b_rect.center().x - gal.size().x * 0.5)
                                                        .round(),
                                                    (b_rect.center().y - gal.size().y * 0.5)
                                                        .round(),
                                                ),
                                                gal,
                                                Color32::WHITE,
                                            );
                                        }
                                    });
                                }
                            });
                    });
            });
    }

    pub(crate) fn trigger_export_dialog(&mut self, format: ExportFormat) {
        let Some(proj_id) = self.active_project_id.clone() else {
            return;
        };
        let is_es = self.config.lang == StudioLang::Es;
        let (ext, filter_name) = match format {
            ExportFormat::Pdf => ("pdf", "PDF"),
            ExportFormat::Png => ("png", "PNG"),
            ExportFormat::Svg => ("svg", "SVG"),
        };

        let safe_stem = sanitize_filename(&self.active_project_name);
        let default_name = format!("{safe_stem}.{ext}");

        let dialog = rfd::FileDialog::new()
            .set_title(if is_es {
                format!("Exportar documento como {filter_name}")
            } else {
                format!("Export document as {filter_name}")
            })
            .set_file_name(&default_name)
            .add_filter(filter_name, &[ext]);

        if let Some(path) = dialog.save_file() {
            let root_dir = self
                .store
                .project_files_dir(&self.active_account_id, &proj_id);
            let main_file = self.current_project_main_file();
            let overrides = self.current_compiler_overrides();
            self.exporting = true;
            let _ = self.compiler_worker.tx.send(
                crate::compiler::WorkerRequest::Export {
                    root_dir,
                    main_file,
                    overrides,
                    format,
                    output_path: path,
                    png_dpi: 300.0,
                },
            );
            self.toast.show(
                if is_es {
                    format!("Exportando {filter_name}...")
                } else {
                    format!("Exporting {filter_name}...")
                },
                ToastKind::Info,
            );
        }
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "documento".to_string()
    } else {
        trimmed.to_string()
    }
}
