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
        await open(work.appendingPathComponent("languages/mine"))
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
        await mirroring()

        group("Language: kept, and nothing written")
        model.setViewLocale("de")
        await open(work.appendingPathComponent("conflict/mine"))
        await wait("the other project") { picker?.state == "English (Source)" }
        await open(work.appendingPathComponent("languages/mine"))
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
        await languageAnnouncements()
        await textBoxes()
        await composing()
        await editingStrings()
        await textWraps()
        await styledText()
    }

    /// The steps of the script in `docs/voiceover-testing.md`.
    private func languageAnnouncements() async {
        group("Language: announcements")
        model.set("width", 130, on: "title")
        await pause(300)
        await checkSaid("the language, then what doesn’t fit", ["Showing German, not saved in the design. Checks: 1 warning"]) { model.setViewLocale("de") }
        await checkSaid("the direction too", ["Showing Arabic, right to left, not saved in the design. Checks: All checks pass"]) { model.setViewLocale("ar") }
        await checkSaid("the source", ["Showing English, not saved in the design"]) { model.setViewLocale(nil) }
        await checkSaid("the layer picked", ["Selected Welcome back, heading, in Content"]) { model.selection = "title" }
        model.selection = nil
        model.undo()
        await pause(300)
    }

    /// What VoiceOver says about the title on the canvas after its name.
    private var titleHelp: String {
        let canvas = window?.all.first { $0.role == "LayoutArea" }
        return canvas?.all.first { $0.name == model.reply?.readingOrder.first?.name }?.help ?? "nothing"
    }

    /// Outlines around text, and what doesn't fit in one language only.
    private func textBoxes() async {
        group("Text boxes: a word that is too long in German")
        model.inspectorTab = .design
        await wait("the Text boxes switch") { window?.first("CheckBox", "Text boxes") != nil || window?.first("Switch", "Text boxes") != nil }
        model.set("width", 130, on: "title")
        check("the English fits", model.textProblems.map(\.code), are: [])
        await press(.text("t"), [.command, .shift])
        await wait("the boxes") { model.showTextBoxes }
        await screenshot("text-boxes-fit")
        model.setViewLocale("de")
        await wait("German") { picker?.state == "German" }
        check("the German doesn’t", model.textProblems.map(\.code), are: ["text-broken-word"])
        check("VoiceOver says so with the layer", titleHelp.contains("`Willkommen` is split across lines"), titleHelp)
        await screenshots("text-boxes")
        model.inspectorTab = .checks
        await wait("it in the Checks tab") { window?.all.contains { $0.name.contains("`Willkommen` is split") || $0.state.contains("`Willkommen` is split") } == true }
        check("the tab counts it", model.checksTabTitle, is: "Checks · \(model.warnings + model.errors)")
        await screenshots("text-boxes-checks")
        model.preview("width", 300, on: "title")
        check("it is gone while a wider box is tried", model.textProblems.map(\.code), are: [])
        model.endPreview()
        await press(.text("t"), [.command, .shift])
        await wait("no boxes") { !model.showTextBoxes }
        model.undo()
        model.setViewLocale(nil)
        model.inspectorTab = .design
        check("nothing is left in the files", git("languages/mine", "status", "--porcelain"), is: "")
    }

    /// What `strings/<language>.arb` says for a string.
    private func stored(_ language: String, _ id: String) -> String {
        let file = Data(read("languages/mine/strings/\(language).arb").utf8)
        return (try? JSONSerialization.jsonObject(with: file) as? [String: Any])?[id] as? String ?? "nothing"
    }

    /// Replaces what the canvas's text editor has, as typing does.
    private func typeOnCanvas(_ text: String) async {
        canvas?.beginTextEditing()
        guard let editor = mainWindow?.firstResponder as? CanvasTextEditor else { return check("the canvas edits text", false) }
        editor.insertText(text, replacementRange: NSRange(location: 0, length: (editor.string as NSString).length))
        await wait("\(text) on the canvas before it is saved") { layers.contains { $0.hasPrefix(text) } }
        editor.finish()
        await pause(200)
    }

    /// What an input method does, such as Japanese: text is marked until it is
    /// accepted, and must not be replaced or saved before. The keys it takes for
    /// itself can't be tested without one; `test-ui.sh listen typing` is for that.
    private func composing() async {
        group("Strings: composing with an input method")
        let whole = NSRange(location: NSNotFound, length: 0)
        model.inspectorTab = .design
        model.selection = "title"
        model.setViewLocale("de")
        await wait("the German text") { window?.first("TextField", "Text (German)") != nil }
        let before = stored("de", "welcome")
        for place in ["canvas", "inspector"] {
            if place == "canvas" {
                canvas?.beginTextEditing()
            } else {
                window?.first("TextField", "Text (German)")?.focus()
                await wait("the field to have the keyboard") { focused?.name == "Text (German)" }
            }
            guard let editor = mainWindow?.firstResponder as? NSTextView else { return check("the \(place) edits text", false) }
            editor.selectAll(nil)
            for step in ["に", "にほ", "にほん"] {
                editor.setMarkedText(step, selectedRange: NSRange(location: (step as NSString).length, length: 0), replacementRange: whole)
                await pause(150)
            }
            check("the \(place) keeps what is composed", [editor.string, String(editor.hasMarkedText())], is: ["にほん", "true"])
            check("and doesn't save it yet", stored("de", "welcome"), is: before)
            editor.insertText("日本", replacementRange: whole)
            await pause(150)
            check("the \(place) takes the accepted text, once", [editor.string, String(editor.hasMarkedText())], is: ["日本", "false"])
            await press(.enter)
            await checkSoon("Return then saves it", stored("de", "welcome"), is: "日本")
            model.undo()
            await wait("undo") { stored("de", "welcome") == before }
            await pause(300)
        }
        // A language chosen while half a word is composed.
        window?.first("TextField", "Text (German)")?.focus()
        await wait("the field to have the keyboard") { focused?.name == "Text (German)" }
        if let editor = mainWindow?.firstResponder as? NSTextView {
            let source = stored("en", "welcome")
            editor.selectAll(nil)
            editor.setMarkedText("いぬ", selectedRange: NSRange(location: 2, length: 0), replacementRange: whole)
            await pause(150)
            model.setViewLocale(nil)
            await pause(600)
            check("half a word never goes to another language", stored("en", "welcome"), is: source)
            check("its own has it, or what was there", [before, "いぬ"].contains(stored("de", "welcome")), stored("de", "welcome"))
            if stored("de", "welcome") != before { model.undo() }
        }
        model.setViewLocale(nil)
        await pause(300)
    }

    /// Text that is a string is changed in the file of the language shown.
    private func editingStrings() async {
        group("Strings: typing changes the words, not the reference")
        let home = read("languages/mine/screens/home.json")
        model.inspectorTab = .design
        model.selection = "title"
        await wait("the title's text") { window?.first("TextField", "Text")?.state == "Welcome back" }
        check("it says there is a string", window?.first("Button", "String of Text") != nil)
        await typeOnCanvas("Hello again")
        check("the canvas changes the source text", stored("en", "welcome"), is: "Hello again")
        check("the inspector follows", window?.first("TextField", "Text")?.state ?? "", is: "Hello again")

        model.setViewLocale("de")
        await wait("the German text") { window?.first("TextField", "Text (German)")?.state == "Willkommen zurück" }
        await typeOnCanvas("Hallo")
        check("in German it changes the translation", [stored("de", "welcome"), stored("en", "welcome")], is: ["Hallo", "Hello again"])
        check("the screen still refers to it", read("languages/mine/screens/home.json"), is: home)

        group("Strings: from the inspector")
        // Tab on the canvas goes to the next layer, so not from there.
        window?.first("TextField", "Text (German)")?.focus()
        await wait("the field to have the keyboard") { focused?.name == "Text (German)" }
        await press(.text("a"), .command)
        await type("Moin")
        // The language can change before the field has saved.
        model.setViewLocale(nil)
        await wait("the source again") { window?.first("TextField", "Text") != nil }
        await pause(200)
        check("a late save goes to the language typed in", [stored("de", "welcome"), stored("en", "welcome")], is: ["Moin", "Hello again"])

        await typeOnCanvas("Hi")
        model.setViewLocale("de")
        await wait("that the German is out of date") { window?.first("Button", "Translation Is Still Right") != nil }
        await screenshots("strings-stale")
        window?.first("Button", "Translation Is Still Right")?.press()
        await wait("that it is up to date") { window?.first("Button", "Translation Is Still Right") == nil }
        if let editing = model.sources["title"].map({ _ in model.editableText("text", of: "title") }) { model.save("", to: editing) }
        await wait("the source text where there is no translation") { layers.first == "Hi [en]" }
        await checkSoon("an emptied translation is removed", stored("de", "welcome"), is: "nothing")
        model.undo()
        await wait("the translation after undo") { layers.first == "Moin [de]" }

        group("Strings: made from plain text")
        model.setViewLocale(nil)
        model.selection = "subtitle"
        await wait("the subtitle's button") { window?.first("Button", "Make string from Text") != nil }
        window?.first("Button", "Make string from Text")?.press()
        await wait("a name for it") { front?.first("TextField", "New string name for Text")?.state == "sign_in_to_pick" }
        if let front { checkBasics(front, in: "naming a string") }
        await screenshots("strings-make")
        front?.first("TextField", "New string name for Text")?.focus()
        await press(.text("a"), .command)
        await type("welcome")
        await checkSaid("why a name is refused", [
            "String not created. subtitle: invalid value for `id`: the string `welcome` exists and says \"Hi\"; choose another id",
        ]) { front?.first("Button", "Create")?.press() }
        await press(.text("a"), .command)
        await type("sign_in_to_pick")
        front?.first("Button", "Create")?.press()
        await wait("the string") { window?.first("Button", "String of Text") != nil }
        await checkSoon("the file has the words", stored("en", "sign_in_to_pick"), is: "Sign in to pick up where you left off.")
        await wait("the popover closing") { front?.role != "Popover" }
        window?.first("Button", "String of Text")?.press()
        await wait("the string's popover") { front?.first("Button", "Use Plain Text Here") != nil }
        if let front { checkBasics(front, in: "a string") }
        await screenshot("strings-popover")
        front?.first("Button", "Use Plain Text Here")?.press()
        await wait("plain text") { model.sources["subtitle"]?["text"]?.string == "Sign in to pick up where you left off." }
        await wait("the popover closing") { front?.role != "Popover" }
        model.selection = nil
    }

    /// The inspector's switch for icons that point somewhere.
    private func mirroring() async {
        group("Language: an icon that turns around")
        let arrow: [String: Any] = ["id": "arrow", "type": "path", "d": "M16 0 L0 12 L16 24 M0 12 L36 12", "stroke": "{color.text.primary}",
                                    "strokeWidth": 3, "a11y": ["hidden": true]]
        guard let request = model.command("add_node", ["node": arrow, "parent": "intro", "index": 0]),
              (try? model.core?.call(request)) != nil else { return check("an arrow can be added", false) }
        model.reload()
        let home = read("languages/mine/screens/home.json")
        func mirrored() -> Bool { model.reply?.screen.node("arrow")?.mirrored ?? false }
        func toggle() -> Element? { window?.first("CheckBox", "Mirror drawing") ?? window?.first("Switch", "Mirror drawing") }
        model.inspectorTab = .design
        model.selection = "arrow"
        await wait("the switch") { toggle() != nil }
        check("it is off", !mirrored())
        toggle()?.press()
        await wait("the layer turning around") { mirrored() }
        check("the file says so", read("languages/mine/screens/home.json").contains("\"mirror\": true"))
        await screenshots("language-mirror")
        toggle()?.press()
        await wait("the layer turning back") { !mirrored() }
        check("off leaves nothing in the file", read("languages/mine/screens/home.json"), is: home)
        for _ in 0..<3 { model.undo() }
        check("undo takes the arrow away", model.reply?.screen.node("arrow") == nil)
        model.selection = nil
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
