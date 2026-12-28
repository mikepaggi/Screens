//! A flat list of draw operations. Every renderer (the CLI's raster backend
//! today, the Metal canvas next) consumes this, so they draw identical pixels.

use crate::color::Color;
use crate::model::{FillRule, NodeType, Playback, StrokeCap, StrokeJoin};
use crate::path::PathData;
use crate::resolve::{Rect, ResolvedNode, ResolvedOutline, ResolvedScreen, ResolvedText};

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
        /// How it plays, if the file moves.
        playback: Playback,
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
        emit(n, &mut ops, &mut Vec::new());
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
    emit(node, &mut ops, &mut Vec::new());
    DisplayList {
        width: node.rect.w,
        height: node.rect.h,
        background: Color::TRANSPARENT,
        ops,
    }
}

/// `clips` are the frames around the layer that cut off what is outside them.
fn emit(n: &ResolvedNode, ops: &mut Vec<DrawOp>, clips: &mut Vec<(Rect, f64)>) {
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
                for span in &mut text.spans {
                    span.color = fade(span.color);
                }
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
                    playback: n.playback.unwrap_or_default(),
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
    if !n.children.is_empty() {
        emit_children(n, ops, clips);
    }
    if let Some(outline) = &n.outline {
        emit_outline(n, outline, ops, clips);
    }
}

/// The line around a layer, over what is in it. The frames around a layer
/// usually fit it closely and would cut the line off, so those that the whole
/// layer is in are left for it and entered again. A layer that sticks out of a
/// frame has its line cut off with it.
fn emit_outline(
    n: &ResolvedNode,
    outline: &ResolvedOutline,
    ops: &mut Vec<DrawOp>,
    clips: &[(Rect, f64)],
) {
    let inside = |r: &Rect| {
        const SLACK: f64 = 0.01;
        n.rect.x >= r.x - SLACK
            && n.rect.y >= r.y - SLACK
            && n.rect.x + n.rect.w <= r.x + r.w + SLACK
            && n.rect.y + n.rect.h <= r.y + r.h + SLACK
    };
    let left = clips.iter().rev().take_while(|(r, _)| inside(r)).count();
    let out = outline.offset + outline.width;
    ops.extend((0..left).map(|_| DrawOp::PopClip));
    ops.push(DrawOp::Shape {
        node: n.id.clone(),
        rect: Rect {
            x: n.rect.x - out,
            y: n.rect.y - out,
            w: (n.rect.w + 2.0 * out).max(0.0),
            h: (n.rect.h + 2.0 * out).max(0.0),
        },
        // It follows round corners at the same distance; square ones stay square.
        radius: if n.radius > 0.0 {
            (n.radius + out).max(0.0)
        } else {
            0.0
        },
        ellipse: n.kind == NodeType::Ellipse,
        fill: None,
        stroke: Some((outline.color.with_alpha_mul(n.opacity), outline.width)),
    });
    for &(rect, radius) in &clips[clips.len() - left..] {
        ops.push(DrawOp::PushClip { rect, radius });
    }
}

fn emit_children(n: &ResolvedNode, ops: &mut Vec<DrawOp>, clips: &mut Vec<(Rect, f64)>) {
    if n.clip {
        clips.push((n.rect, n.radius));
        ops.push(DrawOp::PushClip {
            rect: n.rect,
            radius: n.radius,
        });
    }
    for c in &n.children {
        emit(c, ops, clips);
    }
    if n.clip {
        clips.pop();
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
        // A link in a text has a place for each line it is on.
        let layer = rects.get(entry.node.as_str()).copied();
        let places = match entry.rects.as_slice() {
            [] => layer.as_slice(),
            own => own,
        };
        let Some(&rect) = places.first() else {
            continue;
        };
        for place in places {
            for (color, width, inset) in [(Color::WHITE, 4.0, -2.0), (ANNOTATION_COLOR, 2.0, -1.0)]
            {
                outlines.push(DrawOp::Shape {
                    node: entry.node.clone(),
                    rect: Rect {
                        x: place.x + inset,
                        y: place.y + inset,
                        w: place.w - 2.0 * inset,
                        h: place.h - 2.0 * inset,
                    },
                    radius: 0.0,
                    ellipse: false,
                    fill: None,
                    stroke: Some((color, width)),
                });
            }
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
                underline: false,
                spans: Vec::new(),
            },
        });
    }
    // Badges go over every outline, so a later outline never crosses a number.
    outlines.extend(badges);
    outlines
}
