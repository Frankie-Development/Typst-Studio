// SPDX-License-Identifier: GPL-3.0-only

use crate::storage::versions::{
    format_relative_time, FileChangeKind, ProjectVersionStore, VersionCommit, WorkingTreeStatus,
};
use crate::ui::TypstStudioApp;
use eframe::egui;
use egui::{
    Align, CornerRadius, CursorIcon, FontId, Layout, Margin, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, Vec2,
};
use studio_ui::{
    paint_icon, semibold,
    widgets::{
        icon_btn, paint_badge, paint_divider, segmented_control, small_accent_btn,
        small_accent_icon_btn, small_danger_btn, small_secondary_btn, styled_select,
        styled_singleline_input, truncate_text_to_width,
    },
    Icon, StudioLang, ThemePalette, ToastKind,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VersionsScopeFilter {
    #[default]
    CurrentBranch,
    AllBranches,
}

pub(crate) struct VersionsUiState {
    pub store: ProjectVersionStore,
    pub status: WorkingTreeStatus,
    pub needs_refresh: bool,
    pub commit_message: String,
    pub creating_branch: bool,
    pub new_branch_name: String,
    pub expanded_commit_id: Option<String>,
    pub confirm_restore_id: Option<String>,
    pub scope_filter: VersionsScopeFilter,
}

impl Default for VersionsUiState {
    fn default() -> Self {
        Self {
            store: ProjectVersionStore::default(),
            status: WorkingTreeStatus::default(),
            needs_refresh: true,
            commit_message: String::new(),
            creating_branch: false,
            new_branch_name: String::new(),
            expanded_commit_id: None,
            confirm_restore_id: None,
            scope_filter: VersionsScopeFilter::CurrentBranch,
        }
    }
}

impl VersionsUiState {
    pub fn reset_for_project(&mut self) {
        self.store = ProjectVersionStore::default();
        self.status = WorkingTreeStatus::default();
        self.needs_refresh = true;
        self.commit_message.clear();
        self.creating_branch = false;
        self.new_branch_name.clear();
        self.expanded_commit_id = None;
        self.confirm_restore_id = None;
        self.scope_filter = VersionsScopeFilter::CurrentBranch;
    }

    pub fn invalidate(&mut self) {
        self.needs_refresh = true;
    }
}

impl TypstStudioApp {
    /// Recarga desde disco el índice de versiones y el estado del árbol de trabajo
    /// únicamente cuando `versions_ui.needs_refresh` está marcado.
    pub(crate) fn ensure_versions_refreshed(&mut self) {
        if !self.versions_ui.needs_refresh {
            return;
        }
        self.versions_ui.needs_refresh = false;
        let Some(ref proj_id) = self.active_project_id else {
            self.versions_ui.store = ProjectVersionStore::default();
            self.versions_ui.status = WorkingTreeStatus::default();
            return;
        };
        self.versions_ui.store = self
            .store
            .load_version_store(&self.active_account_id, proj_id);
        self.versions_ui.status = self
            .store
            .working_tree_status(&self.active_account_id, proj_id)
            .unwrap_or_default();
    }

    fn current_author_name(&self) -> String {
        self.accounts
            .iter()
            .find(|a| a.id == self.active_account_id)
            .map(|a| a.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Local".to_string())
    }

    /// Recarga el archivo activo en el editor tras restaurar una versión o cambiar de rama.
    fn reload_active_file_after_version_change(&mut self) {
        let Some(proj_id) = self.active_project_id.clone() else {
            return;
        };
        let main_file = self.current_project_main_file();
        let target_file = if !self.active_file_name.is_empty()
            && self
                .store
                .read_project_file_text(&self.active_account_id, &proj_id, &self.active_file_name)
                .is_ok()
        {
            self.active_file_name.clone()
        } else {
            main_file
        };

        let text = self
            .store
            .read_project_file_text(&self.active_account_id, &proj_id, &target_file)
            .unwrap_or_default();
        self.active_file_name = target_file;
        self.active_file_content = text;
        self.code_undo.reset(&self.active_file_content);
        self.active_file_dirty = false;
        self.last_edit_at = None;
        self.pending_jump_line = None;
        self.files_ui.current_dir.clear();
        self.versions_ui.invalidate();
        self.schedule_compile(true);
    }

    pub(crate) fn render_versions_mode(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;

        if self.active_project_id.is_some() {
            // Si hay edición pendiente en el editor, persistir antes de refrescar el diff
            if self.active_file_dirty && self.versions_ui.needs_refresh {
                self.save_active_file(false);
            }
            self.ensure_versions_refreshed();
        }

        // Cabecera: título + selector de ramas + nueva rama + refrescar
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(if is_es {
                    "Control de versiones"
                } else {
                    "Version control"
                })
                .font(semibold(13.5))
                .color(pal.on_surface),
            );

            if self.active_project_id.is_some() {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if icon_btn(
                        ui,
                        pal,
                        Icon::RefreshCw,
                        if is_es {
                            "Actualizar estado"
                        } else {
                            "Refresh status"
                        },
                        false,
                    )
                    .clicked()
                    {
                        self.save_active_file(false);
                        self.versions_ui.invalidate();
                        self.ensure_versions_refreshed();
                    }
                    if icon_btn(
                        ui,
                        pal,
                        Icon::GitBranchPlus,
                        if is_es { "Nueva rama" } else { "New branch" },
                        self.versions_ui.creating_branch,
                    )
                    .clicked()
                    {
                        self.versions_ui.creating_branch = !self.versions_ui.creating_branch;
                        self.versions_ui.new_branch_name.clear();
                    }
                });
            }
        });

        paint_divider(ui, pal);

        let Some(proj_id) = self.active_project_id.clone() else {
            self.render_placeholder_body(
                ui,
                pal,
                if is_es {
                    "Ningún proyecto abierto"
                } else {
                    "No project open"
                },
                if is_es {
                    "Abre o crea un proyecto para gestionar versiones, ramas e historial tipo Git."
                } else {
                    "Open or create a project to manage Git-like versions, branches and history."
                },
            );
            return;
        };

        // Barra de rama activa (selector + eliminar rama inactiva opcional)
        let current_branch = self.versions_ui.store.current_branch.clone();
        let branch_names: Vec<String> = self
            .versions_ui
            .store
            .branches
            .keys()
            .cloned()
            .collect();
        let mut switch_branch_to: Option<String> = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (ic_r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            paint_icon(ui.painter(), ic_r.center(), Icon::GitBranch, 14.0, pal.accent);
            ui.label(
                RichText::new(if is_es { "Rama:" } else { "Branch:" })
                    .size(11.5)
                    .color(pal.on_surface_muted),
            );

            let options: Vec<(&str, &str)> = branch_names
                .iter()
                .map(|b| (b.as_str(), b.as_str()))
                .collect();
            let select_w = (ui.available_width() - 62.0).clamp(110.0, 220.0);
            if let Some(chosen) = styled_select(
                ui,
                pal,
                "ts_versions_branch_select",
                &current_branch,
                &options,
                select_w,
                26.0,
            ) && chosen != current_branch
            {
                switch_branch_to = Some(chosen);
            }

            let commit_total = self.versions_ui.store.commits.len();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{commit_total} {}",
                        if is_es {
                            if commit_total == 1 { "versión" } else { "versiones" }
                        } else if commit_total == 1 {
                            "version"
                        } else {
                            "versions"
                        }
                    ))
                    .size(11.0)
                    .color(pal.on_surface_muted),
                );
            });
        });

        // Formulario inline para crear nueva rama
        if self.versions_ui.creating_branch {
            egui::Frame::new()
                .fill(pal.surface)
                .stroke(Stroke::new(1.0, pal.accent_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let input_w = (ui.available_width() - 166.0).max(100.0);
                        let te = styled_singleline_input(
                            ui,
                            pal,
                            &mut self.versions_ui.new_branch_name,
                            input_w,
                            26.0,
                            if is_es {
                                "Nombre de rama (ej. revision-final)"
                            } else {
                                "Branch name (e.g. final-review)"
                            },
                            true,
                        );
                        let enter =
                            te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if enter
                            || small_accent_btn(
                                ui,
                                pal,
                                if is_es { "Crear" } else { "Create" },
                                72.0,
                                26.0,
                            )
                        {
                            let raw = self.versions_ui.new_branch_name.clone();
                            match self.store.create_version_branch(
                                &self.active_account_id,
                                &proj_id,
                                &raw,
                                true,
                            ) {
                                Ok(created) => {
                                    self.versions_ui.creating_branch = false;
                                    self.versions_ui.new_branch_name.clear();
                                    self.versions_ui.invalidate();
                                    self.ensure_versions_refreshed();
                                    self.toast.show(
                                        if is_es {
                                            format!("Rama creada y activa: {created}")
                                        } else {
                                            format!("Branch created & active: {created}")
                                        },
                                        ToastKind::Success,
                                    );
                                }
                                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
                            }
                        }
                        if small_secondary_btn(
                            ui,
                            pal,
                            if is_es { "Cancelar" } else { "Cancel" },
                            76.0,
                            26.0,
                        ) {
                            self.versions_ui.creating_branch = false;
                            self.versions_ui.new_branch_name.clear();
                        }
                    });
                });
        }

        // Procesar cambio de rama solicitado desde el selector
        if let Some(target_branch) = switch_branch_to {
            self.save_active_file(false);
            match self.store.switch_version_branch(
                &self.active_account_id,
                &proj_id,
                &target_branch,
            ) {
                Ok(_) => {
                    self.versions_ui.expanded_commit_id = None;
                    self.versions_ui.confirm_restore_id = None;
                    self.reload_active_file_after_version_change();
                    self.ensure_versions_refreshed();
                    self.toast.show(
                        if is_es {
                            format!("Cambiado a rama '{target_branch}'")
                        } else {
                            format!("Switched to branch '{target_branch}'")
                        },
                        ToastKind::Info,
                    );
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }

        // Tarjeta de nueva versión (commit) + cambios pendientes
        let has_head = self.versions_ui.store.head_commit_id().is_some();
        let pending_changes = self.versions_ui.status.changes.clone();
        let has_changes = !pending_changes.is_empty() || self.active_file_dirty;
        let can_commit = has_changes || !has_head;

        let mut want_commit = false;
        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width().max(100.0));
                ui.spacing_mut().item_spacing.y = 7.0;

                // Resumen superior de cambios
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(if is_es {
                            "Nueva versión"
                        } else {
                            "New version"
                        })
                        .font(semibold(12.0))
                        .color(pal.on_surface),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pending_changes.is_empty() && !self.active_file_dirty {
                            paint_badge(
                                ui,
                                if is_es { "Limpio" } else { "Clean" },
                                pal.led_green,
                                pal.surface_elevated,
                                pal.outline,
                            );
                        } else {
                            let n = pending_changes.len().max(usize::from(self.active_file_dirty));
                            let lbl = if is_es {
                                if n == 1 {
                                    "1 cambio".to_string()
                                } else {
                                    format!("{n} cambios")
                                }
                            } else if n == 1 {
                                "1 change".to_string()
                            } else {
                                format!("{n} changes")
                            };
                            paint_badge(
                                ui,
                                &lbl,
                                pal.accent_on_soft,
                                pal.accent_soft,
                                pal.accent_border,
                            );
                        }
                    });
                });

                // Lista compacta de archivos modificados en el árbol de trabajo
                if !pending_changes.is_empty() {
                    let max_show = 4usize;
                    ui.spacing_mut().item_spacing.y = 2.0;
                    for ch in pending_changes.iter().take(max_show) {
                        render_change_line(ui, pal, ch.kind, &ch.rel_path);
                    }
                    if pending_changes.len() > max_show {
                        let extra = pending_changes.len() - max_show;
                        ui.label(
                            RichText::new(if is_es {
                                format!("... y {extra} archivo(s) más")
                            } else {
                                format!("... and {extra} more file(s)")
                            })
                            .size(10.5)
                            .color(pal.on_surface_muted),
                        );
                    }
                    ui.spacing_mut().item_spacing.y = 7.0;
                }

                // Input de mensaje + botón Guardar versión
                let row_w = ui.available_width();
                let btn_w = if is_es { 126.0 } else { 116.0 };
                let input_w = (row_w - btn_w - 6.0).max(90.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let te = styled_singleline_input(
                        ui,
                        pal,
                        &mut self.versions_ui.commit_message,
                        input_w,
                        28.0,
                        if is_es {
                            "Mensaje de versión (ej. Ajustar firma)..."
                        } else {
                            "Version message (e.g. Fix margins)..."
                        },
                        true,
                    );
                    let enter = te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let msg_ready = !self.versions_ui.commit_message.trim().is_empty() && can_commit;
                    if enter && msg_ready {
                        want_commit = true;
                    }
                    ui.add_enabled_ui(msg_ready, |ui| {
                        if small_accent_icon_btn(
                            ui,
                            pal,
                            Icon::GitCommitHorizontal,
                            if is_es {
                                "Guardar versión"
                            } else {
                                "Save version"
                            },
                            btn_w,
                            28.0,
                        ) {
                            want_commit = true;
                        }
                    });
                });
            });

        if want_commit {
            self.save_active_file(false);
            let msg = self.versions_ui.commit_message.clone();
            let author = self.current_author_name();
            match self
                .store
                .create_version_commit(&self.active_account_id, &proj_id, &msg, &author)
            {
                Ok(commit) => {
                    self.versions_ui.commit_message.clear();
                    self.versions_ui.expanded_commit_id = Some(commit.id.clone());
                    self.versions_ui.invalidate();
                    self.ensure_versions_refreshed();
                    self.toast.show(
                        if is_es {
                            format!("Versión {} guardada en '{}'", commit.short_id(), commit.branch)
                        } else {
                            format!("Version {} saved on '{}'", commit.short_id(), commit.branch)
                        },
                        ToastKind::Success,
                    );
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }

        // Filtro de historial cuando existen múltiples ramas
        if branch_names.len() > 1 {
            let filter_w = ui.available_width();
            let opts = if is_es {
                [
                    (
                        VersionsScopeFilter::CurrentBranch,
                        Some(Icon::GitBranch),
                        "Rama actual",
                    ),
                    (
                        VersionsScopeFilter::AllBranches,
                        Some(Icon::History),
                        "Todas las ramas",
                    ),
                ]
            } else {
                [
                    (
                        VersionsScopeFilter::CurrentBranch,
                        Some(Icon::GitBranch),
                        "Current branch",
                    ),
                    (
                        VersionsScopeFilter::AllBranches,
                        Some(Icon::History),
                        "All branches",
                    ),
                ]
            };
            let _ = segmented_control(
                ui,
                pal,
                &opts,
                &mut self.versions_ui.scope_filter,
                filter_w,
                26.0,
            );
        } else {
            self.versions_ui.scope_filter = VersionsScopeFilter::CurrentBranch;
        }

        // Historial cronológico de commits
        let head_id = self
            .versions_ui
            .store
            .head_commit_id()
            .map(str::to_string);
        let history: Vec<VersionCommit> = match self.versions_ui.scope_filter {
            VersionsScopeFilter::CurrentBranch => self
                .versions_ui
                .store
                .branch_history(&self.versions_ui.store.current_branch)
                .into_iter()
                .cloned()
                .collect(),
            VersionsScopeFilter::AllBranches => {
                let mut all = self.versions_ui.store.commits.clone();
                all.reverse();
                all
            }
        };

        let mut restore_commit_id: Option<String> = None;
        let mut delete_branch_name: Option<String> = None;

        egui::Frame::new()
            .fill(pal.surface)
            .stroke(Stroke::new(1.0, pal.outline))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                let inner = ui.available_size();
                let sz = Vec2::new(inner.x.max(80.0), inner.y.max(80.0));
                ui.set_min_size(sz);
                ui.set_max_size(sz);

                if history.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            let (ic_r, _) =
                                ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                            paint_icon(
                                ui.painter(),
                                ic_r.center(),
                                Icon::History,
                                22.0,
                                pal.on_surface_muted,
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(if is_es {
                                    "Aún no hay versiones guardadas"
                                } else {
                                    "No saved versions yet"
                                })
                                .font(semibold(12.5))
                                .color(pal.on_surface),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(if is_es {
                                    "Escribe un mensaje arriba y pulsa \"Guardar versión\" para crear tu primer snapshot."
                                } else {
                                    "Enter a message above and click \"Save version\" to create your first snapshot."
                                })
                                .size(11.5)
                                .color(pal.on_surface_muted),
                            );
                        });
                    });
                    return;
                }

                ScrollArea::vertical()
                    .id_salt("typst_versions_history_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        let list_w = (ui.available_width() - 6.0).max(160.0);
                        ui.set_width(list_w);
                        let total = history.len();

                        for (idx, commit) in history.iter().enumerate() {
                            let is_head = head_id.as_deref() == Some(commit.id.as_str());
                            let is_expanded = self.versions_ui.expanded_commit_id.as_deref()
                                == Some(commit.id.as_str());
                            let is_confirming = self.versions_ui.confirm_restore_id.as_deref()
                                == Some(commit.id.as_str());
                            let branches_here: Vec<String> = self
                                .versions_ui
                                .store
                                .branches_at_commit(&commit.id)
                                .into_iter()
                                .map(str::to_string)
                                .collect();

                            let card_out = render_commit_card(
                                ui,
                                pal,
                                commit,
                                list_w,
                                is_head,
                                idx == 0,
                                idx + 1 == total,
                                is_expanded,
                                is_confirming,
                                &branches_here,
                                &self.versions_ui.store.current_branch,
                                is_es,
                            );

                            if card_out.toggle_expand {
                                if is_expanded {
                                    self.versions_ui.expanded_commit_id = None;
                                } else {
                                    self.versions_ui.expanded_commit_id = Some(commit.id.clone());
                                }
                                self.versions_ui.confirm_restore_id = None;
                            }
                            if card_out.request_restore {
                                self.versions_ui.confirm_restore_id = Some(commit.id.clone());
                            }
                            if card_out.cancel_restore {
                                self.versions_ui.confirm_restore_id = None;
                            }
                            if card_out.confirm_restore {
                                restore_commit_id = Some(commit.id.clone());
                            }
                            if let Some(b) = card_out.delete_branch {
                                delete_branch_name = Some(b);
                            }
                        }
                    });
            });

        if let Some(cid) = restore_commit_id {
            self.save_active_file(false);
            match self
                .store
                .restore_version_commit(&self.active_account_id, &proj_id, &cid)
            {
                Ok(restored) => {
                    self.versions_ui.confirm_restore_id = None;
                    self.reload_active_file_after_version_change();
                    self.ensure_versions_refreshed();
                    self.toast.show(
                        if is_es {
                            format!(
                                "Archivos restaurados a {} (\"{}\")",
                                restored.short_id(),
                                restored.message
                            )
                        } else {
                            format!(
                                "Files restored to {} (\"{}\")",
                                restored.short_id(),
                                restored.message
                            )
                        },
                        ToastKind::Success,
                    );
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }

        if let Some(branch_to_del) = delete_branch_name {
            match self.store.delete_version_branch(
                &self.active_account_id,
                &proj_id,
                &branch_to_del,
            ) {
                Ok(()) => {
                    self.versions_ui.invalidate();
                    self.ensure_versions_refreshed();
                    self.toast.show(
                        if is_es {
                            format!("Rama eliminada: {branch_to_del}")
                        } else {
                            format!("Branch deleted: {branch_to_del}")
                        },
                        ToastKind::Info,
                    );
                }
                Err(e) => self.toast.show(e.to_string(), ToastKind::Error),
            }
        }
    }
}

