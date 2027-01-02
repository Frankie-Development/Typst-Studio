// SPDX-License-Identifier: GPL-3.0-only

#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

mod compiler;
mod config;
mod models;
mod storage;
mod ui;

include!(concat!(env!("OUT_DIR"), "/studio_icons.rs"));

use config::AppConfig;
use studio_ui::{install_crash_handlers, studio_viewport_builder_with_placement};

pub const APP_TITLE: &str = "Typst Studio";

fn main() -> eframe::Result<()> {
    install_crash_handlers("TypstStudio");

    let cfg = AppConfig::load();
    let mut vp = studio_viewport_builder_with_placement(
        APP_TITLE,
        [1240.0, 780.0],
        [860.0, 560.0],
        &cfg.window,
    )
    .with_resizable(true);
    if let Some(icon) = APP_ICONS.and_then(|set| set.window_icon_data()) {
        vp = vp.with_icon(icon);
    }

    let mut native_options = eframe::NativeOptions {
        viewport: vp,
        centered: !cfg.window.has_position(),
        ..Default::default()
    };
    native_options.glow_options.vsync = false;

    eframe::run_native(
        APP_TITLE,
        native_options,
        Box::new(|cc| Ok(Box::new(ui::TypstStudioApp::new(cc)))),
    )
}
