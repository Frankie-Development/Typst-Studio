use super::typst_highlight::highlight_typst;
use crate::compiler::DiagnosticSeverity;
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::text::{CCursor, CCursorRange};
use egui::{
    Align, Color32, CornerRadius, FontId, Id, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, Vec2,
};
use std::collections::HashMap;
use studio_ui::{
    semibold,
    widgets::{icon_btn, paint_divider},
    Icon, StudioLang, ThemePalette,
};

const EDITOR_ID_SALT: &str = "typst_main_code_editor";

#[derive(Clone, Copy)]
enum QuickInsert {
    Bold,
    Italic,
    Underline,
    Heading,
    BulletList,
    NumberList,
    InlineCode,
    Link,
    Image,
}

impl TypstStudioApp {
    pub(crate) fn render_editor_mode(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;

        // Cabecera: nombre de archivo + estado guardado + barra rápida de formato Typst
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let dirty_mark = if self.active_file_dirty { " •" } else { "" };
            ui.label(
                RichText::new(format!("{}{dirty_mark}", self.active_file_name))
                    .font(semibold(13.5))
                    .color(pal.on_surface),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if self.active_project_id.is_some()
                    && icon_btn(
                        ui,
                        pal,
                        Icon::Save,
                        if is_es {
                            "Guardar (Ctrl+S)"
                        } else {
                            "Save (Ctrl+S)"
                        },
                        self.active_file_dirty,
                    )
                    .clicked()
                {
                    self.save_active_file(true);
                }

                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        self.active_file_content.lines().count().max(1),
                        if is_es { "lín." } else { "lines" }
                    ))
                    .size(11.0)
                    .color(pal.on_surface_muted),
                );
            });
        });

        // Barra rápida de formato Typst (referencia Imagen 2)
        let mut quick_action: Option<QuickInsert> = None;
        if self.active_project_id.is_some() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if icon_btn(
                    ui,
                    pal,
                    Icon::Bold,
                    if is_es { "Negrita (*texto*)" } else { "Bold (*text*)" },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::Bold);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::Italic,
                    if is_es { "Cursiva (_texto_)" } else { "Italic (_text_)" },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::Italic);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::Underline,
                    if is_es {
                        "Subrayado (#underline[])"
                    } else {
                        "Underline (#underline[])"
                    },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::Underline);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::Heading,
                    if is_es { "Encabezado (= )" } else { "Heading (= )" },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::Heading);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::List,
                    if is_es {
                        "Lista con viñetas (- )"
                    } else {
                        "Bullet list (- )"
                    },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::BulletList);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::ListOrdered,
                    if is_es {
                        "Lista numerada (+ )"
                    } else {
                        "Numbered list (+ )"
                    },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::NumberList);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::Code,
                    if is_es { "Código (`...`)" } else { "Code (`...`)" },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::InlineCode);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::Link,
                    if is_es { "Enlace (#link)" } else { "Link (#link)" },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::Link);
                }
                if icon_btn(
                    ui,
                    pal,
                    Icon::Image,
                    if is_es { "Imagen (#image)" } else { "Image (#image)" },
                    false,
                )
                .clicked()
                {
                    quick_action = Some(QuickInsert::Image);
                }
            });
        }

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
            return;
        }

        let editor_id = Id::unique(EDITOR_ID_SALT);

        // Aplicar inserción rápida de formato Typst sobre la selección o posición actual del cursor
        if let Some(action) = quick_action {
            apply_quick_insert(ui.ctx(), editor_id, &mut self.active_file_content, action);
            self.mark_active_file_modified();
        }

        // Mapa de diagnósticos por línea del archivo actual para colorear el gutter
        let mut line_diag_map: HashMap<usize, DiagnosticSeverity> = HashMap::new();
        for d in &self.diagnostics {
            let matches_file = d
                .file
                .as_deref()
                .map(|f| f == self.active_file_name)
                .unwrap_or(true);
            if matches_file {
                if let Some(l) = d.line {
                    let entry = line_diag_map.entry(l).or_insert(d.severity);
                    if d.severity == DiagnosticSeverity::Error {
                        *entry = DiagnosticSeverity::Error;
                    }
                }
            }
        }

        let font = FontId::monospace(13.0);
        let row_h = ui.fonts_mut(|f| f.row_height(&font)).max(16.0);
        let line_count = self.active_file_content.split('\n').count().max(1);
        let digits = line_count.to_string().len().max(2);
        let gutter_w = (digits as f32 * 8.5 + 24.0).clamp(38.0, 68.0);

        // Si hay un salto pendiente desde Outline o Issues, calcular offset vertical y posicionar cursor
        let jump_target = self.pending_jump_line.take();
        let jump_scroll_y = jump_target.map(|(line, _)| {
            ((line.saturating_sub(4)) as f32 * row_h).max(0.0)
        });

        let avail = ui.available_size();
        let editor_bg = if pal.is_dark {
            Color32::from_rgb(24, 26, 32)
        } else {
            pal.surface
        };
        let gutter_bg = if pal.is_dark {
            Color32::from_rgb(20, 22, 27)
        } else {
            pal.surface_elevated
        };

        egui::Frame::new()
            .fill(editor_bg)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(4))
            .show(ui, |ui| {
                let inner_w = (avail.x - 8.0).max(160.0);
                let inner_h = (avail.y - 8.0).max(120.0);
                ui.set_min_size(Vec2::new(inner_w, inner_h));
                ui.set_max_size(Vec2::new(inner_w, inner_h));

                let mut scroll = ScrollArea::vertical()
                    .id_salt("typst_code_editor_scroll")
                    .auto_shrink([false, false]);
                if let Some(y) = jump_scroll_y {
                    scroll = scroll.vertical_scroll_offset(y);
                }

                scroll.show(ui, |ui| {
                    let content_h = (line_count as f32 * row_h + 16.0).max(inner_h);
                    let code_w = (inner_w - gutter_w - 16.0).max(120.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        // Gutter de números de línea con indicadores de error/advertencia
                        let (gutter_rect, _) = ui.allocate_exact_size(
                            Vec2::new(gutter_w, content_h),
                            Sense::hover(),
                        );
                        ui.painter().rect_filled(
                            gutter_rect,
                            CornerRadius {
                                nw: 6,
                                sw: 6,
                                ne: 0,
                                se: 0,
                            },
                            gutter_bg,
                        );
                        ui.painter().line_segment(
                            [
                                Pos2::new(gutter_rect.right(), gutter_rect.top()),
                                Pos2::new(gutter_rect.right(), gutter_rect.bottom()),
                            ],
                            Stroke::new(1.0, pal.outline),
                        );

                        // Pintar solo las líneas visibles en el clip_rect para máximo rendimiento
                        let clip = ui.clip_rect();
                        let top_pad = 4.0;
                        let first_vis = (((clip.top() - gutter_rect.top() - top_pad) / row_h)
                            .floor()
                            .max(0.0)) as usize;
                        let last_vis = (((clip.bottom() - gutter_rect.top() - top_pad) / row_h)
                            .ceil()
                            .max(0.0) as usize)
                            .min(line_count);

                        for idx in first_vis..last_vis {
                            let line_no = idx + 1;
                            let y = gutter_rect.top() + top_pad + idx as f32 * row_h;
                            let line_rect = Rect::from_min_size(
                                Pos2::new(gutter_rect.left(), y),
                                Vec2::new(gutter_w, row_h),
                            );

                            let text_col = match line_diag_map.get(&line_no) {
                                Some(DiagnosticSeverity::Error) => {
                                    ui.painter().circle_filled(
                                        Pos2::new(line_rect.left() + 7.0, line_rect.center().y),
                                        3.0,
                                        pal.red_disconnect,
                                    );
                                    pal.red_disconnect
                                }
                                Some(DiagnosticSeverity::Warning) => {
                                    ui.painter().circle_filled(
                                        Pos2::new(line_rect.left() + 7.0, line_rect.center().y),
                                        3.0,
                                        pal.amber_pause,
                                    );
                                    pal.amber_pause
                                }
                                None => pal.on_surface_muted.gamma_multiply(0.75),
                            };

                            let gal = ui.painter().layout_no_wrap(
                                line_no.to_string(),
                                font.clone(),
                                text_col,
                            );
                            ui.painter().galley(
                                Pos2::new(
                                    gutter_rect.right() - gal.size().x - 7.0,
                                    (line_rect.center().y - gal.size().y * 0.5).round(),
                                ),
                                gal,
                                text_col,
                            );
                        }

                        ui.add_space(6.0);

                        // Editor con resaltado de sintaxis Typst (wrap desactivado para mantener 1:1 con números de línea)
                        let pal_copy = *pal;
                        let font_copy = font.clone();
                        let mut layouter = |ui: &egui::Ui, buf: &dyn egui::TextBuffer, _wrap: f32| {
                            let job = highlight_typst(buf.as_str(), &pal_copy, &font_copy, f32::INFINITY);
                            ui.fonts_mut(|f| f.layout_job(job))
                        };

                        let output = egui::TextEdit::multiline(&mut self.active_file_content)
                            .id(editor_id)
                            .font(font.clone())
                            .code_editor()
                            .frame(egui::Frame::NONE)
                            .margin(Margin::symmetric(2, 4))
                            .lock_focus(true)
                            .desired_width(code_w)
                            .layouter(&mut layouter)
                            .show(ui);

                        if output.response.changed() {
                            self.mark_active_file_modified();
                        }

                        // Posicionar cursor si hubo salto desde Outline o Issues
                        if let Some((target_line, target_col)) = jump_target {
                            let char_idx =
                                line_col_to_char_index(&self.active_file_content, target_line, target_col);
                            let mut state = output.state;
                            state
                                .cursor
                                .set_char_range(Some(CCursorRange::one(CCursor::new(char_idx))));
                            state.store(ui.ctx(), editor_id);
                            ui.ctx().memory_mut(|m| m.request_focus(editor_id));
                        }
                    });
                });
            });
    }
}

