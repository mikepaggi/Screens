import XCTest

/// The button beside a text in the inspector, for the string behind it, and
/// changing translations there.
final class StringTests: AppTest {
    private let title = "“Choose a room”, level 4"
    private let make = "Make string from Text"
    private var nameField: XCUIElement { app.textFields["String name"] }

    private func text() throws -> String? { try saved("title")["text"] as? String }

    private func enter(_ text: String, in name: String) {
        type(text, in: name)
        // With the text before, it would be taken for a pasted line.
        app.typeText("\n")
    }

    func testMakesAString() throws {
        inspect(title)
        waitFor(app.buttons[make])
        app.buttons[make].tap()
        waitFor(nameField)
        XCTAssertEqual(nameField.value as? String, "choose_a_room", "a name is suggested")
        type("no spaces", in: "String name")
        app.buttons["Create"].tap()
        waitFor(app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH 'String not created: '")).firstMatch)
        XCTAssertEqual(try text(), "Choose a room")
        type("room_title", in: "String name")
        app.buttons["Create"].tap()
        try wait("the layer refers to it") { try text() == "{strings.room_title}" }
        XCTAssertEqual(try string("en", "room_title"), "Choose a room")
        XCTAssert(nameField.waitForNonExistence(timeout: 5))
        waitFor(app.buttons["String of Text"])
        undo.tap()
        try wait("one undo makes it plain text again") { try text() == "Choose a room" }
    }

    /// Saved after the string is made, it would be put over the reference.
    func testSavesHalfTypedTextFirst() throws {
        inspect(title)
        type("Pick a room", in: "Text")
        app.buttons[make].tap()
        waitFor(nameField)
        XCTAssertEqual(nameField.value as? String, "pick_a_room")
        app.buttons["Create"].tap()
        XCTAssert(nameField.waitForNonExistence(timeout: 10))
        waitFor(app.buttons["String of Text"])
        XCTAssertEqual(try text(), "{strings.pick_a_room}")
        XCTAssertEqual(try string("en", "pick_a_room"), "Pick a room")
    }

    func testTranslatesInTheInspector() throws {
        try openInGerman()
        let before = try file()
        app.navigationBars.buttons["Inspector"].tap()
        app.collectionViews["Layers"].descendants(matching: .any)["“Zimmer wählen”, level 4"].firstMatch.tap()
        enter("Dein Zimmer", in: "Text (German)")
        try wait("the German is changed") { try string("de") == "Dein Zimmer" }
        XCTAssertEqual(try string("en"), "Choose a room")
        XCTAssertEqual(try file(), before, "the screen still refers to the string")

        app.buttons["String of Text"].tap()
        waitFor(app.navigationBars["String"])
        XCTAssert(app.staticTexts["choose"].exists, "its name")
        XCTAssert(app.staticTexts["Choose a room"].exists, "the words it is translated from")
        app.buttons["Done"].tap()
        XCTAssert(app.navigationBars["String"].waitForNonExistence(timeout: 5))

        show("English (Source)")
        enter("Choose your room", in: "Text")
        try wait("the English is changed") { try string("en") == "Choose your room" }
        show("German")
        let right = app.buttons["Translation Is Still Right"]
        waitFor(right)
        right.tap()
        XCTAssert(right.waitForNonExistence(timeout: 5))
        XCTAssertEqual(try string("de"), "Dein Zimmer")

        enter(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 20), clearing: "Text (German)")
        try wait("an emptied translation is removed") { try string("de") == nil }
        waitFor(app.staticTexts["Not translated yet, so it shows the English."])
    }

    private func enter(_ keys: String, clearing name: String) {
        let field = field(name)
        waitFor(field)
        // At the end, where the last line ends.
        field.coordinate(withNormalizedOffset: CGVector(dx: 0.98, dy: 0.8)).tap()
        app.typeText(keys)
        app.typeText("\n")
    }

    func testUsesPlainText() throws {
        try openInGerman()
        app.navigationBars.buttons["Inspector"].tap()
        app.collectionViews["Layers"].descendants(matching: .any)["“Zimmer wählen”, level 4"].firstMatch.tap()
        waitFor(app.buttons["String of Text"])
        app.buttons["String of Text"].tap()
        waitFor(app.buttons["Use Plain Text Here"])
        app.buttons["Use Plain Text Here"].tap()
        try wait("the layer has the words") { try text() == "Choose a room" }
        XCTAssertEqual(try string("en"), "Choose a room", "the string stays")
        XCTAssertEqual(try string("de"), "Zimmer wählen")
        waitFor(app.buttons[make])
    }
}
