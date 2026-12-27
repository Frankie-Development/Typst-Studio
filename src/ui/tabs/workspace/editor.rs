use super::typst_highlight::highlight_typst;
use crate::compiler::DiagnosticSeverity;
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::text::{CCursor, CCursorRange};
use egui::{Align, FontId, Id, Layout, RichText, Vec2};
use std::collections::HashMap;
use studio_ui::{
    semibold,
    widgets::{
        button_group_elevated, char_to_byte_index, code_editor_id, icon_btn, paint_divider,
        render_code_editor, ButtonGroupAction, ButtonGroupItem, CodeEditorConfig, CodeLineMarker,
    },
    Icon, StudioLang, ThemePalette,
};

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

        // Cabecera: nombre de archivo + estado guardado + ajuste de línea + botón guardar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let header_title = if self.active_project_id.is_some() {
                let dirty_mark = if self.active_file_dirty { " •" } else { "" };
                format!("{}{dirty_mark}", self.active_file_name)
            } else {
                "Editor".to_string()
            };
            ui.label(
                RichText::new(header_title)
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

                // Toggle para ajustar texto al ancho del panel (Word Wrap)
                let wrap_tip = if self.config.editor_word_wrap {
                    if is_es {
                        "Ajuste de texto activado (clic para desactivar y usar scroll horizontal)"
                    } else {
                        "Word wrap enabled (click to disable and use horizontal scroll)"
                    }
                } else if is_es {
                    "Ajustar texto al ancho del panel (sin scroll horizontal)"
                } else {
                    "Wrap text to panel width (no horizontal scroll)"
                };
                if icon_btn(
                    ui,
                    pal,
                    Icon::TextWrap,
                    wrap_tip,
                    self.config.editor_word_wrap,
                )
                .clicked()
                {
                    self.config.editor_word_wrap = !self.config.editor_word_wrap;
                    self.config.save();
                }

                if self.active_project_id.is_some() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "{} {}",
                            self.active_file_content.split('\n').count().max(1),
                            if is_es { "lín." } else { "lines" }
                        ))
                        .size(11.0)
                        .color(pal.on_surface_muted),
                    );
                }
            });
        });

        // Barra rápida de formato Typst (grupos elevados `button-group-elevated`)
        let mut quick_action: Option<QuickInsert> = None;
        if self.active_project_id.is_some() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;

                let text_fmt_items = [
                    ButtonGroupItem::icon(
                        Icon::Bold,
                        if is_es { "Negrita (*texto*)" } else { "Bold (*text*)" },
                    ),
                    ButtonGroupItem::icon(
                        Icon::Italic,
                        if is_es { "Cursiva (_texto_)" } else { "Italic (_text_)" },
                    ),
                    ButtonGroupItem::icon(
                        Icon::Underline,
                        if is_es {
                            "Subrayado (#underline[])"
                        } else {
                            "Underline (#underline[])"
                        },
                    ),
                    ButtonGroupItem::icon(
                        Icon::Heading,
                        if is_es { "Encabezado (= )" } else { "Heading (= )" },
                    ),
                ];
                if let ButtonGroupAction::Clicked(idx) =
                    button_group_elevated(ui, pal, "ts_fmt_text_grp", &text_fmt_items, 28.0)
                {
                    quick_action = match idx {
                        0 => Some(QuickInsert::Bold),
                        1 => Some(QuickInsert::Italic),
                        2 => Some(QuickInsert::Underline),
                        _ => Some(QuickInsert::Heading),
                    };
                }

                let list_fmt_items = [
                    ButtonGroupItem::icon(
                        Icon::List,
                        if is_es {
                            "Lista con viñetas (- )"
                        } else {
                            "Bullet list (- )"
                        },
                    ),
                    ButtonGroupItem::icon(
                        Icon::ListOrdered,
                        if is_es {
                            "Lista numerada (+ )"
                        } else {
                            "Numbered list (+ )"
                        },
                    ),
                ];
                if let ButtonGroupAction::Clicked(idx) =
                    button_group_elevated(ui, pal, "ts_fmt_list_grp", &list_fmt_items, 28.0)
                {
                    quick_action = if idx == 0 {
                        Some(QuickInsert::BulletList)
                    } else {
                        Some(QuickInsert::NumberList)
                    };
                }

                let insert_fmt_items = [
                    ButtonGroupItem::icon(
                        Icon::Code,
                        if is_es { "Código (`...`)" } else { "Code (`...`)" },
                    ),
                    ButtonGroupItem::icon(
                        Icon::Link,
                        if is_es { "Enlace (#link)" } else { "Link (#link)" },
                    ),
                    ButtonGroupItem::icon(
                        Icon::Image,
                        if is_es { "Imagen (#image)" } else { "Image (#image)" },
                    ),
                ];
                if let ButtonGroupAction::Clicked(idx) =
                    button_group_elevated(ui, pal, "ts_fmt_insert_grp", &insert_fmt_items, 28.0)
                {
                    quick_action = match idx {
                        0 => Some(QuickInsert::InlineCode),
                        1 => Some(QuickInsert::Link),
                        _ => Some(QuickInsert::Image),
                    };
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

        let ed_id = code_editor_id("typst_main_code_editor");
        if let Some(action) = quick_action {
            let new_cursor =
                apply_quick_insert(ui.ctx(), ed_id, &mut self.active_file_content, action);
            self.code_undo
                .record(&self.active_file_content, Some(new_cursor), true);
            self.mark_active_file_modified();
        }

        // Marcadores de diagnóstico por línea del archivo activo
        let mut line_markers: HashMap<usize, CodeLineMarker> = HashMap::new();
        for d in &self.diagnostics {
            let matches_file = d
                .file
                .as_deref()
                .map(|f| f == self.active_file_name)
                .unwrap_or(true);
            if matches_file
                && let Some(l) = d.line {
                    let marker = match d.severity {
                        DiagnosticSeverity::Error => CodeLineMarker::Error,
                        DiagnosticSeverity::Warning => CodeLineMarker::Warning,
                    };
                    let entry = line_markers.entry(l).or_insert(marker);
                    if marker == CodeLineMarker::Error {
                        *entry = CodeLineMarker::Error;
                    }
                }
        }

        let jump_target = self.pending_jump_line.take();
        let avail = ui.available_size();
        let font = FontId::monospace(13.0);
        let pal_copy = *pal;

        let cfg = CodeEditorConfig {
            font_size: 13.0,
            word_wrap: self.config.editor_word_wrap,
            read_only: false,
            show_line_numbers: true,
            line_markers: Some(&line_markers),
            jump_to_line: jump_target,
        };

        let resp = render_code_editor(
            ui,
            pal,
            "typst_main_code_editor",
            &mut self.active_file_content,
            Vec2::new(avail.x.max(160.0), avail.y.max(120.0)),
            &cfg,
            |text, wrap_w| highlight_typst(text, &pal_copy, &font, wrap_w),
        );

        if resp.changed {
            self.code_undo
                .record(&self.active_file_content, resp.cursor_char_index, false);
            self.mark_active_file_modified();
        }
    }
}

fn apply_quick_insert(
    ctx: &egui::Context,
    editor_id: Id,
    buf: &mut String,
    action: QuickInsert,
) -> usize {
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
    new_cursor
}

#[cfg(test)]
mod tests {
    use studio_ui::widgets::{char_to_byte_index, line_col_to_char_index};

    #[test]
    fn line_col_and_byte_index_handle_utf8() {
        let txt = "Línea 1\nAño 2026\nFin";
        let idx = line_col_to_char_index(txt, 2, 1);
        assert_eq!(idx, 8);
        let b = char_to_byte_index(txt, idx);
        assert_eq!(&txt[b..b + 1], "A");

        let idx2 = line_col_to_char_index(txt, 2, 3);
        assert_eq!(idx2, 10);
        let b2 = char_to_byte_index(txt, idx2);
        assert_eq!(&txt[b2..b2 + 1], "o");
    }
}