fn line_col_to_char_index(text: &str, line_1based: usize, col_1based: usize) -> usize {
    let target_line = line_1based.saturating_sub(1);
    let target_col = col_1based.saturating_sub(1);
    let mut char_idx = 0usize;

    for (cur_line, line) in text.split('\n').enumerate() {
        if cur_line == target_line {
            let line_chars = line.chars().count();
            return char_idx + target_col.min(line_chars);
        }
        char_idx += line.chars().count() + 1;
    }
    text.chars().count()
}

fn char_to_byte_index(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

fn apply_quick_insert(
    ctx: &egui::Context,
    editor_id: Id,
    buf: &mut String,
    action: QuickInsert,
) {
    let total_chars = buf.chars().count();
    let (sel_start, sel_end) = egui::TextEdit::load_state(ctx, editor_id)
        .and_then(|s| s.cursor.char_range())
        .map(|r| {
            let p: usize = r.primary.index.into();
            let s: usize = r.secondary.index.into();
            (p.min(s).min(total_chars), p.max(s).min(total_chars))
        })
        .unwrap_or((total_chars, total_chars));

    let b_start = char_to_byte_index(buf, sel_start);
    let b_end = char_to_byte_index(buf, sel_end);
    let selected = buf[b_start..b_end].to_string();

    let (replacement, cursor_offset_chars) = match action {
        QuickInsert::Bold => {
            if selected.is_empty() {
                ("*negrita*".to_string(), 8)
            } else {
                let s = format!("*{selected}*");
                let len = s.chars().count();
                (s, len)
            }
        }
        QuickInsert::Italic => {
            if selected.is_empty() {
                ("_cursiva_".to_string(), 8)
            } else {
                let s = format!("_{selected}_");
                let len = s.chars().count();
                (s, len)
            }
        }
        QuickInsert::Underline => {
            if selected.is_empty() {
                ("#underline[texto]".to_string(), 16)
            } else {
                let s = format!("#underline[{selected}]");
                let len = s.chars().count();
                (s, len)
            }
        }
        QuickInsert::Heading => {
            let prefix = if b_start > 0 && !buf[..b_start].ends_with('\n') {
                "\n= "
            } else {
                "= "
            };
            let body = if selected.is_empty() {
                "Encabezado"
            } else {
                selected.as_str()
            };
            let s = format!("{prefix}{body}");
            let len = s.chars().count();
            (s, len)
        }
        QuickInsert::BulletList => {
            let prefix = if b_start > 0 && !buf[..b_start].ends_with('\n') {
                "\n- "
            } else {
                "- "
            };
            let s = format!("{prefix}{selected}");
            let len = s.chars().count();
            (s, len)
        }
        QuickInsert::NumberList => {
            let prefix = if b_start > 0 && !buf[..b_start].ends_with('\n') {
                "\n+ "
            } else {
                "+ "
            };
            let s = format!("{prefix}{selected}");
            let len = s.chars().count();
            (s, len)
        }
        QuickInsert::InlineCode => {
            if selected.is_empty() {
                ("`código`".to_string(), 7)
            } else {
                let s = format!("`{selected}`");
                let len = s.chars().count();
                (s, len)
            }
        }
        QuickInsert::Link => {
            let label = if selected.is_empty() {
                "enlace"
            } else {
                selected.as_str()
            };
            let s = format!("#link(\"https://ejemplo.com\")[{label}]");
            let len = s.chars().count();
            (s, len)
        }
        QuickInsert::Image => {
            let s = "#image(\"imagen.png\", width: 60%)".to_string();
            let len = s.chars().count();
            (s, len)
        }
    };

    buf.replace_range(b_start..b_end, &replacement);
    let new_cursor = sel_start + cursor_offset_chars;

    if let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id) {
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(new_cursor))));
        state.store(ctx, editor_id);
        ctx.memory_mut(|m| m.request_focus(editor_id));
    }
}
