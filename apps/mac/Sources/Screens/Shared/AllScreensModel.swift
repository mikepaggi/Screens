import Foundation

/// Where every screen, section and note sits when the canvas shows them all, from
/// the core's `all_screens`.
struct AllScreensReply: Decodable {
    struct Screen: Decodable, Identifiable {
        let id: String
        let section: String?
        let x: Double, y: Double, width: Double, height: Double
        var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }

    /// The area around a section's screens.
    struct Section: Decodable, Identifiable {
        let id: String
        /// Screens in its fullest row.
        let columns: Int
        /// Where its right edge would be with 1 screen in a row, 2 and so on.
        let edges: [Double]
        let x: Double, y: Double, width: Double, height: Double
        var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    }

    /// The room for a section's note.
    struct Note: Decodable {
        let id: String
        let section: String
        /// How many of the screens are read before it.
        let screensBefore: Int
        let x: Double, y: Double, width: Double, height: Double
        var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
        var row: SectionRow { .note(section: section, id: id) }
    }

    /// In reading order.
    let screens: [Screen]
    let sections: [Section]
    let notes: [Note]

    /// What can be picked.
    enum Item {
        case screen(Screen)
        case note(Note)
        case section(Section)
        /// The handle on a section's edge.
        case edge(Section)

        var rect: CGRect {
            switch self {
            case .screen(let s): s.rect
            case .note(let n): n.rect
            case .section(let s), .edge(let s): s.rect
            }
        }

        /// The section it is in, or is.
        var section: String? {
            switch self {
            case .screen(let s): s.section
            case .note(let n): n.section
            case .section(let s), .edge(let s): s.id
            }
        }

        /// A screen or note, which the arrow keys go through.
        var isContent: Bool {
            switch self {
            case .screen, .note: true
            case .section, .edge: false
            }
        }
    }

    /// Everything in reading order: each section and its handle, then what is in it.
    var items: [Item] {
        var rest = self.sections[...], out: [Item] = []
        func sections(above y: CGFloat) {
            while let s = rest.first, s.rect.minY <= y {
                rest.removeFirst()
                out.append(.section(s))
                if s.hasEdge { out.append(.edge(s)) }
            }
        }
        for item in contents {
            sections(above: item.rect.minY)
            out.append(item)
        }
        sections(above: .infinity)
        return out
    }

    /// The screens and notes, in reading order.
    var contents: [Item] {
        var rest = self.notes[...], out: [Item] = []
        func notes(before count: Int) {
            while let n = rest.first, n.screensBefore <= count { out.append(.note(rest.removeFirst())) }
        }
        for (i, s) in screens.enumerated() {
            notes(before: i)
            out.append(.screen(s))
        }
        notes(before: screens.count)
        return out
    }

    var bounds: CGRect {
        (screens.map(\.rect) + sections.map(\.rect)).reduce(.null) { $0.union($1) }
    }

    /// The space the core leaves above every screen and section, for its name.
    static let gap: CGFloat = 120
    /// Above and below a section.
    static let sectionGap: CGFloat = 280
}

/// All Screens: every screen and note on one canvas, to look at and to pick one from.
/// The one picked is the open screen, so the sidebar and inspector are about
/// it. Anything done to its layers goes back to that screen alone.
extension DocumentModel {
    /// Every screen is what shows, not a component over them.
    var showsAllScreensOnly: Bool { showAllScreens && !showsLibraryItem }

    func loadAllScreens() {
        guard showAllScreens else { return }
        allScreens = (try? core?.call(["cmd": "all_screens"], as: AllScreensReply.self)) ?? allScreens
    }

    /// "Home B, exploration of Home".
    func screenTitle(_ id: String) -> String {
        guard let screen = project?.screen(id) else { return id }
        return screen.isExploration ? "\(screen.name), \(explorationTitle(screen).lowercasedFirst)" : screen.name
    }

    func pickScreen(_ id: String) {
        let leftRow = pickedRow != nil
        sectionRow = nil
        guard screenID != id || leftRow else { return }
        if screenID != id { screenID = id }
        announce("Picked \(screenTitle(id))")
    }

