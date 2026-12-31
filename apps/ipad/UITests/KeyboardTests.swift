import XCTest

/// The shortcuts in `ScreensApp.swift`, and the canvas's keys in `CanvasUIView.swift`.
final class KeyboardTests: AppTest {
    private func press(_ key: String, _ modifiers: XCUIElement.KeyModifierFlags = []) { app.typeKey(key, modifierFlags: modifiers) }
    private func press(_ key: XCUIKeyboardKey, _ modifiers: XCUIElement.KeyModifierFlags = []) { app.typeKey(key, modifierFlags: modifiers) }
    /// `XCUIKeyboardKey.return` doesn't reach the app as Return, but this does.
    private let enter = "\n"
    /// `XCUIKeyboardKey.escape` doesn't reach it at all. iPadOS takes this for Escape too.
    private func pressEscape() { press(".", .command) }

    func testZoom() {
        open()
        let fitted = zoom
        press("1", .command)
        wait("the zoom is 100%") { zoom == 100 }
        press("=", .command)
        wait("the zoom is 125%") { zoom == 125 }
        press("-", .command)
        wait("the zoom is 100% again") { zoom == 100 }
        press("0", .command)
        wait("the design fits") { zoom == fitted }
    }

    func testBreakpoints() {
        open()
        press("]", [.command, .control])
        waitFor(subtitle("md"))
        press("]", [.command, .control])
        waitFor(subtitle("lg"))
        press("[", [.command, .control])
        waitFor(subtitle("md"))
        press("b", [.command, .option])
        waitFor(subtitle("All breakpoints"))
        press("b", [.command, .option])
        waitFor(subtitle("md"))
    }

    func testStates() {
        open()
        press("]", [.command, .control, .shift])
        see("Canvas, Rooms, Empty state")
        press("]", [.command, .control, .shift])
        see("Canvas, Rooms, Error state")
        press("[", [.command, .control, .shift])
        see("Canvas, Rooms, Empty state")
        press("[", [.command, .control, .shift])
        see("Canvas, Rooms")
    }

    func testAllScreens() throws {
        open()
        press("a", [.command, .control])
        see("Canvas, all screens")
        press(.rightArrow)
        try wait("the arrow picks Booking") { try picked() == "booking" }
        press(.tab, .shift)
        try wait("Shift-Tab picks Rooms") { try picked() == "rooms" }
        press(.tab)
        try wait("Tab picks Booking") { try picked() == "booking" }
        press(enter)
        see("Canvas, Booking")
        press("a", [.command, .control])
        see("Canvas, all screens")
        press("a", [.command, .control])
        see("Canvas, Booking")
    }

    func testLayers() throws {
        open()
        for id in ["logo", "title", "dates"] {
            press(.tab)
            try wait("Tab picks \(id)") { try picked() == id }
        }
        press(.tab, .shift)
        try wait("Shift-Tab picks title") { try picked() == "title" }
        pressEscape()
        try wait("Escape picks nothing") { try picked() == nil }
        let before = layer("title").frame
        press(.downArrow)
        wait("the arrow moves the design up by 60") { abs(layer("title").frame.minY - before.minY + 60) < 1 }
        press(.rightArrow)
        wait("the arrow moves the design left by 60") { abs(layer("title").frame.minX - before.minX + 60) < 1 }
        press(.upArrow)
        press(.leftArrow)
        wait("the design is back") { abs(layer("title").frame.minY - before.minY) < 1 && abs(layer("title").frame.minX - before.minX) < 1 }
    }

    func testComments() throws {
        open()
        press("c", [.command, .shift])
        waitFor(app.staticTexts["No open comments"])
        press("c", [.command, .shift])
        XCTAssert(app.staticTexts["No open comments"].waitForNonExistence(timeout: 5))

        // C, then Escape or Return without pointing.
        let note = app.staticTexts["Tap a place, or drag over an area"]
        press("c")
        waitFor(note)
        pressEscape()
        XCTAssert(note.waitForNonExistence(timeout: 5))
        press("c")
        waitFor(note)
        press(enter)
        waitFor(app.textFields["Comment on the screen"])
        app.buttons["Cancel"].tap()

        press("k", [.command, .shift])
        let text = app.textFields["Comment on the screen"]
        waitFor(text)
        text.typeText("From the keyboard")
        let name = app.textFields.matching(NSPredicate(format: "placeholderValue == 'Your name'")).firstMatch
        name.tap()
        name.typeText("Tess")
        press(enter, .command)
        try wait("Command-Return saves the comment") { try savedComments().first?["text"] as? String == "From the keyboard" }
    }

    func testInspector() {
        open()
        press("i", [.command, .option])
        waitFor(app.buttons["Design"])
        press("c", [.command, .option])
        wait("Checks is picked") { button(startingWith: "Checks").isSelected }
        // Comments take its place, and it takes theirs.
        press("c", [.command, .shift])
        waitFor(app.staticTexts["No open comments"])
        XCTAssertFalse(app.buttons["Design"].exists)
        press("i", [.command, .option])
        waitFor(app.buttons["Design"])
        XCTAssertFalse(app.staticTexts["No open comments"].exists)
        press("i", [.command, .option])
        XCTAssert(app.buttons["Design"].waitForNonExistence(timeout: 5))
    }

    func testOpenProject() {
        open()
        press("o", .command)
        // The system's picker, which is another process.
        waitFor(app.otherElements["Browse View (Picker)"].firstMatch)
    }
}
