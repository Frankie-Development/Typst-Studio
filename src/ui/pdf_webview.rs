// SPDX-License-Identifier: GPL-3.0-only

//! Visor vectorial WebView2 (SVG nativo) para la vista previa de Typst Studio,
//! modelado sobre el visor vectorial de RenderCV Studio:
//! - Renderizado SVG 100% vectorial y nítido a cualquier nivel de zoom (25% – 400%).
//! - `Ctrl+Rueda`: zoom alrededor del cursor sincronizado con la barra de herramientas.
//! - `Shift+Rueda`: desplazamiento horizontal.
//! - `Espacio + arrastrar` (o botón central): paneo libre.
//! - Modo página oscura mediante filtro CSS preservando imágenes embebidas.
//! - Reenvío de atajos `Ctrl+Z`, `Ctrl+Shift+Z`, `Ctrl+Y`, `Ctrl+S`, `Ctrl+P` al editor
//!   para que funcionen incluso después de interactuar con la vista previa.
//! - Aviso (toast) sincronizado dentro del propio DOM para no quedar oculto tras el WebView2.

use egui::{Color32, Rect};

#[derive(Clone, Debug)]
pub enum WebViewEvent {
    PreviewInteracted,
    ZoomChanged(f32),
    Undo,
    Redo,
    Save,
    Find,
    ToggleProjects,
}

#[cfg(windows)]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

#[cfg(windows)]
use wry::{
    dpi::{PhysicalPosition, PhysicalSize, Position, Size},
    Rect as WryRect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
};

#[cfg(windows)]
pub struct PreviewWebViewHost {
    web_context: Option<WebContext>,
    webview: Option<WebView>,
    init_failed: bool,
    dom_ready: Arc<AtomicBool>,
    last_svg_seq: u64,
    last_bounds: Option<(i32, i32, u32, u32)>,
    last_visible: bool,
    last_theme: Option<(Color32, Color32)>,
    last_zoom: f32,
    last_fit_mode: studio_ui::widgets::ZoomFitMode,
    last_page_mode: studio_ui::widgets::DocumentPreviewMode,
    last_toast: Option<(String, Color32, Color32, Color32)>,
    last_egui_focused: Option<egui::Id>,
    events: Arc<Mutex<Vec<WebViewEvent>>>,
}

