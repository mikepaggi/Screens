//! Vector paths: reads and writes SVG path data, measures and edits anchor
//! points, and turns freehand strokes into curves.
//!
//! A path is stored as SVG path data (`d`), so git diffs, browsers and other
//! tools can read it. In memory it is anchor points with bezier handles, which
//! is what people edit. Combining shapes needs a geometry engine, so it goes
//! through [`PathOps`], which the renderer implements, as text measuring does.

use crate::model::FillRule;
use crate::resolve::Rect;
use serde::{Deserialize, Serialize};

/// How near a circle one cubic per quarter gets.
const KAPPA: f64 = 0.552_284_749_830_793_4;
/// Sizes below this count as none, so a straight line has no height.
const EPS: f64 = 1e-6;
/// Straight pieces each curve is measured with.
const FLAT_STEPS: usize = 24;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    fn lerp(self, to: Point, t: f64) -> Point {
        Point::new(self.x + (to.x - self.x) * t, self.y + (to.y - self.y) * t)
    }

    fn add(self, o: Point) -> Point {
        Point::new(self.x + o.x, self.y + o.y)
    }

    fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }

    fn mul(self, k: f64) -> Point {
        Point::new(self.x * k, self.y * k)
    }

    fn dot(self, o: Point) -> f64 {
        self.x * o.x + self.y * o.y
    }

    fn len(self) -> f64 {
        self.x.hypot(self.y)
    }

    fn unit(self) -> Point {
        let l = self.len();
        if l < EPS {
            Point::default()
        } else {
            self.mul(1.0 / l)
        }
    }
}

/// A point the path goes through, with the bezier handles that bend the
/// segments on each side of it. Handles are positions, not offsets. A segment
/// with no handle at either end is straight.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    /// The handle toward the previous anchor.
    #[serde(rename = "in", default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Point>,
    /// The handle toward the next anchor.
    #[serde(rename = "out", default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Point>,
}

impl Anchor {
    pub fn corner(p: Point) -> Self {
        Anchor {
            x: p.x,
            y: p.y,
            before: None,
            after: None,
        }
    }

    pub fn point(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// Both handles are on one line through the anchor, on opposite sides.
    pub fn is_smooth(&self) -> bool {
        let (Some(b), Some(a)) = (self.before, self.after) else {
            return false;
        };
        let (b, a) = (b.sub(self.point()), a.sub(self.point()));
        b.len() > EPS && a.len() > EPS && b.unit().dot(a.unit()) < -0.999
    }

    fn map(&self, f: &impl Fn(Point) -> Point) -> Anchor {
        let p = f(self.point());
        Anchor {
            x: p.x,
            y: p.y,
            before: self.before.map(f),
            after: self.after.map(f),
        }
    }
}

/// One run of anchors, open or closed back to its start.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct Subpath {
    pub anchors: Vec<Anchor>,
    #[serde(default)]
    pub closed: bool,
}

impl Subpath {
    /// Each segment as its start, two control points and end, with whether it
    /// is straight.
    fn segments(&self) -> Vec<(Cubic, bool)> {
        let n = self.anchors.len();
        let count = if self.closed { n } else { n.saturating_sub(1) };
        (0..count)
            .map(|i| {
                let (a, b) = (&self.anchors[i], &self.anchors[(i + 1) % n]);
                let straight = a.after.is_none() && b.before.is_none();
                let (p, q) = (a.point(), b.point());
                (
                    [p, a.after.unwrap_or(p), b.before.unwrap_or(q), q],
                    straight,
                )
            })
            .collect()
    }

    /// The outline as straight pieces, close enough for hit testing.
    fn flatten(&self) -> Vec<Point> {
        let mut out: Vec<Point> = self.anchors.iter().take(1).map(Anchor::point).collect();
        for (c, straight) in self.segments() {
            if straight {
                out.push(c[3]);
            } else {
                out.extend((1..=FLAT_STEPS).map(|i| at(&c, i as f64 / FLAT_STEPS as f64)));
            }
        }
        out
    }
}

type Cubic = [Point; 4];

