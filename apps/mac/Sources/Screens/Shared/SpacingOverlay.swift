import CoreText
import Foundation
import QuartzCore

// Changing an auto layout frame's gap and padding on the canvas, in both apps: where
// the handles are, what a drag does, and how they look. The edits and the tokens they
// step through are in `SpacingHandlesModel.swift`.

/// A handle for one padding side or one gap, in view points.
struct SpacingHandle {
    /// How large handles are, for what takes hold of them.
    struct Size {
        /// Across an area with less than this, a handle would cover what is in it.
        let least: CGFloat
        let length: CGFloat
        let thickness: CGFloat
        /// How far inside the frame's edge the grip stays with little or no padding.
        let inset: CGFloat

        static let pointer = Size(least: 24, length: 24, thickness: 4, inset: 6)
        static let finger = Size(least: 44, length: 32, thickness: 6, inset: 10)
    }

    /// The smallest space a finger hits well.
    static let reach: CGFloat = 44

    let field: SpacingField
    /// Which of the gaps; they all change together.
    let index: Int
    /// The space it changes.
    let area: CGRect
    /// The handle drawn in the middle of it. Null where there is no room for one: the
    /// space still shows, and zooming in makes some.
    private(set) var grip: CGRect
    /// Dragged sideways rather than up and down.
    let horizontal: Bool
    /// 1 when dragging right or down makes the space bigger.
    let sign: CGFloat

    /// Where a drag can begin: more than the grip, which is thin.
    var target: CGRect { grip.insetBy(dx: horizontal ? -6 : -3, dy: horizontal ? -3 : -6) }
    /// The same for a finger.
    var touchTarget: CGRect {
        grip.isNull ? .null : CGRect(x: grip.midX - Self.reach / 2, y: grip.midY - Self.reach / 2, width: Self.reach, height: Self.reach)
    }

    private init?(_ field: SpacingField, index: Int = 0, area: CGRect, horizontal: Bool, sign: CGFloat, size: Size) {
        // On a zoomed-out or tiny frame, handles would cover what is in it.
        let across = horizontal ? area.height : area.width
        guard across >= size.least else { return nil }
        self.field = field
        self.index = index
        self.area = area
        self.horizontal = horizontal
        self.sign = sign
        let length = min(size.length, across / 2)
        let grip = horizontal ? CGSize(width: size.thickness, height: length) : CGSize(width: length, height: size.thickness)
        var center = CGPoint(x: area.midX, y: area.midY)
        // With little or no padding, the grip stays just inside the frame's edge.
        if field.isPadding {
            if horizontal { center.x = sign > 0 ? max(center.x, area.minX + size.inset) : min(center.x, area.maxX - size.inset) }
            else { center.y = sign > 0 ? max(center.y, area.minY + size.inset) : min(center.y, area.maxY - size.inset) }
        }
        self.grip = CGRect(x: center.x - grip.width / 2, y: center.y - grip.height / 2, width: grip.width, height: grip.height)
    }

    /// Every handle of a frame. Padding grows as its handle is dragged toward
    /// the frame's content. Each one's touch target stays clear of `taken`, the
    /// targets of other handles, and has no grip where there is no room for that.
    static func all(for spacing: Spacing, frame: CGRect, zoom: CGFloat, size: Size = .pointer, avoiding taken: [CGRect] = [],
                    viewRect: (CGRect) -> CGRect) -> [SpacingHandle] {
        let p = spacing.padding
        let (top, bottom) = (p.top * zoom, p.bottom * zoom)
        // Where they are on the screen.
        let left = (spacing.rightToLeft ? p.right : p.left) * zoom
        let right = (spacing.rightToLeft ? p.left : p.right) * zoom
        let sideHeight = max(frame.height - top - bottom, 0)
        var handles: [SpacingHandle?] = []
        if frame.height >= 40 {
            handles += [
                SpacingHandle(.top, area: CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: top),
                              horizontal: false, sign: 1, size: size),
                SpacingHandle(.bottom, area: CGRect(x: frame.minX, y: frame.maxY - bottom, width: frame.width, height: bottom),
                              horizontal: false, sign: -1, size: size),
            ]
        }
        if frame.width >= 40 {
            handles += [
                SpacingHandle(spacing.rightToLeft ? .right : .left, area: CGRect(x: frame.minX, y: frame.minY + top, width: left, height: sideHeight),
                              horizontal: true, sign: 1, size: size),
                SpacingHandle(spacing.rightToLeft ? .left : .right, area: CGRect(x: frame.maxX - right, y: frame.minY + top, width: right, height: sideHeight),
                              horizontal: true, sign: -1, size: size),
            ]
        }
        handles += spacing.gaps.enumerated().map { i, gap in
            SpacingHandle(.gap, index: i, area: viewRect(gap.rect.cgRect), horizontal: gap.horizontal,
                          sign: gap.horizontal && spacing.rightToLeft ? -1 : 1, size: size)
        }
        return handles.compactMap { $0?.clear(of: taken) }
    }

    /// This one, moved along its area as little as it takes.
    private func clear(of taken: [CGRect]) -> SpacingHandle {
        func isClear(_ h: SpacingHandle) -> Bool { !taken.contains { $0.intersects(h.touchTarget) } }
        guard !isClear(self) else { return self }
        let half = Self.reach / 2, middle = horizontal ? grip.midY : grip.midX
        let start = (horizontal ? area.minY : area.minX) + half, end = (horizontal ? area.maxY : area.maxX) - half
        var nearest: (handle: SpacingHandle, by: CGFloat)?
        for other in taken {
            let (before, after) = horizontal ? (other.minY - half, other.maxY + half) : (other.minX - half, other.maxX + half)
            for place in [before, after] where place >= start && place <= end {
                let by = place - middle
                var moved = self
                moved.grip = horizontal ? grip.offsetBy(dx: 0, dy: by) : grip.offsetBy(dx: by, dy: 0)
                if isClear(moved), nearest.map({ abs(by) < abs($0.by) }) ?? true { nearest = (moved, by) }
            }
        }
        if let nearest { return nearest.handle }
        var gripless = self
        gripless.grip = .null
        return gripless
    }
}

