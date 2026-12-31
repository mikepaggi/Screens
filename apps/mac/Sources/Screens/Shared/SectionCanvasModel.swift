import Foundation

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
            placeScreen(id, in: drop.section, at: drop.index, alone: true)
        case .note(let section, let id): moveNote(id, in: section, after: drop.after)
        case .section(let id):
            if project.places.firstIndex(of: .section(id)) != drop.index { placeSection(id, at: drop.index, eachScreen: true) }
        }
    }

    /// One more or one fewer screen in a row, from the keyboard or VoiceOver.
    func stepColumns(of id: String, by step: Int) {
        guard let section = allScreens?.sections.first(where: { $0.id == id }) else { return }
        let next = section.columns + step
        guard (1...max(section.edges.count, 1)).contains(next) else {
            Host.beep()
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
