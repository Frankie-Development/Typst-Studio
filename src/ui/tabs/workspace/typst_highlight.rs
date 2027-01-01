// SPDX-License-Identifier: GPL-3.0-only

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Stroke};
use studio_ui::ThemePalette;
use typst_syntax::{highlight, LinkedNode, Tag};

/// Resalta código Typst en tiempo real usando el parser y clasificador oficial `typst-syntax`.
pub fn highlight_typst(text: &str, pal: &ThemePalette, font: &FontId, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;

    if text.is_empty() {
        return job;
    }

    let root = typst_syntax::parse(text);
    let linked = LinkedNode::new(&root);
    walk_node(&linked, text, None, pal, font, &mut job);
    job
}

/// Resaltado limpio para texto plano / scripts (`.py`, `.json`, `.txt`, etc.) sin errores de sintaxis Typst.
pub fn highlight_plain(text: &str, pal: &ThemePalette, font: &FontId, wrap_width: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    if !text.is_empty() {
        job.append(
            text,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: pal.on_surface,
                ..Default::default()
            },
        );
    }
    job
}

/// Superpone resaltados de búsqueda (`matches` como rangos de bytes ordenados y no solapados)
/// sobre un `LayoutJob` ya coloreado por sintaxis.
pub fn overlay_search_highlights(
    mut job: LayoutJob,
    matches: &[(usize, usize)],
    active_idx: Option<usize>,
    pal: &ThemePalette,
) -> LayoutJob {
    if matches.is_empty() || job.sections.is_empty() {
        return job;
    }

    let normal_bg = if pal.is_dark {
        Color32::from_rgba_unmultiplied(245, 158, 11, 65)
    } else {
        Color32::from_rgba_unmultiplied(250, 204, 21, 120)
    };
    let active_bg = if pal.is_dark {
        Color32::from_rgba_unmultiplied(245, 158, 11, 165)
    } else {
        Color32::from_rgba_unmultiplied(245, 158, 11, 195)
    };
    let active_fg = if pal.is_dark {
        Color32::from_rgb(20, 22, 27)
    } else {
        Color32::from_rgb(17, 24, 39)
    };

    let old_sections = std::mem::take(&mut job.sections);
    job.sections = Vec::with_capacity(old_sections.len() + matches.len() * 2);

    let mut m_idx = 0usize;
    for sec in old_sections {
        let sec_start: usize = sec.byte_range.start.into();
        let sec_end: usize = sec.byte_range.end.into();
        let mut cursor = sec_start;

        while m_idx < matches.len() && matches[m_idx].1 <= cursor {
            m_idx += 1;
        }

        let mut scan = m_idx;
        while cursor < sec_end && scan < matches.len() {
            let (m_start, m_end) = matches[scan];
            if m_start >= sec_end {
                break;
            }
            if m_start > cursor {
                let mut part = sec.clone();
                part.leading_space = if cursor == sec_start {
                    sec.leading_space
                } else {
                    0.0
                };
                part.byte_range = egui::text::ByteIndex(cursor)..egui::text::ByteIndex(m_start);
                job.sections.push(part);
                cursor = m_start;
            }
            let hi_end = m_end.min(sec_end);
            if hi_end > cursor {
                let mut part = sec.clone();
                part.leading_space = if cursor == sec_start {
                    sec.leading_space
                } else {
                    0.0
                };
                part.byte_range = egui::text::ByteIndex(cursor)..egui::text::ByteIndex(hi_end);
                if active_idx == Some(scan) {
                    part.format.background = active_bg;
                    part.format.color = active_fg;
                } else {
                    part.format.background = normal_bg;
                }
                job.sections.push(part);
                cursor = hi_end;
            }
            if m_end <= sec_end {
                scan += 1;
            } else {
                break;
            }
        }

        if cursor < sec_end {
            let mut part = sec;
            part.leading_space = if cursor == sec_start {
                part.leading_space
            } else {
                0.0
            };
            part.byte_range = egui::text::ByteIndex(cursor)..egui::text::ByteIndex(sec_end);
            job.sections.push(part);
        }
    }

    job
}

