import AppKit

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

    func noteText(_ n: AllScreensReply.Note) -> NoteText { .of(project?.note(n.id, in: n.section)?.text ?? "") }

    func pickNote(_ n: AllScreensReply.Note) {
        guard sectionRow != n.row else { return }
        pick(n.row)
        announce("Picked note, \(noteText(n).spoken)")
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

/// Names and outlines over every screen, and the notes. Text keeps its size at any zoom.
final class AllScreensOverlay: CALayer {
    private let areas = CAShapeLayer()
    private let explorations = CAShapeLayer()
    private let picked = CAShapeLayer()
    private let names = CALayer()
    private let notes = CALayer()

    private static let sectionSize: CGFloat = 13

    private static func nameHeight(_ size: CGFloat) -> CGFloat { size + (size / 3).rounded() }

    /// How far a section's name reaches above it.
    @MainActor static var sectionNameRoom: CGFloat { nameHeight(TextSize.canvas(sectionSize)) + 4 }

    override init() {
        super.init()
        for l in [areas, explorations, picked] {
            l.fillColor = nil
            addSublayer(l)
        }
        explorations.lineDashPattern = [8, 5]
        addSublayer(names)
        addSublayer(notes)
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `place` turns canvas points into view points. Called with the canvas's
    /// appearance as the current one.
    @MainActor
    func update(_ all: AllScreensReply, model: DocumentModel, zoom: CGFloat, drag: CanvasDrag?, scale: CGFloat, place: (CGRect) -> CGRect) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let quiet = (contrast ? NSColor.labelColor : .secondaryLabelColor).cgColor
        let gap = AllScreensReply.gap * zoom
        var texts: [CATextLayer] = [], pickedName: CATextLayer?
        @discardableResult
        func name(_ text: String, over r: CGRect, size: CGFloat, width: CGFloat, weight: NSFont.Weight, color: CGColor) -> CATextLayer {
            let l = CATextLayer(), size = TextSize.canvas(size), height = Self.nameHeight(size)
            l.string = text
            l.font = NSFont.systemFont(ofSize: size, weight: weight)
            l.fontSize = size
            l.contentsScale = scale
            l.truncationMode = .end
            l.foregroundColor = color
            l.frame = CGRect(x: r.minX, y: r.minY - height - 4, width: width, height: height)
            texts.append(l)
            return l
        }

        picked.path = nil
        let sections = CGMutablePath(), dashed = CGMutablePath()
        for s in all.sections {
            let r = place(s.rect)
            sections.addRoundedRect(in: r, cornerWidth: min(12, r.width / 2), cornerHeight: min(12, r.height / 2))
            let open = model.sectionRow == .section(s.id)
            name(model.project?.section(s.id)?.name ?? s.id, over: r, size: Self.sectionSize, width: max(r.width, TextSize.canvas(160)),
                 weight: .semibold, color: (open ? NSColor.controlAccentColor : .labelColor).cgColor)
            if open { picked.path = CGPath(roundedRect: r, cornerWidth: min(12, r.width / 2), cornerHeight: min(12, r.height / 2), transform: nil) }
        }
        let sectionNames = texts
        for s in all.screens {
            let r = place(s.rect), open = model.isPicked(.screen(s))
            let exploration = model.project?.screen(s.id)?.isExploration == true
            if open {
                picked.path = CGPath(rect: r.insetBy(dx: -4, dy: -4), transform: nil)
            } else if exploration {
                dashed.addRect(r.insetBy(dx: -4, dy: -4))
            }
            // Zoomed far out there is no room, but the picked one still says.
            guard gap >= Self.nameHeight(TextSize.canvas(12)) + 6 || open else { continue }
            let title = model.project?.screen(s.id).map { exploration ? "\($0.name) · \(model.explorationTitle($0))" : $0.name }
            let text = name(title ?? s.id, over: r.insetBy(dx: 0, dy: -2), size: 12, width: open ? max(r.width + gap - 8, TextSize.canvas(160)) : r.width + gap - 8,
                 weight: open ? .semibold : .regular, color: open ? NSColor.controlAccentColor.cgColor : quiet)
            if open { pickedName = text }
        }
        // Zoomed far out, the picked screen's name reaches its section's, which
        // then goes above it.
        if let pickedName {
            for title in sectionNames where title.textFrame.intersects(pickedName.textFrame) {
                title.frame.origin.y = pickedName.frame.minY - title.frame.height
            }
        }
        areas.path = sections
        areas.strokeColor = (contrast ? NSColor.labelColor : .separatorColor).cgColor
        areas.lineWidth = contrast ? 2 : 1
        explorations.path = dashed
        explorations.strokeColor = quiet
        explorations.lineWidth = contrast ? 2.5 : 1.5
        picked.strokeColor = NSColor.controlAccentColor.cgColor
        picked.lineWidth = contrast ? 4 : 2.5
        names.sublayers = texts
        let ink = NSColor(cgColor: NSColor.labelColor.cgColor) ?? .labelColor
        // The picked one comes last, over the others.
        notes.sublayers = all.notes.sorted { !model.isPicked(.note($0)) && model.isPicked(.note($1)) }.map { n in
            let open = model.isPicked(.note(n))
            let card = NoteCard(model.noteText(n), in: place(n.rect), picked: open && canvasKeepsSmall(n, drag) == false, color: ink)
            let l = CALayer()
            l.frame = card.frame
            // It goes with the pointer as it is, over the rest.
            if let drag, drag.moved, drag.isOf(n) {
                l.frame = card.frame.offsetBy(dx: drag.offset.width, dy: drag.offset.height)
                l.opacity = 0.9
            }
            l.cornerRadius = min(6, card.frame.width / 4)
            l.backgroundColor = Palette.note.cgColor
            l.borderColor = (open ? NSColor.controlAccentColor : contrast ? .labelColor : .separatorColor).cgColor
            l.borderWidth = open ? (contrast ? 4 : 2.5) : (contrast ? 2 : 1)
            if let text = card.text {
                let t = NoteTextLayer()
                t.text = text
                t.contentsScale = scale
                t.frame = l.bounds.insetBy(dx: card.padding, dy: card.padding)
                t.setNeedsDisplay()
                l.addSublayer(t)
            }
            return l
        }
    }
}

/// Whether a note was pressed before it was picked, and so hasn't grown.
private func canvasKeepsSmall(_ n: AllScreensReply.Note, _ drag: CanvasDrag?) -> Bool {
    drag.map { $0.isOf(n) && !$0.wasPicked } ?? false
}

extension CanvasNSView {
    /// The screens to draw and pick from, when the canvas shows them all.
    var shownScreens: AllScreensReply? { model?.showAllScreens == true ? model?.allScreens : nil }

    /// Where a note is drawn when it isn't dragged, in view points.
    func noteFrame(_ n: AllScreensReply.Note) -> CGRect {
        guard let model else { return .zero }
        return NoteCard(model.noteText(n), in: boardRect(n.rect), picked: model.isPicked(.note(n)) && !canvasKeepsSmall(n, canvasDrag)).frame
    }

    private func item(at p: CGPoint) -> AllScreensReply.Item? {
        guard let all = shownScreens else { return nil }
        // The picked note is drawn over what is beside it.
        if let n = model?.pickedNote, noteFrame(n).contains(p) { return .note(n) }
        if let n = all.notes.first(where: { noteFrame($0).contains(p) }) { return .note(n) }
        let at = docPoint(p)
        if let s = all.screens.first(where: { $0.rect.contains(at) }) { return .screen(s) }
        // A section by its name, or by the space around its screens.
        return all.sections.first { s in
            let r = boardRect(s.rect)
            return r.contains(p) || (p.x >= r.minX && p.x <= r.maxX && p.y >= r.minY - AllScreensOverlay.sectionNameRoom && p.y < r.minY)
        }.map { .section($0) }
    }

    /// A click picks what is there, a double click opens it, and a drag moves it.
    func allScreensMouseDown(with event: NSEvent) {
        guard let model else { return }
        let p = convert(event.locationInWindow, from: nil)
        if let s = edge(at: p) {
            model.pickSection(s, edge: true)
            canvasDrag = CanvasDrag(what: .edge(s.id), start: p, at: p)
            return
        }
        guard let item = item(at: p) else { return }
        guard event.clickCount == 2 else {
            let wasPicked = model.isPicked(item)
            switch item {
            case .screen(let s): canvasDrag = CanvasDrag(what: .screen(s.id), start: p, at: p)
            case .section(let s): canvasDrag = CanvasDrag(what: .section(s.id), start: p, at: p)
            case .note(let n): canvasDrag = CanvasDrag(what: .note(section: n.section, id: n.id), start: p, at: p, wasPicked: wasPicked)
            case .edge: break
            }
            // After, so that a note doesn't grow under the pointer.
            model.pick(item)
            return
        }
        switch item {
        case .section(let s): model.sectionSheet = .rename(s.id)
        case .edge: break
        case .screen(let s): model.openScreen(s.id)
        case .note(let n): model.editNote(n)
        }
    }

    func allScreensMenu(for event: NSEvent) -> NSMenu? {
        guard let model else { return nil }
        let p = convert(event.locationInWindow, from: nil)
        if let item = item(at: p) {
            model.pick(item)
            return allScreensMenu(for: item)
        }
        let menu = NSMenu()
        menu.addItem(ActionMenuItem(title: "New Section…") { [weak model] in model?.sectionSheet = .new(screen: model?.screenOutsideSections) })
        return menu
    }

    func allScreensMenu(for item: AllScreensReply.Item) -> NSMenu {
        let menu = NSMenu()
        func add(_ title: String, _ action: ((DocumentModel) -> Void)?) {
            guard let action else { return }
            menu.addItem(ActionMenuItem(title: title) { [weak model] in if let model { action(model) } })
        }
        func addMoves(_ moves: DocumentModel.Moves?) {
            add("Move Up", moves?.up.map { up in { _ in up() } })
            add("Move Down", moves?.down.map { down in { _ in down() } })
        }
        func addSubmenu(_ title: String, _ choices: [(String, Bool, (DocumentModel) -> Void)]) {
            let parent = NSMenuItem(title: title, action: nil, keyEquivalent: ""), sub = NSMenu()
            for (title, on, action) in choices {
                let item = ActionMenuItem(title: title) { [weak model] in if let model { action(model) } }
                item.state = on ? .on : .off
                sub.addItem(item)
            }
            parent.submenu = sub
            menu.addItem(parent)
        }
        switch item {
        case .screen(let s):
            add("Open") { $0.openScreen(s.id) }
            add("Explore a Copy") { $0.exploreCopy(of: s.id) }
            addMoves(model?.moves(ofScreen: s.id))
            let others = (model?.sections ?? []).filter { $0.id != s.section }
            addSubmenu("Move to Section", others.map { to in (to.name, false, { $0.moveScreen(s.id, toSection: to.id) }) }
                + [("New Section…", false, { $0.sectionSheet = .new(screen: s.id) })])
            if let section = s.section {
                add("Move Out of Section") { $0.moveOutOfSection(s.id) }
                add("Add Note After…") { $0.sectionSheet = .newNote(section: section, after: s.id) }
            }
        case .note(let n):
            add("Edit Note…") { $0.editNote(n) }
            for link in model?.noteText(n).links ?? [] { add("Open \(link.absoluteString)") { _ in NSWorkspace.shared.open(link) } }
            addMoves(model?.moves(of: n.row))
            add("Delete Note") { $0.deleteNote(n.id, in: n.section) }
        case .section(let s), .edge(let s):
            add("Rename Section…") { $0.sectionSheet = .rename(s.id) }
            add("Add Note…") { $0.sectionSheet = .newNote(section: s.id, after: nil) }
            addMoves(model?.moves(of: .section(s.id)))
            if s.hasEdge, let model, let info = model.project?.section(s.id) {
                addSubmenu("Screens per Row", [("Automatic", info.columns == nil, { $0.setColumns(nil, of: s.id) })]
                    + model.columnChoices(info).map { n in ("\(n)", info.columns == n, { $0.setColumns(n, of: s.id) }) })
            }
            add("Remove Section") { $0.removeSection(s.id) }
        }
        return menu
    }

    /// The menu of the picked screen or note, beside it.
    func showAllScreensMenu() {
        guard let model, let item = shownScreens?.items.first(where: model.isPicked) else { return }
        showAllScreensMenu(for: item)
    }

    private func showAllScreensMenu(for item: AllScreensReply.Item) {
        let r = if case .note(let n) = item { noteFrame(n) } else { boardRect(item.rect) }
        allScreensMenu(for: item).popUp(positioning: nil, at: CGPoint(x: r.minX, y: min(r.maxY, clearRect.maxY)), in: self)
    }

    /// Returns whether the key did something here.
    func allScreensKeyDown(with event: NSEvent) -> Bool {
        guard let model, event.modifierFlags.isDisjoint(with: [.command, .option]) else { return false }
        func pick(_ item: AllScreensReply.Item?) {
            if let item { model.pick(item) } else { NSSound.beep() }
        }
        if canvasDrag?.moved == true, event.keyCode == 53 {
            endCanvasDrag(save: false)
            return true
        }
        if let edge = model.sectionEdge, edge.adjusting {
            switch event.specialKey {
            case .rightArrow?, .upArrow?: model.stepColumns(of: edge.section, by: 1)
            case .leftArrow?, .downArrow?: model.stepColumns(of: edge.section, by: -1)
            default:
                guard [36, 76, 53].contains(event.keyCode) else { break }
                model.adjustEdge(false)
            }
            // Tab and the rest do what they always do.
            if event.specialKey?.isArrow == true || [36, 76, 53].contains(event.keyCode) { return true }
        }
        switch event.specialKey {
        case .leftArrow?: pick(model.itemBeside(dx: -1, dy: 0))
        case .rightArrow?: pick(model.itemBeside(dx: 1, dy: 0))
        case .upArrow?: pick(model.itemBeside(dx: 0, dy: -1))
        case .downArrow?: pick(model.itemBeside(dx: 0, dy: 1))
        case .tab?, .backTab?:
            // As with layers: past the last one, or with Control, to the next control.
            let backwards = event.specialKey == .backTab
            if !event.modifierFlags.contains(.control), let next = model.itemBeside(backwards: backwards) {
                model.pick(next)
            } else if backwards {
                window?.selectKeyView(preceding: self)
            } else {
                window?.selectKeyView(following: self)
            }
        case .delete?, .deleteForward?:
            guard model.pickedRow != nil, model.sectionEdge == nil else { return false }
            model.deleteSectionRow()
        default:
            if let note = model.pickedNote, [36, 76].contains(event.keyCode) {
                model.editNote(note)
                return true
            }
            if [36, 76].contains(event.keyCode), case .section(let id)? = model.pickedRow {
                if model.sectionEdge != nil { model.adjustEdge(true) } else { model.sectionSheet = .rename(id) }
                return true
            }
            // Return opens the picked screen. Escape does too, as it is the
            // one that was open unless another was picked.
            guard [36, 76, 53].contains(event.keyCode) else { return false }
            model.showAllScreens = false
        }
        return true
    }

    /// Screens per row as a slider. Kept, so that VoiceOver stays on it as the
    /// value changes.
    private func edgeElement(_ s: AllScreensReply.Section, in window: NSWindow) -> SpacingElement {
        let el = edgeElements[s.id] ?? SpacingElement()
        edgeElements[s.id] = el
        el.step = { [weak self] up in self?.model?.stepColumns(of: s.id, by: up ? 1 : -1) }
        el.setAccessibilityParent(self)
        el.setAccessibilityEnabled(true)
        el.setAccessibilityRole(.slider)
        el.setAccessibilityLabel("Screens per row")
        el.setAccessibilityHelp("In \(model?.project?.section(s.id)?.name ?? s.id)")
        el.setAccessibilityMinValue(1)
        el.setAccessibilityMaxValue(s.edges.count)
        el.setAccessibilityValue(s.columns)
        el.setAccessibilityFrame(window.convertToScreen(convert(edgeGrip(s), to: nil)))
        return el
    }

    /// Each section, then its screens and notes, in reading order.
    func allScreensAccessibility(_ all: AllScreensReply, in window: NSWindow) -> [NSAccessibilityElement] {
        guard let model else { return [] }
        func element(_ role: NSAccessibility.Role, _ label: String, _ frame: CGRect) -> LayerElement {
            let el = LayerElement()
            el.setAccessibilityParent(self)
            el.setAccessibilityEnabled(true)
            el.setAccessibilityRole(role)
            el.setAccessibilityLabel(label)
            el.setAccessibilityFrame(window.convertToScreen(convert(frame, to: nil)))
            return el
        }
        var out: [NSAccessibilityElement] = []
        for item in all.items {
            let el: LayerElement
            switch item {
            case .screen(let s):
                el = element(.button, model.screenTitle(s.id), boardRect(s.rect))
                el.press = { [weak model] in model?.openScreen(s.id) }
                el.setAccessibilityHelp("Opens the screen")
                el.setAccessibilityIdentifier(s.id)
            case .note(let n):
                el = element(.button, "\(model.noteText(n).spoken), note", noteFrame(n))
                el.press = { [weak model] in model?.editNote(n) }
                el.setAccessibilityHelp("Edits the note")
                el.setAccessibilityIdentifier("\(n.section)/\(n.id)")
            case .section(let s):
                let count = all.screens.filter { $0.section == s.id }.count
                let name = model.project?.section(s.id)?.name ?? s.id, r = boardRect(s.rect)
                // Only where its name is, so what is at a point is a screen
                // and not the section around it.
                el = element(.button, "\(name), section, \(count) screen\(count == 1 ? "" : "s")",
                             CGRect(x: r.minX, y: r.minY - 21, width: r.width, height: 21))
                el.press = { [weak model] in model?.sectionSheet = .rename(s.id) }
                el.setAccessibilityHelp("Renames the section")
                el.setAccessibilityIdentifier("section/\(s.id)")
            case .edge(let s):
                out.append(edgeElement(s, in: window))
                continue
            }
            el.showMenu = { [weak self] in self?.showAllScreensMenu(for: item) }
            el.setAccessibilityValue(model.isPicked(item) ? "picked" : nil)
            out.append(el)
        }
        return out
    }
}

private extension NSEvent.SpecialKey {
    var isArrow: Bool { [.leftArrow, .rightArrow, .upArrow, .downArrow].contains(self) }
}
