import AppKit

// Vector paths on the canvas: the pen and pencil, and dragging a path's points
// and handles. `PathEditing.swift` has the edits themselves.

/// What the canvas keeps while a path is drawn or edited.
final class PathCanvas {
    let overlay = PathOverlay()
    fileprivate var drag: PathDrag?
    /// True while the button is down on a new pen point, whose handles follow.
    fileprivate var pulling = false
    /// The freehand stroke so far, in screen points.
    fileprivate var pencil: [CGPoint]?
    /// Where the next pen point would go, in screen points.
    fileprivate var pointer: CGPoint?
    /// The arrow keys moved the pointer, so it needs a mark of its own.
    fileprivate var keyboard = false
    /// Kept while a path is edited, so VoiceOver stays on a point as it moves.
    fileprivate var elements: [PointID: PathPointElement] = [:]
}

/// Points or a handle being dragged.
private struct PathDrag {
    let start: CGPoint
    /// The path before the drag, which every preview counts from.
    let path: PathShape
    var delta = CGSize.zero
    var split = false
    /// A Shift-click on a selected point takes it out, unless it was dragged.
    var deselect: PointID?
}

extension CanvasNSView {
    private func viewPoint(_ p: CGPoint) -> CGPoint { viewRect(CGRect(origin: p, size: .zero)).origin }

    /// Points land on whole points until the view is close enough to place
    /// them finer.
    private func snapped(_ v: CGFloat) -> CGFloat { zoom < 4 ? v.rounded() : (v * 10).rounded() / 10 }
    private func snapped(_ p: CGPoint) -> CGPoint { CGPoint(x: snapped(p.x), y: snapped(p.y)) }

    // MARK: Mouse

    /// Starts drawing or dragging. False when the click is for the canvas.
    func pathMouseDown(at p: CGPoint, event: NSEvent) -> Bool {
        guard let model else { return false }
        switch model.tool {
        case .pen:
            penDown(at: p, event: event)
            return true
        case .pencil:
            paths.pencil = [localPoint(p)]
            return true
        case .select:
            return pointDown(at: p, event: event)
        default:
            return false
        }
    }

    private func penDown(at p: CGPoint, event: NSEvent) {
        guard let model else { return }
        paths.keyboard = false
        if let anchors = model.penDraft?.anchors, let first = anchors.first, let last = anchors.last {
            // The first point closes the path; the last one ends it.
            if anchors.count > 1, near(p, viewPoint(first.point)) { return model.finishPen(closed: true) }
            if event.clickCount > 1 || near(p, viewPoint(last.point), 3) { return model.finishPen() }
        }
        let at = penPosition(p, straight: event.modifierFlags.contains(.shift))
        paths.pointer = at
        paths.pulling = true
        model.addPenPoint(at)
    }

    /// Where a pen point goes. Holding Shift keeps the line at 45° steps.
    private func penPosition(_ p: CGPoint, straight: Bool) -> CGPoint {
        let at = localPoint(p)
        guard straight, let last = model?.penDraft?.anchors.last?.point else { return snapped(at) }
        return snapped(Self.straightened(at, from: last))
    }

    private static func straightened(_ p: CGPoint, from o: CGPoint) -> CGPoint {
        let step = CGFloat.pi / 4
        let angle = (atan2(p.y - o.y, p.x - o.x) / step).rounded() * step
        let length = (p.x - o.x) * cos(angle) + (p.y - o.y) * sin(angle)
        return CGPoint(x: o.x + cos(angle) * length, y: o.y + sin(angle) * length)
    }

    private func near(_ a: CGPoint, _ b: CGPoint, _ reach: CGFloat = 8) -> Bool { hypot(a.x - b.x, a.y - b.y) <= reach }

