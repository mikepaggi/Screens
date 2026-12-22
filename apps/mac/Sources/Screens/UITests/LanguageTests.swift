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
        guard await wait("the project and its picker", { model.locales.count == 3 && picker != nil && !layers.isEmpty }) else { return }
        await wait("the View menu") { menu?.item(withTitle: "German") != nil }
        let source = layers
        check("the source is shown first", picker?.state ?? "", is: "English (Source)")
        check("the source has its text", source.first ?? "", is: "Welcome back")
        let explained = { self.window?.all.contains { $0.state.hasPrefix("Arabic can’t be shown yet") } ?? false }
        await wait("why Arabic is missing", explained)
        check("the Design tab says why Arabic is missing", explained())
        check("the View menu has every language", (menu?.items ?? []).filter { !$0.isSeparatorItem }.map { ($0.isEnabled ? "" : "- ") + $0.title }, are: [
            "English (Source)", "- Arabic (Not Available Yet)", "German", "Test Language",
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
        await wait("the source without its file") { picker?.state == "English (Source)" }
        check("the canvas went back to the source", layers, are: source)
        try? FileManager.default.moveItem(at: away, to: file)
        await wait("German when its file is back") { picker?.state == "German" }
        model.setViewLocale(nil)
    }
}
