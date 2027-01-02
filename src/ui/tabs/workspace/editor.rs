// SPDX-License-Identifier: GPL-3.0-only

use super::typst_highlight::{highlight_plain, highlight_typst, overlay_search_highlights};
use crate::compiler::DiagnosticSeverity;
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::text::{CCursor, CCursorRange};
use egui::{Align, CornerRadius, FontId, Id, Layout, Margin, Pos2, RichText, ScrollArea, Stroke, Vec2};
use std::collections::HashMap;
use studio_ui::{
    semibold,
    widgets::{
        button_group_elevated, char_to_byte_index, code_editor_id, icon_btn, paint_divider,
        render_code_editor, render_context_menu_popup, styled_singleline_input,
        ButtonGroupAction, ButtonGroupItem, CodeEditorConfig, CodeLineMarker, ContextMenuItem,
        ContextMenuState,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

#[derive(Default)]
pub(crate) struct EditorSearchState {
    pub open: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub active_match: usize,
    pub request_focus: bool,
    pub py_menu: ContextMenuState,
    pub py_candidates: Vec<String>,
}

impl EditorSearchState {
    pub fn open_and_focus(&mut self) {
        self.open = true;
        self.request_focus = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.request_focus = false;
    }
}

#[derive(Clone, Copy)]
enum QuickInsert {
    Bold,
    Italic,
    Underline,
    Heading,
    CaseTitle,
    CaseUpper,
    CaseLower,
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

                // Botón Ejecutar script Python (.py) en el lugar que ocupaba Guardar
                if self.active_project_id.is_some() {
                    let active_is_py = self
                        .active_file_name
                        .to_ascii_lowercase()
                        .ends_with(".py");
                    let py_tip = if self.python_running {
                        if is_es {
                            "Ejecutando script Python..."
                        } else {
                            "Running Python script..."
                        }
                    } else if active_is_py {
                        if is_es {
                            "Ejecutar este script Python"
                        } else {
                            "Run this Python script"
                        }
                    } else if is_es {
                        "Ejecutar script Python (.py) del proyecto"
                    } else {
                        "Run project Python (.py) script"
                    };

                    let py_resp = icon_btn(ui, pal, Icon::Play, py_tip, self.python_running);
                    if py_resp.clicked() && !self.python_running {
                        if active_is_py {
                            let script = self.active_file_name.clone();
                            self.run_python_script_in_project(ui.ctx(), &script);
                        } else if let Some(ref pid) = self.active_project_id {
                            let scripts: Vec<String> = self
                                .store
                                .list_project_tree(&self.active_account_id, pid)
                                .unwrap_or_default()
                                .into_iter()
                                .filter(|e| {
                                    !e.is_dir && e.name.to_ascii_lowercase().ends_with(".py")
                                })
                                .map(|e| e.rel_path)
                                .collect();
                            match scripts.len() {
                                0 => {
                                    self.toast.show(
                                        if is_es {
                                            "No hay archivos .py en este proyecto"
                                        } else {
                                            "No .py files in this project"
                                        },
                                        ToastKind::Info,
                                    );
                                }
                                1 => {
                                    self.run_python_script_in_project(ui.ctx(), &scripts[0]);
                                }
                                _ => {
                                    self.editor_search.py_candidates = scripts;
                                    let pos = Pos2::new(
                                        (py_resp.rect.right() - 200.0).max(8.0),
                                        py_resp.rect.bottom() + 4.0,
                                    );
                                    self.editor_search.py_menu.open_at(pos);
                                }
                            }
                        }
                    }

                    // Botón Buscar en código (Ctrl+F)
                    let find_tip = if is_es {
                        "Buscar en el código (Ctrl+F)"
                    } else {
                        "Find in code (Ctrl+F)"
                    };
                    if icon_btn(ui, pal, Icon::Search, find_tip, self.editor_search.open).clicked()
                    {
                        if self.editor_search.open {
                            self.editor_search.close();
                        } else {
                            self.editor_search.open_and_focus();
                        }
                    }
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

                let case_fmt_items = [
                    ButtonGroupItem::icon(
                        Icon::CaseSensitive,
                        if is_es {
                            "Capitalizar selección (Aa)"
                        } else {
                            "Title case selection (Aa)"
                        },
                    ),
                    ButtonGroupItem::icon(
                        Icon::CaseUpper,
                        if is_es {
                            "MAYÚSCULAS selección (AA)"
                        } else {
                            "UPPERCASE selection (AA)"
                        },
                    ),
                    ButtonGroupItem::icon(
                        Icon::CaseLower,
                        if is_es {
                            "minúsculas selección (aa)"
                        } else {
                            "lowercase selection (aa)"
                        },
                    ),
                ];
                if let ButtonGroupAction::Clicked(idx) =
                    button_group_elevated(ui, pal, "ts_fmt_case_grp", &case_fmt_items, 28.0)
                {
                    quick_action = match idx {
                        0 => Some(QuickInsert::CaseTitle),
                        1 => Some(QuickInsert::CaseUpper),
                        _ => Some(QuickInsert::CaseLower),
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
        if let Some(action) = quick_action
            && let Some(new_cursor) =
                apply_quick_insert(ui.ctx(), ed_id, &mut self.active_file_content, action)
        {
            self.code_undo
                .record(&self.active_file_content, Some(new_cursor), true);
            self.mark_active_file_modified();
        }

        // Menú emergente para elegir script .py cuando hay varios en el proyecto
        if self.editor_search.py_menu.open && !self.editor_search.py_candidates.is_empty() {
            let candidates = self.editor_search.py_candidates.clone();
            let items: Vec<ContextMenuItem<'_, usize>> = candidates
                .iter()
                .enumerate()
                .map(|(i, path)| {
                    ContextMenuItem::action(i, Some(Icon::Play), path.as_str())
                })
                .collect();
            if let Some(idx) = render_context_menu_popup(
                ui.ctx(),
                pal,
                "typst_editor_py_picker",
                &mut self.editor_search.py_menu,
                &items,
            ) && let Some(chosen) = candidates.get(idx)
            {
                self.run_python_script_in_project(ui.ctx(), chosen);
            }
        }

        // Barra de búsqueda Ctrl+F
        let mut search_matches: Vec<(usize, usize)> = Vec::new();
        let mut jump_to_match = false;

        if self.editor_search.open {
            if !self.editor_search.query.is_empty() {
                search_matches = find_all_matches(
                    &self.active_file_content,
                    &self.editor_search.query,
                    self.editor_search.case_sensitive,
                );
                if search_matches.is_empty()
                    || self.editor_search.active_match >= search_matches.len()
                {
                    self.editor_search.active_match = 0;
                }
            } else {
                self.editor_search.active_match = 0;
            }

            let mut close_search = false;
            let mut step_delta: i32 = 0;
            let mut query_changed = false;

            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let controls_w = 186.0;
                        let input_w = (ui.available_width() - controls_w).max(90.0);
                        let prev_q = self.editor_search.query.clone();
                        let te = styled_singleline_input(
                            ui,
                            pal,
                            &mut self.editor_search.query,
                            input_w,
                            26.0,
                            if is_es { "Buscar..." } else { "Find..." },
                            false,
                        );
                        if self.editor_search.request_focus {
                            te.request_focus();
                            self.editor_search.request_focus = false;
                        }
                        if self.editor_search.query != prev_q {
                            query_changed = true;
                        }
                        if te.has_focus() || te.lost_focus() {
                            let (enter, shift, esc) = ui.input(|i| {
                                (
                                    i.key_pressed(egui::Key::Enter),
                                    i.modifiers.shift,
                                    i.key_pressed(egui::Key::Escape),
                                )
                            });
                            if esc {
                                close_search = true;
                            } else if enter {
                                step_delta = if shift { -1 } else { 1 };
                                te.request_focus();
                            }
                        }

                        let count_text = if self.editor_search.query.is_empty() {
                            String::new()
                        } else if search_matches.is_empty() {
                            "0/0".to_string()
                        } else {
                            format!(
                                "{}/{}",
                                self.editor_search.active_match + 1,
                                search_matches.len()
                            )
                        };
                        let count_col = if !self.editor_search.query.is_empty()
                            && search_matches.is_empty()
                        {
                            pal.red_disconnect
                        } else {
                            pal.on_surface_muted
                        };
                        ui.add_sized(
                            Vec2::new(42.0, 24.0),
                            egui::Label::new(
                                RichText::new(count_text)
                                    .font(FontId::monospace(10.5))
                                    .color(count_col),
                            ),
                        );

                        if icon_btn(
                            ui,
                            pal,
                            Icon::CaseSensitive,
                            if is_es {
                                "Coincidir mayúsculas/minúsculas"
                            } else {
                                "Match case"
                            },
                            self.editor_search.case_sensitive,
                        )
                        .clicked()
                        {
                            self.editor_search.case_sensitive = !self.editor_search.case_sensitive;
                            query_changed = true;
                        }
                        if icon_btn(
                            ui,
                            pal,
                            Icon::ChevronUp,
                            if is_es {
                                "Coincidencia anterior (Shift+Enter)"
                            } else {
                                "Previous match (Shift+Enter)"
                            },
                            false,
                        )
                        .clicked()
                        {
                            step_delta = -1;
                        }
                        if icon_btn(
                            ui,
                            pal,
                            Icon::ChevronDown,
                            if is_es {
                                "Siguiente coincidencia (Enter)"
                            } else {
                                "Next match (Enter)"
                            },
                            false,
                        )
                        .clicked()
                        {
                            step_delta = 1;
                        }
                        if icon_btn(
                            ui,
                            pal,
                            Icon::X,
                            if is_es {
                                "Cerrar búsqueda (Esc)"
                            } else {
                                "Close find (Esc)"
                            },
                            false,
                        )
                        .clicked()
                        {
                            close_search = true;
                        }
                    });
                });

            if close_search {
                self.editor_search.close();
                search_matches.clear();
            } else {
                if query_changed {
                    search_matches = find_all_matches(
                        &self.active_file_content,
                        &self.editor_search.query,
                        self.editor_search.case_sensitive,
                    );
                    self.editor_search.active_match = 0;
                    if !search_matches.is_empty() {
                        jump_to_match = true;
                    }
                }
                if step_delta != 0 && !search_matches.is_empty() {
                    let len = search_matches.len();
                    if step_delta > 0 {
                        self.editor_search.active_match =
                            (self.editor_search.active_match + 1) % len;
                    } else {
                        self.editor_search.active_match =
                            (self.editor_search.active_match + len - 1) % len;
                    }
                    jump_to_match = true;
                }
            }
        }

        if jump_to_match
            && let Some(&(byte_start, _)) = search_matches.get(self.editor_search.active_match)
        {
            self.pending_jump_line =
                Some(byte_offset_to_line_col(&self.active_file_content, byte_start));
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

        // Espacio reservado si hay salida visible de un script Python
        let has_py_output = self.python_last_output.is_some();
        let py_panel_reserve = if has_py_output { 104.0 } else { 0.0 };

        let jump_target = self.pending_jump_line.take();
        let avail = ui.available_size();
        let font = FontId::monospace(13.0);
        let pal_copy = *pal;
        let is_typst_file = self
            .active_file_name
            .to_ascii_lowercase()
            .ends_with(".typ");
        let active_match_opt = if self.editor_search.open && !search_matches.is_empty() {
            Some(self.editor_search.active_match)
        } else {
            None
        };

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
            Vec2::new(avail.x.max(160.0), (avail.y - py_panel_reserve).max(120.0)),
            &cfg,
            |text, wrap_w| {
                let job = if is_typst_file {
                    highlight_typst(text, &pal_copy, &font, wrap_w)
                } else {
                    highlight_plain(text, &pal_copy, &font, wrap_w)
                };
                if !search_matches.is_empty() {
                    overlay_search_highlights(job, &search_matches, active_match_opt, &pal_copy)
                } else {
                    job
                }
            },
        );

        if resp.changed {
            self.code_undo
                .record(&self.active_file_content, resp.cursor_char_index, false);
            self.mark_active_file_modified();
        }

        // Panel compacto y descartable con la salida del último script Python ejecutado
        if let Some(py_out) = self.python_last_output.clone() {
            let mut dismiss = false;
            let border_col = if py_out.ok {
                pal.outline
            } else {
                pal.red_border
            };
            let title_col = if py_out.ok {
                pal.led_green
            } else {
                pal.red_disconnect
            };
            egui::Frame::new()
                .fill(pal.terminal_bg)
                .stroke(Stroke::new(1.0, border_col))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let code_suffix = match py_out.exit_code {
                        Some(code) if !py_out.ok => format!(" · exit {code}"),
                        _ => String::new(),
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Python · {} ({} ms){code_suffix}",
                                py_out.script_rel, py_out.elapsed_ms
                            ))
                            .font(semibold(11.0))
                            .color(title_col),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_btn(
                                ui,
                                pal,
                                Icon::X,
                                if is_es { "Cerrar salida" } else { "Close output" },
                                false,
                            )
                            .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    });
                    ScrollArea::vertical()
                        .id_salt("typst_py_output_scroll")
                        .max_height(60.0)
                        .show(ui, |ui| {
                            let body = match (py_out.stdout.is_empty(), py_out.stderr.is_empty()) {
                                (false, false) => format!("{}\n{}", py_out.stdout, py_out.stderr),
                                (false, true) => py_out.stdout.clone(),
                                (true, false) => py_out.stderr.clone(),
                                (true, true) => {
                                    if is_es {
                                        "Ejecutado sin salida.".to_string()
                                    } else {
                                        "Finished with no output.".to_string()
                                    }
                                }
                            };
                            ui.label(
                                RichText::new(body)
                                    .font(FontId::monospace(11.0))
                                    .color(if py_out.ok {
                                        pal.on_surface_elevated
                                    } else {
                                        pal.red_disconnect
                                    }),
                            );
                        });
                });
            if dismiss {
                self.python_last_output = None;
            }
        }
    }
}