    private func pointDown(at p: CGPoint, event: NSEvent) -> Bool {
        guard let model, let path = model.editedPath() else { return false }
        let shift = event.modifierFlags.contains(.shift)
        // Handles first: a short one sits on its point.
        for id in model.pathSelection.points {
            for side in [HandleSide.out, .in] {
                guard let h = path.anchor(id)?.handle(side), near(p, viewPoint(h)) else { continue }
                model.selectPoints([id], handle: side)
                paths.drag = PathDrag(start: p, path: path)
                return true
            }
        }
        let hit = path.points.filter { path.anchor($0).map { near(p, viewPoint($0.point)) } ?? false }
            .min { a, b in distance(p, path, a) < distance(p, path, b) }
        if let hit {
            if event.clickCount == 2 {
                model.selectPoints([hit])
                model.setPoints(smooth: !model.selectedPointsAreSmooth)
                return true
            }
            var drag = PathDrag(start: p, path: path)
            let selected = model.pathSelection.points.contains(hit)
            if shift, selected {
                drag.deselect = hit
            } else if shift {
                model.selectPoints(model.pathSelection.points + [hit])
            } else {
                model.selectPoints(selected ? model.pathSelection.points : [hit])
            }
            paths.drag = drag
            return true
        }
        let outline = path.cgPath(viewPoint)
        if outline.copy(strokingWithWidth: 12, lineCap: .round, lineJoin: .round, miterLimit: 10).contains(p) {
            if event.clickCount == 2 { model.insertPoint(at: localPoint(p)) } else { model.pathSelection = PathSelection() }
            return true
        }
        // A click beside the path leaves it; one inside only lets go of the points.
        if model.layer(at: localPoint(p), slack: pickSlack) == model.editingPath {
            model.pathSelection = PathSelection()
            return true
        }
        model.stopEditingPath()
        return false
    }

    private func distance(_ p: CGPoint, _ path: PathShape, _ id: PointID) -> CGFloat {
        guard let a = path.anchor(id).map({ viewPoint($0.point) }) else { return .infinity }
        return hypot(a.x - p.x, a.y - p.y)
    }

    /// Follows the pointer. False when no path is being drawn or dragged.
    func pathMouseDragged(to p: CGPoint, event: NSEvent) -> Bool {
        guard let model else { return false }
        if paths.pencil != nil {
            paths.pencil?.append(localPoint(p))
            updateOverlay()
            return true
        }
        if paths.pulling, var draft = model.penDraft, var last = draft.anchors.last {
            // Dragging pulls both handles out of the point, which makes it smooth.
            var to = localPoint(p)
            if event.modifierFlags.contains(.shift) { to = Self.straightened(to, from: last.point) }
            to = snapped(to)
            let pulled = hypot(to.x - last.x, to.y - last.y) * zoom > 4
            last.out = pulled ? PathPoint(to) : nil
            last.in = pulled ? PathPoint(CGPoint(x: 2 * last.x - to.x, y: 2 * last.y - to.y)) : nil
            draft.anchors[draft.anchors.count - 1] = last
            model.penDraft = draft
            updateOverlay()
            return true
        }
        guard var drag = paths.drag else { return paths.pulling }
        // A few points of slack so a click never moves anything.
        guard drag.delta != .zero || near(p, drag.start, 3) == false else { return true }
        var dx = (p.x - drag.start.x) / zoom, dy = (p.y - drag.start.y) / zoom
        if event.modifierFlags.contains(.shift), model.pathSelection.handle == nil {
            if abs(dx) > abs(dy) { dy = 0 } else { dx = 0 }
        }
        let delta = CGSize(width: snapped(dx), height: snapped(dy))
        let split = event.modifierFlags.contains(.option)
        guard delta != drag.delta || split != drag.split else { return true }
        drag.delta = delta
        drag.split = split
        drag.deselect = nil
        paths.drag = drag
        if let id = model.editingPath, let edit = model.moveEdit(dx: delta.width, dy: delta.height, in: drag.path, split: split) {
            model.previewPath([edit], on: id)
        }
        updateOverlay()
        return true
    }

    func pathMouseUp(at p: CGPoint) -> Bool {
        guard let model else { return false }
        if let stroke = paths.pencil {
            paths.pencil = nil
            // Ending where it began closes the shape.
            let closed = stroke.count > 8 && near(viewPoint(stroke[0]), p, 10)
            if stroke.contains(where: { !near(viewPoint($0), viewPoint(stroke[0]), 4) }) {
                model.finishPencil(stroke, tolerance: 2 / zoom, closed: closed)
            }
            updateOverlay()
            return true
        }
        if paths.pulling {
            paths.pulling = false
            return true
        }
        guard let drag = paths.drag else { return false }
        paths.drag = nil
        if drag.delta != .zero,
           let edit = model.moveEdit(dx: drag.delta.width, dy: drag.delta.height, in: drag.path, split: drag.split) {
            model.editPath([edit])
            if let said = model.pathSelectionDescription { model.announce(said) }
        } else if let id = drag.deselect {
            model.selectPoints(model.pathSelection.points.filter { $0 != id })
        }
        updateOverlay()
        return true
    }

