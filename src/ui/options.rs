// SPDX-License-Identifier: GPL-3.0-only

use super::{OptionsTab, TypstStudioApp};
use eframe::egui;
use egui::{Align, Layout, RichText};
use studio_ui::{
    options_section_header, render_appearance_section_localized, render_options_viewport, semibold,
    widgets::{accent_radio, paint_divider},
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
                id: OptionsTab::About,
                icon: Icon::Info,
                label: if is_es { "Acerca de" } else { "About" },
            },
        ];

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
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if is_es { "Idioma:" } else { "Language:" })
                                .size(12.5)
                                .color(pal.on_surface_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if accent_radio(
                                ui,
                                pal,
                                self.config.lang == StudioLang::En,
                                "English",
                            )
                            .clicked()
                            {
                                self.config.lang = StudioLang::En;
                                self.config.save();
                            }
                            ui.add_space(8.0);
                            if accent_radio(
                                ui,
                                pal,
                                self.config.lang == StudioLang::Es,
                                "Español",
                            )
                            .clicked()
                            {
                                self.config.lang = StudioLang::Es;
                                self.config.save();
                            }
                        });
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
                                "Segundo plano · instalar al cerrar (tipo VS Code)"
                            } else {
                                "Background · install on exit (VS Code style)"
                            },
                        ),
                        (
                            UpdateInstallMode::StartupSplash,
                            if is_es {
                                "Al iniciar · barra de progreso antes de abrir (tipo Steam)"
                            } else {
                                "On startup · progress splash before opening (Steam style)"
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
    }
}