fn to_title_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut start_of_word = true;
    for ch in input.chars() {
        if ch.is_alphabetic() {
            if start_of_word {
                for uc in ch.to_uppercase() {
                    out.push(uc);
                }
                start_of_word = false;
            } else {
                for lc in ch.to_lowercase() {
                    out.push(lc);
                }
            }
        } else {
            out.push(ch);
            start_of_word = !ch.is_alphanumeric() && ch != '\'' && ch != '’';
        }
    }
    out
}

fn apply_quick_insert(
    ctx: &egui::Context,
    editor_id: Id,
    buf: &mut String,
    action: QuickInsert,
) -> Option<usize> {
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

    if matches!(
        action,
        QuickInsert::CaseTitle | QuickInsert::CaseUpper | QuickInsert::CaseLower
    ) {
        if selected.is_empty() {
            return None;
        }
        let transformed = match action {
            QuickInsert::CaseTitle => to_title_case(&selected),
            QuickInsert::CaseUpper => selected.to_uppercase(),
            QuickInsert::CaseLower => selected.to_lowercase(),
            _ => unreachable!(),
        };
        if transformed == selected {
            return None;
        }
        let new_len_chars = transformed.chars().count();
        let new_end = sel_start + new_len_chars;
        buf.replace_range(b_start..b_end, &transformed);
        if let Some(mut state) = egui::TextEdit::load_state(ctx, editor_id) {
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(sel_start),
                CCursor::new(new_end),
            )));
            state.store(ctx, editor_id);
            ctx.memory_mut(|m| m.request_focus(editor_id));
        }
        return Some(new_end);
    }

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
        QuickInsert::CaseTitle | QuickInsert::CaseUpper | QuickInsert::CaseLower => unreachable!(),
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
    Some(new_cursor)
}