#[derive(Default)]
struct CommitCardAction {
    toggle_expand: bool,
    request_restore: bool,
    confirm_restore: bool,
    cancel_restore: bool,
    delete_branch: Option<String>,
}

#[allow(clippy::too_many_arguments)]
fn render_commit_card(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    commit: &VersionCommit,
    total_w: f32,
    is_head: bool,
    is_first: bool,
    is_last: bool,
    is_expanded: bool,
    is_confirming_restore: bool,
    branches_here: &[String],
    current_branch: &str,
    is_es: bool,
) -> CommitCardAction {
    let mut out = CommitCardAction::default();
    let rail_w = 20.0_f32;
    let card_w = (total_w - rail_w - 4.0).max(120.0);

    let row_resp = ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let rail_origin = ui.cursor().min;
        let _ = ui.allocate_exact_size(Vec2::new(rail_w, 28.0), Sense::hover());

        let (fill, border) = if is_expanded {
            (pal.surface_elevated, Stroke::new(1.0, pal.accent_border))
        } else if is_head {
            (pal.surface_card, Stroke::new(1.0, pal.accent_border))
        } else {
            (pal.surface_card, Stroke::new(1.0, pal.outline))
        };

        let frame_resp = egui::Frame::new()
            .fill(fill)
            .stroke(border)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                let inner_w = (card_w - 22.0).max(90.0);
                ui.vertical(|ui| {
                    ui.set_width(inner_w);
                    ui.spacing_mut().item_spacing.y = 5.0;

                    // Fila 1: Mensaje + Hash corto (clickeable para expandir/contraer)
                    let hdr_w = inner_w;
                    let (hdr_r, hdr_resp) =
                        ui.allocate_exact_size(Vec2::new(hdr_w, 20.0), Sense::click());
                    if hdr_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if hdr_resp.clicked() {
                        out.toggle_expand = true;
                    }

                    let hash_font = FontId::monospace(10.5);
                    let hash_gal = ui.painter().layout_no_wrap(
                        commit.short_id().to_string(),
                        hash_font,
                        pal.accent_on_soft,
                    );
                    let hash_w = hash_gal.size().x + 12.0;
                    let hash_rect = Rect::from_min_size(
                        Pos2::new(hdr_r.right() - hash_w, hdr_r.center().y - 9.0),
                        Vec2::new(hash_w, 18.0),
                    );
                    ui.painter().rect(
                        hash_rect,
                        CornerRadius::same(5),
                        pal.accent_soft,
                        Stroke::new(1.0, pal.accent_border),
                        StrokeKind::Inside,
                    );
                    ui.painter().galley(
                        Pos2::new(
                            hash_rect.center().x - hash_gal.size().x * 0.5,
                            (hash_rect.center().y - hash_gal.size().y * 0.5).round(),
                        ),
                        hash_gal,
                        pal.accent_on_soft,
                    );

                    let msg_font = semibold(12.0);
                    let max_msg_w = (hash_rect.left() - hdr_r.left() - 8.0).max(40.0);
                    let shown_msg = truncate_text_to_width(
                        ui.painter(),
                        &commit.message,
                        msg_font.clone(),
                        max_msg_w,
                    );
                    let msg_gal = ui
                        .painter()
                        .layout_no_wrap(shown_msg, msg_font, pal.on_surface);
                    ui.painter().galley(
                        Pos2::new(hdr_r.left(), (hdr_r.center().y - msg_gal.size().y * 0.5).round()),
                        msg_gal,
                        pal.on_surface,
                    );

                    // Fila 2: Badges de rama + fecha relativa + resumen +A ~M -D
                    let (added, modified, deleted) = commit.changes.iter().fold(
                        (0usize, 0usize, 0usize),
                        |(a, m, d), c| match c.kind {
                            FileChangeKind::Added => (a + 1, m, d),
                            FileChangeKind::Modified => (a, m + 1, d),
                            FileChangeKind::Deleted => (a, m, d + 1),
                        },
                    );

                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                        if is_head {
                            paint_badge(ui, "HEAD", pal.on_accent, pal.accent, pal.accent);
                        }
                        for b in branches_here {
                            let is_cur = b == current_branch;
                            paint_badge(
                                ui,
                                b,
                                if is_cur {
                                    pal.accent_on_soft
                                } else {
                                    pal.on_surface_muted
                                },
                                if is_cur {
                                    pal.accent_soft
                                } else {
                                    pal.surface_elevated
                                },
                                if is_cur {
                                    pal.accent_border
                                } else {
                                    pal.outline
                                },
                            );
                            if !is_cur && b != "main" && is_expanded {
                                let (xr, xresp) =
                                    ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                if xresp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                paint_icon(
                                    ui.painter(),
                                    xr.center(),
                                    Icon::Trash2,
                                    11.0,
                                    if xresp.hovered() {
                                        pal.red_disconnect
                                    } else {
                                        pal.on_surface_muted
                                    },
                                );
                                if xresp
                                    .on_hover_text(if is_es {
                                        "Eliminar rama"
                                    } else {
                                        "Delete branch"
                                    })
                                    .clicked()
                                {
                                    out.delete_branch = Some(b.clone());
                                }
                            }
                        }

                        let rel_time = format_relative_time(commit.created_unix, is_es);
                        ui.label(
                            RichText::new(format!("{} · {}", commit.author, rel_time))
                                .size(10.5)
                                .color(pal.on_surface_muted),
                        );

                        if added > 0 {
                            ui.label(
                                RichText::new(format!("+{added}"))
                                    .font(FontId::monospace(10.5))
                                    .color(pal.led_green),
                            );
                        }
                        if modified > 0 {
                            ui.label(
                                RichText::new(format!("~{modified}"))
                                    .font(FontId::monospace(10.5))
                                    .color(pal.amber_pause),
                            );
                        }
                        if deleted > 0 {
                            ui.label(
                                RichText::new(format!("-{deleted}"))
                                    .font(FontId::monospace(10.5))
                                    .color(pal.red_disconnect),
                            );
                        }
                    });

                    // Detalle expandido: archivos cambiados + botón Restaurar versión
                    if is_expanded {
                        paint_divider(ui, pal);

                        if commit.changes.is_empty() {
                            ui.label(
                                RichText::new(if is_es {
                                    format!("Snapshot completo ({} archivo(s))", commit.files.len())
                                } else {
                                    format!("Full snapshot ({} file(s))", commit.files.len())
                                })
                                .size(11.0)
                                .color(pal.on_surface_muted),
                            );
                        } else {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for ch in &commit.changes {
                                render_change_line(ui, pal, ch.kind, &ch.rel_path);
                            }
                            ui.spacing_mut().item_spacing.y = 6.0;
                        }

                        ui.add_space(2.0);
                        if is_confirming_restore {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    RichText::new(if is_es {
                                        "¿Sobrescribir archivos actuales con esta versión?"
                                    } else {
                                        "Overwrite current files with this version?"
                                    })
                                    .size(11.0)
                                    .color(pal.amber_pause),
                                );
                                if small_danger_btn(
                                    ui,
                                    pal,
                                    if is_es { "Sí, restaurar" } else { "Yes, restore" },
                                    98.0,
                                    24.0,
                                ) {
                                    out.confirm_restore = true;
                                }
                                if small_secondary_btn(
                                    ui,
                                    pal,
                                    if is_es { "Cancelar" } else { "Cancel" },
                                    72.0,
                                    24.0,
                                ) {
                                    out.cancel_restore = true;
                                }
                            });
                        } else {
                            ui.horizontal(|ui| {
                                if small_accent_icon_btn(
                                    ui,
                                    pal,
                                    Icon::RotateCcw,
                                    if is_es {
                                        "Restaurar esta versión"
                                    } else {
                                        "Restore this version"
                                    },
                                    156.0,
                                    26.0,
                                ) {
                                    out.request_restore = true;
                                }
                            });
                        }
                    }
                });
            });

        (rail_origin, frame_resp.response.rect)
    });

    // Pintar riel gráfico estilo Git log (línea vertical + nodo circular)
    let (rail_origin, card_rect) = row_resp.inner;
    let cx = rail_origin.x + rail_w * 0.5;
    let cy = card_rect.top() + 18.0;
    let line_col = pal.outline_variant;

    if !is_first {
        ui.painter().line_segment(
            [Pos2::new(cx, card_rect.top() - 6.0), Pos2::new(cx, cy - 5.0)],
            Stroke::new(1.5, line_col),
        );
    }
    if !is_last {
        ui.painter().line_segment(
            [
                Pos2::new(cx, cy + 5.0),
                Pos2::new(cx, card_rect.bottom() + 6.0),
            ],
            Stroke::new(1.5, line_col),
        );
    }

    if is_head {
        ui.painter().circle_filled(Pos2::new(cx, cy), 5.0, pal.accent);
        ui.painter()
            .circle_filled(Pos2::new(cx, cy), 2.0, pal.on_accent);
    } else {
        ui.painter()
            .circle_filled(Pos2::new(cx, cy), 4.0, pal.surface);
        ui.painter()
            .circle_stroke(Pos2::new(cx, cy), 4.0, Stroke::new(1.5, pal.on_surface_muted));
    }

    out
}

fn render_change_line(ui: &mut egui::Ui, pal: &ThemePalette, kind: FileChangeKind, rel_path: &str) {
    let (tag, col) = match kind {
        FileChangeKind::Added => ("+", pal.led_green),
        FileChangeKind::Modified => ("~", pal.amber_pause),
        FileChangeKind::Deleted => ("-", pal.red_disconnect),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new(tag)
                .font(FontId::monospace(11.5))
                .color(col),
        );
        let avail_w = ui.available_width().max(60.0);
        let font = FontId::monospace(11.0);
        let shown = truncate_text_to_width(ui.painter(), rel_path, font.clone(), avail_w);
        ui.label(RichText::new(shown).font(font).color(if kind == FileChangeKind::Deleted {
            pal.on_surface_muted
        } else {
            pal.on_surface_elevated
        }));
    });
}
