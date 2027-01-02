import XCTest

/// Typing in a text on the canvas, and links and styles for part of one.
final class TypingTests: AppTest {
    private var editor: XCUIElement { app.textViews["text-editor"] }
    private var bar: XCUIElement { app.otherElements["Typing"] }

    private func text(_ id: String = "title") throws -> String? { try saved(id)["text"] as? String }

    private func pick(_ id: String) throws {
        waitFor(layer(id))
        layer(id).tap()
        try wait("\(id) is picked") { try picked() == id }
    }

    /// With the keyboard, as most of what is tested isn't how typing starts. All of the text is
    /// selected then. Don't select it with Command-A: XCTest then waits a minute for every step
    /// after, for an animation it never sees end.
    private func startTyping(in id: String = "title") throws {
        try pick(id)
        app.typeKey("\n", modifierFlags: [])
        waitFor(editor)
    }

    private func inFile(_ path: String...) throws -> Any? {
        var value: Any? = try JSONSerialization.jsonObject(with: file())
        for key in path { value = (value as? [String: Any])?[key] }
        return value
    }

    // MARK: Starting and ending

    func testADoubleTapStartsAndReturnSavesInOneStep() throws {
        open()
        let before = try file()
        layer("title").doubleTap()
        waitFor(editor)
        XCTAssertEqual(editor.label, "Text of “Choose a room”")
        XCTAssertEqual(editor.value as? String, "Choose a room")
        // All of it is selected. The canvas has tools on some of these letters.
        editor.typeText("Five cats fit")
        XCTAssertEqual(editor.value as? String, "Five cats fit")
        XCTAssertEqual(try file(), before, "nothing is saved yet")
        editor.typeText("\n")
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        try wait("it is saved") { try text() == "Five cats fit" }
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
    }

    func testAPointerStarts() throws {
        open()
        layer("dates").doubleClick()
        waitFor(editor)
        XCTAssertEqual(editor.value as? String, "Friday 14 to Sunday 16 May, 2 guests")
    }

    func testEscapeSavesAndOptionReturnAddsALine() throws {
        open()
        try startTyping()
        editor.typeText("One")
        editor.typeKey("\n", modifierFlags: .option)
        editor.typeText("Two")
        editor.typeKey(".", modifierFlags: .command)
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        try wait("both lines are saved") { try text() == "One\nTwo" }
        // The canvas has the keys again.
        app.typeKey("f", modifierFlags: [])
        waitFor(app.buttons["Place"])
    }

    func testUndoKeyBelongsToTheText() throws {
        open()
        let before = try file()
        try startTyping()
        editor.typeText("One")
        // The system can take a word back in more than one step.
        for _ in 0..<3 where editor.value as? String != "Choose a room" { editor.typeKey("z", modifierFlags: .command) }
        XCTAssertEqual(editor.value as? String, "Choose a room")
        bar.buttons["Done"].tap()
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        XCTAssertEqual(try file(), before)
        XCTAssertFalse(undo.isEnabled)
    }

    func testStartsFromTheMenuAndEndsWithATapElsewhere() throws {
        open()
        try pick("logo")
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Edit Text"])
        XCTAssertFalse(app.buttons["Edit Text"].isEnabled, "an image has no text")
        app.buttons["Duplicate"].tap()
        undo.tap()
        try pick("title")
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Edit Text"])
        app.buttons["Edit Text"].tap()
        waitFor(editor)
        editor.typeText("One")
        bar.buttons["New Line"].tap()
        editor.typeText("Two")
        layer("logo").tap()
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        try wait("it is saved") { try text() == "One\nTwo" }
        try wait("what was tapped is picked") { try picked() == "logo" }
    }

    func testAnotherLayerInTheListSavesIt() throws {
        open()
        try startTyping()
        editor.typeText("One")
        app.collectionViews["Layers"].descendants(matching: .any)["Logo, level 3"].firstMatch.tap()
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        try wait("it is saved") { try text() == "One" }
        try wait("the other is picked") { try picked() == "logo" }
    }

    // MARK: The canvas around it

