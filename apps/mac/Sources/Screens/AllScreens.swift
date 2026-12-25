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

    /// What can be picked: a screen, or a note.
    enum Item {
        case screen(Screen)
        case note(Note)

        var rect: CGRect {
            switch self {
            case .screen(let s): s.rect
            case .note(let n): n.rect
            }
        }
    }

    /// The screens and notes, in reading order.
    var items: [Item] {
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

    /// The first of the notes that follow the same screen, which stands in the
    /// row. The others are under it.
    func topNote(of n: Note) -> Note {
        notes.first { $0.section == n.section && $0.screensBefore == n.screensBefore } ?? n
    }

    var bounds: CGRect {
        (screens.map(\.rect) + sections.map(\.rect)).reduce(.null) { $0.union($1) }
    }

    /// The space the core leaves above every screen and section, for its name.
    static let gap: CGFloat = 120
}

/// All Screens: every screen and note on one canvas, to look at and to pick one from.
/// The one picked is the open screen, so the sidebar and inspector are about
/// it. Anything done to its layers goes back to that screen alone.
extension DocumentModel {
    /// Every screen is what shows, not a component over them.
    var showsAllScreensOnly: Bool { showAllScreens && selectedComponent == nil }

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
        let leftNote = pickedNote != nil
        sectionRow = nil
        guard screenID != id || leftNote else { return }
        if screenID != id { screenID = id }
        announce("Picked \(screenTitle(id))")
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
        }
    }

    func isPicked(_ item: AllScreensReply.Item) -> Bool {
        switch item {
        case .screen(let s): s.id == screenID && pickedNote == nil
        case .note(let n): n.row == sectionRow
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
        componentID = nil
        selection = nil
        showAllScreens = true
    }

    /// The screen or note before or after the picked one in reading order.
    func itemBeside(backwards: Bool) -> AllScreensReply.Item? {
        guard let items = allScreens?.items, let at = items.firstIndex(where: isPicked) else { return nil }
        let next = at + (backwards ? -1 : 1)
        return items.indices.contains(next) ? items[next] : nil
    }

    /// The nearest screen or note in the direction of an arrow key.
    func itemBeside(dx: Double, dy: Double) -> AllScreensReply.Item? {
        guard let all = allScreens, let from = all.items.first(where: isPicked) else { return nil }
        /// The top of the row it is in.
        func top(_ item: AllScreensReply.Item) -> CGFloat {
            if case .note(let n) = item { all.topNote(of: n).rect.minY } else { item.rect.minY }
        }
        func distance(_ to: AllScreensReply.Item) -> Double? {
            let x = to.rect.midX - from.rect.midX
            // Left and right stay in the row. Up and down go to the next one,
            // whose screens can be of other widths, or between notes that
            // stand on top of each other.
            if dx != 0 {
                let along = x * dx
                return along > 0 && to.rect.minY == top(from) ? along : nil
            }
            if to.rect.minY != top(to), top(to) != top(from) || x != 0 { return nil }
            let along = (to.rect.minY - from.rect.minY) * dy
            return along > 0 ? along * 1000 + abs(x) : nil
        }
        let found = all.items.compactMap { item in distance(item).map { (item, $0) } }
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
    func update(_ all: AllScreensReply, model: DocumentModel, zoom: CGFloat, scale: CGFloat, place: (CGRect) -> CGRect) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let quiet = (contrast ? NSColor.labelColor : .secondaryLabelColor).cgColor
        let gap = AllScreensReply.gap * zoom
        var texts: [CATextLayer] = []
        func name(_ text: String, over r: CGRect, size: CGFloat, height: CGFloat, width: CGFloat, weight: NSFont.Weight, color: CGColor) {
            let l = CATextLayer()
            l.string = text
            l.font = NSFont.systemFont(ofSize: size, weight: weight)
            l.fontSize = size
            l.contentsScale = scale
            l.truncationMode = .end
            l.foregroundColor = color
            l.frame = CGRect(x: r.minX, y: r.minY - height - 4, width: width, height: height)
            texts.append(l)
        }

        let sections = CGMutablePath(), dashed = CGMutablePath()
        for s in all.sections {
            let r = place(s.rect)
            sections.addRoundedRect(in: r, cornerWidth: min(12, r.width / 2), cornerHeight: min(12, r.height / 2))
            name(model.project?.section(s.id)?.name ?? s.id, over: r, size: 13, height: 17, width: max(r.width, 160),
                 weight: .semibold, color: NSColor.labelColor.cgColor)
        }
        picked.path = nil
        for s in all.screens {
            let r = place(s.rect), open = model.isPicked(.screen(s))
            let exploration = model.project?.screen(s.id)?.isExploration == true
            if open {
                picked.path = CGPath(rect: r.insetBy(dx: -4, dy: -4), transform: nil)
            } else if exploration {
                dashed.addRect(r.insetBy(dx: -4, dy: -4))
            }
            // Zoomed far out there is no room, but the picked one still says.
            guard gap >= 22 || open else { continue }
            let title = model.project?.screen(s.id).map { exploration ? "\($0.name) · \(model.explorationTitle($0))" : $0.name }
            name(title ?? s.id, over: r.insetBy(dx: 0, dy: -2), size: 12, height: 16, width: open ? max(r.width + gap - 8, 160) : r.width + gap - 8,
                 weight: open ? .semibold : .regular, color: open ? NSColor.controlAccentColor.cgColor : quiet)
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
            let card = NoteCard(model.noteText(n), in: place(n.rect), picked: open, color: ink)
            let l = CALayer()
            l.frame = card.frame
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

extension CanvasNSView {
    /// The screens to draw and pick from, when the canvas shows them all.
    var shownScreens: AllScreensReply? { model?.showAllScreens == true ? model?.allScreens : nil }

    /// Where a note is drawn, in view points.
    func noteFrame(_ n: AllScreensReply.Note) -> CGRect {
        guard let model else { return .zero }
        return NoteCard(model.noteText(n), in: boardRect(n.rect), picked: model.isPicked(.note(n))).frame
    }

    private func item(at p: CGPoint) -> AllScreensReply.Item? {
        guard let all = shownScreens else { return nil }
        // The picked note is drawn over what is beside it.
        if let n = model?.pickedNote, noteFrame(n).contains(p) { return .note(n) }
        if let n = all.notes.first(where: { noteFrame($0).contains(p) }) { return .note(n) }
        let at = docPoint(p)
        return all.screens.first { $0.rect.contains(at) }.map { .screen($0) }
    }

    /// A click picks a screen or note, and a double click opens it.
    func allScreensMouseDown(with event: NSEvent) {
        guard let model, let item = item(at: convert(event.locationInWindow, from: nil)) else { return }
        guard event.clickCount == 2 else { return model.pick(item) }
        switch item {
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
        let at = docPoint(p)
        guard let section = shownScreens?.sections.first(where: { $0.rect.contains(at) }) else { return nil }
        let menu = NSMenu()
        menu.addItem(ActionMenuItem(title: "Add Note…") { [weak model] in model?.sectionSheet = .newNote(section: section.id, after: nil) })
        return menu
    }

    func allScreensMenu(for item: AllScreensReply.Item) -> NSMenu {
        let menu = NSMenu()
        func add(_ title: String, _ action: ((DocumentModel) -> Void)?) {
            guard let action else { return }
            menu.addItem(ActionMenuItem(title: title) { [weak model] in if let model { action(model) } })
        }
        switch item {
        case .screen(let s):
            add("Open") { $0.openScreen(s.id) }
            add("Explore a Copy") { $0.exploreCopy(of: s.id) }
            if let section = s.section { add("Add Note After…") { $0.sectionSheet = .newNote(section: section, after: s.id) } }
        case .note(let n):
            add("Edit Note…") { $0.editNote(n) }
            for link in model?.noteText(n).links ?? [] { add("Open \(link.absoluteString)") { _ in NSWorkspace.shared.open(link) } }
            let moves = model?.moves(of: n.row)
            add("Move Up", moves?.up.map { up in { _ in up() } })
            add("Move Down", moves?.down.map { down in { _ in down() } })
            add("Delete Note") { $0.deleteNote(n.id, in: n.section) }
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
            guard let note = model.pickedNote else { return false }
            model.deleteNote(note.id, in: note.section)
        default:
            if let note = model.pickedNote, [36, 76].contains(event.keyCode) {
                model.editNote(note)
                return true
            }
            // Return opens the picked screen. Escape does too, as it is the
            // one that was open unless another was picked.
            guard [36, 76, 53].contains(event.keyCode) else { return false }
            model.showAllScreens = false
        }
        return true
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
        var sections = all.sections[...]
        func sectionsAbove(_ y: Double) -> [NSAccessibilityElement] {
            var found: [NSAccessibilityElement] = []
            while let s = sections.first, s.y <= y {
                sections.removeFirst()
                let count = all.screens.filter { $0.section == s.id }.count
                let name = model.project?.section(s.id)?.name ?? s.id
                // Only where its name is, so what is at a point is a screen
                // and not the section around it.
                let title = CGRect(x: s.x, y: s.y - 21 / zoom, width: s.width, height: 21 / zoom)
                found.append(element(.staticText, "\(name), section, \(count) screen\(count == 1 ? "" : "s")", boardRect(title)))
            }
            return found
        }
        var out: [NSAccessibilityElement] = []
        for item in all.items {
            out += sectionsAbove(item.rect.minY)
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
            }
            el.showMenu = { [weak self] in self?.showAllScreensMenu(for: item) }
            el.setAccessibilityValue(model.isPicked(item) ? "picked" : nil)
            out.append(el)
        }
        return out + sectionsAbove(.infinity)
    }
}
