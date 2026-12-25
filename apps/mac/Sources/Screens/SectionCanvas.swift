import AppKit

// Moving screens, sections and notes on the All Screens canvas, and the handle on a
// section's edge that changes how many screens it shows in a row. The core
// still places everything: a drag only picks a place in the order.

// MARK: - Where a drag lands

/// Where a dragged screen, section or note would go.
struct CanvasDrop: Equatable {
    /// The section it goes into, or none.
    var section: String?
    /// Its place among the production screens there, or, in no section, among
    /// the screens and sections. For a note, how many of the section's screens
    /// come before it.
    var index: Int
    /// The screen a note would follow.
    var after: String?
    /// The gap it would take, in canvas points.
    var line: CGRect
}

/// Something dragged on the canvas, or about to be.
struct CanvasDrag {
    enum What: Equatable {
        case screen(String)
        case section(String)
        case note(section: String, id: String)
        case edge(String)
    }

    let what: What
    /// In view points.
    let start: CGPoint
    var at: CGPoint
    /// Whether the pointer has moved enough for a click to become a drag.
    var moved = false
    var drop: CanvasDrop?
    /// For an edge, the screens in a row it would give.
    var columns: Int?
    /// For a note, whether it was picked before, and so may be a larger card.
    /// It keeps the shape it was grabbed in.
    var wasPicked = false

    /// How far the pointer has gone, in view points.
    var offset: CGSize { moved ? CGSize(width: at.x - start.x, height: at.y - start.y) : .zero }

    func isOf(_ n: AllScreensReply.Note) -> Bool { what == .note(section: n.section, id: n.id) }
}

extension AllScreensReply {
    /// One thing in rows, in order: where it starts, and where what goes with
    /// it ends, such as a screen's notes.
    private struct Slot {
        let start: CGRect
        var end: CGRect
        /// A section, which has its rows to itself.
        var isSection = false
    }

    /// The first of the slots that `p` comes before, and a line in the gap there.
    /// A section goes by its own edge, `lead`, as it is wherever it was grabbed.
    private static func place(_ p: CGPoint, lead: CGFloat? = nil, among slots: [Slot], in empty: CGRect?) -> (index: Int, line: CGRect) {
        let half = Self.gap / 2, sectionHalf = Self.sectionGap / 2
        func bottom(of row: CGFloat) -> CGFloat { slots.filter { $0.start.minY == row }.map(\.start.maxY).max() ?? row }
        let index = slots.firstIndex { slot in
            let r = slot.start
            if slot.isSection { return (lead ?? p.y) < r.midY }
            if let lead, p.y < r.minY - half || p.y > bottom(of: r.minY) + half { return lead < r.midY }
            return p.y < r.minY - half || (p.y <= bottom(of: r.minY) + half && p.x < r.midX)
        } ?? slots.count
        func level(_ y: CGFloat, _ r: CGRect) -> CGRect { CGRect(x: r.minX, y: y, width: r.width, height: 0) }
        func upright(_ x: CGFloat, _ r: CGRect) -> CGRect { CGRect(x: x, y: r.minY, width: 0, height: r.height) }
        guard !slots.isEmpty else {
            let r = empty ?? .zero
            return (0, upright(r.minX + half / 2, r.insetBy(dx: 0, dy: min(half / 2, r.height / 2))))
        }
        // Beside the one it goes before, unless the pointer is at the end of the row above.
        let next = index < slots.count ? slots[index] : nil, last = index > 0 ? slots[index - 1] : nil
        if let next, next.isSection, last?.isSection != false || p.y > (last?.end.maxY ?? 0) {
            return (index, level(next.start.minY - sectionHalf, next.start))
        }
        if let last, last.isSection, next == nil || p.y < last.end.maxY + sectionHalf { return (index, level(last.end.maxY + sectionHalf, last.end)) }
        if index < slots.count, index == 0 || p.y >= slots[index].start.minY - half {
            return (index, upright(slots[index].start.minX - half, slots[index].start))
        }
        return (index, upright(slots[index - 1].end.maxX + half, slots[index - 1].end))
    }