fn at(c: &Cubic, t: f64) -> Point {
    let u = 1.0 - t;
    c[0].mul(u * u * u)
        .add(c[1].mul(3.0 * u * u * t))
        .add(c[2].mul(3.0 * u * t * t))
        .add(c[3].mul(t * t * t))
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PathData {
    pub subpaths: Vec<Subpath>,
}

/// Where an anchor is: its subpath, then its place in it.
pub type AnchorId = (usize, usize);

impl PathData {
    /// Reads SVG path data. Every command is understood; quadratic curves and
    /// arcs become cubic curves.
    pub fn parse(d: &str) -> Result<PathData, String> {
        Parser::new(d).run()
    }

    /// The path as SVG path data, in absolute coordinates to two decimals.
    pub fn to_d(&self) -> String {
        let mut out = String::new();
        let mut put = |command: char, points: &[Point]| {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push(command);
            let numbers: Vec<String> = points
                .iter()
                .flat_map(|p| [number(p.x), number(p.y)])
                .collect();
            out.push_str(&numbers.join(" "));
        };
        for s in &self.subpaths {
            let Some(first) = s.anchors.first() else {
                continue;
            };
            put('M', &[first.point()]);
            let segments = s.segments();
            for (i, (c, straight)) in segments.iter().enumerate() {
                // `Z` draws the last side of a closed path when it is straight.
                if *straight && s.closed && i + 1 == segments.len() {
                    continue;
                }
                if *straight {
                    put('L', &[c[3]]);
                } else {
                    put('C', &c[1..]);
                }
            }
            if s.closed {
                put('Z', &[]);
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.subpaths.iter().all(|s| s.anchors.is_empty())
    }

    /// Whether a fill or a stroke would show: some two points differ.
    pub fn has_extent(&self) -> bool {
        self.bounds().is_some_and(|b| b.w > EPS || b.h > EPS)
    }

    /// The exact box around the curves themselves, not their handles.
    pub fn bounds(&self) -> Option<Rect> {
        let mut min = Point::new(f64::INFINITY, f64::INFINITY);
        let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut add = |p: Point| {
            min = Point::new(min.x.min(p.x), min.y.min(p.y));
            max = Point::new(max.x.max(p.x), max.y.max(p.y));
        };
        for s in &self.subpaths {
            s.anchors.iter().for_each(|a| add(a.point()));
            for (c, straight) in s.segments() {
                if !straight {
                    for t in extrema(&c, |p| p.x).chain(extrema(&c, |p| p.y)) {
                        add(at(&c, t));
                    }
                }
            }
        }
        (min.x <= max.x).then_some(Rect {
            x: min.x,
            y: min.y,
            w: max.x - min.x,
            h: max.y - min.y,
        })
    }

    pub fn map(&self, f: impl Fn(Point) -> Point) -> PathData {
        PathData {
            subpaths: self
                .subpaths
                .iter()
                .map(|s| Subpath {
                    anchors: s.anchors.iter().map(|a| a.map(&f)).collect(),
                    closed: s.closed,
                })
                .collect(),
        }
    }

    pub fn translated(&self, dx: f64, dy: f64) -> PathData {
        self.map(|p| Point::new(p.x + dx, p.y + dy))
    }

    /// The path turned around, left to right, within its own bounds.
    pub fn mirrored(&self) -> PathData {
        let Some(b) = self.bounds() else {
            return self.clone();
        };
        self.map(|p| Point::new(2.0 * b.x + b.w - p.x, p.y))
    }

    /// Moves and stretches the path so its bounds are `rect`. A side the path
    /// has no size along (a straight line's) is not stretched.
    pub fn fitted(&self, rect: Rect) -> PathData {
        let Some(b) = self.bounds() else {
            return self.clone();
        };
        let scale = |to: f64, from: f64| if from > EPS { to / from } else { 1.0 };
        let (sx, sy) = (scale(rect.w, b.w), scale(rect.h, b.h));
        self.map(|p| Point::new(rect.x + (p.x - b.x) * sx, rect.y + (p.y - b.y) * sy))
    }

    /// Whether a point is inside the fill. Open subpaths fill as if closed,
    /// as SVG does.
    pub fn contains(&self, p: Point, rule: FillRule) -> bool {
        let mut winding = 0i32;
        for s in &self.subpaths {
            let line = s.flatten();
            for (i, a) in line.iter().enumerate() {
                let b = line[(i + 1) % line.len()];
                if (a.y <= p.y) != (b.y <= p.y) {
                    let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                    if x > p.x {
                        winding += if b.y > a.y { 1 } else { -1 };
                    }
                }
            }
        }
        match rule {
            FillRule::Nonzero => winding != 0,
            FillRule::Evenodd => winding % 2 != 0,
        }
    }

    /// How far a point is from the outline.
    pub fn distance(&self, p: Point) -> f64 {
        let mut best = f64::INFINITY;
        for s in &self.subpaths {
            let line = s.flatten();
            if let [only] = line[..] {
                best = best.min(only.sub(p).len());
            }
            for w in line.windows(2) {
                best = best.min(nearest_on_line(w[0], w[1], p).0.sub(p).len());
            }
        }
        best
    }

    pub fn anchor(&self, (s, i): AnchorId) -> Option<&Anchor> {
        self.subpaths.get(s)?.anchors.get(i)
    }

    fn anchor_mut(&mut self, (s, i): AnchorId) -> Result<&mut Anchor, String> {
        self.subpaths
            .get_mut(s)
            .and_then(|s| s.anchors.get_mut(i))
            .ok_or_else(|| format!("the path has no point {i} in subpath {s}"))
    }

    /// Makes one edit. Returns the anchors to select afterwards.
    pub fn apply(&mut self, edit: &PathEdit) -> Result<Vec<AnchorId>, String> {
        match edit {
            PathEdit::Move { points, dx, dy } => {
                let by = Point::new(*dx, *dy);
                for id in unique(points) {
                    let a = self.anchor_mut(id)?;
                    *a = a.map(&|p| p.add(by));
                }
                Ok(points.clone())
            }
            PathEdit::Handle {
                point,
                handle,
                x,
                y,
                split,
            } => {
                let a = self.anchor_mut(*point)?;
                let (smooth, c, to) = (a.is_smooth(), a.point(), Point::new(*x, *y));
                let (moved, other) = match handle {
                    Handle::In => (&mut a.before, &mut a.after),
                    Handle::Out => (&mut a.after, &mut a.before),
                };
                *moved = Some(to);
                // The other side keeps its length and stays opposite.
                if smooth
                    && !split
                    && let Some(o) = other
                    && to.sub(c).len() > EPS
                {
                    *o = c.sub(to.sub(c).unit().mul(o.sub(c).len()));
                }
                Ok(vec![*point])
            }
            PathEdit::RemoveHandle { point, handle } => {
                let a = self.anchor_mut(*point)?;
                match handle {
                    Handle::In => a.before = None,
                    Handle::Out => a.after = None,
                }
                Ok(vec![*point])
            }
            PathEdit::Insert { x, y } => {
                let id = self
                    .insert_near(Point::new(*x, *y))
                    .ok_or("the path has no segment to add a point to")?;
                Ok(vec![id])
            }
            PathEdit::Delete { points } => {
                let mut ids = unique(points);
                for &id in &ids {
                    self.anchor_mut(id)?;
                }
                ids.sort_unstable();
                for (s, i) in ids.into_iter().rev() {
                    self.subpaths[s].anchors.remove(i);
                }
                // One point alone draws nothing.
                self.subpaths.retain(|s| s.anchors.len() > 1);
                Ok(Vec::new())
            }
            PathEdit::Smooth { points } => {
                for (s, i) in unique(points) {
                    self.anchor_mut((s, i))?;
                    self.smooth(s, i);
                }
                Ok(points.clone())
            }
            PathEdit::Corner { points } => {
                for id in unique(points) {
                    let a = self.anchor_mut(id)?;
                    a.before = None;
                    a.after = None;
                }
                Ok(points.clone())
            }
            PathEdit::Close { subpath, closed } => {
                let s = self
                    .subpaths
                    .get_mut(*subpath)
                    .ok_or_else(|| format!("the path has no subpath {subpath}"))?;
                s.closed = *closed;
                Ok(Vec::new())
            }
        }
    }

    /// Gives an anchor handles along the line between its neighbors, a third
    /// of the way to each. An end of an open path gets one handle.
    fn smooth(&mut self, s: usize, i: usize) {
        let sub = &mut self.subpaths[s];
        let n = sub.anchors.len();
        let c = sub.anchors[i].point();
        let neighbor = |wanted: Option<usize>| wanted.map(|k| sub.anchors[k].point());
        let prev = neighbor(match i {
            0 => (sub.closed && n > 1).then_some(n - 1),
            _ => Some(i - 1),
        });
        let next = neighbor(match i + 1 {
            k if k < n => Some(k),
            _ => (sub.closed && n > 1).then_some(0),
        });
        let mut along = next.unwrap_or(c).sub(prev.unwrap_or(c)).unit();
        if along.len() < EPS {
            // The neighbors are one point: turn square to the way there.
            let d = next.or(prev).unwrap_or(c).sub(c).unit();
            along = Point::new(-d.y, d.x);
        }
        let a = &mut sub.anchors[i];
        a.before = prev.map(|p| c.sub(along.mul(p.sub(c).len() / 3.0)));
        a.after = next.map(|p| c.add(along.mul(p.sub(c).len() / 3.0)));
    }

    /// Splits the segment nearest to `p` there, without changing its shape.
    fn insert_near(&mut self, p: Point) -> Option<AnchorId> {
        let mut best: Option<(f64, usize, usize, f64)> = None;
        for (s, sub) in self.subpaths.iter().enumerate() {
            for (i, (c, straight)) in sub.segments().iter().enumerate() {
                let (t, d) = nearest_on_segment(c, *straight, p);
                if best.is_none_or(|b| d < b.0) {
                    best = Some((d, s, i, t));
                }
            }
        }
        let (_, s, i, t) = best?;
        // Not on top of an anchor there already is.
        let t = t.clamp(0.01, 0.99);
        let sub = &mut self.subpaths[s];
        let (c, straight) = sub.segments()[i];
        let j = (i + 1) % sub.anchors.len();
        let new = if straight {
            Anchor::corner(c[0].lerp(c[3], t))
        } else {
            let (left, right) = split(&c, t);
            sub.anchors[i].after = Some(left[1]);
            sub.anchors[j].before = Some(right[2]);
            Anchor {
                x: left[3].x,
                y: left[3].y,
                before: Some(left[2]),
                after: Some(right[1]),
            }
        };
        sub.anchors.insert(i + 1, new);
        Some((s, i + 1))
    }

    /// A rectangle with rounded corners, or an ellipse, as a path.
    pub fn from_shape(r: Rect, radius: f64, ellipse: bool) -> PathData {
        let (rx, ry) = if ellipse {
            (r.w / 2.0, r.h / 2.0)
        } else {
            let radius = radius.clamp(0.0, r.w.min(r.h).max(0.0) / 2.0);
            (radius, radius)
        };
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
        if rx < EPS || ry < EPS {
            let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
            return PathData {
                subpaths: vec![Subpath {
                    anchors: corners
                        .into_iter()
                        .map(|(x, y)| Anchor::corner(Point::new(x, y)))
                        .collect(),
                    closed: true,
                }],
            };
        }
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        // Clockwise from the top edge: each corner goes in, then out.
        let mut anchors: Vec<Anchor> = Vec::new();
        let mut add = |x: f64, y: f64, before: Option<(f64, f64)>, after: Option<(f64, f64)>| {
            let offset = |o: Option<(f64, f64)>| o.map(|(dx, dy)| Point::new(x + dx, y + dy));
            let (before, after) = (offset(before), offset(after));
            match anchors.last_mut() {
                // Corners that meet share an anchor.
                Some(l) if (l.x - x).abs() < EPS && (l.y - y).abs() < EPS => {
                    l.after = after.or(l.after);
                }
                _ => anchors.push(Anchor {
                    x,
                    y,
                    before,
                    after,
                }),
            }
        };
        add(x1 - rx, y0, None, Some((kx, 0.0)));
        add(x1, y0 + ry, Some((0.0, -ky)), None);
        add(x1, y1 - ry, None, Some((0.0, ky)));
        add(x1 - rx, y1, Some((kx, 0.0)), None);
        add(x0 + rx, y1, None, Some((-kx, 0.0)));
        add(x0, y1 - ry, Some((0.0, ky)), None);
        add(x0, y0 + ry, None, Some((0.0, -ky)));
        add(x0 + rx, y0, Some((-kx, 0.0)), None);
        let (first, last) = (anchors[0], anchors[anchors.len() - 1]);
        if first.point().sub(last.point()).len() < EPS {
            anchors.pop();
            anchors[0].before = last.before;
        }
        PathData {
            subpaths: vec![Subpath {
                anchors,
                closed: true,
            }],
        }
    }

    /// Fits smooth curves to a freehand stroke, staying within `tolerance`
    /// points of it, so a drawing has a few anchors to edit and not hundreds.
    pub fn from_freehand(points: &[Point], tolerance: f64, closed: bool) -> PathData {
        let mut pts: Vec<Point> = Vec::with_capacity(points.len());
        for p in points {
            if pts.last().is_none_or(|l| l.sub(*p).len() > 0.01) {
                pts.push(*p);
            }
        }
        if closed && pts.len() > 2 && pts[0].sub(pts[pts.len() - 1]).len() > 0.01 {
            pts.push(pts[0]);
        }
        let mut curves = Vec::new();
        if pts.len() > 1 {
            let (first, last) = (
                pts[1].sub(pts[0]).unit(),
                pts[pts.len() - 2].sub(pts[pts.len() - 1]).unit(),
            );
            fit(&pts, first, last, tolerance.max(0.01), &mut curves);
        }
        let mut anchors: Vec<Anchor> = Vec::new();
        for c in &curves {
            match anchors.last_mut() {
                Some(a) => a.after = Some(c[1]),
                None => anchors.push(Anchor {
                    after: Some(c[1]),
                    ..Anchor::corner(c[0])
                }),
            }
            anchors.push(Anchor {
                before: Some(c[2]),
                ..Anchor::corner(c[3])
            });
        }
        let closed = closed && anchors.len() > 2;
        if closed {
            let last = anchors.pop().expect("more than two");
            anchors[0].before = last.before;
        }
        PathData {
            subpaths: vec![Subpath { anchors, closed }],
        }
    }
}

fn unique(points: &[AnchorId]) -> Vec<AnchorId> {
    let mut out: Vec<AnchorId> = Vec::with_capacity(points.len());
    for p in points {
        if !out.contains(p) {
            out.push(*p);
        }
    }
    out
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Handle {
    In,
    Out,
}

/// One change to a path's anchors. Points are `[subpath, index]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(
    tag = "op",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PathEdit {
    /// Moves anchors and their handles.
    Move {
        points: Vec<AnchorId>,
        dx: f64,
        dy: f64,
    },
    /// Puts a handle at a position, adding it when there is none. The other
    /// handle of a smooth point turns with it unless `split` is set.
    Handle {
        point: AnchorId,
        handle: Handle,
        x: f64,
        y: f64,
        #[serde(default)]
        split: bool,
    },
    RemoveHandle {
        point: AnchorId,
        handle: Handle,
    },
    /// Adds an anchor to the segment nearest to a position. The shape stays.
    Insert {
        x: f64,
        y: f64,
    },
    Delete {
        points: Vec<AnchorId>,
    },
    /// Bends the path evenly through the points.
    Smooth {
        points: Vec<AnchorId>,
    },
    /// Removes the points' handles.
    Corner {
        points: Vec<AnchorId>,
    },
    /// Joins a subpath's ends, or with `closed: false` opens it.
    Close {
        subpath: usize,
        #[serde(default = "yes")]
        closed: bool,
    },
}

fn yes() -> bool {
    true
}

/// How shapes combine.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BooleanOp {
    /// Everything any shape covers.
    Union,
    /// The bottom shape without what the others cover.
    Subtract,
    /// Only what every shape covers.
    Intersect,
    /// What an odd number of the shapes cover.
    Exclude,
}

/// Combines filled shapes. The renderer provides it, as its graphics library
/// has the geometry engine for it.
pub trait PathOps {
    /// The shapes combined bottom to top, or `None` when the engine fails.
    /// The result can be empty.
    fn combine(
        &self,
        op: BooleanOp,
        shapes: &[(PathData, FillRule)],
    ) -> Option<(PathData, FillRule)>;
}

/// Two decimals, without a trailing `.0` or a negative zero.
pub(crate) fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 { 0.0 } else { r }
}

fn number(v: f64) -> String {
    round2(v).to_string()
}

/// Where a curve turns back along one axis.
fn extrema(c: &Cubic, axis: impl Fn(Point) -> f64) -> impl Iterator<Item = f64> {
    let [p0, p1, p2, p3] = [axis(c[0]), axis(c[1]), axis(c[2]), axis(c[3])];
    let a = -p0 + 3.0 * p1 - 3.0 * p2 + p3;
    let b = 2.0 * (p0 - 2.0 * p1 + p2);
    let d = p1 - p0;
    let roots = if a.abs() < 1e-12 {
        if b.abs() < 1e-12 {
            [f64::NAN; 2]
        } else {
            [-d / b, f64::NAN]
        }
    } else {
        // NaN when there are none, which the filter drops.
        let q = (b * b - 4.0 * a * d).sqrt();
        [(-b + q) / (2.0 * a), (-b - q) / (2.0 * a)]
    };
    roots.into_iter().filter(|t| *t > 0.0 && *t < 1.0)
}

fn split(c: &Cubic, t: f64) -> (Cubic, Cubic) {
    let (ab, bc, cd) = (c[0].lerp(c[1], t), c[1].lerp(c[2], t), c[2].lerp(c[3], t));
    let (abc, bcd) = (ab.lerp(bc, t), bc.lerp(cd, t));
    let m = abc.lerp(bcd, t);
    ([c[0], ab, abc, m], [m, bcd, cd, c[3]])
}

/// The nearest point on a line to `p`, and how far along it is.
fn nearest_on_line(a: Point, b: Point, p: Point) -> (Point, f64) {
    let d = b.sub(a);
    let l = d.dot(d);
    let t = if l < EPS * EPS {
        0.0
    } else {
        (p.sub(a).dot(d) / l).clamp(0.0, 1.0)
    };
    (a.lerp(b, t), t)
}

fn nearest_on_segment(c: &Cubic, straight: bool, p: Point) -> (f64, f64) {
    if straight {
        let (q, t) = nearest_on_line(c[0], c[3], p);
        return (t, q.sub(p).len());
    }
    let dist = |t: f64| at(c, t).sub(p).len();
    let steps = 64;
    let coarse = (0..=steps)
        .map(|i| i as f64 / steps as f64)
        .min_by(|a, b| dist(*a).total_cmp(&dist(*b)))
        .unwrap_or(0.0);
    // Narrow in around the best sample.
    let (mut lo, mut hi) = (
        (coarse - 1.0 / steps as f64).max(0.0),
        (coarse + 1.0 / steps as f64).min(1.0),
    );
    for _ in 0..30 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if dist(a) < dist(b) { hi = b } else { lo = a }
    }
    let t = (lo + hi) / 2.0;
    (t, dist(t))
}

// MARK: Curve fitting, after Philip J. Schneider's "An Algorithm for
// Automatically Fitting Digitized Curves" (Graphics Gems, 1990).

/// Fits cubics to points. `t1` and `t2` are the directions into the stroke at
/// its two ends.
fn fit(pts: &[Point], t1: Point, t2: Point, tolerance: f64, out: &mut Vec<Cubic>) {
    let n = pts.len();
    let (first, last) = (pts[0], pts[n - 1]);
    if n == 2 {
        let d = last.sub(first).len() / 3.0;
        out.push([first, first.add(t1.mul(d)), last.add(t2.mul(d)), last]);
        return;
    }
    // How far along the stroke each point is.
    let mut u = vec![0.0; n];
    for i in 1..n {
        u[i] = u[i - 1] + pts[i].sub(pts[i - 1]).len();
    }
    let total = u[n - 1];
    u.iter_mut().for_each(|v| *v /= total);
    let mut worst = n / 2;
    for _ in 0..8 {
        let c = fit_one(pts, &u, t1, t2);
        let (error, i) = (1..n - 1)
            .map(|i| (at(&c, u[i]).sub(pts[i]).len(), i))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .expect("more than two points");
        if error <= tolerance {
            out.push(c);
            return;
        }
        worst = i;
        // Far off: improving the parameters will not save it.
        if error > tolerance * 8.0 {
            break;
        }
        for (v, p) in u.iter_mut().zip(pts) {
            *v = newton(&c, *p, *v);
        }
    }
    let ahead = pts[worst - 1].sub(pts[worst + 1]);
    let mid = if ahead.len() < EPS {
        pts[worst - 1].sub(pts[worst])
    } else {
        ahead
    }
    .unit();
    fit(&pts[..=worst], t1, mid, tolerance, out);
    fit(&pts[worst..], mid.mul(-1.0), t2, tolerance, out);
}

/// The least-squares cubic through a run's ends with the given directions.
fn fit_one(pts: &[Point], u: &[f64], t1: Point, t2: Point) -> Cubic {
    let (first, last) = (pts[0], pts[pts.len() - 1]);
    let (mut c00, mut c01, mut c11, mut x0, mut x1) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (p, &t) in pts.iter().zip(u) {
        let v = 1.0 - t;
        let (b0, b1, b2, b3) = (v * v * v, 3.0 * t * v * v, 3.0 * t * t * v, t * t * t);
        let (a1, a2) = (t1.mul(b1), t2.mul(b2));
        c00 += a1.dot(a1);
        c01 += a1.dot(a2);
        c11 += a2.dot(a2);
        let rest = p.sub(first.mul(b0 + b1)).sub(last.mul(b2 + b3));
        x0 += a1.dot(rest);
        x1 += a2.dot(rest);
    }
    let det = c00 * c11 - c01 * c01;
    let span = last.sub(first).len();
    let (mut l, mut r) = if det.abs() < 1e-12 {
        (0.0, 0.0)
    } else {
        ((x0 * c11 - x1 * c01) / det, (c00 * x1 - c01 * x0) / det)
    };
    // Handles behind the ends turn back, and ones longer than half the stroke
    // loop past it between points, where the error does not show. An arc of up
    // to a half circle needs less.
    let far = pts.windows(2).map(|w| w[1].sub(w[0]).len()).sum::<f64>() / 2.0;
    if l < 1e-3 * span || r < 1e-3 * span || l > far || r > far {
        (l, r) = (span / 3.0, span / 3.0);
    }
    [first, first.add(t1.mul(l)), last.add(t2.mul(r)), last]
}

/// One step toward the parameter where the curve is nearest to `p`.
fn newton(c: &Cubic, p: Point, t: f64) -> f64 {
    let v = 1.0 - t;
    let d1 = c[1]
        .sub(c[0])
        .mul(3.0 * v * v)
        .add(c[2].sub(c[1]).mul(6.0 * v * t))
        .add(c[3].sub(c[2]).mul(3.0 * t * t));
    let d2 = c[2]
        .sub(c[1].mul(2.0))
        .add(c[0])
        .mul(6.0 * v)
        .add(c[3].sub(c[2].mul(2.0)).add(c[1]).mul(6.0 * t));
    let e = at(c, t).sub(p);
    let den = d1.dot(d1) + e.dot(d2);
    if den.abs() < 1e-12 {
        t
    } else {
        (t - e.dot(d1) / den).clamp(0.0, 1.0)
    }
}

// MARK: Reading SVG path data

struct Parser<'a> {
    src: &'a [u8],
    at: usize,
    subpaths: Vec<Subpath>,
    /// The current point.
    p: Point,
    /// Where the current subpath started, which `Z` goes back to.
    start: Point,
    /// The last curve's second control point, for `S`, or control, for `T`.
    cubic: Option<Point>,
    quad: Option<Point>,
    /// After `Z`, drawing goes on in a new subpath from its start.
    fresh: bool,
}

