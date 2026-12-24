use crate::compiler::{DiagnosticSeverity, ExportFormat};
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Pos2, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Vec2,
};
use studio_ui::{
    cap_center_offset_y, card_frame, paint_icon, paint_two_line_centered, semibold,
    widgets::{
        icon_accent_btn, icon_btn, paint_divider, paint_spinner, paint_status_badge,
        zoom_button_group, ZoomButtonAction, ZoomFitMode,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

const PREVIEW_EXPORT_FORMATS: [ExportFormat; 3] =
    [ExportFormat::Pdf, ExportFormat::Png, ExportFormat::Svg];

fn export_format_icon(fmt: ExportFormat) -> Icon {
    match fmt {
        ExportFormat::Pdf => Icon::FileText,
        ExportFormat::Png => Icon::Image,
        ExportFormat::Svg => Icon::Code,
    }
}

fn export_format_label(fmt: ExportFormat, is_es: bool) -> &'static str {
    match (fmt, is_es) {
        (ExportFormat::Pdf, true) => "Exportar PDF",
        (ExportFormat::Pdf, false) => "Export PDF",
        (ExportFormat::Png, true) => "Exportar PNG (300 DPI)",
        (ExportFormat::Png, false) => "Export PNG (300 DPI)",
        (ExportFormat::Svg, true) => "Exportar SVG",
        (ExportFormat::Svg, false) => "Export SVG",
    }
}

fn export_format_desc(fmt: ExportFormat, is_es: bool) -> &'static str {
    match (fmt, is_es) {
        (ExportFormat::Pdf, true) => "Documento vectorial listo para imprimir o compartir",
        (ExportFormat::Pdf, false) => "Vector document ready for print or sharing",
        (ExportFormat::Png, true) => "Imágenes rasterizadas en alta resolución (300 DPI)",
        (ExportFormat::Png, false) => "High-resolution rasterized page images (300 DPI)",
        (ExportFormat::Svg, true) => "Gráficos vectoriales escalables por página",
        (ExportFormat::Svg, false) => "Scalable vector graphics per page",
    }
}