#[cfg(windows)]
impl Default for PreviewWebViewHost {
    fn default() -> Self {
        Self {
            web_context: None,
            webview: None,
            init_failed: false,
            dom_ready: Arc::new(AtomicBool::new(false)),
            last_svg_seq: 0,
            last_bounds: None,
            last_visible: false,
            last_theme: None,
            last_zoom: 1.0,
            last_fit_mode: studio_ui::widgets::ZoomFitMode::FitWidth,
            last_page_mode: studio_ui::widgets::DocumentPreviewMode::Light,
            last_toast: None,
            last_egui_focused: None,
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

#[cfg(windows)]
impl PreviewWebViewHost {
    pub fn init_failed(&self) -> bool {
        self.init_failed
    }

    pub fn is_svg_visible(&self) -> bool {
        self.webview.is_some() && self.last_visible
    }

    pub fn drain_events(&mut self) -> Vec<WebViewEvent> {
        if let Ok(mut guard) = self.events.lock() {
            std::mem::take(&mut *guard)
        } else {
            Vec::new()
        }
    }

    pub fn apply_theme_now(&mut self, bg: Color32, outline: Color32) {
        if self.last_theme == Some((bg, outline)) || !self.dom_ready.load(Ordering::Acquire) {
            return;
        }
        if let Some(wv) = &self.webview {
            let _ = wv.set_background_color((bg.r(), bg.g(), bg.b(), 255));
            let bg_hex = format!("#{:02X}{:02X}{:02X}", bg.r(), bg.g(), bg.b());
            let bd_hex = format!("#{:02X}{:02X}{:02X}", outline.r(), outline.g(), outline.b());
            let _ = wv.evaluate_script(&format!(
                "if(window.__setTheme)window.__setTheme('{bg_hex}','{bd_hex}');"
            ));
            self.last_theme = Some((bg, outline));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn sync(
        &mut self,
        frame: &eframe::Frame,
        ctx: &egui::Context,
        visible: bool,
        logical_rect: Option<Rect>,
        svgs: &[String],
        svg_seq: u64,
        bg: Color32,
        outline: Color32,
        zoom: f32,
        fit_mode: studio_ui::widgets::ZoomFitMode,
        page_mode: studio_ui::widgets::DocumentPreviewMode,
    ) {
        if self.init_failed {
            return;
        }

        let Some(rect) = logical_rect else {
            self.set_hidden();
            return;
        };

        if !visible
            || svgs.is_empty()
            || !rect.is_positive()
            || rect.width() < 20.0
            || rect.height() < 20.0
        {
            self.set_hidden();
            return;
        }

        let ppp = ctx.pixels_per_point().max(1.0);
        let px_x = (rect.min.x * ppp).round() as i32;
        let px_y = (rect.min.y * ppp).round() as i32;
        let px_w = (rect.width() * ppp).round().max(1.0) as u32;
        let px_h = (rect.height() * ppp).round().max(1.0) as u32;
        let bounds_tuple = (px_x, px_y, px_w, px_h);

        let wry_rect = WryRect {
            position: Position::Physical(PhysicalPosition::new(px_x, px_y)),
            size: Size::Physical(PhysicalSize::new(px_w, px_h)),
        };

        if self.webview.is_none() {
            let data_dir = std::env::temp_dir().join("typst_studio_webview2");
            let _ = std::fs::create_dir_all(&data_dir);
            if self.web_context.is_none() {
                self.web_context = Some(WebContext::new(Some(data_dir)));
            }
            let wc = self.web_context.as_mut().unwrap();

            let events_sink = Arc::clone(&self.events);
            let dom_ready_flag = Arc::clone(&self.dom_ready);
            dom_ready_flag.store(false, Ordering::Release);
            let repainter = ctx.clone();
            // Pasar HTML vacío (sin SVGs embebidos) para no superar jamás el límite de 2 MB
            // de `NavigateToString` en WebView2 cuando el documento contiene imágenes Base64.
            // Además, iniciar con `with_visible(false)` evita que un fallo en `build_as_child`
            // deje un HWND hijo visible zombi superpuesto a egui (bug de `wry` 0.58).
            let html = build_viewer_html(bg, outline, zoom, fit_mode, page_mode);

            let builder = WebViewBuilder::new_with_web_context(wc)
                .with_bounds(wry_rect)
                .with_visible(false)
                .with_focused(false)
                .with_devtools(false)
                .with_default_context_menus(false)
                .with_background_color((bg.r(), bg.g(), bg.b(), 255))
                .with_ipc_handler(move |req| {
                    let body = req.body();
                    if body == "cmd:ready" {
                        dom_ready_flag.store(true, Ordering::Release);
                        repainter.request_repaint_of(egui::ViewportId::ROOT);
                        return;
                    }
                    let ev = if let Some(rest) = body.strip_prefix("zoom:") {
                        rest.parse::<f32>().ok().map(WebViewEvent::ZoomChanged)
                    } else {
                        match body.as_str() {
                            "cmd:preview_focus" => Some(WebViewEvent::PreviewInteracted),
                            "cmd:undo" => Some(WebViewEvent::Undo),
                            "cmd:redo" => Some(WebViewEvent::Redo),
                            "cmd:save" => Some(WebViewEvent::Save),
                            "cmd:find" => Some(WebViewEvent::Find),
                            "cmd:projects" => Some(WebViewEvent::ToggleProjects),
                            _ => None,
                        }
                    };
                    if let Some(ev) = ev {
                        if let Ok(mut guard) = events_sink.lock() {
                            guard.push(ev);
                        }
                        repainter.request_repaint_of(egui::ViewportId::ROOT);
                    }
                })
                .with_html(html);

            match builder.build_as_child(frame) {
                Ok(wv) => {
                    let _ = wv.set_visible(true);
                    let _ = wv.focus_parent();
                    self.webview = Some(wv);
                    // Dejar `last_svg_seq = 0` para inyectar los SVGs en cuanto llegue `cmd:ready`.
                    self.last_svg_seq = 0;
                    self.last_bounds = Some(bounds_tuple);
                    self.last_visible = true;
                    self.last_theme = Some((bg, outline));
                    self.last_zoom = zoom;
                    self.last_fit_mode = fit_mode;
                    self.last_page_mode = page_mode;
                }
                Err(err) => {
                    eprintln!("[pdf_webview] WebView2 build_as_child falló: {err}");
                    self.init_failed = true;
                }
            }
            return;
        }

        if let Some(wv) = &self.webview {
            let is_ready = self.dom_ready.load(Ordering::Acquire);

            if self.last_bounds != Some(bounds_tuple) {
                let _ = wv.set_bounds(wry_rect);
                self.last_bounds = Some(bounds_tuple);
            }

            if is_ready && self.last_theme != Some((bg, outline)) {
                let _ = wv.set_background_color((bg.r(), bg.g(), bg.b(), 255));
                let bg_hex = format!("#{:02X}{:02X}{:02X}", bg.r(), bg.g(), bg.b());
                let bd_hex = format!("#{:02X}{:02X}{:02X}", outline.r(), outline.g(), outline.b());
                let _ = wv.evaluate_script(&format!(
                    "if(window.__setTheme)window.__setTheme('{bg_hex}','{bd_hex}');"
                ));
                self.last_theme = Some((bg, outline));
            }

            if is_ready && self.last_svg_seq != svg_seq {
                let _ = wv.evaluate_script(&format!(
                    "if(window.__beginPages)window.__beginPages({});",
                    svgs.len()
                ));
                for (idx, svg) in svgs.iter().enumerate() {
                    if let Ok(json) = serde_json::to_string(svg) {
                        let _ = wv.evaluate_script(&format!(
                            "if(window.__setPage)window.__setPage({idx},{json});"
                        ));
                    }
                }
                let _ = wv.evaluate_script("if(window.__endPages)window.__endPages();");
                self.last_svg_seq = svg_seq;
            }

            if is_ready && (self.last_fit_mode != fit_mode || (self.last_zoom - zoom).abs() > 0.005) {
                let fit_str = match fit_mode {
                    studio_ui::widgets::ZoomFitMode::FitWidth => "width",
                    studio_ui::widgets::ZoomFitMode::FitHeight => "height",
                    studio_ui::widgets::ZoomFitMode::Custom => "custom",
                };
                let _ = wv.evaluate_script(&format!(
                    "if(window.__setZoom)window.__setZoom({:.4},'{fit_str}');",
                    zoom.clamp(0.25, 4.0)
                ));
                self.last_zoom = zoom;
                self.last_fit_mode = fit_mode;
            }

            if is_ready && self.last_page_mode != page_mode {
                let mode_str = match page_mode {
                    studio_ui::widgets::DocumentPreviewMode::Light => "light",
                    studio_ui::widgets::DocumentPreviewMode::Dark => "dark",
                    studio_ui::widgets::DocumentPreviewMode::Invert => "invert",
                };
                let _ = wv.evaluate_script(&format!(
                    "if(window.__setPageMode)window.__setPageMode('{mode_str}');"
                ));
                self.last_page_mode = page_mode;
            }

            if !self.last_visible {
                let _ = wv.set_visible(true);
                self.last_visible = true;
            }

            // Devolver foco de teclado al HWND padre (egui) solo cuando el usuario hace clic
            // fuera del WebView o cuando un nuevo widget de egui toma foco (evita robar foco
            // al hacer clic sobre la vista previa para usar Espacio + arrastrar).
            let clicked_outside_wv = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !rect.contains(p))
            });
            let cur_egui_focused = ctx.memory(|m| m.focused());
            let egui_gained_focus =
                cur_egui_focused.is_some() && cur_egui_focused != self.last_egui_focused;
            if clicked_outside_wv || egui_gained_focus {
                let _ = wv.focus_parent();
            }
            self.last_egui_focused = cur_egui_focused;
        }
    }

    pub fn sync_toast(&mut self, toast: Option<(&str, Color32, Color32, Color32)>) {
        if !self.is_svg_visible() || !self.dom_ready.load(Ordering::Acquire) {
            return;
        }
        let next = toast.map(|(msg, bg, border, fg)| (msg.to_string(), bg, border, fg));
        if self.last_toast == next {
            return;
        }
        if let Some(wv) = &self.webview {
            match &next {
                Some((msg, bg, border, fg)) => {
                    let msg_json =
                        serde_json::to_string(msg).unwrap_or_else(|_| "\"\"".to_string());
                    let bg_hex = format!("#{:02X}{:02X}{:02X}", bg.r(), bg.g(), bg.b());
                    let bd_hex = format!("#{:02X}{:02X}{:02X}", border.r(), border.g(), border.b());
                    let fg_hex = format!("#{:02X}{:02X}{:02X}", fg.r(), fg.g(), fg.b());
                    let _ = wv.evaluate_script(&format!(
                        "if(window.__setToast)window.__setToast({msg_json},'{bg_hex}','{bd_hex}','{fg_hex}');"
                    ));
                }
                None => {
                    let _ = wv.evaluate_script("if(window.__setToast)window.__setToast(null);");
                }
            }
            self.last_toast = next;
        }
    }

    fn set_hidden(&mut self) {
        if let Some(wv) = &self.webview
            && self.last_visible {
                let _ = wv.set_visible(false);
                let _ = wv.focus_parent();
                self.last_visible = false;
            }
    }
}

#[cfg(windows)]
fn build_viewer_html(
    bg: Color32,
    outline: Color32,
    zoom: f32,
    fit_mode: studio_ui::widgets::ZoomFitMode,
    page_mode: studio_ui::widgets::DocumentPreviewMode,
) -> String {
    let bg_hex = format!("#{:02X}{:02X}{:02X}", bg.r(), bg.g(), bg.b());
    let bd_hex = format!("#{:02X}{:02X}{:02X}", outline.r(), outline.g(), outline.b());
    let fit_str = match fit_mode {
        studio_ui::widgets::ZoomFitMode::FitWidth => "width",
        studio_ui::widgets::ZoomFitMode::FitHeight => "height",
        studio_ui::widgets::ZoomFitMode::Custom => "custom",
    };
    let dark_cls = match page_mode {
        studio_ui::widgets::DocumentPreviewMode::Light => "",
        studio_ui::widgets::DocumentPreviewMode::Dark => "dark-page",
        studio_ui::widgets::DocumentPreviewMode::Invert => "invert-page",
    };
    let z = zoom.clamp(0.25, 4.0);

    format!(
        r#"<!DOCTYPE html>
<html>
<head>
<meta charset="utf-8">
<style>
  :root {{
    --bg: {bg_hex};
    --border: {bd_hex};
  }}
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  html, body {{
    width: 100%;
    height: 100%;
    overflow: hidden;
    background: var(--bg);
    user-select: text;
  }}
  #viewport {{
    width: 100%;
    height: 100%;
    overflow: auto;
    padding: 12px;
    background: var(--bg);
    cursor: grab;
    user-select: none;
  }}
  #viewport.grab {{ cursor: grab; user-select: none; }}
  #viewport.grabbing {{ cursor: grabbing; user-select: none; }}
  #viewport::-webkit-scrollbar {{ width: 8px; height: 8px; }}
  #viewport::-webkit-scrollbar-track {{ background: transparent; }}
  #viewport::-webkit-scrollbar-corner {{ background: transparent; }}
  #viewport::-webkit-scrollbar-thumb {{
    background: rgba(140, 140, 140, 0.38);
    border-radius: 4px;
  }}
  #viewport::-webkit-scrollbar-thumb:hover {{
    background: rgba(140, 140, 140, 0.62);
  }}
  #pages {{
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    min-width: fit-content;
    width: 100%;
  }}
  .page {{
    background: #ffffff;
    border-radius: 4px;
    border: 1px solid var(--border);
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.22);
    overflow: hidden;
    flex-shrink: 0;
  }}
  .page > svg {{
    display: block;
    width: 100%;
    height: auto;
  }}
  #pages.dark-page .page,
  #pages.invert-page .page {{
    background: #080808;
  }}
  #pages.dark-page .page > svg,
  #pages.invert-page .page > svg {{
    background: #ffffff;
    filter: invert(0.95) hue-rotate(180deg) contrast(1.04);
  }}
  #pages.dark-page .page > svg image,
  #pages.dark-page .page img {{
    filter: invert(1) hue-rotate(180deg);
  }}
  #ts-toast {{
    position: fixed;
    right: 18px;
    bottom: 18px;
    max-width: min(340px, calc(100% - 36px));
    padding: 8px 12px;
    border-radius: 8px;
    border: 1px solid transparent;
    font-family: "Segoe UI", system-ui, -apple-system, sans-serif;
    font-size: 12px;
    line-height: 1.38;
    word-break: break-word;
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.28);
    pointer-events: none;
    user-select: none;
    z-index: 9999;
    display: none;
  }}