impl<'a> Parser<'a> {
    fn new(d: &'a str) -> Self {
        Parser {
            src: d.as_bytes(),
            at: 0,
            subpaths: Vec::new(),
            p: Point::default(),
            start: Point::default(),
            cubic: None,
            quad: None,
            fresh: true,
        }
    }

    fn run(mut self) -> Result<PathData, String> {
        let mut command: Option<u8> = None;
        loop {
            self.skip();
            let Some(&c) = self.src.get(self.at) else {
                break;
            };
            if c.is_ascii_alphabetic() {
                self.at += 1;
                if command.is_none() && !matches!(c, b'M' | b'm') {
                    return Err("path data must start with `M`".into());
                }
                command = Some(c);
            } else {
                // More numbers repeat the command; after a move they are lines.
                command = match command {
                    Some(b'M') => Some(b'L'),
                    Some(b'm') => Some(b'l'),
                    Some(b'Z' | b'z') | None => return Err(self.unexpected()),
                    same => same,
                };
            }
            self.step(command.expect("just set"))?;
        }
        let mut path = PathData {
            subpaths: self.subpaths,
        };
        path.subpaths.iter_mut().for_each(close_seam);
        path.subpaths.retain(|s| s.anchors.len() > 1);
        if path.subpaths.is_empty() {
            return Err("path data draws nothing".into());
        }
        Ok(path)
    }