    /// Where something dropped at `p` goes.
    /// `moved` is how far down it was dragged.
    func drop(_ what: CanvasDrag.What, at p: CGPoint, moved: CGFloat, in project: ProjectInfo) -> CanvasDrop? {
        switch what {
        case .edge: return nil
        case .screen(let id):
            guard let target = sections.first(where: { $0.rect.contains(p) }) else { return loose(what, at: p, in: project) }
            var slots: [Slot] = []
            for item in contents where item.section == target.id {
                if case .screen(let s) = item, s.id == id { continue }
                if case .screen(let s) = item, project.screen(s.id)?.isExploration == false {
                    slots.append(Slot(start: s.rect, end: s.rect))
                } else if !slots.isEmpty {
                    // An exploration or a note stays after the screen before it.
                    slots[slots.count - 1].end = item.rect
                }
            }
            let place = Self.place(p, among: slots, in: target.rect)
            return CanvasDrop(section: target.id, index: place.index, line: place.line)
        case .note(let section, let id):
            // Notes belong to their section, as in the sidebar.
            guard let target = sections.first(where: { $0.id == section }), target.rect.contains(p) else { return nil }
            var slots: [Slot] = [], screens: [String] = []
            // The other notes there, by how many screens come before them.
            var beside: [Int: [Note]] = [:]
            for item in contents where item.section == section {
                switch item {
                case .screen(let s):
                    slots.append(Slot(start: s.rect, end: s.rect))
                    screens.append(s.id)
                case .note(let n) where n.id != id: beside[slots.count, default: []].append(n)
                default: break
                }
            }
            let place = Self.place(p, among: slots, in: target.rect)
            var line = place.line
            // Notes that follow the same screen go by id, so the line is where
            // it will be among them, not where the pointer is.
            let others = beside[place.index] ?? []
            if let last = others.last(where: { $0.id < id })?.rect {
                line = CGRect(x: last.maxX + Self.gap / 2, y: last.minY, width: 0, height: last.height)
            } else if let next = others.first?.rect {
                line = CGRect(x: next.minX - Self.gap / 2, y: next.minY, width: 0, height: next.height)
            }
            return CanvasDrop(section: section, index: place.index, after: place.index > 0 ? screens[place.index - 1] : nil, line: line)
        case .section(let id):
            // One without a production screen has no place in the order.
            guard project.places.contains(.section(id)), let r = sections.first(where: { $0.id == id })?.rect else { return nil }
            return loose(what, at: p, lead: (moved > 0 ? r.maxY : r.minY) + moved, in: project)
        }
    }

    private func loose(_ what: CanvasDrag.What, at p: CGPoint, lead: CGFloat? = nil, in project: ProjectInfo) -> CanvasDrop? {
        let slots = project.places.compactMap { place -> Slot? in
            switch place {
            case .screen(let id):
                guard what != .screen(id), let r = screens.first(where: { $0.id == id })?.rect else { return nil }
                return Slot(start: r, end: r)
            case .section(let id):
                guard what != .section(id), let r = sections.first(where: { $0.id == id })?.rect else { return nil }
                return Slot(start: r, end: r, isSection: true)
            }
        }
        let place = Self.place(p, lead: lead, among: slots, in: nil)
        return CanvasDrop(section: nil, index: place.index, line: place.line)
    }
}

extension AllScreensReply.Section {
    /// The screens in a row that put the edge nearest to `x`, and the one it
    /// has now where two are as near.
    func columns(at x: CGFloat) -> Int {
        let near = edges.enumerated().min { a, b in
            let (da, db) = (abs(a.element - x), abs(b.element - x))
            return da == db ? a.offset + 1 == columns : da < db
        }
        return near.map { $0.offset + 1 } ?? columns
    }

    /// With one screen or none there is nothing to change.
    var hasEdge: Bool { edges.count > 1 }
}

// MARK: - Edits

extension DocumentModel {
    /// Drops a screen, section or note, unless that is where it was.
    func drop(_ what: CanvasDrag.What, at drop: CanvasDrop) {
        guard let project else { return }
        switch what {
        case .edge: break
        case .screen(let id):
            guard let screen = project.screen(id) else { return }
            if screen.section == drop.section {
                if screen.isExploration { return }
                let now = drop.section.map { project.orderedScreens(in: $0).firstIndex(of: id) } ?? project.places.firstIndex(of: .screen(id))
                if now == drop.index { return }
            }
            placeScreen(id, in: drop.section, at: drop.index)
        case .note(let section, let id): moveNote(id, in: section, after: drop.after)
        case .section(let id):
            if project.places.firstIndex(of: .section(id)) != drop.index { placeSection(id, at: drop.index) }
        }
    }

    /// One more or one fewer screen in a row, from the keyboard or VoiceOver.
    func stepColumns(of id: String, by step: Int) {
        guard let section = allScreens?.sections.first(where: { $0.id == id }) else { return }
        let next = section.columns + step
        guard (1...max(section.edges.count, 1)).contains(next) else {
            NSSound.beep()
            return announce("Already \(perRow(section.columns))\(step > 0 ? ", all in one row" : "")")
        }
        setColumns(next, of: id)
    }

    /// Starts or stops changing the picked edge with the arrow keys.
    func adjustEdge(_ on: Bool) {
        guard let edge = sectionEdge, edge.adjusting != on,
              let section = allScreens?.sections.first(where: { $0.id == edge.section }) else { return }
        sectionEdge?.adjusting = on
        announce(on ? "Changing screens per row, \(section.columns). Use the arrow keys, then Return" : "Done, \(perRow(section.columns))")
    }
}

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
                NSSound.beep()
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