    func testOneFingerStillMovesTheCanvas() throws {
        open()
        try startTyping()
        editor.typeText("One")
        let start = editor.frame, from = layer("dates").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        from.press(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 60, dy: 60)))
        wait("the editor goes with the canvas") { editor.frame.minX - start.minX > 30 }
        XCTAssertEqual(editor.value as? String, "One")
        editor.typeText(" more\n")
        try wait("typing went on") { try text() == "One more" }
    }

    /// At the bottom of the screen, where the keyboard comes.
    func testStaysAboveTheKeyboard() throws {
        try changeScreen {
            let text: [String: Any] = ["id": "low", "type": "text", "absolute": true, "x": 24, "y": 790, "text": "At the bottom",
                                       "style": ["typography": "{typography.body}", "color": "{color.text.primary}"]]
            $0["children"] = ($0["children"] as? [Any] ?? []) + [text]
        }
        // Without a key first, which makes the simulator hide its keyboard.
        launch(project)
        see("Canvas, Rooms")
        let start = layer("low").frame
        layer("low").doubleTap()
        waitFor(editor)
        try XCTSkipUnless(app.keyboards.firstMatch.waitForExistence(timeout: 5), "This simulator uses the Mac's keyboard")
        wait("the text is above the keyboard and the bar") {
            editor.frame.maxY <= app.keyboards.firstMatch.frame.minY && editor.frame.maxY <= bar.frame.minY && bar.frame.maxY <= app.keyboards.firstMatch.frame.minY
        }
        bar.buttons["Done"].tap()
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        wait("the design is back where it was") { abs(layer("low").frame.minY - start.minY) < 2 }
    }

    // MARK: Where it is saved

    func testABreakpointAndAStateChangeOnlyThemselves() throws {
        open()
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(subtitle("md"))
        try startTyping()
        editor.typeText("Wider\n")
        try wait("md has it") { try inFile("breakpoints", "md", "overrides", "title", "text") as? String == "Wider" }
        XCTAssertEqual(try text(), "Choose a room")
        app.typeKey("[", modifierFlags: [.command, .control])
        app.typeKey("]", modifierFlags: [.command, .control, .shift])
        wait("a state is shown") { canvas.label.hasSuffix("state") }
        try startTyping()
        editor.typeText("In a state\n")
        try wait("the state has it") {
            (try inFile("states") as? [String: [String: Any]] ?? [:]).values.contains {
                (($0["overrides"] as? [String: [String: Any]])?["title"]?["text"] as? String) == "In a state"
            }
        }
        XCTAssertEqual(try text(), "Choose a room")
    }

    private func string(_ language: String) throws -> String? {
        let data = try Data(contentsOf: project.appending(path: "strings/\(language).arb"))
        return (try JSONSerialization.jsonObject(with: data) as? [String: Any])?["choose"] as? String
    }

    /// Opens it with the title in two languages, showing German.
    private func openInGerman() throws {
        try FileManager.default.createDirectory(at: project.appending(path: "strings"), withIntermediateDirectories: true)
        for (language, words) in [("en", "Choose a room"), ("de", "Zimmer wählen")] {
            try JSONSerialization.data(withJSONObject: ["@@locale": language, "choose": words]).write(to: project.appending(path: "strings/\(language).arb"))
        }
        let screen = project.appending(path: "screens/rooms.json")
        try String(contentsOf: screen, encoding: .utf8).replacingOccurrences(of: "\"Choose a room\"", with: "\"{strings.choose}\"")
            .write(to: screen, atomically: true, encoding: .utf8)
        open()
        app.buttons["View"].tap()
        let language = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Language'")).firstMatch
        waitFor(language)
        language.tap()
        waitFor(app.buttons["German"])
        app.buttons["German"].tap()
        wait("the German") { layer("title").label == "Zimmer wählen" }
        // The first tap outside only closes the panel.
        canvas.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.98)).tap()
        XCTAssert(language.waitForNonExistence(timeout: 5))
    }

    func testATranslationChangesOnlyItsLanguage() throws {
        try openInGerman()
        let before = try file()
        try startTyping()
        XCTAssert(editor.label.hasPrefix("German text of"), editor.label)
        editor.typeText("Dein Zimmer\n")
        try wait("the German is changed") { try string("de") == "Dein Zimmer" }
        XCTAssertEqual(try string("en"), "Choose a room")
        XCTAssertEqual(try file(), before, "the screen still refers to the string")
        undo.tap()
        try wait("one undo takes it back") { try string("de") == "Zimmer wählen" }
        try startTyping()
        editor.typeText("Zimmer\n")
        try wait("the German is changed again") { try string("de") == "Zimmer" }
        try startTyping()
        editor.typeKey("k", modifierFlags: .command)
        try wait("the German has the link") { try string("de") == "<zimmer>Zimmer</zimmer>" }
    }

    // MARK: Links and styles

    func testStylesTheSelectedWords() throws {
        open()
        try startTyping()
        editor.typeText("Room")
        XCTAssertFalse(bar.buttons["Bold"].isEnabled, "nothing is selected")
        editor.typeText("\n")
        try wait("it is saved") { try text() == "Room" }
        try startTyping()
        wait("words are selected") { bar.buttons["Bold"].isEnabled }
        bar.buttons["Bold"].tap()
        XCTAssert(editor.waitForNonExistence(timeout: 5))
        try wait("the words are bold") { try text() == "<room>Room</room>" }
        let bold = try XCTUnwrap(saved("title")["spans"] as? [String: [String: Any]])
        XCTAssertEqual((bold["room"]?["style"] as? [String: Any])?["fontWeight"] as? Double, 700)
        undo.tap()
        try wait("undo takes the style") { try text() == "Room" }
        undo.tap()
        try wait("and then the words") { try text() == "Choose a room" }
        try startTyping()
        editor.typeKey("k", modifierFlags: .command)
        try wait("with a key they are a link") { ((try saved("title")["spans"] as? [String: [String: Any]])?.values.first?["link"] as? Bool) == true }
    }

    func testStylesAndRemovesFromTheInspector() throws {
        inspect("“Choose a room”, level 4")
        let add = app.buttons["Style Some of the Text…"], list = app.collectionViews.containing(.staticText, identifier: "Type").firstMatch
        for _ in 0..<8 where !add.exists || !add.isHittable { list.swipeUp(velocity: .slow) }
        add.tap()
        type("nowhere", in: "Words to style")
        app.navigationBars["Style Some of the Text"].buttons["Add"].tap()
        waitFor(app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH 'Not added: '")).firstMatch)
        type("room", in: "Words to style")
        app.navigationBars["Style Some of the Text"].buttons["Add"].tap()
        try wait("the word is a link") { try text() == "Choose a <room>room</room>" }
        let row = app.buttons["room, Link"]
        waitFor(row)
        XCTAssertEqual(row.value as? String, "Collapsed")
        row.tap()
        let remove = app.buttons["Remove the style of room"]
        for _ in 0..<6 where !remove.exists || !remove.isHittable { list.swipeUp(velocity: .slow) }
        remove.tap()
        try wait("the word is like the rest") { try text() == "Choose a room" }
    }
}