    fn step(&mut self, command: u8) -> Result<(), String> {
        let relative = command.is_ascii_lowercase();
        let from = if relative { self.p } else { Point::default() };
        let (cubic, quad) = (self.cubic.take(), self.quad.take());
        match command.to_ascii_uppercase() {
            b'M' => {
                self.p = self.point(from)?;
                self.start = self.p;
                self.fresh = true;
            }
            b'L' => {
                let to = self.point(from)?;
                self.line(to);
            }
            b'H' => {
                let to = Point::new(from.x + self.num()?, self.p.y);
                self.line(to);
            }
            b'V' => {
                let to = Point::new(self.p.x, from.y + self.num()?);
                self.line(to);
            }
            b'C' => {
                let (a, b, to) = (self.point(from)?, self.point(from)?, self.point(from)?);
                self.curve(a, b, to);
                self.cubic = Some(b);
            }
            b'S' => {
                let a = cubic.map_or(self.p, |c| self.p.mul(2.0).sub(c));
                let (b, to) = (self.point(from)?, self.point(from)?);
                self.curve(a, b, to);
                self.cubic = Some(b);
            }
            b'Q' => {
                let (q, to) = (self.point(from)?, self.point(from)?);
                self.quadratic(q, to);
            }
            b'T' => {
                let q = quad.map_or(self.p, |c| self.p.mul(2.0).sub(c));
                let to = self.point(from)?;
                self.quadratic(q, to);
            }
            b'A' => {
                let (rx, ry, turn) = (self.num()?, self.num()?, self.num()?);
                let (large, sweep) = (self.flag()?, self.flag()?);
                let to = self.point(from)?;
                self.arc(rx.abs(), ry.abs(), turn.to_radians(), large, sweep, to);
            }
            b'Z' => {
                if let Some(s) = self.subpaths.last_mut().filter(|_| !self.fresh) {
                    s.closed = true;
                }
                self.p = self.start;
                self.fresh = true;
            }
            _ => return Err(format!("`{}` is not a path command", command as char)),
        }
        Ok(())
    }

