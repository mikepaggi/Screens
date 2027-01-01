import XCTest

/// Choosing colors, spacing and fonts in the inspector.
final class TokenTests: AppTest {
    private let title = "“Choose a room”, level 4"

    private func style(_ id: String = "title") throws -> [String: Any] {
        try XCTUnwrap(saved(id)["style"] as? [String: Any])
    }

    /// Scrolls what is around an element until it can be tapped.
    private func reach(_ element: XCUIElement, in list: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        waitFor(list, file: file, line: line)
        for _ in 0..<8 where !element.exists || !element.isHittable {
            let from = list.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7))
            from.press(forDuration: 0.05, thenDragTo: list.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4)))
        }
        XCTAssert(element.exists && element.isHittable, "\(element) can’t be reached", file: file, line: line)
    }

    /// Opens the picker of a field, and waits until it takes taps.
    private func pick(_ field: String, file: StaticString = #filePath, line: UInt = #line) {
        let row = app.buttons.matching(NSPredicate(format: "label == %@ AND value != nil", field)).firstMatch
        let panel = app.collectionViews.allElementsBoundByIndex.max { $0.frame.maxX < $1.frame.maxX }!
        reach(row, in: panel, file: file, line: line)
        row.tap()
        waitFor(picker, file: file, line: line)
    }

    private func choose(_ token: String, file: StaticString = #filePath, line: UInt = #line) {
        reach(app.buttons[token], in: picker, file: file, line: line)
        app.buttons[token].tap()
        wait("the tokens close", file: file, line: line) { !picker.exists }
    }

    private var page: XCUIElement { app.otherElements.matching(NSPredicate(format: "label ENDSWITH ' tokens'")).firstMatch }
    private var picker: XCUIElement { page.collectionViews.firstMatch }

    private func says(_ words: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", words)).firstMatch
    }

    func testAColorIsSavedAndUndone() throws {
        inspect(title)
        let before = try file()
        pick("Color")
        XCTAssert(app.buttons["None"].exists)
        field("Filter tokens").tap()
        app.typeText("accent")
        wait("only those are listed") { !app.buttons["color.text.disabled"].exists }
        choose("color.accent.default")
        try wait("it is saved") { try style()["color"] as? String == "{color.accent.default}" }
        undo.tap()
        try wait("the file is as it was") { try file() == before }
    }

    func testARefusedColorSaysWhy() throws {
        inspect(title)
        let before = try file()
        pick("Color")
        choose("color.text.disabled")
        waitFor(says("Change not applied. text contrast"))
        XCTAssertEqual(try file(), before)
    }

    /// The core gives text styles no fields, which must not read as a mistake.
    func testTextStylesAreMeantForText() throws {
        inspect(title)
        XCTAssertEqual(app.buttons["Style"].value as? String, "typography.title")
        pick("Style")
        XCTAssertFalse(says("Show ").exists)
        choose("typography.label")
        try wait("it is saved") { try style()["typography"] as? String == "{typography.label}" }
    }

    func testOneSideOfThePadding() throws {
        inspect("Page, level 1, expanded")
        func padding() throws -> [String: Any]? { (try saved("page")["layout"] as? [String: Any])?["padding"] as? [String: Any] }
        let before = try XCTUnwrap(padding())
        pick("Padding top")
        choose("space.xl")
        try wait("the top is saved") { try padding()?["top"] as? String == "{space.xl}" }
        for side in ["right", "bottom", "left"] { XCTAssertEqual(try padding()?[side] as? String, before[side] as? String) }
    }

    func testABreakpointGetsItsOwnColor() throws {
        inspect(title)
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(says("Changes here apply from 768"))
        pick("Color")
        choose("color.accent.default")
        try wait("md has it") {
            let document = try JSONSerialization.jsonObject(with: file()) as? [String: Any]
            let md = (document?["breakpoints"] as? [String: Any])?["md"] as? [String: Any]
            let own = (md?["overrides"] as? [String: Any])?["title"] as? [String: Any]
            return (own?["style"] as? [String: Any])?["color"] as? String == "{color.accent.default}"
        }
        XCTAssertEqual(try style()["color"] as? String, "{color.text.primary}")
    }

    func testARawColorBecomesAToken() throws {
        inspect(title)
        let before = try file()
        pick("Color")
        let allow = app.buttons["Allow Raw Values in This Project"]
        waitFor(allow)
        allow.tap()
        let css = field("Color CSS color")
        waitFor(css)
        type("#2f7fc1", in: "Color CSS color")
        XCTAssertEqual(try file(), before)
        app.typeText("\n")
        try wait("the color is saved") { try style()["color"] as? String == "#2f7fc1" }
        waitFor(app.buttons.matching(NSPredicate(format: "label == 'Color' AND value CONTAINS 'Not from a token'")).firstMatch)

        pick("Color")
        waitFor(app.buttons["Create Token"])
        // The name it suggests is one that isn't taken.
        XCTAssertEqual(field("New token name for Color").value as? String, "color.accent.new")
        app.buttons["Create Token"].tap()
        try wait("the layer uses the token") { try style()["color"] as? String == "{color.accent.new}" }
    }

    /// Closing the picker leaves a color that was typed and not saved.
    func testClosingThePickerSavesNothing() throws {
        inspect(title)
        pick("Color")
        let allow = app.buttons["Allow Raw Values in This Project"]
        waitFor(allow)
        allow.tap()
        waitFor(field("Color CSS color"))
        let before = try file()
        type("#2f7fc1", in: "Color CSS color")
        app.buttons["Back"].tap()
        wait("the tokens close") { !picker.exists }
        XCTAssertEqual(try file(), before)
        // iPadOS takes ⌘. for Escape, which tests can't press.
        pick("Color")
        waitFor(field("Color CSS color"))
        app.typeKey(".", modifierFlags: .command)
        wait("the keyboard closes them") { !picker.exists }
        XCTAssertEqual(try file(), before)
        XCTAssertEqual(app.buttons["Color"].firstMatch.value as? String, "color.text.primary, oklch(0.2101 0.0318 264.66)")
    }

    func testFontWeightAndItalic() throws {
        inspect(title)
        waitFor(says("Inter is not in the project’s assets folder or installed on this iPad"))
        button(startingWith: "Font, From style (Inter)").tap()
        waitFor(app.buttons["American Typewriter"])
        app.buttons["American Typewriter"].tap()
        try wait("the font is saved") { try style()["fontFamily"] as? String == "American Typewriter" }
        wait("the note is gone") { !says("Inter is not in").exists }
        button(startingWith: "Weight, From style").tap()
        waitFor(app.buttons["Regular 400"])
        app.buttons["Regular 400"].tap()
        try wait("the weight is a number") { try style()["fontWeight"] as? Double == 400 }
        app.switches["Italic"].firstMatch.switches.firstMatch.tap()
        try wait("it is italic") { try style()["fontStyle"] as? String == "italic" }
        waitFor(says("American Typewriter has no italic"))
        button(startingWith: "Font, American Typewriter").tap()
        waitFor(app.buttons["From style"])
        app.buttons["From style"].tap()
        try wait("the style decides again") { try style()["fontFamily"] == nil }
    }
}
