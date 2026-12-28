import AppKit

/// Links and styles inside a text (`Spans.swift`), in the project with
/// languages.
extension UITests {
    private var links: [Element] {
        window?.all.first { $0.role == "LayoutArea" }?.all.filter { $0.role == "Link" } ?? []
    }

    private func spans(_ id: String) -> JSONValue? { model.sources[id]?["spans"] }

    /// Selects words in the canvas's editor.
    private func select(_ words: String, in id: String) async {
        model.selection = id
        await pause(300)
        canvas?.beginTextEditing()
        guard let editor = mainWindow?.firstResponder as? CanvasTextEditor else { return check("the canvas edits text", false) }
        editor.setSelectedRange((editor.string as NSString).range(of: words))
        await pause(300)
    }

    private func shortcut(_ key: String, on words: String, in id: String) async {
        await select(words, in: id)
        await press(.text(key), .command)
    }

    func styledText() async {
        model.setViewLocale(nil)
        model.inspectorTab = .design
        let before = git("languages/mine", "diff")
        let text = "Sign in to pick up where you left off."

        group("Links and styles: while typing on the canvas")
        await select("Sign in", in: "subtitle")
        await checkSaid("what became a link", ["“Sign in” is a link"]) { await press(.text("k"), .command) }
        await checkSoon("the words are marked", model.sources["subtitle"]?["text"]?.string ?? "", is: "<sign-in>Sign in</sign-in> to pick up where you left off.")
        check("a link has a line, not only a color", spans("subtitle")?["sign-in.style.underline"]?.bool ?? false)
        await shortcut("b", on: "left off", in: "subtitle")
        await checkSoon("bold words", spans("subtitle")?["left-off.style.fontWeight"]?.number ?? 0, is: 700)

        group("Links and styles: what VoiceOver finds")
        await wait("the link on the canvas") { links.count == 1 }
        check("the link goes by its words", links.first?.name ?? "", is: "Sign in")
        let whole = window?.all.first { $0.role == "LayoutArea" }?.all.first { $0.name == text }
        check("the text is read without marks", whole != nil)
        let order = (canvas?.accessibilityChildrenInNavigationOrder() ?? []).compactMap { ($0 as? NSAccessibilityElement)?.accessibilityLabel() }
        check("VoiceOver goes from the text to its link", order.firstIndex(of: text).map { order.dropFirst($0 + 1).first == "Sign in" } ?? false, order.joined(separator: ", "))
        if let link = links.first, let whole {
            check("the link's frame is its words", link.frame.width > 0 && link.frame.width < whole.frame.width && whole.frame.insetBy(dx: -2, dy: -2).contains(link.frame), "\(link.frame) in \(whole.frame)")
        }

        group("Links and styles: in the inspector")
        await wait("the button") { window?.first("Button", "Style Some of the Text…") != nil }
        await scroll(to: window?.first("Button", "Style Some of the Text…"))
        await screenshots("spans-inspector")
        window?.first("Button", "Style Some of the Text…")?.press()
        guard await wait("the panel", { front?.first("TextField", "Words to style") != nil }) else { return }
        if let front { checkBasics(front, in: "styling words") }
        await screenshots("spans-panel")
        await largeText("spans-panel")
        front?.first("TextField", "Words to style")?.focus()
        await wait("the field to have the keyboard") { focused?.name == "Words to style" }
        await type("nowhere")
        await press(.enter)
        await wait("why it is refused") { front?.all.contains { ($0.name + $0.state).hasPrefix("Not added: ") } ?? false }
        await press(.text("a"), .command)
        await type("pick up")
        await press(.enter)
        await wait("the panel closing") { front?.role != "Popover" }
        await checkSoon("the words are a link too", spans("subtitle")?["pick-up.link"]?.bool ?? false, is: true)
        await wait("both links") { links.map(\.name) == ["Sign in", "pick up"] }

        // Opens the first one, to see its controls.
        func row() -> Element? { window?.first("Button", "Sign in, Link") }
        if let first = row() {
            check("it says that it is closed", first.state, is: "Collapsed")
            await scroll(to: first)
            first.press()
            await wait("its controls") { row()?.state == "Expanded" }
            first.focus()
            await wait("the row to have the keyboard") { focused?.name == "Sign in, Link" }
            // The key can be there before the row is ready for it.
            await pause(400)
            await press(.space)
            await wait("Space closing it") { row()?.state == "Collapsed" }
            await press(.space)
            await wait("Space opening it") { window?.first("Button", "Remove the style of Sign in") != nil }
            await scroll(to: window?.first("Button", "Remove the style of Sign in"))
            if let window { checkBasics(window, in: "a style's controls"); save(window.outline(), as: "spans-window.txt") }
            await screenshots("spans-open")
            window?.first("Button", "Remove the style of Sign in")?.press()
            await wait("one link") { links.map(\.name) == ["pick up"] }
            check("removing it keeps the words", model.reply?.readingOrder.contains { $0.name == text } ?? false)
        } else {
            check("a style opens", false, window?.outline() ?? "")
        }

        group("Links and styles: in a translation")
        model.setViewLocale("de")
        await wait("the German") { window?.first("TextField", "Text (German)") != nil || model.reply != nil }
        let word = String(read("languages/mine/strings/de.arb").components(separatedBy: "\"welcome\": \"").dropFirst().first?.prefix { $0.isLetter } ?? "")
        await shortcut("k", on: word, in: "title")
        await checkSoon("the translation has the mark", read("languages/mine/strings/de.arb").contains("<\(word.lowercased())>\(word)</\(word.lowercased())>"), is: true)
        model.setViewLocale(nil)
        await pause(300)

        group("Links and styles: undo")
        for _ in 0..<12 where git("languages/mine", "diff") != before { model.undo(); await pause(80) }
        check("undo leaves nothing", git("languages/mine", "diff"), is: before)
        model.selection = nil
    }
}