</style>
</head>
<body>
<div id="viewport" tabindex="-1"><div id="pages" class="{dark_cls}"></div></div>
<div id="ts-toast"></div>
<script>
(function() {{
  const vp = document.getElementById('viewport');
  const pagesEl = document.getElementById('pages');
  const toastEl = document.getElementById('ts-toast');
  let zoom = {z:.4};
  let fitMode = '{fit_str}';

  function getFirstPageAspect() {{
    const svg = pagesEl.querySelector('.page > svg');
    if (svg) {{
      const vb = svg.getAttribute('viewBox');
      if (vb) {{
        const parts = vb.trim().split(/[\s,]+/).map(Number);
        if (parts.length === 4 && parts[2] > 0 && parts[3] > 0) {{
          return parts[3] / parts[2];
        }}
      }}
      const wAttr = parseFloat(svg.getAttribute('width') || '0');
      const hAttr = parseFloat(svg.getAttribute('height') || '0');
      if (wAttr > 0 && hAttr > 0) return hAttr / wAttr;
    }}
    return 1.414;
  }}

  function calcPageWidth() {{
    const base = Math.max(200, vp.clientWidth - 28);
    if (fitMode === 'width') return base;
    if (fitMode === 'height') {{
      const availH = Math.max(160, vp.clientHeight - 28);
      return Math.max(120, Math.round(availH / getFirstPageAspect()));
    }}
    return Math.round(base * zoom);
  }}

  function applyPageSizes(anchorClientX, anchorClientY, oldW) {{
    const newW = calcPageWidth();
    const children = pagesEl.children;
    for (let i = 0; i < children.length; i++) {{
      children[i].style.width = newW + 'px';
    }}
    if (oldW && oldW > 0 && anchorClientX !== undefined) {{
      const ratio = newW / oldW;
      const rect = vp.getBoundingClientRect();
      const relX = anchorClientX - rect.left;
      const relY = anchorClientY - rect.top;
      vp.scrollLeft = Math.max(0, (vp.scrollLeft + relX) * ratio - relX);
      vp.scrollTop = Math.max(0, (vp.scrollTop + relY) * ratio - relY);
    }}
  }}

  window.__setTheme = function(bg, border) {{
    document.documentElement.style.setProperty('--bg', bg);
    document.documentElement.style.setProperty('--border', border);
    document.documentElement.style.background = bg;
    document.body.style.background = bg;
    vp.style.background = bg;
  }};

  window.__setZoom = function(z, mode) {{
    const oldW = calcPageWidth();
    zoom = Math.max(0.25, Math.min(4.0, z));
    fitMode = (mode === 'width' || mode === 'height') ? mode : 'custom';
    const rect = vp.getBoundingClientRect();
    applyPageSizes(rect.left + rect.width * 0.5, rect.top + rect.height * 0.5, oldW);
  }};

  window.__setPageMode = function(mode) {{
    pagesEl.classList.toggle('dark-page', mode === 'dark');
    pagesEl.classList.toggle('invert-page', mode === 'invert');
  }};

  let pendingScrollLeft = 0;
  let pendingScrollTop = 0;

  window.__beginPages = function(count) {{
    pendingScrollLeft = vp.scrollLeft;
    pendingScrollTop = vp.scrollTop;
    while (pagesEl.children.length > count) {{
      pagesEl.removeChild(pagesEl.lastChild);
    }}
  }};

  window.__setPage = function(i, svg) {{
    const pw = calcPageWidth();
    let div = pagesEl.children[i];
    if (!div) {{
      div = document.createElement('div');
      div.className = 'page';
      pagesEl.appendChild(div);
    }}
    div.style.width = pw + 'px';
    if (div.innerHTML !== svg) {{
      div.innerHTML = svg;
    }}
  }};

  window.__endPages = function() {{
    if (fitMode !== 'custom') applyPageSizes();
    vp.scrollLeft = pendingScrollLeft;
    vp.scrollTop = pendingScrollTop;
  }};

  window.__setPages = function(svgs) {{
    window.__beginPages(svgs.length);
    for (let i = 0; i < svgs.length; i++) {{
      window.__setPage(i, svgs[i]);
    }}
    window.__endPages();
  }};

  // Bloquear menú contextual nativo del navegador en la vista previa
  window.addEventListener('contextmenu', function(e) {{
    e.preventDefault();
  }}, {{ capture: true }});

  // Ctrl+Wheel = zoom alrededor del cursor; Shift+Wheel = scroll horizontal
  vp.addEventListener('wheel', function(e) {{
    if (e.ctrlKey || e.metaKey) {{
      e.preventDefault();
      const oldW = calcPageWidth();
      if (fitMode !== 'custom') {{
        const base = Math.max(200, vp.clientWidth - 28);
        zoom = Math.max(0.25, Math.min(4.0, oldW / base));
        fitMode = 'custom';
      }}
      const factor = e.deltaY < 0 ? 1.12 : (1 / 1.12);
      zoom = Math.max(0.25, Math.min(4.0, zoom * factor));
      applyPageSizes(e.clientX, e.clientY, oldW);
      if (window.ipc) {{
        window.ipc.postMessage('zoom:' + zoom.toFixed(4));
      }}
    }} else if (e.shiftKey) {{
      e.preventDefault();
      const delta = Math.abs(e.deltaX) > 0.5 ? e.deltaX : e.deltaY;
      vp.scrollLeft += delta;
    }}
  }}, {{ passive: false }});

  // Navegación con cursor de manito por defecto (arrastrar con botón izquierdo, Espacio + arrastrar o botón central)
  // + Reenvío de Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y / Ctrl+S / Ctrl+P al editor
  let spaceDown = false;
  let dragging = false;
  let lastX = 0, lastY = 0;

  window.addEventListener('keydown', function(e) {{
    if (e.code === 'Space' || e.key === ' ') {{
      e.preventDefault();
      if (!e.repeat) {{
        spaceDown = true;
        if (!dragging) vp.classList.add('grab');
      }}
      return;
    }}
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey) {{
      const k = (e.key || '').toLowerCase();
      if (k === 'z' && e.shiftKey) {{
        e.preventDefault();
        if (window.ipc) window.ipc.postMessage('cmd:redo');
        return;
      }}
      if (k === 'y' && !e.shiftKey) {{
        e.preventDefault();
        if (window.ipc) window.ipc.postMessage('cmd:redo');
        return;
      }}
      if (k === 'z' && !e.shiftKey) {{
        e.preventDefault();
        if (window.ipc) window.ipc.postMessage('cmd:undo');
        return;
      }}
      if (k === 's') {{
        e.preventDefault();
        if (window.ipc) window.ipc.postMessage('cmd:save');
        return;
      }}
      if (k === 'f') {{
        e.preventDefault();
        if (window.ipc) window.ipc.postMessage('cmd:find');
        return;
      }}
      if (k === 'p') {{
        e.preventDefault();
        if (window.ipc) window.ipc.postMessage('cmd:projects');
        return;
      }}
    }}
  }}, {{ capture: true }});

  window.addEventListener('keyup', function(e) {{
    if (e.code === 'Space' || e.key === ' ') {{
      e.preventDefault();
      spaceDown = false;
    }}
  }}, {{ capture: true }});

  window.addEventListener('blur', function() {{
    spaceDown = false;
    dragging = false;
    vp.classList.remove('grabbing');
  }});

  vp.addEventListener('mousedown', function(e) {{
    vp.focus({{ preventScroll: true }});
    if (window.ipc) window.ipc.postMessage('cmd:preview_focus');
    if (e.button === 0 || e.button === 1) {{
      e.preventDefault();
      dragging = true;
      lastX = e.clientX;
      lastY = e.clientY;
      vp.classList.add('grabbing');
    }}
  }});
  window.addEventListener('mousemove', function(e) {{
    if (!dragging) return;
    const dx = e.clientX - lastX;
    const dy = e.clientY - lastY;
    lastX = e.clientX;
    lastY = e.clientY;
    vp.scrollLeft -= dx;
    vp.scrollTop -= dy;
  }});
  window.addEventListener('mouseup', function() {{
    if (!dragging) return;
    dragging = false;
    vp.classList.remove('grabbing');
  }});

  window.addEventListener('resize', function() {{
    if (fitMode !== 'custom') applyPageSizes();
  }});

  window.__setToast = function(msg, bg, border, fg) {{
    if (!toastEl) return;
    if (!msg) {{
      toastEl.style.display = 'none';
      toastEl.textContent = '';
      return;
    }}
    toastEl.textContent = msg;
    toastEl.style.background = bg || '#1f232b';
    toastEl.style.borderColor = border || '#3b82f6';
    toastEl.style.color = fg || '#f3f4f6';
    toastEl.style.display = 'block';
  }};

  if (window.ipc) {{
    window.ipc.postMessage('cmd:ready');
  }}
}})();
</script>
</body>
</html>"#
    )
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct PreviewWebViewHost;

#[cfg(not(windows))]
impl PreviewWebViewHost {
    pub fn init_failed(&self) -> bool {
        true
    }

    pub fn is_svg_visible(&self) -> bool {
        false
    }

    pub fn drain_events(&mut self) -> Vec<WebViewEvent> {
        Vec::new()
    }

    pub fn apply_theme_now(&mut self, _bg: Color32, _outline: Color32) {}

    pub fn sync_toast(&mut self, _toast: Option<(&str, Color32, Color32, Color32)>) {}

    #[allow(clippy::too_many_arguments)]
    pub fn sync(
        &mut self,
        _frame: &eframe::Frame,
        _ctx: &egui::Context,
        _visible: bool,
        _logical_rect: Option<Rect>,
        _svgs: &[String],
        _svg_seq: u64,
        _bg: Color32,
        _outline: Color32,
        _zoom: f32,
        _fit_mode: studio_ui::widgets::ZoomFitMode,
        _page_mode: studio_ui::widgets::DocumentPreviewMode,
    ) {
    }
}
