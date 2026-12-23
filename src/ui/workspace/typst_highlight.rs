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
        if let Some(slice) = source.get(range) {
            if !slice.is_empty() {
                job.append(slice, 0.0, format_for_tag(current_tag, pal, font));
            }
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