fn walk_node(
    node: &LinkedNode<'_>,
    source: &str,
    inherited: Option<Tag>,
    pal: &ThemePalette,
    font: &FontId,
    job: &mut LayoutJob,
) {
    let current_tag = highlight(node).or(inherited);
    let mut has_children = false;
    for child in node.children() {
        has_children = true;
        walk_node(&child, source, current_tag, pal, font, job);
    }

    if !has_children {
        let range = node.range();
        if let Some(slice) = source.get(range)
            && !slice.is_empty() {
                job.append(slice, 0.0, format_for_tag(current_tag, pal, font));
            }
    }
}

fn format_for_tag(tag: Option<Tag>, pal: &ThemePalette, font: &FontId) -> TextFormat {
    let dark = pal.is_dark;
    let mut fmt = TextFormat {
        font_id: font.clone(),
        color: pal.on_surface,
        ..Default::default()
    };

    let Some(t) = tag else {
        return fmt;
    };

    fmt.color = match t {
        Tag::Comment => {
            if dark {
                Color32::from_rgb(118, 126, 140)
            } else {
                Color32::from_rgb(115, 125, 140)
            }
        }
        Tag::Keyword => {
            if dark {
                Color32::from_rgb(198, 120, 221)
            } else {
                Color32::from_rgb(138, 43, 226)
            }
        }
        Tag::Function => {
            if dark {
                Color32::from_rgb(97, 175, 239)
            } else {
                Color32::from_rgb(29, 78, 216)
            }
        }
        Tag::String => {
            if dark {
                Color32::from_rgb(152, 195, 121)
            } else {
                Color32::from_rgb(21, 128, 61)
            }
        }
        Tag::Number => {
            if dark {
                Color32::from_rgb(209, 154, 102)
            } else {
                Color32::from_rgb(180, 83, 9)
            }
        }
        Tag::Heading => {
            if dark {
                Color32::from_rgb(229, 192, 123)
            } else {
                Color32::from_rgb(161, 98, 7)
            }
        }
        Tag::Strong => {
            if dark {
                Color32::from_rgb(245, 200, 120)
            } else {
                Color32::from_rgb(146, 64, 14)
            }
        }
        Tag::Emph => {
            if dark {
                Color32::from_rgb(190, 215, 245)
            } else {
                Color32::from_rgb(30, 64, 175)
            }
        }
        Tag::Raw => {
            if dark {
                Color32::from_rgb(86, 182, 194)
            } else {
                Color32::from_rgb(14, 116, 144)
            }
        }
        Tag::Link => {
            fmt.underline = Stroke::new(1.0, pal.accent);
            pal.accent
        }
        Tag::Label | Tag::Ref => {
            if dark {
                Color32::from_rgb(224, 108, 117)
            } else {
                Color32::from_rgb(190, 18, 60)
            }
        }
        Tag::MathDelimiter | Tag::MathOperator | Tag::MathGroupingParens => {
            if dark {
                Color32::from_rgb(86, 182, 194)
            } else {
                Color32::from_rgb(15, 118, 110)
            }
        }
        Tag::ListMarker | Tag::ListTerm => {
            if dark {
                Color32::from_rgb(224, 108, 117)
            } else {
                Color32::from_rgb(185, 28, 28)
            }
        }
        Tag::Interpolated | Tag::Escape => {
            if dark {
                Color32::from_rgb(126, 200, 227)
            } else {
                Color32::from_rgb(3, 105, 161)
            }
        }
        Tag::Operator => {
            if dark {
                Color32::from_rgb(175, 184, 200)
            } else {
                Color32::from_rgb(71, 85, 105)
            }
        }
        Tag::Punctuation => pal.on_surface_muted,
        Tag::Error => {
            fmt.underline = Stroke::new(1.5, pal.red_disconnect);
            pal.red_disconnect
        }
    };

    fmt
}