extension [SpacingHandle] {
    /// The one to take hold of at a point. Targets can overlap in a small frame: the
    /// closest grip wins.
    func at(_ p: CGPoint, touch: Bool = false) -> SpacingHandle? {
        filter { (touch ? $0.touchTarget : $0.target).contains(p) }
            .min { hypot($0.grip.midX - p.x, $0.grip.midY - p.y) < hypot($1.grip.midX - p.x, $1.grip.midY - p.y) }
    }
}

// MARK: A drag

/// A handle being dragged.
struct SpacingDrag {
    let node: String
    let handle: SpacingHandle
    /// In view points.
    let start: CGPoint
    /// The frame's spacing before the drag.
    let before: Spacing
    /// Where the drag is now; nil until the pointer has really moved.
    fileprivate(set) var field: SpacingField?
    fileprivate(set) var step: SpacingStep?

    /// Whether letting go here would change anything.
    var changes: Bool {
        guard let field, let step else { return false }
        return before.value(field) != step.value
    }
}

extension DocumentModel {
    func startSpacing(_ handle: SpacingHandle, at p: CGPoint) -> SpacingDrag? {
        guard let id = selection, let before = selectedSpacing() else { return nil }
        return SpacingDrag(node: id, handle: handle, start: p, before: before)
    }

    /// Follows a dragged handle to the nearest token, and shows the frame with it.
    /// `allSides` changes the whole padding.
    func drag(_ drag: inout SpacingDrag, to p: CGPoint, zoom: CGFloat, allSides: Bool) {
        let handle = drag.handle
        let distance = handle.horizontal ? p.x - drag.start.x : p.y - drag.start.y
        // A few points of slack so a click never changes anything.
        guard drag.field != nil || abs(distance) > 3, let from = drag.before.value(handle.field) else { return }
        let field = allSides && handle.field.isPadding ? .padding : handle.field
        let raw = max(from + distance * handle.sign / zoom, 0)
        // Back where it began is what it was, even a raw size beside a token.
        let token = spacingToken(field, on: drag.node)
        let step = field == handle.field && !strictTokens && abs(raw - from) < 0.5
            ? SpacingStep(token: token, reference: token.map { "{\($0)}" }, value: from)
            : dragStep(field, to: raw, reach: 5 / zoom)
        guard let step else { return }
        let moved = drag.field != field || drag.step?.value != step.value
        drag.field = field
        drag.step = step
        guard moved else { return }
        if drag.changes { preview(field.path, stored(step), on: drag.node) } else { endPreview() }
    }

    /// Lets go of the handle, as one undo step. Returns whether that changed anything.
    @discardableResult
    func finish(_ drag: SpacingDrag) -> Bool {
        guard drag.changes, let field = drag.field, let step = drag.step else {
            cancel(drag)
            return false
        }
        return setSpacing(field, to: step, on: drag.node)
    }

    func cancel(_ drag: SpacingDrag) {
        if drag.field != nil { endPreview() }
    }

    /// "Top padding · space.md · 16 pt", for the label on the canvas. `step` is where a
    /// drag is now.
    func spacingWords(_ field: SpacingField, _ step: SpacingStep?, of spacing: Spacing, on id: String) -> String {
        let token = step != nil ? step?.token : spacingToken(field, on: id)
        let value = step?.value ?? spacing.value(field) ?? 0
        return [field.title, token.map(tokenName), "\(formatted(value)) pt"].compactMap { $0 }.joined(separator: " · ")
    }
}