    /// The line from the last pen point follows the pointer.
    func pathMouseMoved(to p: CGPoint, event: NSEvent) {
        guard model?.tool == .pen else { return }
        paths.keyboard = false
        paths.pointer = penPosition(p, straight: event.modifierFlags.contains(.shift))
        if model?.penDraft != nil { updateOverlay() }
    }

    // MARK: Keyboard

    /// Keys for drawing and for editing points. False for any other.
    func pathKeyDown(with event: NSEvent) -> Bool {
        guard let model, event.modifierFlags.isDisjoint(with: [.command, .option, .control]) else { return false }
        let step: CGFloat = event.modifierFlags.contains(.shift) ? 10 : 1
        let arrow: CGSize? = switch event.specialKey {
        case .leftArrow?: CGSize(width: -step, height: 0)
        case .rightArrow?: CGSize(width: step, height: 0)
        case .upArrow?: CGSize(width: 0, height: -step)
        case .downArrow?: CGSize(width: 0, height: step)
        default: nil
        }
        // Escape during a drag puts everything back.
        if event.keyCode == 53, paths.drag != nil || paths.pencil != nil {
            if paths.drag.map({ $0.delta != .zero }) == true { model.endPreview() }
            paths.drag = nil
            paths.pencil = nil
            return true
        }
        if model.tool == .pen { return penKeyDown(event, arrow: arrow) }
        guard model.tool == .select else { return false }
        guard model.editingPath != nil else {
            guard [36, 76].contains(event.keyCode), let id = model.selection, model.isPath(id) else { return false }
            model.editPoints(of: id)
            return true
        }
        if let arrow {
            model.nudgePoints(dx: arrow.width, dy: arrow.height)
            return true
        }
        switch event.specialKey {
        case .tab?: model.selectNextPoint()
        case .backTab?: model.selectNextPoint(backwards: true)
        default:
            switch event.keyCode {
            case 51, 117: model.deletePoints()
            case 36, 76: model.stopEditingPath()
            case 53:
                if model.pathSelection.isEmpty { model.stopEditingPath() } else { model.pathSelection = PathSelection() }
            default: return false
            }
        }
        return true
    }

    /// Where the pen is, or the middle of the screen before it has moved.
    private func penPlace(on screen: DocScreen) -> CGPoint {
        paths.pointer.map(snapped) ?? CGPoint(x: (screen.width / 2).rounded(), y: (screen.height / 2).rounded())
    }

    /// Space puts a point where the pen is. It does so when let go, as holding
    /// it pans the canvas.
    func penSpace() {
        guard let model, let screen = model.reply?.screen else { return }
        let at = penPlace(on: screen)
        paths.keyboard = true
        paths.pointer = at
        if at == model.penDraft?.anchors.first?.point, (model.penDraft?.anchors.count ?? 0) > 2 {
            model.finishPen(closed: true)
        } else if at == model.penDraft?.anchors.last?.point {
            NSSound.beep()
        } else {
            model.addPenPoint(at)
        }
    }

    /// The arrow keys move the pen, and Return ends the path, or places a
    /// shape when none is drawn. `penSpace` places points.
    private func penKeyDown(_ event: NSEvent, arrow: CGSize?) -> Bool {
        guard let model, let screen = model.reply?.screen else { return false }
        let first = model.penDraft?.anchors.first?.point
        var at = penPlace(on: screen)
        if let arrow {
            // The first press shows where the pen is.
            if paths.keyboard { at.x += arrow.width; at.y += arrow.height }
            paths.keyboard = true
            paths.pointer = at
            model.announce(at == first ? "\(model.place(at)), first point" : model.place(at))
            return true
        }
        switch event.keyCode {
        case 51 where model.penDraft != nil, 117 where model.penDraft != nil: model.removePenPoint()
        case 36, 76: model.placePath()
        // Escape keeps what is drawn, then leaves the tool as usual.
        case 53 where model.penDraft != nil: model.finishPen()
        default: return false
        }
        return true
    }

