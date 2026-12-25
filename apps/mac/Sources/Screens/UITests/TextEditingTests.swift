import AppKit

/// Typing into a text on the canvas (`CanvasTextEditor`), whose cursor has to
/// stay on the letters the canvas draws. Part of `languages`, whose project it
/// uses for strings and right to left.
extension UITests {
    func textWraps() async {
        let long = "Welcome back to all of your screens and tokens"
        for (what, align, locale, id) in [
            ("a text with no width", nil, nil, "subtitle"),
            ("a text that fills its frame", nil, nil, "title"),
            ("a centered text", "center", nil, "subtitle"),
            ("a text aligned to the end", "end", nil, "subtitle"),
            ("a right-to-left text", nil, rightToLeftTestLocale, "subtitle"),
        ] as [(String, String?, String?, String)] {
            group("Typing on the canvas: \(what)")
            let before = git("languages/mine", "diff")
            model.setViewLocale(locale)
            var changes = 0
            if id == "subtitle" { model.set("width", nil, on: id); changes += 1 }
            if let align { model.set("style.align", align, on: id); changes += 1 }
            await pause(200)
            model.selection = id
            canvas?.beginTextEditing()
            guard let editor = mainWindow?.firstResponder as? CanvasTextEditor else { return check("the canvas edits text", false) }
            if let align { check("the canvas has it so", model.reply?.screen.node(id)?.text?.align, is: align) }
            // The rest one letter at a time, past where either text wraps.
            let start = "Welcome back to all"
            editor.insertText(start, replacementRange: NSRange(location: 0, length: (editor.string as NSString).length))
            var astray: [String] = []
            var most = 0
            func look() async {
                await settle(seconds: 1) { cursorAstray(editor) == nil }
                if let problem = cursorAstray(editor) { astray.append("\"\(editor.string)\": \(problem)") }
                most = max(most, lines(editor).drawn)
            }
            for letter in long.dropFirst(start.count) {
                editor.insertText(String(letter), replacementRange: editor.selectedRange())
                await pause(10)
                await look()
                if astray.count > 3 { break }
            }
            check("the cursor stays with the text as it wraps", astray.isEmpty, astray.joined(separator: "\n"))
            check("the text did wrap", most > 1)
            if what == "a text with no width" { await screenshot("text-editor-wrapped") }
            astray = []
            while editor.string.count > start.count, astray.count < 4 {
                editor.deleteBackward(nil)
                await pause(10)
                await look()
            }
            check("and as it goes back to one line", astray.isEmpty && lines(editor).drawn == 1, astray.joined(separator: "\n"))
            await press(.enter, .option)
            editor.insertText("Two", replacementRange: editor.selectedRange())
            astray = []
            await look()
            check("Option-Return starts a line", astray.isEmpty && lines(editor).drawn == 2, astray.joined(separator: "\n"))
            editor.finish()
            await pause(200)
            for _ in 0..<(changes + 1) { model.undo() }
            model.setViewLocale(nil)
            await checkSoon("undo leaves nothing", git("languages/mine", "diff"), is: before)
        }
        await exampleWraps()
        model.selection = nil
    }

    /// With a placeholder, the editor shows other words than the canvas, and
    /// can need more lines.
    private func exampleWraps() async {
        group("Typing on the canvas: a string with a placeholder")
        let file = "languages/mine/strings/en.arb", before = read(file)
        let words = "Hi {somebody}"
        let changed = """
        { "@@locale": "en", "welcome": "\(words)", "@welcome": { "placeholders": { "somebody": { "example": "Al" } } } }
        """
        try? changed.write(to: work.appendingPathComponent(file), atomically: true, encoding: .utf8)
        await wait("the example") { model.reply?.screen.node("title")?.text?.content == "Hi Al" }
        model.selection = "title"
        canvas?.beginTextEditing()
        guard let editor = mainWindow?.firstResponder as? CanvasTextEditor else { return check("the canvas edits text", false) }
        check("the editor has the placeholder, on one line", [editor.string, String(lines(editor).edited)], is: [words, "1"])
        check("and shows it", editor.drawsBackground)
        editor.insertText(" and {somebody} and {somebody} and all of the others", replacementRange: NSRange(location: (words as NSString).length, length: 0))
        await checkSoon("it wraps when the canvas does", lines(editor).drawn > 1 && lines(editor).edited > lines(editor).drawn, "\(lines(editor))")
        await checkSoon("none of its lines are cut off", editor.frame.height >= Double(lines(editor).edited) * (editor.defaultParagraphStyle?.minimumLineHeight ?? 0) - 1, "\(editor.frame)")
        await screenshot("text-editor-placeholder")
        editor.finish()
        await pause(200)
        model.undo()
        try? before.write(to: work.appendingPathComponent(file), atomically: true, encoding: .utf8)
        await wait("the text from before") { model.reply?.screen.node("title")?.text?.content != "Hi Al" }
    }

    /// How many lines the canvas draws, and how many the editor has.
    private func lines(_ editor: CanvasTextEditor) -> (drawn: Int, edited: Int) {
        guard let node = model.reply?.screen.node(editor.nodeID), let text = node.text, let layout = editor.layoutManager else { return (0, 0) }
        var edited = layout.extraLineFragmentTextContainer == nil ? 0 : 1
        layout.enumerateLineFragments(forGlyphRange: NSRange(location: 0, length: layout.numberOfGlyphs)) { _, _, _, _, _ in edited += 1 }
        return (Int((node.rect.h / (text.fontSize * (text.lineHeight ?? 1))).rounded()), edited)
    }

    /// What is wrong with where the cursor is, if anything: it belongs in the
    /// layer's box, on the last line, as that is where the test types.
    private func cursorAstray(_ editor: CanvasTextEditor) -> String? {
        guard let canvas, let window = editor.window, let node = model.reply?.screen.node(editor.nodeID) else { return "no editor" }
        let (drawn, edited) = lines(editor)
        if drawn != edited { return "\(edited) lines, and the canvas has \(drawn)" }
        let onScreen = editor.firstRect(forCharacterRange: editor.selectedRange(), actualRange: nil)
        let cursor = canvas.convert(window.convertFromScreen(onScreen), from: nil), box = canvas.viewRect(node.rect.cgRect)
        // The room the editor has for the cursor after the last letter.
        guard cursor.midX > box.minX - 3, cursor.midX < box.maxX + 3 else { return "cursor at \(cursor.midX), outside \(box.minX) to \(box.maxX)" }
        let line = Int(((cursor.midY - box.minY) / (box.height / Double(drawn))).rounded(.down)) + 1
        return line == drawn ? nil : "cursor on line \(line) of \(drawn)"
    }
}
