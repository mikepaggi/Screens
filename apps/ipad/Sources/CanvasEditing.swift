import UIKit

// Adding, moving and resizing layers on the canvas. What a drag does to a layer is
// in `Shared/LayerDragModel.swift`.
//
// One finger moves around the canvas, except on the selected layer or its handles,
// which it drags. So a layer is picked with a tap first. A pointer has the trackpad
// or wheel to move around with, so as on the Mac it drags any layer at once. Two
// fingers always move the canvas, and putting a second one down cancels a drag.
//
// The selected frame's padding and gaps have handles too. Those for its size come
// first, and there is always somewhere left to take the frame itself.

/// What a finger or pointer is doing to the design.
enum CanvasEdit {
    case move(LayerDrag)
    case resize(LayerResize)
    case spacing(SpacingDrag)
    /// Outlining a new layer, in the coordinates of the design being edited.
    case add(from: CGPoint, to: CGPoint)
}

/// Where a layer can be dragged to another size, in view points.
struct ResizeHandle {
    let edge: ResizeEdge
    let center: CGPoint
    /// Where a finger can take it.
    let target: CGRect

    static let reach = SpacingHandle.reach

    /// The handles of a layer that is at `r`. Most of each is outside the layer, so that
    /// a small one can still be dragged by its middle. The sides get handles of
    /// their own when those don't cover the corner's.
    static func all(_ edges: [ResizeEdge], on r: CGRect, growsLeft: Bool) -> [ResizeHandle] {
        edges.compactMap { edge in
            let isAlone = !edges.contains(.both)
            switch edge {
            case .width where !isAlone && r.height < 2 * reach, .height where !isAlone && r.width < 2 * reach: return nil
            default: return ResizeHandle(edge, on: r, growsLeft: growsLeft)
            }
        }
    }

    init(_ edge: ResizeEdge, on r: CGRect, growsLeft: Bool) {
        self.edge = edge
        let side = growsLeft ? r.minX : r.maxX
        center = CGPoint(x: edge == .height ? r.midX : side, y: edge == .width ? r.midY : r.maxY)
        // How much of it is over the layer.
        let inX = min(Self.reach / 2, r.width / 4), inY = min(Self.reach / 2, r.height / 4)
        target = CGRect(x: edge == .height ? center.x - Self.reach / 2 : growsLeft ? side + inX - Self.reach : side - inX,
                        y: edge == .width ? center.y - Self.reach / 2 : r.maxY - inY, width: Self.reach, height: Self.reach)
    }
}

/// What the canvas draws about the selected layer and a drag: the frames around it,
/// its handles, where it would land, and a label that says what the drag does.
final class EditOverlay: CALayer {
    private let nesting = NestingOutlines()
    private let ghost = CAShapeLayer()
    private let dropLine = DropLine()
    private let handles = CAShapeLayer()
    private let badge = CALayer()
    private let words = CATextLayer()

    struct Look {
        let color: CGColor
        let contrast: Bool
        let font: UIFont
        let scale: CGFloat
    }

