import CoreGraphics
import Foundation
import QuartzCore

// Moving and resizing a layer by dragging it on the canvas. The canvas says where
// the pointer or finger is; what that does is the same in both apps. Nothing is
// saved before `finish`, so dropping the value cancels the drag.

/// A place in an auto layout frame that a dragged layer would go to.
struct LayerDrop {
    let frame: String
    /// Among the layers shown there.
    let index: Int
    /// A line in the gap it would take.
    let line: CGRect
}

/// A layer being moved. Auto layout decides where its layers go, so dragging one
/// of those finds it another place in the flow. Any other layer moves, until it is
/// over an auto layout frame.
struct LayerDrag {
    let id: String
    /// Where it was picked up, in the coordinates of the design being edited.
    let start: CGPoint
    /// The frame it was in, nil for the top level.
    let cameFrom: String?
    fileprivate let isPlaced: Bool
    /// How far it has come, in design points.
    fileprivate(set) var delta = CGSize.zero
    fileprivate(set) var drop: LayerDrop?
}

/// What a resize handle changes.
enum ResizeEdge: CaseIterable { case width, height, both }

/// A layer being resized.
struct LayerResize {
    let id: String
    let edge: ResizeEdge
    let start: CGPoint
    fileprivate let size: CGSize
    /// Its right edge stays where it is, as in a frame turned around for a
    /// language written right to left.
    fileprivate let growsLeft: Bool
    /// The new size. A side that hasn't changed is nil and keeps what it has, such as `fill`.
    fileprivate(set) var width: Double?
    fileprivate(set) var height: Double?
}

extension DocumentModel {
    // MARK: Moving

    /// Picks up the selected layer.
    func startDrag(at p: CGPoint) -> LayerDrag? {
        guard let id = selection, selectedNode != nil else { return nil }
        return LayerDrag(id: id, start: p, cameFrom: parents[id], isPlaced: isPlacedByLayout(id))
    }

    /// The pointer is at `p`. `free` keeps a loose layer out of auto layout.
    /// A drag shorter than `slack` points on screen is still a click.
    func drag(_ drag: inout LayerDrag, to p: CGPoint, zoom: CGFloat, free: Bool, slack: CGFloat = 0) {
        let moved = CGSize(width: p.x - drag.start.x, height: p.y - drag.start.y)
        let far = hypot(moved.width, moved.height) * zoom
        if drag.isPlaced {
            guard drag.drop != nil || far > 4, let drop = reorderSlot(for: drag.id, at: p) else { return }
            drag.drop = drop
            drag.delta = moved
            return
        }
        guard drag.delta != .zero || far > slack else { return }
        drag.delta = CGSize(width: moved.width.rounded(), height: moved.height.rounded())
        drag.drop = free || far <= 4 ? nil : flowFrame(for: drag.id, at: p).flatMap { insertSlot(for: drag.id, in: $0, at: p) }
    }

    /// Lets go of the layer, as one undo step. Returns whether it was somewhere else
    /// than where it began, even if the move was then refused.
    @discardableResult
    func finish(_ drag: LayerDrag) -> Bool {
        guard drag.id == selection else { return false }
        if let drop = drag.drop {
            place(drag.id, in: drop)
            return true
        }
        guard drag.delta != .zero else { return false }
        moveSelection(dx: drag.delta.width, dy: drag.delta.height)
        return true
    }

    /// The frame a drop goes into, to outline, when that isn't the layer's own.
    func frame(of drop: LayerDrop, for id: String) -> DocNode? {
        drop.frame == parents[id] ? nil : reply?.screen.node(drop.frame)
    }

    /// Puts a layer in its new place in an auto layout frame.
    private func place(_ id: String, in drop: LayerDrop) {
        let name = layerName(id)
        if drop.frame == parents[id] {
            if shownPosition(of: id)?.index != drop.index { reorder(id, to: drop.index, "Moved \(name)") }
        } else {
            let into = reply?.screen.node(drop.frame)?.displayName ?? "the frame"
            moveInto(id, frame: drop.frame, place: drop.index, "Moved \(name) into \(into)")
        }
    }

    /// Where a layer placed by auto layout would land if dropped at `p`: in the auto
    /// layout frame there, or else in its own.
    private func reorderSlot(for id: String, at p: CGPoint) -> LayerDrop? {
        guard let parent = parents[id] else { return nil }
        // Not the layer itself, nor inside it, and in an instance only a slot.
        let frame = reply?.screen.frame(at: p, moving: id) { hasLayout($0.id) && canMove(id, into: $0.id) }?.id
        return insertSlot(for: id, in: frame ?? parent, at: p)
    }