    // MARK: Drawing it

    func updatePaths() {
        let overlay = paths.overlay
        guard let model else { overlay.isHidden = true; return }
        if model.tool != .pen {
            paths.pulling = false
            paths.keyboard = false
            paths.pointer = nil
        }
        effectiveAppearance.performAsCurrentDrawingAppearance {
            if let stroke = paths.pencil {
                let line = CGMutablePath()
                line.addLines(between: stroke.map(viewPoint))
                overlay.update(outline: line)
            } else if model.tool == .pen, model.penDraft != nil || paths.keyboard {
                let anchors = model.penDraft?.anchors ?? []
                let draft = PathShape(subpaths: [PathSubpath(anchors: anchors, closed: false)])
                var next: CGPath?
                if let last = anchors.last, let to = paths.pointer, !paths.pulling {
                    let line = CGMutablePath()
                    line.move(to: viewPoint(last.point))
                    line.addCurve(to: viewPoint(to), control1: viewPoint(last.out?.cgPoint ?? last.point), control2: viewPoint(to))
                    next = line
                }
                overlay.update(outline: draft.cgPath(viewPoint), next: next, path: draft,
                               selection: PathSelection(points: Array(draft.points.suffix(1))),
                               pointer: paths.keyboard ? paths.pointer.map(viewPoint) : nil, place: viewPoint)
            } else if model.tool == .select, let path = model.editedPath() {
                overlay.update(outline: path.cgPath(viewPoint), path: path, selection: model.pathSelection, place: viewPoint)
            } else {
                overlay.isHidden = true
            }
        }
    }

    // MARK: VoiceOver

    /// The points of the path being edited, and the handles of those selected.
    /// Pressing one selects it; its actions move and change it.
    func pathAccessibility(in window: NSWindow) -> [NSAccessibilityElement] {
        guard let model, model.tool == .select, let path = model.editedPath() else {
            paths.elements = [:]
            return []
        }
        let points = path.points
        paths.elements = paths.elements.filter { points.contains($0.key) }
        return points.flatMap { id -> [NSAccessibilityElement] in
            guard let anchor = path.anchor(id) else { return [] }
            let el = paths.elements[id] ?? PathPointElement()
            paths.elements[id] = el
            let selected = model.pathSelection.points.contains(id)
            describe(el, id, nil, at: anchor.point, selected: selected && model.pathSelection.handle == nil, in: path, window)
            guard selected else { return [el] }
            return [el] + [HandleSide.in, .out].compactMap { side in
                guard let h = anchor.handle(side) else { return nil }
                let handle = el.handles[side] ?? PathPointElement()
                el.handles[side] = handle
                describe(handle, id, side, at: h, selected: model.pathSelection.handle == side, in: path, window)
                return handle
            }
        }
    }

    private func describe(_ el: PathPointElement, _ id: PointID, _ side: HandleSide?, at p: CGPoint, selected: Bool,
                          in path: PathShape, _ window: NSWindow) {
        guard let model else { return }
        let select = { [weak model] in model?.selectPoints([id], handle: side) }
        el.press = { select() }
        el.setAccessibilityParent(self)
        el.setAccessibilityEnabled(true)
        el.setAccessibilityRole(.button)
        el.setAccessibilityRoleDescription(side == nil ? "point" : "handle")
        el.setAccessibilityLabel(model.describe(id, handle: side, in: path))
        el.setAccessibilitySelected(selected)
        let v = viewPoint(p)
        el.setAccessibilityFrame(window.convertToScreen(convert(CGRect(x: v.x - 8, y: v.y - 8, width: 16, height: 16), to: nil)))
        func action(_ name: String, _ run: @escaping (DocumentModel) -> Void) -> NSAccessibilityCustomAction {
            NSAccessibilityCustomAction(name: name) { [weak model] in
                guard let model else { return false }
                select()
                run(model)
                return true
            }
        }
        var actions = [
            action("Move left") { $0.nudgePoints(dx: -1, dy: 0) },
            action("Move right") { $0.nudgePoints(dx: 1, dy: 0) },
            action("Move up") { $0.nudgePoints(dx: 0, dy: -1) },
            action("Move down") { $0.nudgePoints(dx: 0, dy: 1) },
            action("Delete") { $0.deletePoints() },
        ]
        if side == nil {
            let anchor = path.anchor(id)
            let curved = anchor?.in != nil || anchor?.out != nil
            actions.append(action(curved ? "Make corner" : "Make smooth") { $0.setPoints(smooth: !curved) })
            actions.append(action("Add point after") { $0.insertPointAfterSelection() })
        }
        el.setAccessibilityCustomActions(actions)
    }
}

