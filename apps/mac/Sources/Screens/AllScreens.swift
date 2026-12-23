import AppKit

/// Where every screen and section sits when the canvas shows them all, from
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

    /// In reading order.
    let screens: [Screen]
    let sections: [Section]

    var bounds: CGRect {
        (screens.map(\.rect) + sections.map(\.rect)).reduce(.null) { $0.union($1) }
    }

    /// The space the core leaves above every screen and section, for its name.
    static let gap: CGFloat = 120
}

/// All Screens: every screen on one canvas, to look at and to pick one from.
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
        sectionRow = nil
        guard screenID != id else { return }
        screenID = id
        announce("Picked \(screenTitle(id))")
    }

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

    /// The screen before or after the picked one in reading order.
    func screenBeside(backwards: Bool) -> String? {
        guard let screens = allScreens?.screens, let at = screens.firstIndex(where: { $0.id == screenID }) else { return nil }
        let next = at + (backwards ? -1 : 1)
        return screens.indices.contains(next) ? screens[next].id : nil
    }

    /// The nearest screen in the direction of an arrow key.
    func screenBeside(dx: Double, dy: Double) -> String? {
        guard let screens = allScreens?.screens, let from = screens.first(where: { $0.id == screenID })?.rect else { return nil }
        func distance(_ r: CGRect) -> Double? {
            let x = r.midX - from.midX, y = r.minY - from.minY
            let along = x * dx + y * dy, across = abs(x * dy) + abs(y * dx)
            // Left and right stay in the row. Up and down go to the next one,
            // whose screens can be of other widths.
            if dx != 0 { return along > 0 && across < 1 ? along : nil }
            return along > 0 ? along * 1000 + across : nil
        }
        let found = screens.compactMap { s in distance(s.rect).map { (s.id, $0) } }
        return found.min { $0.1 < $1.1 }?.0
    }
}

/// Names and outlines over every screen. The names keep their size at any zoom.
final class AllScreensOverlay: CALayer {
    private let areas = CAShapeLayer()
    private let explorations = CAShapeLayer()
    private let picked = CAShapeLayer()
    private let names = CALayer()

    override init() {
        super.init()
        for l in [areas, explorations, picked] {
            l.fillColor = nil
            addSublayer(l)
        }
        explorations.lineDashPattern = [8, 5]
        addSublayer(names)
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
            let r = place(s.rect), open = s.id == model.screenID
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
    }
}

extension CanvasNSView {
    /// The screens to draw and pick from, when the canvas shows them all.
    var shownScreens: AllScreensReply? { model?.showAllScreens == true ? model?.allScreens : nil }

    private func screen(at p: CGPoint) -> String? {
        let at = docPoint(p)
        return shownScreens?.screens.first { $0.rect.contains(at) }?.id
    }

    /// A click picks a screen, and a double click opens it.
    func allScreensMouseDown(with event: NSEvent) {
        guard let model, let id = screen(at: convert(event.locationInWindow, from: nil)) else { return }
        if event.clickCount == 2 { model.openScreen(id) } else { model.pickScreen(id) }
    }

    func allScreensMenu(for event: NSEvent) -> NSMenu? {
        guard let model, let id = screen(at: convert(event.locationInWindow, from: nil)) else { return nil }
        model.pickScreen(id)
        return allScreensMenu(for: id)
    }

    func allScreensMenu(for id: String) -> NSMenu {
        let menu = NSMenu()
        menu.addItem(ActionMenuItem(title: "Open") { [weak model] in model?.openScreen(id) })
        menu.addItem(ActionMenuItem(title: "Explore a Copy") { [weak model] in model?.exploreCopy(of: id) })
        return menu
    }

    /// Returns whether the key did something here.
    func allScreensKeyDown(with event: NSEvent) -> Bool {
        guard let model, event.modifierFlags.isDisjoint(with: [.command, .option]) else { return false }
        func pick(_ id: String?) {
            if let id { model.pickScreen(id) } else { NSSound.beep() }
        }
        switch event.specialKey {
        case .leftArrow?: pick(model.screenBeside(dx: -1, dy: 0))
        case .rightArrow?: pick(model.screenBeside(dx: 1, dy: 0))
        case .upArrow?: pick(model.screenBeside(dx: 0, dy: -1))
        case .downArrow?: pick(model.screenBeside(dx: 0, dy: 1))
        case .tab?, .backTab?:
            // As with layers: past the last one, or with Control, to the next control.
            let backwards = event.specialKey == .backTab
            if !event.modifierFlags.contains(.control), let next = model.screenBeside(backwards: backwards) {
                model.pickScreen(next)
            } else if backwards {
                window?.selectKeyView(preceding: self)
            } else {
                window?.selectKeyView(following: self)
            }
        default:
            // Return opens the picked screen. Escape does too, as it is the
            // one that was open unless another was picked.
            guard [36, 76, 53].contains(event.keyCode) else { return false }
            model.showAllScreens = false
        }
        return true
    }

    /// Each section, then its screens, in reading order.
    func allScreensAccessibility(_ all: AllScreensReply, in window: NSWindow) -> [NSAccessibilityElement] {
        guard let model else { return [] }
        func element(_ role: NSAccessibility.Role, _ label: String, _ rect: CGRect) -> LayerElement {
            let el = LayerElement()
            el.setAccessibilityParent(self)
            el.setAccessibilityEnabled(true)
            el.setAccessibilityRole(role)
            el.setAccessibilityLabel(label)
            el.setAccessibilityFrame(window.convertToScreen(convert(boardRect(rect), to: nil)))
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
                found.append(element(.staticText, "\(name), section, \(count) screen\(count == 1 ? "" : "s")", title))
            }
            return found
        }
        var out: [NSAccessibilityElement] = []
        for s in all.screens {
            out += sectionsAbove(s.y)
            let el = element(.button, model.screenTitle(s.id), s.rect)
            el.press = { [weak model] in model?.openScreen(s.id) }
            el.showMenu = { [weak self] in
                guard let self else { return }
                let r = self.boardRect(s.rect)
                self.allScreensMenu(for: s.id).popUp(positioning: nil, at: CGPoint(x: r.minX, y: r.maxY), in: self)
            }
            el.setAccessibilityValue(s.id == model.screenID ? "picked" : nil)
            el.setAccessibilityHelp("Opens the screen")
            el.setAccessibilityIdentifier(s.id)
            out.append(el)
        }
        return out + sectionsAbove(.infinity)
    }
}