impl TypstStudioApp {
    pub(crate) fn render_preview_panel(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;
        let has_project = self.active_project_id.is_some();

        card_frame(pal).show(ui, |ui| {
            let card_inner = ui.available_size();
            let cw = card_inner.x.max(120.0);
            let ch = card_inner.y.max(120.0);
            ui.set_min_size(Vec2::new(cw, ch));
            ui.set_max_size(Vec2::new(cw, ch));
            ui.spacing_mut().item_spacing.y = 8.0;

                // Barra de herramientas de la vista previa (paridad exacta con RenderCV Studio)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    let zoom_pct = (self.preview_zoom * 100.0).round().clamp(25.0, 400.0) as u32;
                    match zoom_button_group(
                        ui,
                        pal,
                        "ts_preview_zoom_grp",
                        zoom_pct,
                        self.preview_fit_mode,
                        28.0,
                        self.config.lang,
                    ) {
                        ZoomButtonAction::ZoomOut => {
                            self.preview_fit_mode = ZoomFitMode::Custom;
                            self.preview_zoom = (self.preview_zoom - 0.15).clamp(0.25, 4.0);
                        }
                        ZoomButtonAction::ZoomIn => {
                            self.preview_fit_mode = ZoomFitMode::Custom;
                            self.preview_zoom = (self.preview_zoom + 0.15).clamp(0.25, 4.0);
                        }
                        ZoomButtonAction::FitWidth => {
                            self.preview_fit_mode = ZoomFitMode::FitWidth;
                            self.preview_zoom = 1.0;
                            self.preview_scroll = Vec2::ZERO;
                        }
                        ZoomButtonAction::FitHeight => {
                            self.preview_fit_mode = ZoomFitMode::FitHeight;
                            self.preview_scroll.x = 0.0;
                        }
                        ZoomButtonAction::SetPercent(pct) => {
                            self.preview_fit_mode = ZoomFitMode::Custom;
                            self.preview_zoom = (pct as f32 / 100.0).clamp(0.25, 4.0);
                        }
                        ZoomButtonAction::None => {}
                    }

                    let dark_tip = if is_es {
                        "Modo oscuro de página (conserva imágenes)"
                    } else {
                        "Dark page mode (preserves images)"
                    };
                    let dark_active = self.config.preview_page_mode
                        == studio_ui::widgets::DocumentPreviewMode::Dark;
                    let dark_clicked = if dark_active {
                        icon_accent_btn(ui, pal, Icon::Moon, dark_tip).clicked()
                    } else {
                        icon_btn(ui, pal, Icon::Moon, dark_tip, false).clicked()
                    };
                    if dark_clicked {
                        self.config.preview_page_mode = if dark_active {
                            studio_ui::widgets::DocumentPreviewMode::Light
                        } else {
                            studio_ui::widgets::DocumentPreviewMode::Dark
                        };
                        self.config.save();
                    }

                    let invert_tip = if is_es {
                        "Invertir página e imágenes (fondo blanco a oscuro)"
                    } else {
                        "Invert page and images (white background to dark)"
                    };
                    let invert_active = self.config.preview_page_mode
                        == studio_ui::widgets::DocumentPreviewMode::Invert;
                    let invert_clicked = if invert_active {
                        icon_accent_btn(ui, pal, Icon::Contrast, invert_tip).clicked()
                    } else {
                        icon_btn(ui, pal, Icon::Contrast, invert_tip, false).clicked()
                    };
                    if invert_clicked {
                        self.config.preview_page_mode = if invert_active {
                            studio_ui::widgets::DocumentPreviewMode::Light
                        } else {
                            studio_ui::widgets::DocumentPreviewMode::Invert
                        };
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
                                "Actualizando..."
                            } else {
                                "Updating..."
                            },
                            true,
                            pal,
                        );
                    } else if self.webview_available && !self.preview_svgs.is_empty() {
                        let n = self.preview_svgs.len();
                        let lbl = if is_es {
                            if n == 1 {
                                format!("1 pág. · vectorial · {} ms", self.last_compile_ms)
                            } else {
                                format!("{n} págs. · vectorial · {} ms", self.last_compile_ms)
                            }
                        } else if n == 1 {
                            format!("1 page · vector · {} ms", self.last_compile_ms)
                        } else {
                            format!("{n} pages · vector · {} ms", self.last_compile_ms)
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
                    }

                    // Botón partido Exportar (menú flotante en viewport aparte por encima de WebView2)
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        self.render_preview_export_split_btn(ui, pal, has_project);
                    });
                });

                paint_divider(ui, pal);

                // Contenedor de vista previa (ocupa todo el espacio restante sin desbordar el borde)
                egui::Frame::new()
                    .fill(pal.surface)
                    .stroke(Stroke::new(1.0, pal.outline))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        let inner = ui.available_size();
                        let inner_w = inner.x.max(80.0);
                        let inner_h = inner.y.max(80.0);
                        ui.set_min_size(Vec2::new(inner_w, inner_h));
                        ui.set_max_size(Vec2::new(inner_w, inner_h));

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

                        let has_preview = (self.webview_available && !self.preview_svgs.is_empty())
                            || !self.preview_textures.is_empty();

                        let first_err = self
                            .diagnostics
                            .iter()
                            .find(|d| d.severity == DiagnosticSeverity::Error)
                            .cloned();

                        let mut avail_h = inner_h;
                        let mut showed_full_error = false;

                        if let Some(err) = first_err {
                            if has_preview {
                                // Banner compacto superior manteniendo la última vista previa vectorial intacta
                                let loc = match (&err.file, err.line) {
                                    (Some(f), Some(l)) => format!("{f}:{l} · "),
                                    (Some(f), None) => format!("{f} · "),
                                    _ => String::new(),
                                };
                                let banner_resp = egui::Frame::new()
                                    .fill(pal.red_soft)
                                    .stroke(Stroke::new(1.0, pal.red_border))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width().max(80.0));
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.label(
                                                RichText::new(if is_es {
                                                    "Error de compilación:"
                                                } else {
                                                    "Compilation error:"
                                                })
                                                .font(semibold(11.5))
                                                .color(pal.red_disconnect),
                                            );
                                            ui.label(
                                                RichText::new(format!("{loc}{}", err.message))
                                                    .size(11.5)
                                                    .color(pal.on_surface),
                                            );
                                        });
                                    })
                                    .response;
                                ui.add_space(6.0);
                                avail_h = (inner_h - banner_resp.rect.height() - 6.0).max(100.0);
                            } else {
                                showed_full_error = true;
                                ScrollArea::vertical()
                                    .id_salt("typst_preview_err_scroll")
                                    .max_height(inner_h)
                                    .show(ui, |ui| {
                                        ui.set_min_width(inner_w);
                                        egui::Frame::new()
                                            .fill(pal.red_soft)
                                            .stroke(Stroke::new(1.0, pal.red_border))
                                            .corner_radius(CornerRadius::same(8))
                                            .inner_margin(Margin::same(12))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.label(
                                                    RichText::new(if is_es {
                                                        "Error de compilación"
                                                    } else {
                                                        "Compilation error"
                                                    })
                                                    .font(semibold(13.0))
                                                    .color(pal.red_disconnect),
                                                );
                                                ui.add_space(6.0);
                                                ui.label(
                                                    RichText::new(&err.message)
                                                        .size(12.0)
                                                        .color(pal.on_surface),
                                                );
                                                for h in &err.hints {
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new(format!("Sugerencia: {h}"))
                                                            .size(11.5)
                                                            .color(pal.on_surface_muted),
                                                    );
                                                }
                                            });
                                    });
                            }
                        }

                        if showed_full_error {
                            // Pantalla completa de error cuando aún no hay vista previa previa
                        } else if self.webview_available && !self.preview_svgs.is_empty() {
                            // Reservar rectángulo exacto para el WebView2 vectorial
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(inner_w, avail_h),
                                Sense::hover(),
                            );
                            self.preview_viewport_rect = Some(rect);
                        } else if !self.preview_textures.is_empty() {
                            // Fallback rasterizado con controles idénticos a RenderCV Studio
                            self.render_preview_fallback_canvas(ui, pal, inner_w, avail_h);
                        } else {
                            // Estado de carga inicial o documento vacío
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
                                    } else {
                                        ui.label(
                                            RichText::new(if is_es {
                                                "Vista previa en tiempo real"
                                            } else {
                                                "Real-time preview"
                                            })
                                            .size(12.5)
                                            .color(pal.on_surface_muted),
                                        );
                                    }
                                });
                            });
                        }
                    });
            });
    }

    /// Lienzo fallback (non-Windows o sin WebView2) con los mismos controles que RenderCV Studio:
    /// - `Ctrl + Scroll`: zoom alrededor del cursor (25% – 400%)
    /// - `Shift + Scroll`: desplazamiento horizontal
    /// - `Espacio + arrastrar` (o botón central): paneo libre
    /// - Barras de desplazamiento arrastrables y recorte estricto.
    fn render_preview_fallback_canvas(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        inner_w: f32,
        inner_h: f32,
    ) {
        let (viewport_rect, canvas_resp) =
            ui.allocate_exact_size(Vec2::new(inner_w, inner_h), Sense::click_and_drag());

        let textures = match self.config.preview_page_mode {
            studio_ui::widgets::DocumentPreviewMode::Dark
                if self.preview_dark_textures.len() == self.preview_textures.len() =>
            {
                &self.preview_dark_textures
            }
            studio_ui::widgets::DocumentPreviewMode::Invert
                if self.preview_invert_textures.len() == self.preview_textures.len() =>
            {
                &self.preview_invert_textures
            }
            _ => &self.preview_textures,
        };

        let pad = 14.0_f32;
        let page_gap = 16.0_f32;
        let base_w = (inner_w - pad * 2.0).max(180.0);

        let calc_layout = |zoom: f32, texs: &[egui::TextureHandle]| -> (Vec<Vec2>, f32, f32) {
            let mut sizes = Vec::with_capacity(texs.len());
            let mut max_w = 0.0_f32;
            let mut total_h = pad * 2.0;
            for (idx, tex) in texs.iter().enumerate() {
                let ts = tex.resolution_vec2();
                let aspect = if ts.x > 0.0 { ts.y / ts.x } else { 1.414 };
                let pw = base_w * zoom;
                let ph = pw * aspect;
                max_w = max_w.max(pw);
                total_h += ph;
                if idx + 1 < texs.len() {
                    total_h += page_gap;
                }
                sizes.push(Vec2::new(pw, ph));
            }
            (sizes, max_w + pad * 2.0, total_h)
        };

        let wants_kb = ui.ctx().egui_wants_keyboard_input();
        let (
            hover_pos,
            ctrl_down,
            shift_down,
            space_down,
            primary_pressed,
            primary_down,
            middle_down,
            pointer_delta,
            wheel_raw,
            wheel_px,
        ) = ui.ctx().input(|i| {
            let hpos = i.pointer.hover_pos();
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let space = !wants_kb && i.key_down(egui::Key::Space);

            let mut raw = Vec2::ZERO;
            let mut px = Vec2::ZERO;
            for ev in &i.events {
                if let egui::Event::MouseWheel { unit, delta, .. } = ev {
                    raw += *delta;
                    let scale = match unit {
                        egui::MouseWheelUnit::Point => 1.0,
                        egui::MouseWheelUnit::Line => 48.0,
                        egui::MouseWheelUnit::Page => inner_h * 0.8,
                    };
                    px += *delta * scale;
                }
            }
            (
                hpos,
                ctrl,
                shift,
                space,
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.pointer.middle_down(),
                i.pointer.delta(),
                raw,
                px,
            )
        });

        let pointer_in_canvas = canvas_resp.hovered();
        let first_aspect = textures
            .first()
            .map(|tex| {
                let ts = tex.resolution_vec2();
                if ts.x > 0.0 { ts.y / ts.x } else { 1.414 }
            })
            .unwrap_or(1.414);
        let fit_height_zoom =
            (((inner_h - pad * 2.0).max(80.0)) / (base_w * first_aspect).max(1.0)).clamp(0.25, 4.0);
        let resolve_zoom = |fit_mode: ZoomFitMode, z: f32| -> f32 {
            match fit_mode {
                ZoomFitMode::FitWidth => 1.0,
                ZoomFitMode::FitHeight => fit_height_zoom,
                ZoomFitMode::Custom => z,
            }
        };

        let cur_zoom = resolve_zoom(self.preview_fit_mode, self.preview_zoom);
        let (_, old_content_w, old_content_h) = calc_layout(cur_zoom, textures);

        if pointer_in_canvas && ctrl_down {
            let z_delta = if wheel_raw.y.abs() > 0.001 {
                wheel_raw.y
            } else {
                wheel_raw.x
            };
            if z_delta.abs() > 0.001 {
                let old_zoom = cur_zoom;
                let factor = if z_delta > 0.0 { 1.12 } else { 1.0 / 1.12 };
                let new_zoom = (old_zoom * factor).clamp(0.25, 4.0);
                self.preview_fit_mode = ZoomFitMode::Custom;
                self.preview_zoom = new_zoom;

                if let Some(mpos) = hover_pos {
                    let rel = mpos - viewport_rect.min;
                    let old_center_x = ((inner_w - old_content_w) * 0.5).max(0.0);
                    let old_center_y = ((inner_h - old_content_h) * 0.5).max(0.0);
                    let doc_pt = Vec2::new(
                        (self.preview_scroll.x + rel.x - old_center_x) / old_zoom,
                        (self.preview_scroll.y + rel.y - old_center_y) / old_zoom,
                    );
                    let (_, new_cw, new_ch) = calc_layout(new_zoom, textures);
                    let new_center_x = ((inner_w - new_cw) * 0.5).max(0.0);
                    let new_center_y = ((inner_h - new_ch) * 0.5).max(0.0);
                    self.preview_scroll.x = doc_pt.x * new_zoom - rel.x + new_center_x;
                    self.preview_scroll.y = doc_pt.y * new_zoom - rel.y + new_center_y;
                }
            }
        } else if pointer_in_canvas && shift_down {
            let h_px = if wheel_px.x.abs() > 0.01 {
                wheel_px.x
            } else {
                wheel_px.y
            };
            if h_px.abs() > 0.01 {
                self.preview_scroll.x -= h_px;
            }
        } else if pointer_in_canvas && (wheel_px.x.abs() > 0.01 || wheel_px.y.abs() > 0.01) {
            self.preview_scroll.x -= wheel_px.x;
            self.preview_scroll.y -= wheel_px.y;
        }

        // Navegación con cursor de manito por defecto (arrastrar con botón izquierdo o central)
        let _ = (space_down, primary_pressed, primary_down, middle_down);
        let dragging_pan = canvas_resp.dragged_by(egui::PointerButton::Primary)
            || canvas_resp.dragged_by(egui::PointerButton::Middle);
        self.preview_panning = dragging_pan;
        if dragging_pan {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if pointer_delta != Vec2::ZERO {
                self.preview_scroll -= pointer_delta;
            }
        } else if pointer_in_canvas {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }

        let eff_zoom = resolve_zoom(self.preview_fit_mode, self.preview_zoom);
        if self.preview_fit_mode == ZoomFitMode::FitHeight {
            self.preview_zoom = eff_zoom;
        }
        let (page_sizes, content_w, content_h) = calc_layout(eff_zoom, textures);
        let max_scroll_x = (content_w - inner_w).max(0.0);
        let max_scroll_y = (content_h - inner_h).max(0.0);
        self.preview_scroll.x = self.preview_scroll.x.clamp(0.0, max_scroll_x);
        self.preview_scroll.y = self.preview_scroll.y.clamp(0.0, max_scroll_y);

        let painter = ui.painter_at(viewport_rect);
        let start_y = if content_h <= inner_h {
            viewport_rect.top() + (inner_h - content_h) * 0.5 + pad
        } else {
            viewport_rect.top() + pad - self.preview_scroll.y
        };

        let mut cur_y = start_y;
        for (tex, size) in textures.iter().zip(page_sizes.iter()) {
            let page_x = if content_w <= inner_w {
                viewport_rect.left() + (inner_w - size.x) * 0.5
            } else {
                viewport_rect.left() + pad - self.preview_scroll.x
            };
            let page_rect = Rect::from_min_size(Pos2::new(page_x, cur_y), *size);
            if page_rect.intersects(viewport_rect) {
                painter.rect_filled(page_rect, CornerRadius::same(4), Color32::WHITE);
                painter.image(
                    tex.id(),
                    page_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                painter.rect_stroke(
                    page_rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0, pal.outline_variant),
                    StrokeKind::Outside,
                );
            }
            cur_y += size.y + page_gap;
        }

        let bar_thickness = 6.0_f32;
        let bar_margin = 3.0_f32;
        let corner_gap = if max_scroll_x > 0.5 && max_scroll_y > 0.5 {
            bar_thickness + bar_margin * 2.0
        } else {
            bar_margin
        };

        if max_scroll_y > 0.5 {
            let track_h = (inner_h - bar_margin - corner_gap).max(24.0);
            let track_rect = Rect::from_min_size(
                Pos2::new(
                    viewport_rect.right() - bar_thickness - bar_margin,
                    viewport_rect.top() + bar_margin,
                ),
                Vec2::new(bar_thickness, track_h),
            );
            let thumb_h = ((inner_h / content_h) * track_h).clamp(28.0, track_h);
            let travel = (track_h - thumb_h).max(1.0);
            let frac = (self.preview_scroll.y / max_scroll_y).clamp(0.0, 1.0);
            let thumb_rect = Rect::from_min_size(
                Pos2::new(track_rect.left(), track_rect.top() + travel * frac),
                Vec2::new(bar_thickness, thumb_h),
            );
            let sb_resp = ui.interact(
                track_rect.expand(3.0),
                Id::unique("typst_preview_vscroll_bar"),
                Sense::drag(),
            );
            if sb_resp.dragged() {
                self.preview_scroll.y =
                    (self.preview_scroll.y + sb_resp.drag_delta().y * (max_scroll_y / travel))
                        .clamp(0.0, max_scroll_y);
            }
            let col = if sb_resp.hovered() || sb_resp.dragged() {
                pal.on_surface_muted
            } else {
                pal.outline_variant
            };
            painter.rect_filled(thumb_rect, CornerRadius::same(3), col);
        }

        if max_scroll_x > 0.5 {
            let track_w = (inner_w - bar_margin - corner_gap).max(24.0);
            let track_rect = Rect::from_min_size(
                Pos2::new(
                    viewport_rect.left() + bar_margin,
                    viewport_rect.bottom() - bar_thickness - bar_margin,
                ),
                Vec2::new(track_w, bar_thickness),
            );
            let thumb_w = ((inner_w / content_w) * track_w).clamp(28.0, track_w);
            let travel = (track_w - thumb_w).max(1.0);
            let frac = (self.preview_scroll.x / max_scroll_x).clamp(0.0, 1.0);
            let thumb_rect = Rect::from_min_size(
                Pos2::new(track_rect.left() + travel * frac, track_rect.top()),
                Vec2::new(thumb_w, bar_thickness),
            );
            let sb_resp = ui.interact(
                track_rect.expand(3.0),
                Id::unique("typst_preview_hscroll_bar"),
                Sense::drag(),
            );
            if sb_resp.dragged() {
                self.preview_scroll.x =
                    (self.preview_scroll.x + sb_resp.drag_delta().x * (max_scroll_x / travel))
                        .clamp(0.0, max_scroll_x);
            }
            let col = if sb_resp.hovered() || sb_resp.dragged() {
                pal.on_surface_muted
            } else {
                pal.outline_variant
            };
            painter.rect_filled(thumb_rect, CornerRadius::same(3), col);
        }
    }

    fn render_preview_export_split_btn(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        has_project: bool,
    ) {
        let is_es = self.config.lang == StudioLang::Es;
        let main_w = 108.0;
        let chev_w = 24.0;
        let h = 28.0;

        let (split_rect, _) = ui.allocate_exact_size(Vec2::new(main_w + chev_w, h), Sense::hover());
        let main_rect = Rect::from_min_size(split_rect.min, Vec2::new(main_w, h));
        let chev_rect = Rect::from_min_size(
            Pos2::new(split_rect.left() + main_w, split_rect.top()),
            Vec2::new(chev_w, h),
        );

        let main_resp = ui.interact(
            main_rect,
            Id::unique("typst_preview_export_split_main"),
            Sense::click(),
        );
        let chev_resp = ui.interact(
            chev_rect,
            Id::unique("typst_preview_export_split_chev"),
            Sense::click(),
        );

        let enabled = has_project && !self.exporting;
        if enabled && (main_resp.hovered() || chev_resp.hovered()) {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let base_bg = if enabled {
            pal.accent
        } else {
            pal.surface_elevated
        };
        let hover_bg = if enabled {
            pal.accent.gamma_multiply(0.90)
        } else {
            pal.surface_elevated
        };
        let fg = if enabled {
            pal.on_accent
        } else {
            pal.on_surface_muted
        };

        ui.painter().rect(
            split_rect,
            CornerRadius::same(8),
            base_bg,
            if enabled {
                Stroke::NONE
            } else {
                Stroke::new(1.0, pal.outline)
            },
            StrokeKind::Inside,
        );

        if enabled && main_resp.hovered() {
            ui.painter().rect_filled(
                main_rect,
                CornerRadius {
                    nw: 8,
                    sw: 8,
                    ne: 0,
                    se: 0,
                },
                hover_bg,
            );
        }
        if enabled && (chev_resp.hovered() || self.preview_export_menu_open) {
            ui.painter().rect_filled(
                chev_rect,
                CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 8,
                    se: 8,
                },
                hover_bg,
            );
        }

        let sep_col = if enabled {
            pal.on_accent.gamma_multiply(0.32)
        } else {
            pal.outline
        };
        ui.painter().line_segment(
            [
                Pos2::new(main_rect.right(), split_rect.top() + 5.0),
                Pos2::new(main_rect.right(), split_rect.bottom() - 5.0),
            ],
            Stroke::new(1.0, sep_col),
        );

        let font = FontId::proportional(12.0);
        let dy = cap_center_offset_y(ui.painter(), &font);
        let btn_label = if is_es { "Exportar PDF" } else { "Export PDF" };
        let gal = ui.painter().layout_no_wrap(btn_label.to_string(), font, fg);
        let total_w = 18.0 + gal.size().x;
        let x0 = main_rect.center().x - total_w * 0.5;
        paint_icon(
            ui.painter(),
            Pos2::new(x0 + 7.0, main_rect.center().y),
            Icon::FileDown,
            14.0,
            fg,
        );
        ui.painter()
            .galley(Pos2::new(x0 + 18.0, main_rect.center().y - dy), gal, fg);

        paint_icon(
            ui.painter(),
            chev_rect.center(),
            if self.preview_export_menu_open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            },
            14.0,
            fg,
        );

        self.preview_export_menu_anchor = Some(split_rect);

        if enabled && main_resp.clicked() {
            self.preview_export_menu_open = false;
            self.preview_export_menu_stage = 0;
            self.trigger_export_dialog(ExportFormat::Pdf);
        }
        if enabled && chev_resp.clicked() {
            self.preview_export_menu_open = !self.preview_export_menu_open;
            self.preview_export_menu_toggled = true;
            self.preview_export_menu_stage = if self.preview_export_menu_open { 2 } else { 0 };
        }

        main_resp.on_hover_text(if is_es {
            "Exportar documento directamente como PDF"
        } else {
            "Export document directly as PDF"
        });
        chev_resp.on_hover_text(if is_es {
            "Más formatos de exportación (PDF, PNG, SVG)"
        } else {
            "More export formats (PDF, PNG, SVG)"
        });

        if !self.preview_export_menu_toggled
            && self.preview_export_menu_open
            && ui.ctx().input(|i| i.pointer.any_pressed())
            && ui.ctx().input(|i| {
                i.pointer
                    .interact_pos()
                    .is_some_and(|p| !split_rect.contains(p))
            })
        {
            self.preview_export_menu_open = false;
            self.preview_export_menu_stage = 0;
        }
    }

    /// Menú flotante de formatos de exportación en un viewport inmediato independiente,
    /// para dibujarse siempre por encima del WebView2 vectorial (igual que en RenderCV Studio).
    pub(crate) fn render_preview_export_menu_viewport(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        if !self.preview_export_menu_open
            || self.projects_modal_open
            || self.active_project_id.is_none()
        {
            self.preview_export_menu_open = false;
            self.preview_export_menu_stage = 0;
            self.preview_export_menu_toggled = false;
            return;
        }

        let Some(anchor) = self.preview_export_menu_anchor else {
            self.preview_export_menu_open = false;
            self.preview_export_menu_stage = 0;
            self.preview_export_menu_toggled = false;
            return;
        };

        let is_es = self.config.lang == StudioLang::Es;
        let menu_w = 296.0;
        let item_h = 44.0;
        let item_gap = 2.0;
        let pad = 6.0;
        let count = PREVIEW_EXPORT_FORMATS.len() as f32;
        let menu_h = count * item_h + (count - 1.0) * item_gap + pad * 2.0;

        let win_origin = ctx
            .input(|i| i.viewport().inner_rect.or(i.viewport().outer_rect))
            .map(|r| r.min)
            .unwrap_or(Pos2::ZERO);

        let pos = Pos2::new(
            (win_origin.x + anchor.right() - menu_w).max(8.0),
            (win_origin.y + anchor.bottom() + 4.0).max(8.0),
        );

        let menu_id = egui::ViewportId::from_hash_of("typst_preview_export_menu_vp");
        let start_visible = self.preview_export_menu_stage == 0;

        let vb = egui::ViewportBuilder::default()
            .with_title("Typst Studio Export Menu")
            .with_inner_size([menu_w, menu_h])
            .with_position(pos)
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_visible(start_visible);

        let mut picked: Option<ExportFormat> = None;
        let mut should_close = false;
        let stage = self.preview_export_menu_stage;
        let just_toggled = self.preview_export_menu_toggled;

        ctx.show_viewport_immediate(menu_id, vb, |ui, _class| {
            let pop_ctx = ui.ctx().clone();
            if pop_ctx.input(|i| i.viewport().close_requested()) {
                pop_ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                should_close = true;
                return;
            }
            if pop_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                should_close = true;
            }
            if stage == 0
                && !just_toggled
                && pop_ctx.input(|i| i.viewport().focused) == Some(false)
            {
                should_close = true;
            }

            egui::Frame::new()
                .fill(pal.surface_card)
                .stroke(Stroke::new(1.0, pal.outline_variant))
                .inner_margin(Margin::same(pad as i8))
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new(menu_w - pad * 2.0, menu_h - pad * 2.0));
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, item_gap);

                    let row_w = (menu_w - pad * 2.0).max(120.0);
                    for fmt in PREVIEW_EXPORT_FORMATS {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, item_h), Sense::click());
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }

                        let is_pdf = fmt == ExportFormat::Pdf;
                        if resp.hovered() {
                            ui.painter().rect(
                                r,
                                CornerRadius::same(7),
                                pal.surface_elevated,
                                Stroke::new(1.0, pal.outline),
                                StrokeKind::Inside,
                            );
                        } else if is_pdf {
                            ui.painter().rect(
                                r,
                                CornerRadius::same(7),
                                pal.accent_card_bg,
                                Stroke::new(1.0, pal.accent_border),
                                StrokeKind::Inside,
                            );
                        }

                        paint_icon(
                            ui.painter(),
                            Pos2::new(r.left() + 18.0, r.center().y),
                            export_format_icon(fmt),
                            16.0,
                            if is_pdf || resp.hovered() {
                                pal.accent
                            } else {
                                pal.on_surface_muted
                            },
                        );

                        paint_two_line_centered(
                            ui.painter(),
                            r.left() + 38.0,
                            r.center().y,
                            export_format_label(fmt, is_es),
                            semibold(12.0),
                            pal.on_surface,
                            export_format_desc(fmt, is_es),
                            FontId::proportional(10.5),
                            pal.on_surface_muted,
                            6.0,
                        );

                        if resp.clicked() {
                            picked = Some(fmt);
                            should_close = true;
                        }
                    }
                });
        });

        if self.preview_export_menu_stage > 0 {
            self.preview_export_menu_stage -= 1;
            ctx.request_repaint_of(menu_id);
            ctx.request_repaint();
            if self.preview_export_menu_stage == 0 {
                ctx.send_viewport_cmd_to(menu_id, egui::ViewportCommand::Visible(true));
                ctx.send_viewport_cmd_to(menu_id, egui::ViewportCommand::Focus);
            }
        }

        self.preview_export_menu_toggled = false;

        if should_close {
            self.preview_export_menu_open = false;
            self.preview_export_menu_stage = 0;
        }

        if let Some(fmt) = picked {
            if !self.exporting {
                self.trigger_export_dialog(fmt);
            }
        }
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
            let _ = self
                .compiler_worker
                .tx
                .send(crate::compiler::WorkerRequest::Export {
                    root_dir,
                    main_file,
                    overrides,
                    format,
                    output_path: path,
                    png_dpi: 300.0,
                });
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
