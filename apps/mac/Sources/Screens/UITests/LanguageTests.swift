import AppKit

/// Showing the canvas in another language (`Languages.swift`), in a project
/// with English, German and Arabic.
extension UITests {
    /// The canvas's layers as VoiceOver reads them, with their language.
    private var layers: [String] {
        let names = Set(model.reply?.readingOrder.map(\.name) ?? [])
        // Only the canvas: a row in the sidebar can have a layer's name.
        let canvas = window?.all.first { $0.role == "LayoutArea" }
        return (canvas?.all ?? []).filter { ["StaticText", "Heading"].contains($0.role) && names.contains($0.name) }.map { e in
            e.name + (e.language.map { " [\($0)]" } ?? "")
        }
    }

    private var picker: Element? { window?.first("PopUpButton", "Language") }

    /// The Language menu in the View menu, brought up to date as opening it does.
    private var menu: NSMenu? {
        guard let view = NSApp.mainMenu?.items.compactMap(\.submenu).first(where: { $0.item(withTitle: "Language") != nil }) else { return nil }
        for menu in [view, view.item(withTitle: "Language")?.submenu].compactMap({ $0 }) {
            menu.delegate?.menuNeedsUpdate?(menu)
            menu.update()
        }
        return view.item(withTitle: "Language")?.submenu
    }

    func languages() async {
        group("Language: what VoiceOver finds")
        model.open(work.appendingPathComponent("languages/mine"))
        model.selection = nil
        NSApp.activate(ignoringOtherApps: true)
        guard await wait("the project and its picker", { model.locales.count == 3 && picker != nil && layers.first == "Welcome back" }) else { return }
        await wait("the View menu") { menu?.item(withTitle: "German") != nil }
        let source = layers
        check("the source is shown first", picker?.state ?? "", is: "English (Source)")
        check("the source has its text", source.first ?? "", is: "Welcome back")
        check("the View menu has every language", (menu?.items ?? []).filter { !$0.isSeparatorItem }.map { ($0.isEnabled ? "" : "- ") + $0.title }, are: [
            "English (Source)", "Arabic", "German", "Test Language", "Right-to-Left Test",
        ])

        group("Language: chosen in the View menu")
        if let menu { menu.performActionForItem(at: menu.indexOfItem(withTitle: "German")) }
        await wait("German") { picker?.state == "German" }
        check("the canvas is German, and says what isn’t", Array(layers.prefix(2)), are: [
            "Willkommen zurück [de]", "Sign in to pick up where you left off. [en]",
        ])
        await wait("the window's subtitle") { mainWindow?.subtitle == "Home, German" }
        check("the window says which language", mainWindow?.subtitle ?? "", is: "Home, German")
        await screenshots("language-german")
        if let window { save(window.outline(), as: "language-window.txt") }

        model.setViewLocale(testLocale)
        await pause(300)
        check("the test language needs no translation", layers.first?.hasPrefix("[Ŵéļçömé båçķ") ?? false, layers.first ?? "nothing")
        await screenshot("language-test")

        group("Language: right to left")
        let left = { self.model.reply?.screen.node("logo")?.rect.cgRect ?? .zero }
        let before = left(), width = model.reply?.screen.width ?? 0
        model.setViewLocale("ar")
        await wait("Arabic") { picker?.state == "Arabic" }
        check("the canvas is Arabic", layers.first ?? "", is: "مرحبا [ar]")
        check("the logo is on the other side", abs(left().maxX - (width - before.minX)) < 0.5, "\(before) then \(left())")
        await screenshots("language-arabic")
        model.setViewLocale(rightToLeftTestLocale)
        await wait("the right-to-left test") { picker?.state == "Right-to-Left Test" }
        check("its text is the source's", layers.first ?? "", is: "Welcome back [en]")
        rightToLeftEditing()

        group("Language: kept, and nothing written")
        model.setViewLocale("de")
        model.open(work.appendingPathComponent("conflict/mine"))
        await wait("the other project") { picker?.state == "English (Source)" }
        model.open(work.appendingPathComponent("languages/mine"))
        await wait("German again") { picker?.state == "German" }
        check("no file changed", git("languages/mine", "status", "--porcelain"), is: "")

        // A language can go away while it is shown.
        let file = work.appendingPathComponent("languages/mine/strings/de.arb")
        let away = work.appendingPathComponent("de.arb")
        try? FileManager.default.moveItem(at: file, to: away)
        await wait("the source without its file") { picker?.state == "English (Source)" && layers == source }
        check("the canvas went back to the source", layers, are: source)
        try? FileManager.default.moveItem(at: away, to: file)
        await wait("German when its file is back") { picker?.state == "German" }
        model.setViewLocale(nil)
    }

    /// What is dragged on a mirrored canvas, worked out without a pointer.
    private func rightToLeftEditing() {
        // Three layers in a row, the first on the right.
        let row = [200.0, 100, 0].map { CGRect(x: $0, y: 0, width: 80, height: 40) }
        func slot(_ x: Double) -> FlowSlot? { FlowSlot(at: CGPoint(x: x, y: 20), among: row, row: true, wraps: false, rightToLeft: true) }
        check("a layer dropped at the right goes first", slot(270)?.index == 0 && slot(270)?.line.minX == 282)
        check("and one dropped at the left goes last", slot(10)?.index == 3 && slot(10)?.line.minX == -2)

        let json = """
        {"gap":8,"padding":{"top":0,"right":10,"bottom":0,"left":40},"rightToLeft":true,
         "gaps":[{"rect":{"x":100,"y":0,"w":8,"h":100},"horizontal":true}]}
        """
        guard let spacing = try? JSONDecoder().decode(Spacing.self, from: Data(json.utf8)) else {
            return check("spacing can be read", false)
        }
        let handles = SpacingHandle.all(for: spacing, frame: CGRect(x: 0, y: 0, width: 200, height: 100), zoom: 1) { $0 }
        let start = handles.first { $0.field == .left }, gap = handles.first { $0.field == .gap }
        check("the left padding's handle is on the right", start?.area == CGRect(x: 160, y: 0, width: 40, height: 100) && start?.sign == -1)
        check("a gap grows as it is dragged left", gap?.sign == -1)
    }
}