    /// The auto layout frame a loose layer dropped at `p` goes into: the
    /// innermost frame there, if it has auto layout. A layer set to ignore
    /// auto layout stays loose.
    private func flowFrame(for id: String, at p: CGPoint) -> String? {
        guard sources[id]?["absolute"]?.bool != true else { return nil }
        guard let frame = reply?.screen.frame(at: p, moving: id)?.id, hasLayout(frame), canMove(id, into: frame) else { return nil }
        return frame
    }

    /// The place at `p` in an auto layout frame's flow, for the layer `id`.
    private func insertSlot(for id: String, in frame: String, at p: CGPoint) -> LayerDrop? {
        guard let node = reply?.screen.node(frame) else { return nil }
        let others = node.listedChildren.filter { $0.id != id }
        if let slot = flowSlot(among: others, in: frame, at: p) {
            return LayerDrop(frame: frame, index: slot.index, line: slot.line)
        }
        // A frame with nothing in its flow takes the layer first.
        guard frame != parents[id] else { return nil }
        let r = node.dropArea.insetBy(dx: 4, dy: 4)
        let start = reply?.screen.rightToLeft == true ? r.maxX : r.minX
        let line = isRow(frame) ? CGRect(x: start, y: r.minY, width: 0, height: r.height)
            : CGRect(x: r.minX, y: r.minY, width: r.width, height: 0)
        return LayerDrop(frame: frame, index: 0, line: line)
    }

    // MARK: Resizing

    /// What can be dragged to resize a layer. A text is as tall as its words need,
    /// and a slot belongs to its component.
    func resizeEdges(of id: String) -> [ResizeEdge] {
        guard let type = sources[id]?["type"]?.string, reply?.screen.node(id) != nil else { return [] }
        return type == "text" ? [.width] : ResizeEdge.allCases
    }

    /// Whether a layer gets wider to the left.
    func growsLeft(_ id: String) -> Bool {
        reply?.screen.rightToLeft == true && parents[id].flatMap { reply?.screen.node($0) }?.mirrored == true
    }

    /// Picks up a handle of the selected layer.
    func startResize(_ edge: ResizeEdge, at p: CGPoint) -> LayerResize? {
        guard let node = selectedNode, resizeEdges(of: node.id).contains(edge) else { return nil }
        return LayerResize(id: node.id, edge: edge, start: p, size: node.rect.cgRect.size, growsLeft: growsLeft(node.id))
    }

    /// The handle is at `p`. Shows the layer at that size. A corner changes a side
    /// once it has moved more than `slack` points on screen that way, so that
    /// dragging it straight along one side leaves the other alone.
    func drag(_ resize: inout LayerResize, to p: CGPoint, zoom: CGFloat, slack: CGFloat) {
        let dx = (p.x - resize.start.x) * (resize.growsLeft ? -1 : 1), dy = p.y - resize.start.y
        func side(_ now: Double?, _ size: CGFloat, _ d: CGFloat) -> Double? {
            guard now != nil || resize.edge != .both || abs(d) * zoom > slack else { return nil }
            let new = max((size + d).rounded(), 1)
            return now == nil && new == size.rounded() ? nil : new
        }
        let width = resize.edge == .height ? nil : side(resize.width, resize.size.width, dx)
        let height = resize.edge == .width ? nil : side(resize.height, resize.size.height, dy)
        guard width != resize.width || height != resize.height else { return }
        (resize.width, resize.height) = (width, height)
        preview(resize.sides, resize.edge == .height ? "height" : "width", on: resize.id)
    }

    /// Saves the new size, as one undo step. Returns whether it was saved.
    @discardableResult
    func finish(_ resize: LayerResize) -> Bool {
        // Back where it began, which a side that is `fill` may not say in numbers.
        let same = (resize.width ?? resize.size.width.rounded()) == resize.size.width.rounded()
            && (resize.height ?? resize.size.height.rounded()) == resize.size.height.rounded()
        guard !same else {
            endPreview()
            return false
        }
        return self.resize(resize.id, width: resize.width, height: resize.height)
    }