/// A path's point or handle as assistive technology sees it.
final class PathPointElement: NSAccessibilityElement {
    var press: (() -> Void)?
    fileprivate var handles: [HandleSide: PathPointElement] = [:]

    override func accessibilityPerformPress() -> Bool {
        press?()
        return press != nil
    }
}

/// Draws a path's outline, its points as squares and their handles as circles.
/// What is selected is filled and larger, so color isn't the only cue.
final class PathOverlay: CALayer {
    private let halo = CAShapeLayer()
    private let outline = CAShapeLayer()
    /// The part of a pen path that isn't placed yet.
    private let next = CAShapeLayer()
    private let arms = CAShapeLayer()
    private let points = CAShapeLayer()
    private let chosen = CAShapeLayer()

    override init() {
        super.init()
        for l in [halo, outline, next, arms, points, chosen] {
            l.fillColor = nil
            addSublayer(l)
        }
        next.lineDashPattern = [4, 3]
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// Call with Core Animation actions off: nothing here animates.
    func update(outline line: CGPath, next upcoming: CGPath? = nil, path: PathShape? = nil,
                selection: PathSelection = PathSelection(), pointer: CGPoint? = nil,
                place: (CGPoint) -> CGPoint = { $0 }) {
        isHidden = false
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let accent = (contrast ? NSColor.systemBlue : .controlAccentColor).cgColor
        let size: CGFloat = contrast ? 10 : 7
        let arms = CGMutablePath(), points = CGMutablePath(), chosen = CGMutablePath()
        func box(_ p: CGPoint, _ size: CGFloat) -> CGRect { CGRect(x: p.x - size / 2, y: p.y - size / 2, width: size, height: size) }
        for id in path?.points ?? [] {
            guard let anchor = path?.anchor(id) else { continue }
            let p = place(anchor.point), selected = selection.points.contains(id)
            if selected {
                for side in [HandleSide.in, .out] {
                    guard let h = anchor.handle(side).map(place) else { continue }
                    arms.move(to: p)
                    arms.addLine(to: h)
                    if selection.handle == side { chosen.addEllipse(in: box(h, size + 2)) } else { points.addEllipse(in: box(h, size)) }
                }
            }
            if selected, selection.handle == nil { chosen.addRect(box(p, size + 2)) } else { points.addRect(box(p, size)) }
        }
        if let pointer {
            arms.addLines(between: [CGPoint(x: pointer.x - 10, y: pointer.y), CGPoint(x: pointer.x + 10, y: pointer.y)])
            arms.addLines(between: [CGPoint(x: pointer.x, y: pointer.y - 10), CGPoint(x: pointer.x, y: pointer.y + 10)])
        }
        self.outline.path = line
        // A white edge, so the outline shows on any color.
        halo.path = line
        next.path = upcoming
        self.arms.path = arms
        self.points.path = points
        self.chosen.path = chosen
        halo.strokeColor = NSColor.white.withAlphaComponent(contrast ? 1 : 0.7).cgColor
        halo.lineWidth = contrast ? 6 : 3.5
        for l in [self.outline, next, self.arms, self.points] { l.strokeColor = accent }
        for l in [self.outline, next, self.points] { l.lineWidth = contrast ? 3 : 1.5 }
        self.arms.lineWidth = contrast ? 2 : 1
        self.points.fillColor = NSColor.white.cgColor
        self.chosen.fillColor = accent
        self.chosen.strokeColor = NSColor.white.cgColor
        self.chosen.lineWidth = contrast ? 2 : 1
    }
}