    override init() {
        super.init()
        [nesting, ghost, dropLine, handles, badge].forEach(addSublayer)
        badge.addSublayer(words)
        badge.cornerRadius = 6
        // Dark in both appearances, so the text always has the contrast it needs.
        badge.backgroundColor = UIColor.black.withAlphaComponent(0.85).cgColor
        words.foregroundColor = UIColor.white.cgColor
        words.truncationMode = .end
        handles.fillColor = UIColor.white.cgColor
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// The frames around the layer that is selected, innermost first.
    func show(frames: [CGRect], around selection: CGRect?, contrast: Bool) {
        nesting.isHidden = selection == nil
        if let selection { nesting.update(frames, around: selection, contrast: contrast) }
    }

    /// What is dragged, where it is now.
    func show(ghost rect: CGRect?, look: Look) {
        ghost.path = rect.map { CGPath(rect: $0, transform: nil) }
        ghost.fillColor = look.color.copy(alpha: 0.12)
        ghost.strokeColor = look.color
        ghost.lineWidth = look.contrast ? 4 : 2
    }

    func show(drop line: CGRect?, around frame: CGRect?, look: Look) {
        dropLine.show(line, around: frame, color: look.color, contrast: look.contrast)
    }

    func show(_ all: [ResizeHandle], look: Look) {
        let path = CGMutablePath(), size: CGFloat = look.contrast ? 16 : 12
        for h in all {
            // A bar along a side, and a circle on the corner.
            let box = CGSize(width: h.edge == .height ? size * 2 : h.edge == .width ? size / 2 : size,
                             height: h.edge == .width ? size * 2 : h.edge == .height ? size / 2 : size)
            let r = CGRect(x: h.center.x - box.width / 2, y: h.center.y - box.height / 2, width: box.width, height: box.height)
            let round = min(box.width, box.height) / 2
            path.addRoundedRect(in: r, cornerWidth: round, cornerHeight: round)
        }
        handles.path = path
        handles.strokeColor = look.color
        handles.lineWidth = look.contrast ? 3 : 2
    }

    /// Beside `rect`, above it where there is room, as a finger covers what is below.
    func show(_ text: String?, beside rect: CGRect?, within visible: CGRect, look: Look) {
        badge.isHidden = text == nil
        guard let text else { return }
        let size = (text as NSString).size(withAttributes: [.font: look.font])
        words.font = look.font
        words.fontSize = look.font.pointSize
        words.string = text
        words.contentsScale = look.scale
        let rect = rect ?? CGRect(x: visible.midX, y: visible.maxY, width: 0, height: 0)
        var box = CGRect(x: 0, y: 0, width: min(ceil(size.width) + 16, visible.width - 16), height: ceil(size.height) + 8)
        box.origin = CGPoint(x: rect.midX - box.width / 2, y: rect.minY - box.height - 12)
        if box.minY < visible.minY + 8 { box.origin.y = rect.maxY + 28 }
        box.origin.x = min(max(box.minX, visible.minX + 8), visible.maxX - box.width - 8)
        box.origin.y = min(max(box.minY, visible.minY + 8), visible.maxY - box.height - 8)
        badge.frame = box
        words.frame = badge.bounds.insetBy(dx: 8, dy: 4)
    }
}

extension CanvasUIView {
    // MARK: What can be taken hold of

    private var editedNode: DocNode? { allScreens == nil && model.tool == .select && editor == nil ? model.selectedNode : nil }

    var resizeHandles: [ResizeHandle] {
        guard let node = editedNode else { return [] }
        return ResizeHandle.all(model.resizeEdges(of: node.id), on: viewRect(node.rect.cgRect), growsLeft: model.growsLeft(node.id))
    }

    /// The selected frame's padding and gaps. None where they would leave a finger no
    /// room to move the frame: zooming in makes some, and the menu and sliders always work.
    var spacingHandles: [SpacingHandle] {
        guard let node = editedNode, let spacing = model.selectedSpacing() else { return [] }
        let frame = viewRect(node.rect.cgRect), sizes = resizeHandles.map(\.target)
        let handles = SpacingHandle.all(for: spacing, frame: frame, zoom: zoom, size: .finger, avoiding: sizes, viewRect: viewRect)
        // A drag keeps the handles it began with, however small the frame gets.
        if case .spacing = edit { return handles }
        return canMove(node) && !Self.hasRoom(in: frame, besides: handles.map(\.touchTarget) + sizes) ? [] : handles
    }

    /// Whether a finger can take a layer at `r` somewhere clear of its handles.
    static func hasRoom(in r: CGRect, besides taken: [CGRect]) -> Bool {
        let size = CGSize(width: min(r.width, ResizeHandle.reach), height: min(r.height, ResizeHandle.reach)), step = ResizeHandle.reach / 4
        return stride(from: r.minY, through: r.maxY - size.height, by: step).contains { y in
            stride(from: r.minX, through: r.maxX - size.width, by: step).contains { x in
                let spot = CGRect(origin: CGPoint(x: x, y: y), size: size)
                return !taken.contains { $0.intersects(spot) }
            }
        }
    }

    /// Whether a layer is all there is to put a finger on, such as a screen's
    /// background. A drag there moves the canvas, as it would anywhere else.
    private func coversView(_ node: DocNode) -> Bool {
        guard let screen = model.reply?.screen else { return false }
        let r = node.rect.cgRect
        return r.contains(CGRect(x: 0, y: 0, width: screen.width, height: screen.height).insetBy(dx: 1, dy: 1))
            || viewRect(r).contains(clear.insetBy(dx: 24, dy: 24))
    }

    private func canMove(_ node: DocNode) -> Bool { model.sources[node.id] != nil && !coversView(node) }

    // MARK: Dragging