    /// Sets a layer's width, height or both. Says why when it is refused, and then changes nothing.
    @discardableResult
    func resize(_ id: String, width: Double?, height: Double?) -> Bool {
        guard let core, sources[id] != nil,
              let request = command("resize_node", LayerResize.sides(width, height).merging(["node": id]) { $1 }) else { return false }
        do {
            try core.save(request)
            clearRefusal()
            reload()
            announce(placed("\(layerName(id)) is \(sizeWords(of: id))"))
            return true
        } catch {
            endPreview()
            Host.beep()
            report(error, "Change not applied")
            return false
        }
    }

    // MARK: In words

    /// "160 by 40".
    func sizeWords(of id: String) -> String {
        guard let r = reply?.screen.node(id)?.rect else { return "" }
        return "\(formatted(r.w.rounded())) by \(formatted(r.h.rounded()))"
    }

    /// "24, 40", from the corner of the frame it is in.
    func placeWords(of id: String, movedBy delta: CGSize = .zero) -> String {
        func at(_ field: String, _ d: CGFloat) -> String { formatted(((sources[id]?[field]?.number ?? 0) + d).rounded()) }
        return "\(at("x", delta.width)), \(at("y", delta.height))"
    }
}

private extension LayerResize {
    var sides: [String: Any] { Self.sides(width, height) }

    static func sides(_ width: Double?, _ height: Double?) -> [String: Any] {
        ["width": width, "height": height].compactMapValues { $0 }
    }
}

/// Moving or resizing a layer a step at a time: what dragging does, for keys, menus
/// and a screen reader.
enum LayerNudge: CaseIterable {
    case left, right, up, down
    case wider, narrower, taller, shorter

    static let moves: [LayerNudge] = [.left, .right, .up, .down]
    static let sizes: [LayerNudge] = [.wider, .narrower, .taller, .shorter]
    /// How far a menu's item goes, and an arrow key with Shift. An arrow alone goes one point.
    static let step = 10.0

    var title: String {
        let does = switch self {
        case .left: "Move Left"
        case .right: "Move Right"
        case .up: "Move Up"
        case .down: "Move Down"
        case .wider: "Make Wider"
        case .narrower: "Make Narrower"
        case .taller: "Make Taller"
        case .shorter: "Make Shorter"
        }
        return "\(does) by \(formatted(Self.step))"
    }

    private var direction: (x: Double, y: Double) {
        switch self {
        case .left, .narrower: (-1, 0)
        case .right, .wider: (1, 0)
        case .up, .shorter: (0, -1)
        case .down, .taller: (0, 1)
        }
    }

    @MainActor func isEnabled(_ model: DocumentModel, on id: String?) -> Bool {
        guard let id, model.sources[id] != nil, !model.showAllScreens else { return false }
        if Self.moves.contains(self) { return !model.isPlacedByLayout(id) }
        return model.resizeEdges(of: id).contains(direction.x != 0 ? .width : .height)
    }

    /// Does it and says where the layer is then. False when it can't be or was refused.
    @MainActor @discardableResult
    func perform(_ model: DocumentModel, on id: String, by step: Double = step) -> Bool {
        guard isEnabled(model, on: id) else { return false }
        model.selection = id
        if Self.moves.contains(self) {
            guard model.moveSelection(dx: direction.x * step, dy: direction.y * step) else { return false }
            model.announce(model.placed("Moved to \(model.placeWords(of: id))"))
            return true
        }
        guard let r = model.reply?.screen.node(id)?.rect else { return false }
        func side(_ size: Double, _ d: Double) -> Double? { d == 0 ? nil : max((size + d * step).rounded(), 1) }
        return model.resize(id, width: side(r.w, direction.x), height: side(r.h, direction.y))
    }
}

/// Where a dragged layer would land: a line in the gap, and an outline around a
/// frame that isn't its own.
final class DropLine: CAShapeLayer {
    override init() {
        super.init()
        fillColor = nil
        lineCap = .round
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// In view points. Call with Core Animation actions off.
    func show(_ line: CGRect?, around frame: CGRect?, color: CGColor, contrast: Bool) {
        path = line.map { line in
            let path = CGMutablePath()
            path.move(to: CGPoint(x: line.minX, y: line.minY))
            path.addLine(to: CGPoint(x: line.maxX, y: line.maxY))
            if let frame { path.addRect(frame) }
            return path
        }
        lineWidth = contrast ? 4 : 2.5
        strokeColor = color.onDesign
    }
}
