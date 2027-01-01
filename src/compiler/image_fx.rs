// SPDX-License-Identifier: GPL-3.0-only

//! Procesamiento no destructivo de imágenes por archivo para `StudioWorld`.
//!
//! Transforma en memoria imágenes del proyecto (`.png`, `.jpg`, `.jpeg`, `.webp`) aplicando:
//! - `RemoveWhiteBg`: convierte el fondo blanco/papel en transparencia real mediante
//!   des-premultiplicación sobre blanco (equivalente visual a *Multiply* en PDF/SVG/PNG).
//! - `Watermark`: hornea la opacidad directamente en el canal alfa (eliminando primero
//!   el fondo blanco si se activa o si la imagen no tiene canal alfa).
//!
//! El resultado se codifica como PNG y se almacena en caché por `(ruta, mtime, tamaño, regla)`
//! para que las recompilaciones en tiempo real tengan costo cero.

use crate::models::ImageFxRule;
use anyhow::{Context, Result};
use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, Rgba, RgbaImage};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use typst::foundations::Bytes;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct CacheKey {
    path: PathBuf,
    mtime_nanos: u128,
    size_bytes: u64,
    rule: ImageFxRule,
}

/// Caché en memoria compartida entre compilaciones del `TypstWorker`.
#[derive(Default)]
pub struct ImageFxCache {
    entries: Mutex<HashMap<CacheKey, Bytes>>,
}

impl ImageFxCache {
    pub fn get_or_process(&self, path: &Path, rule: &ImageFxRule) -> Result<Bytes> {
        let meta = std::fs::metadata(path)
            .with_context(|| format!("No se pudo inspeccionar '{}'", path.display()))?;
        let mtime_nanos = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let key = CacheKey {
            path: path.to_path_buf(),
            mtime_nanos,
            size_bytes: meta.len(),
            rule: rule.clone(),
        };

        if let Ok(guard) = self.entries.lock()
            && let Some(hit) = guard.get(&key)
        {
            return Ok(hit.clone());
        }

        let raw = std::fs::read(path)
            .with_context(|| format!("No se pudo leer '{}'", path.display()))?;
        let png_bytes = apply_image_fx(&raw, rule)?;
        let bytes = Bytes::new(png_bytes);

        if let Ok(mut guard) = self.entries.lock() {
            if guard.len() > 64 {
                guard.clear();
            }
            guard.insert(key, bytes.clone());
        }

        Ok(bytes)
    }
}

pub fn apply_image_fx(raw_bytes: &[u8], rule: &ImageFxRule) -> Result<Vec<u8>> {
    let img = image::load_from_memory(raw_bytes)
        .context("No se pudo decodificar la imagen")?
        .to_rgba8();

    let processed = match *rule {
        ImageFxRule::RemoveWhiteBg { threshold, trim } => {
            remove_white_bg_multiply(&img, threshold, trim)
        }
        ImageFxRule::Watermark {
            opacity_pct,
            remove_white_bg,
            threshold,
        } => bake_watermark_opacity(&img, opacity_pct, remove_white_bg, threshold),
    };

    encode_rgba_png(&processed)
}

pub fn remove_white_bg_multiply(img: &RgbaImage, threshold: u8, trim: bool) -> RgbaImage {
    let (w, h) = img.dimensions();
    let wp = (f32::from(threshold.clamp(100, 255))) / 255.0;
    let mut out = RgbaImage::new(w, h);

    for (x, y, px) in img.enumerate_pixels() {
        let [r, g, b, a_orig] = px.0;
        if a_orig == 0 {
            out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            continue;
        }

        let rn = ((f32::from(r) / 255.0) / wp).min(1.0);
        let gn = ((f32::from(g) / 255.0) / wp).min(1.0);
        let bn = ((f32::from(b) / 255.0) / wp).min(1.0);

        let alpha_ink = 1.0 - rn.min(gn).min(bn);
        if alpha_ink <= 1e-4 {
            out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            continue;
        }

        let inv_a = 1.0 / alpha_ink;
        let r_out = (((rn - (1.0 - alpha_ink)) * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        let g_out = (((gn - (1.0 - alpha_ink)) * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        let b_out = (((bn - (1.0 - alpha_ink)) * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
        let a_out = (alpha_ink * f32::from(a_orig)).round().clamp(0.0, 255.0) as u8;

        out.put_pixel(x, y, Rgba([r_out, g_out, b_out, a_out]));
    }

    if trim {
        trim_transparent_borders(&out, 2)
    } else {
        out
    }
}

pub fn bake_watermark_opacity(
    img: &RgbaImage,
    opacity_pct: u8,
    remove_white_bg: bool,
    threshold: u8,
) -> RgbaImage {
    let has_transparency = img.pixels().any(|p| p.0[3] < 255);
    let mut base = if remove_white_bg || !has_transparency {
        remove_white_bg_multiply(img, threshold, false)
    } else {
        img.clone()
    };

    let factor = f32::from(opacity_pct.min(100)) / 100.0;
    for px in base.pixels_mut() {
        px.0[3] = (f32::from(px.0[3]) * factor).round().clamp(0.0, 255.0) as u8;
    }
    base
}

fn trim_transparent_borders(img: &RgbaImage, pad: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    for (x, y, px) in img.enumerate_pixels() {
        if px.0[3] > 2 {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
            found = true;
        }
    }

    if !found {
        return img.clone();
    }

    let x0 = min_x.saturating_sub(pad);
    let y0 = min_y.saturating_sub(pad);
    let x1 = (max_x + 1 + pad).min(w);
    let y1 = (max_y + 1 + pad).min(h);
    let cw = (x1 - x0).max(1);
    let ch = (y1 - y0).max(1);

    let mut cropped = RgbaImage::new(cw, ch);
    for cy in 0..ch {
        for cx in 0..cw {
            cropped.put_pixel(cx, cy, *img.get_pixel(x0 + cx, y0 + cy));
        }
    }
    cropped
}

fn encode_rgba_png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let encoder = PngEncoder::new(&mut buf);
    encoder
        .write_image(img.as_raw(), img.width(), img.height(), ColorType::Rgba8.into())
        .context("No se pudo codificar la imagen procesada como PNG")?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_white_bg_makes_paper_transparent_and_preserves_ink() {
        let mut img = RgbaImage::from_pixel(20, 20, Rgba([248, 248, 248, 255]));
        // Tinta azul en el centro
        img.put_pixel(10, 10, Rgba([20, 50, 180, 255]));

        let res = remove_white_bg_multiply(&img, 235, true);
        // Debe recortarse alrededor del píxel central (1 + 2*2 = 5)
        assert_eq!(res.dimensions(), (5, 5));
        assert_eq!(res.get_pixel(0, 0).0[3], 0);
        let ink = res.get_pixel(2, 2).0;
        assert!(ink[3] > 200);
        assert!(ink[2] > ink[0]);
    }

    #[test]
    fn watermark_scales_alpha_channel() {
        let img = RgbaImage::from_pixel(4, 4, Rgba([237, 28, 37, 255]));
        let res = bake_watermark_opacity(&img, 10, false, 245);
        let px = res.get_pixel(0, 0).0;
        assert!(px[3] >= 20 && px[3] <= 30);
    }
}