    fn current(&mut self) -> &mut Vec<Anchor> {
        if self.fresh {
            self.fresh = false;
            self.start = self.p;
            self.subpaths.push(Subpath {
                anchors: vec![Anchor::corner(self.p)],
                closed: false,
            });
        }
        &mut self.subpaths.last_mut().expect("just added").anchors
    }

    fn line(&mut self, to: Point) {
        self.current().push(Anchor::corner(to));
        self.p = to;
    }

    fn curve(&mut self, a: Point, b: Point, to: Point) {
        let anchors = self.current();
        anchors.last_mut().expect("starts with one").after = Some(a);
        anchors.push(Anchor {
            before: Some(b),
            ..Anchor::corner(to)
        });
        self.p = to;
    }

    fn quadratic(&mut self, q: Point, to: Point) {
        let a = self.p.lerp(q, 2.0 / 3.0);
        let b = to.lerp(q, 2.0 / 3.0);
        self.curve(a, b, to);
        self.quad = Some(q);
    }

    /// An elliptical arc as cubics, by the SVG specification's conversion from
    /// end points to a center (appendix B.2.4).
    fn arc(&mut self, rx: f64, ry: f64, turn: f64, large: bool, sweep: bool, to: Point) {
        let from = self.p;
        if from.sub(to).len() < 1e-12 {
            return;
        }
        if rx < 1e-12 || ry < 1e-12 {
            return self.line(to);
        }
        let (sin, cos) = turn.sin_cos();
        let half = from.sub(to).mul(0.5);
        let q = Point::new(cos * half.x + sin * half.y, -sin * half.x + cos * half.y);
        // Radii too small to reach grow until they do.
        let grow = ((q.x / rx).powi(2) + (q.y / ry).powi(2)).sqrt().max(1.0);
        let (rx, ry) = (rx * grow, ry * grow);
        let (a, b) = ((rx * q.y).powi(2), (ry * q.x).powi(2));
        let k = (((rx * ry).powi(2) - a - b) / (a + b)).max(0.0).sqrt();
        let k = if large == sweep { -k } else { k };
        let c = Point::new(k * rx * q.y / ry, -k * ry * q.x / rx);
        let mid = from.add(to).mul(0.5);
        let center = Point::new(cos * c.x - sin * c.y + mid.x, sin * c.x + cos * c.y + mid.y);
        let angle = |x: f64, y: f64| (y / ry).atan2(x / rx);
        let t0 = angle(q.x - c.x, q.y - c.y);
        let mut delta = angle(-q.x - c.x, -q.y - c.y) - t0;
        let full = std::f64::consts::TAU;
        if sweep && delta < 0.0 {
            delta += full;
        } else if !sweep && delta > 0.0 {
            delta -= full;
        }
        // One cubic for each quarter turn or less.
        let count = (delta.abs() / (full / 4.0) - 1e-9).ceil().max(1.0) as usize;
        let step = delta / count as f64;
        let h = 4.0 / 3.0 * (step / 4.0).tan();
        let place = |x: f64, y: f64| {
            let (x, y) = (x * rx, y * ry);
            Point::new(cos * x - sin * y + center.x, sin * x + cos * y + center.y)
        };
        for i in 0..count {
            let (s0, c0) = (t0 + step * i as f64).sin_cos();
            let (s1, c1) = (t0 + step * (i + 1) as f64).sin_cos();
            let end = if i + 1 == count { to } else { place(c1, s1) };
            self.curve(
                place(c0 - h * s0, s0 + h * c0),
                place(c1 + h * s1, s1 - h * c1),
                end,
            );
        }
    }