    /// The section or note picked in place of a screen, if the canvas shows it.
    var pickedRow: SectionRow? {
        guard let row = sectionRow, let all = allScreens else { return nil }
        return pickedNote != nil || all.sections.contains { row == .section($0.id) } ? row : nil
    }

    func pickSection(_ s: AllScreensReply.Section, edge: Bool = false) {
        guard sectionRow != .section(s.id) || (sectionEdge != nil) != edge else { return }
        pick(.section(s.id))
        sectionEdge = edge ? SectionEdge(section: s.id) : nil
        let name = project?.section(s.id)?.name ?? s.id
        announce(edge ? "Picked edge of \(name), \(perRow(s.columns)). Return to change" : "Picked section, \(name)")
    }

    /// The note picked on the canvas or in the sidebar, in place of a screen.
    var pickedNote: AllScreensReply.Note? {
        guard let row = sectionRow else { return nil }
        return allScreens?.notes.first { $0.row == row }
    }

    /// A note's Markdown, as in its section's file.
    func noteMarkdown(_ n: AllScreensReply.Note) -> String { project?.note(n.id, in: n.section)?.text ?? "" }

    func pickNote(_ n: AllScreensReply.Note) {
        guard sectionRow != n.row else { return }
        pick(n.row)
        announce("Picked note, \(NoteText.of(noteMarkdown(n)).spoken)")
    }

    func pick(_ item: AllScreensReply.Item) {
        switch item {
        case .screen(let s): pickScreen(s.id)
        case .note(let n): pickNote(n)
        case .section(let s): pickSection(s)
        case .edge(let s): pickSection(s, edge: true)
        }
    }

    func isPicked(_ item: AllScreensReply.Item) -> Bool {
        switch item {
        case .screen(let s): s.id == screenID && pickedRow == nil
        case .note(let n): n.row == sectionRow
        case .section(let s): sectionRow == .section(s.id) && sectionEdge == nil
        case .edge(let s): sectionEdge?.section == s.id
        }
    }

    func editNote(_ n: AllScreensReply.Note) { sectionSheet = .note(section: n.section, id: n.id) }

    /// Goes from every screen to one of them.
    func openScreen(_ id: String) {
        screenID = id
        showAllScreens = false
    }

    /// Goes back from one screen, or a component, to every screen. The screen
    /// that was open stays picked.
    func backToAllScreens() {
        sectionRow = nil
        libraryItem = nil
        selection = nil
        showAllScreens = true
    }

    /// What is before or after the picked one in reading order.
    func itemBeside(backwards: Bool) -> AllScreensReply.Item? {
        guard let items = allScreens?.items, let at = items.firstIndex(where: isPicked) else { return nil }
        let next = at + (backwards ? -1 : 1)
        return items.indices.contains(next) ? items[next] : nil
    }

    /// The nearest screen or note in the direction of an arrow key.
    func itemBeside(dx: Double, dy: Double) -> AllScreensReply.Item? {
        guard let all = allScreens, let at = all.items.firstIndex(where: isPicked) else { return nil }
        let from = all.items[at]
        // From a section, to what is right after or before it.
        guard from.isContent else {
            return dx + dy > 0 ? all.items[at...].first(where: \.isContent) : all.items[..<at].last(where: \.isContent)
        }
        func distance(_ to: AllScreensReply.Item) -> Double? {
            let x = to.rect.midX - from.rect.midX
            // Left and right stay in the row. Up and down go to the next one,
            // whose screens can be of other widths.
            if dx != 0 {
                let along = x * dx
                return along > 0 && to.rect.minY == from.rect.minY ? along : nil
            }
            let along = (to.rect.minY - from.rect.minY) * dy
            return along > 0 ? along * 1000 + abs(x) : nil
        }
        let found = all.contents.compactMap { item in distance(item).map { (item, $0) } }
        return found.min { $0.1 < $1.1 }?.0
    }
}