fn find_all_matches(text: &str, query: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }
    if case_sensitive {
        return text
            .match_indices(query)
            .map(|(start, matched)| (start, start + matched.len()))
            .collect();
    }

    let needle: Vec<char> = query.chars().flat_map(|c| c.to_lowercase()).collect();
    if needle.is_empty() {
        return Vec::new();
    }

    let mut folded: Vec<char> = Vec::with_capacity(text.len());
    let mut byte_starts: Vec<usize> = Vec::with_capacity(text.len() + 1);
    for (b_idx, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            folded.push(lc);
            byte_starts.push(b_idx);
        }
    }
    byte_starts.push(text.len());

    let mut out = Vec::new();
    let n_len = needle.len();
    let mut i = 0usize;
    while i + n_len <= folded.len() {
        if folded[i..i + n_len] == needle[..] {
            let b_start = byte_starts[i];
            let b_end = byte_starts[i + n_len];
            if b_end > b_start && text.is_char_boundary(b_start) && text.is_char_boundary(b_end) {
                out.push((b_start, b_end));
            }
            i += n_len;
        } else {
            i += 1;
        }
    }
    out
}

fn byte_offset_to_line_col(text: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(text.len());
    let prefix = &text[..clamped];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let last_nl = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let col = prefix[last_nl..].chars().count() + 1;
    (line, col)
}

#[cfg(test)]
mod tests {
    use super::{byte_offset_to_line_col, find_all_matches};
    use studio_ui::widgets::{char_to_byte_index, line_col_to_char_index};

    #[test]
    fn find_matches_handles_utf8_and_case_folding() {
        let txt = "Certificado de Año 2026\naño escolar\nAÑO nuevo";
        let insens = find_all_matches(txt, "año", false);
        assert_eq!(insens.len(), 3);
        assert_eq!(&txt[insens[0].0..insens[0].1], "Año");
        assert_eq!(&txt[insens[1].0..insens[1].1], "año");
        assert_eq!(&txt[insens[2].0..insens[2].1], "AÑO");

        let sens = find_all_matches(txt, "año", true);
        assert_eq!(sens.len(), 1);
        assert_eq!(byte_offset_to_line_col(txt, sens[0].0), (2, 1));
    }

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