// MARK: Drawing

/// Draws the spacing of the selected frame: a tint and an edge on each space, a grip
/// in it, and a label beside the one in use. They are on the design, which can be
/// white or black in either appearance, so the color is made dark enough for white,
/// and white beside it shows it on the rest.
final class SpacingOverlay: CALayer {
    struct Look {
        let color: CGColor
        let contrast: Bool
        /// For the label.
        let font: CTFont
        let scale: CGFloat
    }

    private static let white = CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1)

    private let areas = CAShapeLayer()
    private let activeAreas = CAShapeLayer()
    private let keyline = CAShapeLayer()
    private let edges = CAShapeLayer()
    private let grips = CAShapeLayer()
    private let badge = CALayer()
    private let label = CATextLayer()

    /// What the edges and grips are drawn in.
    var colors: [CGColor] { [edges.strokeColor, grips.fillColor].compactMap { $0 } }
    /// What is beside them.
    var keylineColors: [CGColor] { [keyline.strokeColor, grips.strokeColor].compactMap { $0 } }

    override init() {
        super.init()
        [areas, activeAreas, keyline, edges, grips, badge].forEach(addSublayer)
        for l in [keyline, edges] { l.fillColor = nil }
        keyline.strokeColor = Self.white
        grips.strokeColor = Self.white
        badge.addSublayer(label)
        badge.cornerRadius = 5
        // Dark in both appearances, so the text always has the contrast it needs.
        badge.backgroundColor = CGColor(srgbRed: 0, green: 0, blue: 0, alpha: 0.85)
        label.foregroundColor = Self.white
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `active` is the handle in use; `fields` are those it changes.
    /// Call with Core Animation actions off: nothing here animates.
    func update(_ handles: [SpacingHandle], active: SpacingHandle?, fields: Set<SpacingField>, text: String?,
                within visible: CGRect, look: Look) {
        isHidden = handles.isEmpty
        guard !handles.isEmpty else { return }
        let contrast = look.contrast, color = look.color.onDesign
        let all = CGMutablePath(), chosen = CGMutablePath(), lines = CGMutablePath(), inner = CGMutablePath(), pills = CGMutablePath()
        let width: CGFloat = contrast ? 2 : 1
        for h in handles {
            (fields.contains(h.field) ? chosen : all).addRect(h.area)
            // All inside the space, so that they don't cover what is beside it. Where there
            // is no room for that, the grip is enough.
            let across = min(h.area.width, h.area.height)
            if across >= 2 * width { lines.addRect(h.area.insetBy(dx: width / 2, dy: width / 2)) }
            if across >= 2 * width + 2 { inner.addRect(h.area.insetBy(dx: width + 0.5, dy: width + 0.5)) }
            guard !h.grip.isNull else { continue }
            let grip = contrast ? h.grip.insetBy(dx: -1, dy: -1) : h.grip
            let radius = min(grip.width, grip.height) / 2
            pills.addRoundedRect(in: grip, cornerWidth: radius, cornerHeight: radius)
        }
        areas.path = all
        activeAreas.path = chosen
        edges.path = lines
        keyline.path = inner
        grips.path = pills
        areas.fillColor = color.copy(alpha: contrast ? 0.2 : 0.1)
        activeAreas.fillColor = color.copy(alpha: contrast ? 0.45 : 0.3)
        // An edge as well as a tint, which is too faint to rely on.
        edges.strokeColor = color
        edges.lineWidth = width
        grips.fillColor = color
        grips.lineWidth = contrast ? 2 : 1

        badge.isHidden = text == nil || active == nil
        guard let text, let active else { return }
        label.font = look.font
        label.fontSize = CTFontGetSize(look.font)
        label.string = text
        label.contentsScale = look.scale
        let height = CTFontGetAscent(look.font) + CTFontGetDescent(look.font) + CTFontGetLeading(look.font)
        var box = CGRect(x: 0, y: 0, width: CanvasTyping.width(of: text, in: look.font) + 12, height: ceil(height) + 6)
        // Beside the grip, clear of the pointer, and never outside the canvas.
        box.origin = active.horizontal
            ? CGPoint(x: active.grip.midX - box.width / 2, y: active.grip.maxY + 8)
            : CGPoint(x: active.grip.maxX + 12, y: active.grip.midY - box.height / 2)
        box.origin.x = min(max(box.minX, visible.minX + 4), visible.maxX - box.width - 4)
        box.origin.y = min(max(box.minY, visible.minY + 4), visible.maxY - box.height - 4)
        badge.frame = box
        label.frame = badge.bounds.insetBy(dx: 7, dy: 3)
    }
}