    fn skip(&mut self) {
        while self
            .src
            .get(self.at)
            .is_some_and(|c| c.is_ascii_whitespace() || *c == b',')
        {
            self.at += 1;
        }
    }

    fn unexpected(&self) -> String {
        match self.src.get(self.at) {
            Some(_) => {
                let rest = String::from_utf8_lossy(&self.src[self.at..]);
                let c = rest.chars().next().unwrap_or('?');
                format!("unexpected `{c}` at character {}", self.at + 1)
            }
            None => "path data ends in the middle of a command".into(),
        }
    }

    fn point(&mut self, from: Point) -> Result<Point, String> {
        Ok(Point::new(from.x + self.num()?, from.y + self.num()?))
    }

    /// Arc flags are one digit, and can run into what follows.
    fn flag(&mut self) -> Result<bool, String> {
        self.skip();
        match self.src.get(self.at) {
            Some(c @ (b'0' | b'1')) => {
                self.at += 1;
                Ok(*c == b'1')
            }
            _ => Err(self.unexpected()),
        }
    }

    fn num(&mut self) -> Result<f64, String> {
        self.skip();
        let start = self.at;
        let peek = |at: usize| self.src.get(at).copied().unwrap_or(0);
        let mut i = start;
        if matches!(peek(i), b'+' | b'-') {
            i += 1;
        }
        let digits = i;
        while peek(i).is_ascii_digit() {
            i += 1;
        }
        let mut any = i > digits;
        if peek(i) == b'.' {
            let point = i + 1;
            i = point;
            while peek(i).is_ascii_digit() {
                i += 1;
            }
            any |= i > point;
        }
        if !any {
            return Err(self.unexpected());
        }
        if matches!(peek(i), b'e' | b'E') {
            let mut j = i + 1;
            if matches!(peek(j), b'+' | b'-') {
                j += 1;
            }
            if peek(j).is_ascii_digit() {
                while peek(j).is_ascii_digit() {
                    j += 1;
                }
                i = j;
            }
        }
        self.at = i;
        std::str::from_utf8(&self.src[start..i])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("a number at character {} is out of range", start + 1))
    }
}

/// A closed subpath drawn all the way back to its start has its first point
/// twice. One anchor is left, so moving it moves both ends.
fn close_seam(s: &mut Subpath) {
    if !s.closed || s.anchors.len() < 3 {
        return;
    }
    let (first, last) = (s.anchors[0], s.anchors[s.anchors.len() - 1]);
    if first.point().sub(last.point()).len() < 1e-3 {
        s.anchors.pop();
        s.anchors[0].before = last.before;
    }
}
