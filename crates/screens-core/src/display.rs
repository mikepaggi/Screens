//! A flat list of draw operations. Every renderer (the CLI's raster backend
//! today, the Metal canvas next) consumes this, so they draw identical pixels.

use crate::color::Color;
use crate::model::NodeType;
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
    },
    PushClip {
        rect: Rect,
        radius: f64,
    },
    PopClip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplayList {
    pub width: f64,
    pub height: f64,
    pub background: Color,
    pub ops: Vec<DrawOp>,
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
