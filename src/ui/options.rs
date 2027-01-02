// SPDX-License-Identifier: GPL-3.0-only

use super::{OptionsTab, TypstStudioApp};
use crate::config::{AppConfig, TypstEngine};
use eframe::egui;
use egui::{CornerRadius, FontId, Margin, RichText, Stroke};
use studio_ui::{
    options_section_header, render_appearance_section_localized, render_language_setting_row,
    render_options_viewport, semibold,
    widgets::{accent_radio, paint_divider, small_accent_icon_btn, small_secondary_btn},
    Icon, OptionsTabItem, StudioLang, ThemePalette, UpdateInstallMode, STUDIO_UI_VERSION,
};

impl TypstStudioApp {
    pub(crate) fn render_options_window(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let is_es = self.config.lang == StudioLang::Es;
        let opt_tabs = [
            OptionsTabItem {
                id: OptionsTab::Appearance,
                icon: Icon::Palette,
                label: if is_es { "Apariencia" } else { "Appearance" },
            },
            OptionsTabItem {
                id: OptionsTab::Settings,
                icon: Icon::Settings,
                label: if is_es { "Configuración" } else { "Settings" },
            },
            OptionsTabItem {
                id: OptionsTab::About,
                icon: Icon::Info,
                label: if is_es { "Acerca de" } else { "About" },
            },
        ];

        let mut pending_recompile = false;
        let mut pending_switch_root: Option<std::path::PathBuf> = None;

        let sidebar_toggled = render_options_viewport(
            ctx,
            pal,
            "typst_studio_options",
            if is_es {
                "Opciones · Typst Studio"
            } else {
                "Options · Typst Studio"
            },
            &mut self.options_win,
            &opt_tabs,
            &mut self.options_tab,
            |ui, pal, tab| match tab {
                OptionsTab::Appearance => {
                    if render_appearance_section_localized(
                        ui,
                        pal,
                        &mut self.config.theme,
                        self.config.lang,
                    ) {
                        self.config.save();
                    }
                    ui.add_space(6.0);
                    paint_divider(ui, pal);
                    ui.add_space(4.0);
                    if render_language_setting_row(ui, pal, &mut self.config.lang) {
                        self.config.save();
                    }
                }
                OptionsTab::Settings => {
                    options_section_header(
                        ui,
                        pal,
                        if is_es {
                            "MOTOR DE COMPILACIÓN TYPST"
                        } else {
                            "TYPST COMPILER ENGINE"
                        },
                    );
                    ui.label(
                        RichText::new(if is_es {
                            "Ambos motores están embebidos en el ejecutable y puedes alternar en vivo sin reiniciar."
                        } else {
                            "Both engines are embedded in the binary and you can switch live without restarting."
                        })
                        .size(11.5)
                        .color(pal.on_surface_muted),
                    );
                    ui.add_space(6.0);
                    let engines = [
                        (
                            TypstEngine::Official,
                            if is_es {
                                "Typst oficial (0.15.1)"
                            } else {
                                "Official Typst (0.15.1)"
                            },
                        ),
                        (
                            TypstEngine::Fork,
                            "Typst Fork (HectorZaGa · image-blend-modes)",
                        ),
                    ];
                    for (engine, lbl) in engines {
                        if accent_radio(ui, pal, self.config.typst_engine == engine, lbl).clicked()
                            && self.config.typst_engine != engine
                        {
                            self.config.typst_engine = engine;
                            self.config.save();
                            if self.active_project_id.is_some() {
                                pending_recompile = true;
                            }
                        }
                    }

                    ui.add_space(12.0);
                    paint_divider(ui, pal);
                    ui.add_space(10.0);

                    options_section_header(
                        ui,
                        pal,
                        if is_es {
                            "UBICACIÓN DE PROYECTOS"
                        } else {
                            "PROJECTS LOCATION"
                        },
                    );
                    ui.label(
                        RichText::new(if is_es {
                            "Carpeta raíz donde se organizan tus usuarios/teams, proyectos y su historial de versiones (versions/). Por defecto en instalaciones nuevas: Documentos\\Typst Studio."
                        } else {
                            "Root folder where your users/teams, projects and version history (versions/) are stored. Default for new installs: Documents\\Typst Studio."
                        })
                        .size(11.5)
                        .color(pal.on_surface_muted),
                    );
                    ui.add_space(6.0);

                    let current_path_str = self.store.root().display().to_string();
                    egui::Frame::new()
                        .fill(pal.surface)
                        .stroke(Stroke::new(1.0, pal.outline))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(&current_path_str)
                                    .font(FontId::monospace(11.5))
                                    .color(pal.on_surface),
                            );
                        });
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if small_accent_icon_btn(
                            ui,
                            pal,
                            Icon::FolderOpen,
                            if is_es {
                                "Cambiar carpeta..."
                            } else {
                                "Change folder..."
                            },
                            146.0,
                            28.0,
                        ) && let Some(dir) = rfd::FileDialog::new()
                            .set_title(if is_es {
                                "Seleccionar carpeta para proyectos de Typst Studio"
                            } else {
                                "Select folder for Typst Studio projects"
                            })
                            .pick_folder()
                        {
                            self.config.projects_dir = Some(dir.display().to_string());
                            self.config.save();
                            pending_switch_root = Some(dir);
                        }

                        if small_secondary_btn(
                            ui,
                            pal,
                            if is_es {
                                "Usar Documentos"
                            } else {
                                "Use Documents"
                            },
                            132.0,
                            28.0,
                        ) {
                            let def = AppConfig::default_projects_dir();
                            self.config.projects_dir = Some(def.display().to_string());
                            self.config.save();
                            pending_switch_root = Some(def);
                        }
                    });
                }
                OptionsTab::About => {
                    options_section_header(ui, pal, if is_es { "ACERCA DE" } else { "ABOUT" });
                    ui.label(
                        RichText::new(format!(
                            "Typst Studio v{} (studio-ui v{STUDIO_UI_VERSION})",
                            env!("CARGO_PKG_VERSION")
                        ))
                        .font(semibold(13.5))
                        .color(pal.on_surface),
                    );
                    ui.label(
                        RichText::new(if is_es {
                            "Editor nativo de Typst en tiempo real con compilador embebido, proyectos multifichero y exportación directa. Desarrollado por HeroZaGa Studios."
                        } else {
                            "Native real-time Typst editor with embedded compiler, multi-file projects and direct export. Built by HeroZaGa Studios."
                        })
                        .size(12.0)
                        .color(pal.on_surface_muted),
                    );
                    ui.add_space(10.0);
                    paint_divider(ui, pal);
                    ui.add_space(8.0);
                    self.updater
                        .render_about_update_row(ui, ctx, pal, self.config.lang);
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(if is_es {
                            "Modo de actualización:"
                        } else {
                            "Update mode:"
                        })
                        .size(12.0)
                        .color(pal.on_surface_muted),
                    );
                    ui.add_space(4.0);
                    let modes = [
                        (
                            UpdateInstallMode::BackgroundOnExit,
                            if is_es {
                                "Segundo plano · instalar al cerrar"
                            } else {
                                "Background · install on exit"
                            },
                        ),
                        (
                            UpdateInstallMode::StartupSplash,
                            if is_es {
                                "Al iniciar · barra de progreso antes de abrir"
                            } else {
                                "On startup · progress splash before opening"
                            },
                        ),
                        (
                            UpdateInstallMode::Interactive,
                            if is_es {
                                "Manual · preguntar antes de descargar"
                            } else {
                                "Manual · ask before downloading"
                            },
                        ),
                    ];
                    for (mode, lbl) in modes {
                        if accent_radio(ui, pal, self.config.update_install_mode == mode, lbl)
                            .clicked()
                        {
                            self.config.update_install_mode = mode;
                            self.updater.set_install_mode(mode);
                            self.config.save();
                        }
                    }
                }
            },
        );
        if sidebar_toggled {
            self.config.options_sidebar_compact = self.options_win.sidebar_compact;
            self.config.save();
        }
        if let Some(new_root) = pending_switch_root {
            self.switch_projects_root(new_root);
        } else if pending_recompile {
            self.schedule_compile(true);
        }
    }
}