    /// Starts what a drag from `p` does to the design, if anything.
    func beginEdit(at p: CGPoint, pointer: Bool) {
        note = nil
        if model.tool.addsLayer {
            pickLayout(at: p)
            edit = .add(from: localPoint(p), to: localPoint(p))
        } else if model.tool == .select {
            if let handle = resizeHandles.filter({ $0.target.contains(p) }).min(by: { $0.center.distance(to: p) < $1.center.distance(to: p) }) {
                edit = model.startResize(handle.edge, at: localPoint(p)).map(CanvasEdit.resize)
            } else if let handle = spacingHandles.at(p, touch: !pointer) {
                edit = model.startSpacing(handle, at: p).map(CanvasEdit.spacing)
            } else if pointer {
                let before = (model.breakpoint, model.selection)
                pickLayout(at: p)
                guard let id = model.layer(at: localPoint(p), slack: max(3, 6 / zoom)), let node = model.reply?.screen.node(id), canMove(node) else {
                    if model.breakpoint != before.0 { model.breakpoint = before.0; model.selection = before.1 }
                    return
                }
                model.selection = id
                edit = model.startDrag(at: localPoint(p)).map(CanvasEdit.move)
            } else if let node = editedNode, canMove(node) {
                let r = viewRect(node.rect.cgRect)
                // A small layer is easier to take than it looks.
                let grab = r.insetBy(dx: min((r.width - ResizeHandle.reach) / 2, 0), dy: min((r.height - ResizeHandle.reach) / 2, 0))
                if grab.contains(p) { edit = model.startDrag(at: localPoint(p)).map(CanvasEdit.move) }
            }
        }
        if edit != nil { TestProject.cancelSoon { [weak self] in self?.cancelEdit(ignoringRest: true) } }
    }

    /// `free` keeps a loose layer out of auto layout, and `allSides` changes the whole padding.
    func updateEdit(to p: CGPoint, free: Bool, allSides: Bool) {
        let at = localPoint(p)
        switch edit {
        case .move(var drag):
            model.drag(&drag, to: at, zoom: zoom, free: free)
            edit = .move(drag)
        case .resize(var resize):
            model.drag(&resize, to: at, zoom: zoom, slack: 8)
            edit = .resize(resize)
        case .spacing(var drag):
            model.drag(&drag, to: p, zoom: zoom, allSides: allSides)
            edit = .spacing(drag)
        case .add(let from, _): edit = .add(from: from, to: at)
        case nil: break
        }
        setNeedsLayout()
    }

    /// Saves what the drag did, as one undo step.
    func finishEdit() {
        guard let done = edit else { return }
        edit = nil
        switch done {
        case .move(let drag):
            guard model.finish(drag), model.errorMessage == nil else { break }
            if let drop = drag.drop {
                // Which frame a layer is in is the same in every layout. Its place there isn't.
                if model.overriding {
                    note = drop.frame == drag.cameFrom ? model.placed("Moved") : "Moved in every layout"
                }
            } else {
                model.announce(model.placed("Moved to \(model.placeWords(of: drag.id))"))
                if model.overriding { note = model.placed("Moved") }
            }
        case .resize(let resize):
            if model.finish(resize), model.overriding { note = model.placed("Resized") }
        case .spacing(let drag):
            if model.finish(drag) {
                if model.overriding { note = model.placed("Changed") }
            } else if drag.changes {
                model.explainRefusal()
            }
        case .add(let from, let to):
            add(CGRect(x: min(from.x, to.x), y: min(from.y, to.y), width: abs(from.x - to.x), height: abs(from.y - to.y)))
        }
        setNeedsLayout()
    }

    /// Leaves everything as it was. With `ignoringRest`, what the finger does until it
    /// is lifted does nothing.
    func cancelEdit(ignoringRest: Bool) {
        guard let dropped = edit else { return }
        edit = nil
        ignoresDrag = ignoringRest
        switch dropped {
        case .resize: model.endPreview()
        case .spacing(let drag): model.cancel(drag)
        case .move, .add: break
        }
        model.announce("Canceled")
        setNeedsLayout()
    }

    /// Whether what is dragged is gone, or isn't what is selected anymore.
    func dropStaleEdit() {
        let id: String? = switch edit {
        case .move(let drag): drag.id
        case .resize(let resize): resize.id
        case .spacing(let drag): drag.node
        case .add, nil: nil
        }
        if let id, id != model.selection { cancelEdit(ignoringRest: true) }
    }

    /// Adds a layer with the tool that is chosen. Without a place, in the selected
    /// frame or beside the selected layer.
    func add(_ rect: CGRect? = nil) {
        model.place(rect)
        if model.errorMessage == nil, model.overriding { note = model.placed("Added") }
    }

    // MARK: Keys

