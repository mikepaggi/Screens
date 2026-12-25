//! A flat list of draw operations. Every renderer (the CLI's raster backend
//! today, the Metal canvas next) consumes this, so they draw identical pixels.

use crate::color::Color;
use crate::model::{FillRule, NodeType, StrokeCap, StrokeJoin};
use crate::path::PathData;
use crate::resolve::{Rect, ResolvedNode, ResolvedScreen, ResolvedText};

#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp {
    Shape {
        node: String,
        rect: Rect,
        radius: f64,
        ellipse: bool,
        fill: Option<Color>,
        stroke: Option<(Color, f64)>,
    },
    /// A vector path in screen points. Its stroke is centered on the outline.
    Path {
        node: String,
        path: PathData,
        fill_rule: FillRule,
        fill: Option<Color>,
        stroke: Option<PathStroke>,
    },
    Text {
        node: String,
        rect: Rect,
        text: ResolvedText,
    },
    Image {
        node: String,
        rect: Rect,
        radius: f64,
        src: String,
        opacity: f32,
        /// Drawn turned around, left to right.
        flipped: bool,
    },
    PushClip {
        rect: Rect,
        radius: f64,
    },
    PopClip,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathStroke {
    pub color: Color,
    pub width: f64,
    pub cap: StrokeCap,
    pub join: StrokeJoin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayList {
    pub width: f64,
    pub height: f64,
    pub background: Color,
    pub ops: Vec<DrawOp>,
}

impl DisplayList {
    /// The vector paths a canvas shows beyond the screen's edges, so artwork
    /// drawn past them is not lost. Only a frame that fills the screen lets its
    /// paths out: a smaller one, or a component, clips them as designed.
    pub fn beyond_edges(&self) -> impl Iterator<Item = &DrawOp> {
        let mut clips = Vec::new();
        self.ops.iter().filter(move |op| match op {
            DrawOp::PushClip { rect, .. } => {
                clips.push(rect.covers_screen(self.width, self.height));
                false
            }
            DrawOp::PopClip => {
                clips.pop();
                false
            }
            DrawOp::Path { node, .. } => !node.contains('/') && clips.iter().all(|c| *c),
            _ => false,
        })
    }
}

pub fn display_list(screen: &ResolvedScreen) -> DisplayList {
    let mut ops = Vec::new();
    for n in &screen.children {
        emit(n, &mut ops);
    }
    DisplayList {
        width: screen.width,
        height: screen.height,
        background: screen.background,
        ops,
    }
}

/// One layer and everything in it on nothing, as a list the size of the layer.
/// The operations keep their place on the screen, so draw them from
/// `node.rect`'s corner.
pub fn layer_display_list(node: &ResolvedNode) -> DisplayList {
    let mut ops = Vec::new();
    emit(node, &mut ops);
    DisplayList {
        width: node.rect.w,
        height: node.rect.h,
        background: Color::TRANSPARENT,
        ops,
    }
}

fn emit(n: &ResolvedNode, ops: &mut Vec<DrawOp>) {
    if n.opacity <= 0.0 {
        return;
    }
    let fade = |c: Color| c.with_alpha_mul(n.opacity);
    match n.kind {
        NodeType::Frame | NodeType::Rect | NodeType::Ellipse => {
            if n.fill.is_some() || n.stroke.is_some() {
                ops.push(DrawOp::Shape {
                    node: n.id.clone(),
                    rect: n.rect,
                    radius: n.radius,
                    ellipse: n.kind == NodeType::Ellipse,
                    fill: n.fill.map(fade),
                    stroke: n.stroke.map(|(c, w)| (fade(c), w)),
                });
            }
        }
        NodeType::Path => {
            if let Some(path) = &n.path
                && (n.fill.is_some() || n.stroke.is_some())
            {
                ops.push(DrawOp::Path {
                    node: n.id.clone(),
                    path: path.data.clone(),
                    fill_rule: path.fill_rule,
                    fill: n.fill.map(fade),
                    stroke: n.stroke.map(|(c, width)| PathStroke {
                        color: fade(c),
                        width,
                        cap: path.stroke_cap,
                        join: path.stroke_join,
                    }),
                });
            }
        }
        NodeType::Text => {
            if let Some(t) = &n.text {
                let mut text = t.clone();
                text.color = fade(text.color);
                ops.push(DrawOp::Text {
                    node: n.id.clone(),
                    rect: n.rect,
                    text,
                });
            }
        }
        NodeType::Image => {
            if let Some(src) = &n.src {
                ops.push(DrawOp::Image {
                    node: n.id.clone(),
                    rect: n.rect,
                    radius: n.radius,
                    src: src.clone(),
                    opacity: n.opacity,
                    flipped: n.flipped,
                });
            }
            if let Some((c, w)) = n.stroke {
                ops.push(DrawOp::Shape {
                    node: n.id.clone(),
                    rect: n.rect,
                    radius: n.radius,
                    ellipse: false,
                    fill: None,
                    stroke: Some((fade(c), w)),
                });
            }
        }
        NodeType::Instance => {}
    }
    if n.children.is_empty() {
        return;
    }
    if n.clip {
        ops.push(DrawOp::PushClip {
            rect: n.rect,
            radius: n.radius,
        });
    }
    for c in &n.children {
        emit(c, ops);
    }
    if n.clip {
        ops.push(DrawOp::PopClip);
    }
}

/// Pink for accessibility annotations. White text on it is 6.4:1, and it reads
/// against light and dark designs alike thanks to a white keyline.
pub const ANNOTATION_COLOR: Color = Color::rgb(
    0xC2 as f32 / 255.0,
    0x18 as f32 / 255.0,
    0x5B as f32 / 255.0,
);

/// Diameter of a reading-order badge, in points.
pub const ANNOTATION_BADGE: f64 = 20.0;

/// Draw operations that annotate a screen for accessibility review: an outline
/// around each element a screen reader announces and a numbered badge at its
/// top-left corner, numbered in reading order (1 is read first). Append them
/// to the screen's display list; `entries` is the screen's
/// [`accessibility_tree`](crate::a11y::accessibility_tree).
///
/// Badges stay inside the screen and are nudged sideways (then down) so that
/// elements sharing a corner keep readable numbers.
pub fn a11y_annotations(
    screen: &ResolvedScreen,
    entries: &[crate::a11y::A11yEntry],
) -> Vec<DrawOp> {
    let rects: std::collections::HashMap<&str, Rect> = screen
        .walk()
        .into_iter()
        .map(|(n, _)| (n.id.as_str(), n.rect))
        .collect();
    let d = ANNOTATION_BADGE;
    let max_x = (screen.width - d).max(0.0);
    let max_y = (screen.height - d).max(0.0);
    let mut outlines = Vec::new();
    let mut badges = Vec::new();
    let mut placed: Vec<Rect> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let Some(&rect) = rects.get(entry.node.as_str()) else {
            continue;
        };
        for (color, width, inset) in [(Color::WHITE, 4.0, -2.0), (ANNOTATION_COLOR, 2.0, -1.0)] {
            outlines.push(DrawOp::Shape {
                node: entry.node.clone(),
                rect: Rect {
                    x: rect.x + inset,
                    y: rect.y + inset,
                    w: rect.w - 2.0 * inset,
                    h: rect.h - 2.0 * inset,
                },
                radius: 0.0,
                ellipse: false,
                fill: None,
                stroke: Some((color, width)),
            });
        }
        let mut badge = Rect {
            x: (rect.x - d / 2.0).clamp(0.0, max_x),
            y: (rect.y - d / 2.0).clamp(0.0, max_y),
            w: d,
            h: d,
        };
        let overlaps = |a: &Rect, b: &Rect| {
            a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
        };
        // Bounded so a crowded screen still finishes.
        for _ in 0..64 {
            if !placed.iter().any(|p| overlaps(p, &badge)) {
                break;
            }
            if badge.x + d + 2.0 <= max_x {
                badge.x += d + 2.0;
            } else {
                badge.x = (rect.x - d / 2.0).clamp(0.0, max_x);
                badge.y = (badge.y + d + 2.0).min(max_y);
            }
        }
        placed.push(badge);
        let label = (i + 1).to_string();
        badges.push(DrawOp::Shape {
            node: entry.node.clone(),
            rect: badge,
            radius: d / 2.0,
            ellipse: true,
            fill: Some(ANNOTATION_COLOR),
            stroke: Some((Color::WHITE, 1.5)),
        });
        let font_size = if label.len() > 2 { 9.0 } else { 11.0 };
        badges.push(DrawOp::Text {
            node: entry.node.clone(),
            rect: badge,
            text: ResolvedText {
                content: label,
                font_family: crate::resolve::DEFAULT_FONT_FAMILY.to_owned(),
                font_size,
                font_weight: 700.0,
                font_style: Default::default(),
                line_height: d / font_size,
                color: Color::WHITE,
                align: crate::model::TextAlign::Center,
                wrap: false,
                right_to_left: false,
            },
        });
    }
    // Badges go over every outline, so a later outline never crosses a number.
    outlines.extend(badges);
    outlines
}
