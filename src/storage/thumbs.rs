// SPDX-License-Identifier: GPL-3.0-only

#![allow(dead_code)]

use anyhow::{Context, Result};
use egui::{ColorImage, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::Path;
use std::time::UNIX_EPOCH;

struct CachedThumb {
    mtime_secs: u64,
    texture: Option<TextureHandle>,
}

/// Caché de miniaturas (`thumb.png`) para tarjetas de proyectos y plantillas.
/// Invalida automáticamente la textura cuando cambia la fecha de modificación en disco.
#[derive(Default)]
pub struct ThumbnailCache {
    entries: HashMap<String, CachedThumb>,
}

impl ThumbnailCache {
    pub fn get_or_load(
        &mut self,
        ctx: &egui::Context,
        key: &str,
        path: &Path,
    ) -> Option<&TextureHandle> {
        let mtime_secs = file_mtime_secs(path)?;

        let needs_reload = match self.entries.get(key) {
            Some(cached) => cached.mtime_secs != mtime_secs,
            None => true,
        };

        if needs_reload {
            let tex = load_color_image_from_png(path).map(|img| {
                ctx.load_texture(format!("thumb_{key}"), img, TextureOptions::LINEAR)
            });
            self.entries.insert(
                key.to_string(),
                CachedThumb {
                    mtime_secs,
                    texture: tex,
                },
            );
        }

        self.entries.get(key).and_then(|c| c.texture.as_ref())
    }

    pub fn invalidate(&mut self, key: &str) {
        self.entries.remove(key);
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

pub fn write_thumbnail_png(path: &Path, png_bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("No se pudo crear el directorio '{}'", parent.display()))?;
    }
    std::fs::write(path, png_bytes)
        .with_context(|| format!("No se pudo guardar la miniatura en '{}'", path.display()))?;
    Ok(())
}

pub fn load_color_image_from_png(path: &Path) -> Option<ColorImage> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    if size[0] == 0 || size[1] == 0 {
        return None;
    }
    Some(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

fn file_mtime_secs(path: &Path) -> Option<u64> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta.modified().ok()?;
    mtime
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}
