import AppKit

// Moving screens, sections and notes on the All Screens canvas, and the handle on a
// section's edge that changes how many screens it shows in a row. The core
// still places everything: a drag only picks a place in the order.

// MARK: - The pointer

extension CanvasNSView {
    /// The handle on a section's right edge, in view points.
    func edgeGrip(_ s: AllScreensReply.Section) -> CGRect {
        let r = boardRect(s.rect), height = min(28, r.height / 2)
        return CGRect(x: r.maxX - 3, y: r.midY - height / 2, width: 6, height: height)
    }

    /// The section whose edge can be dragged from `p`: anywhere along it.
    func edge(at p: CGPoint) -> AllScreensReply.Section? {
        shownScreens?.sections.first { s in
            let r = boardRect(s.rect)
            return s.hasEdge && abs(p.x - r.maxX) <= 5 && p.y >= r.minY && p.y <= r.maxY
        }
    }

    func dragOnCanvas(to p: CGPoint) {
        guard var drag = canvasDrag, let model, let all = shownScreens, let project = model.project else { return }
        // A few points of slack, so a click never moves anything.
        guard drag.moved || hypot(p.x - drag.start.x, p.y - drag.start.y) > 4 else { return }
        drag.moved = true
        drag.at = p
        if case .edge(let id) = drag.what {
            let grabbed = all.sections.first { $0.id == id }
            // From where it was grabbed, so that it doesn't jump.
            drag.columns = grabbed.map { $0.columns(at: $0.rect.maxX + (p.x - drag.start.x) / zoom) }
        } else {
            drag.drop = all.drop(drag.what, at: docPoint(p), moved: drag.offset.height / zoom, in: project)
        }
        canvasDrag = drag
        updateOverlay()
        refreshCursor()
    }

    /// Lets go, and saves unless Escape was pressed.
    func endCanvasDrag(save: Bool) {
        guard let drag = canvasDrag else { return }
        canvasDrag = nil
        if save, drag.moved, let model {
            if case .edge(let id) = drag.what {
                let now = shownScreens?.sections.first { $0.id == id }?.columns
                if let columns = drag.columns, columns != now { model.setColumns(columns, of: id) }
            } else if let drop = drag.drop {
                model.drop(drag.what, at: drop)
            } else {
                Host.beep()
            }
        }
        updateOverlay()
        refreshCursor()
    }

    var allScreensCursor: NSCursor {
        if let drag = canvasDrag {
            if case .edge = drag.what { return .resizeLeftRight }
            return drag.moved ? .closedHand : .arrow
        }
        guard let window else { return .arrow }
        let p = convert(window.mouseLocationOutsideOfEventStream, from: nil)
        return edge(at: p) == nil ? .arrow : .resizeLeftRight
    }
}

// MARK: - Drawing

/// The handle of the picked section, and what a drag would do. Nothing here
/// animates, so Reduce Motion has nothing to stop.
final class SectionCanvasOverlay: CALayer {
    private let grip = CAShapeLayer()
    private let line = CAShapeLayer()
    private let ghost = CAShapeLayer()
    private let badge = CALayer()
    private let label = CATextLayer()