    /// An arrow key with a layer selected: moves it, or resizes it with Option.
    func nudge(dx: Double, dy: Double, resizes: Bool, far: Bool) {
        guard let id = model.selection else { return }
        let nudge: LayerNudge = resizes ? (dx > 0 ? .wider : dx < 0 ? .narrower : dy > 0 ? .taller : .shorter)
            : (dx > 0 ? .right : dx < 0 ? .left : dy > 0 ? .down : .up)
        note = nil
        if nudge.isEnabled(model, on: id) {
            if nudge.perform(model, on: id, by: far ? LayerNudge.step : 1), model.overriding { note = model.placed(resizes ? "Resized" : "Moved") }
        } else {
            // iPadOS has no sound that says so.
            note = resizes ? "This layer’s \(dx == 0 ? "height" : "width") can’t be set here" : "Placed by auto layout. Drag it, or bring it forward or send it backward"
            model.announce(note ?? "")
        }
        setNeedsLayout()
    }

    // MARK: Drawing

    func drawEdit(_ scale: CGFloat, color: CGColor, contrast: Bool) {
        let font = UIFontMetrics(forTextStyle: .footnote).scaledFont(for: .systemFont(ofSize: 13, weight: .medium), maximumPointSize: 28)
        let look = EditOverlay.Look(color: color.onDesign, contrast: contrast, font: font, scale: scale)
        let node = editedNode, selected = node.map { viewRect($0.rect.cgRect) }
        let spacing = spacingHandles
        var ghost: CGRect?, drop: LayerDrop?, into: DocNode?, label = note, isMoving = false, hold: SpacingHandle?, fields: Set<SpacingField> = []
        switch edit {
        case .move(let drag):
            isMoving = true
            guard drag.delta != .zero || drag.drop != nil else { break }
            ghost = selected?.offsetBy(dx: drag.delta.width * zoom, dy: drag.delta.height * zoom)
            drop = drag.drop
            into = drop.flatMap { model.frame(of: $0, for: drag.id) }
            label = if let into { "Into \(into.displayName)\(model.overriding ? ", in every layout" : "")" }
                else if let drop { model.placed("Place \(drop.index + 1)") }
                else { model.placed(model.placeWords(of: drag.id, movedBy: drag.delta)) }
        case .resize(let resize):
            label = model.placed(model.sizeWords(of: resize.id))
            if model.refusal?.pending == true { label = "Can’t be saved: \(model.sizeWords(of: resize.id))" }
        case .spacing(let drag):
            hold = spacing.first { ($0.field, $0.index) == (drag.handle.field, drag.handle.index) } ?? drag.handle
            let field = drag.field ?? drag.handle.field
            fields = field == .padding ? Set(SpacingField.sides) : [field]
            let words = model.spacingWords(field, drag.step, of: drag.before, on: drag.node)
            label = model.refusal?.pending == true ? "Can’t be saved: \(words)" : model.placed(words)
        case .add(let from, let to):
            let r = CGRect(x: min(from.x, to.x), y: min(from.y, to.y), width: abs(from.x - to.x), height: abs(from.y - to.y))
            ghost = viewRect(r)
            label = model.placed("\(formatted(r.width.rounded())) by \(formatted(r.height.rounded()))")
        case nil: break
        }
        let frames = node.map { model.ancestors(of: $0.id).compactMap { model.reply?.screen.node($0)?.rect.cgRect } } ?? []
        editOverlay.show(frames: frames.map(viewRect), around: edit == nil ? selected : nil, contrast: contrast)
        editOverlay.show(ghost: ghost, look: look)
        editOverlay.show(drop: drop.map { viewRect($0.line) }, around: into.map { viewRect($0.dropArea) }, look: look)
        editOverlay.show(isMoving ? [] : resizeHandles, look: look)
        // The label is the one all drags have, which a finger doesn't cover.
        spacingLayer.update(isMoving ? [] : spacing, active: hold, fields: fields, text: nil, within: clear,
                            look: SpacingOverlay.Look(color: color, contrast: contrast, font: font as CTFont, scale: scale))
        editOverlay.show(allScreens == nil ? label : nil, beside: hold.map { $0.touchTarget } ?? ghost ?? selected, within: clear, look: look)
    }
}

extension DocumentModel {
    /// Steps a frame's gap or padding, from a menu, a key or VoiceOver.
    func changeSpacing(_ field: SpacingField, up: Bool, on id: String?) {
        guard let id, hasLayout(id) else { return }
        selection = id
        clearRefusal()
        stepSpacing(field, up: up)
        explainRefusal()
    }

    /// Says why the last edit was refused. The inspector does too, but may be closed.
    func explainRefusal() {
        guard let refusal, !refusal.pending else { return }
        errorTitle = refusal.title
        errorMessage = refusal.reasons.joined(separator: " ")
    }
}

private extension CGPoint {
    func distance(to p: CGPoint) -> CGFloat { hypot(x - p.x, y - p.y) }
}