    override init() {
        super.init()
        [ghost, line, grip, badge].forEach(addSublayer)
        ghost.lineDashPattern = [6, 4]
        line.fillColor = nil
        line.lineCap = .round
        badge.addSublayer(label)
        badge.cornerRadius = 5
        // Dark in both appearances, so the text always has the contrast it needs.
        badge.backgroundColor = NSColor.black.withAlphaComponent(0.85).cgColor
        label.foregroundColor = NSColor.white.cgColor
        label.truncationMode = .end
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// Called with the canvas's appearance as the current one.
    @MainActor
    func update(_ all: AllScreensReply, model: DocumentModel, drag: CanvasDrag?, canvas: CanvasNSView, scale: CGFloat) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let accent = NSColor.controlAccentColor.cgColor
        var text: String?, by = CGPoint.zero
        grip.path = nil
        line.path = nil
        ghost.path = nil

        if let s = all.sections.first(where: { model.sectionRow == .section($0.id) }), s.hasEdge {
            let edge = model.sectionEdge
            let r = canvas.edgeGrip(s).insetBy(dx: edge == nil ? 0 : -2, dy: edge == nil ? 0 : -4)
            grip.path = CGPath(roundedRect: r, cornerWidth: r.width / 2, cornerHeight: r.width / 2, transform: nil)
            grip.fillColor = edge == nil ? NSColor.white.cgColor : accent
            grip.strokeColor = edge == nil ? accent : NSColor.white.cgColor
            grip.lineWidth = contrast ? 2.5 : 1.5
            if edge != nil { (text, by) = (model.perRow(s.columns), CGPoint(x: r.maxX + 8, y: r.maxY + 16)) }
        }

        func draw(_ from: CGPoint, _ to: CGPoint) {
            let path = CGMutablePath()
            path.move(to: from)
            path.addLine(to: to)
            line.path = path
            line.strokeColor = accent
            line.lineWidth = contrast ? 4 : 2.5
        }
        if let drag, drag.moved {
            let pointer = CGPoint(x: drag.at.x + 14, y: drag.at.y + 18)
            var moving: CGRect?
            switch drag.what {
            case .edge(let id):
                guard let s = all.sections.first(where: { $0.id == id }), let columns = drag.columns, s.edges.indices.contains(columns - 1) else { break }
                let r = canvas.boardRect(s.rect), x = canvas.boardRect(CGRect(x: s.edges[columns - 1], y: 0, width: 0, height: 0)).minX
                draw(CGPoint(x: x, y: r.minY), CGPoint(x: x, y: r.maxY))
                (text, by) = (model.perRow(columns), pointer)
            case .screen(let id):
                moving = all.screens.first { $0.id == id }?.rect
                let to = drag.drop?.section.flatMap { model.project?.section($0)?.name }
                let name = model.project?.screen(id)?.name ?? id
                (text, by) = (to.map { "\(name), in \($0)" } ?? name, pointer)
            case .note:
                // The note itself follows the pointer, with this under it.
                let card = all.notes.first(where: drag.isOf).map(canvas.noteFrame) ?? .zero
                let under = CGPoint(x: card.minX + drag.offset.width, y: card.maxY + drag.offset.height + 18)
                let after = drag.drop?.after.map { "after \(model.project?.screen($0)?.name ?? $0)" }
                (text, by) = (drag.drop == nil ? "Notes stay in their section" : "Note, \(after ?? "at the start")", under)
            case .section(let id):
                moving = all.sections.first { $0.id == id }?.rect
                let name = model.project?.section(id)?.name ?? id
                (text, by) = (drag.drop == nil ? "Add a screen to move \(name)" : name, pointer)
            }
            if let moving {
                let r = canvas.boardRect(moving).offsetBy(dx: drag.offset.width, dy: drag.offset.height)
                ghost.path = CGPath(rect: r, transform: nil)
                ghost.fillColor = NSColor.controlAccentColor.withAlphaComponent(contrast ? 0.25 : 0.12).cgColor
                ghost.strokeColor = accent
                ghost.lineWidth = contrast ? 2.5 : 1.5
            }
            if let drop = drag.drop {
                let r = canvas.boardRect(drop.line)
                draw(CGPoint(x: r.minX, y: r.minY), CGPoint(x: r.maxX, y: r.maxY))
            }
        }

        badge.isHidden = text == nil
        guard let text else { return }
        let font = NSFont.systemFont(ofSize: TextSize.canvas(12), weight: .medium)
        let size = (text as NSString).size(withAttributes: [.font: font]), visible = canvas.clearRect
        label.font = font
        label.fontSize = font.pointSize
        label.string = text
        label.contentsScale = scale
        var box = CGRect(x: by.x, y: by.y - size.height / 2, width: min(size.width.rounded(.up) + 16, TextSize.canvas(260)), height: size.height.rounded(.up) + 8)
        box.origin.x = max(min(box.minX, visible.maxX - box.width - 4), visible.minX + 4)
        box.origin.y = max(min(box.minY, visible.maxY - box.height - 4), visible.minY + 4)
        badge.frame = box
        label.frame = badge.bounds.insetBy(dx: 7, dy: 4)
    }
}
