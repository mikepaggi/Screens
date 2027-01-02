import XCTest

/// Editing what a layer does when it is used, and a screen's notes, in the
/// inspector. What was saved is read from the screen's file.
final class BehaviorTests: AppTest {
    private let title = "“Choose a room”, level 4", dates = "“Friday 14 to Sunday 16 M”, level 4"

    private func behavior() throws -> [String: Any] {
        let document = try XCTUnwrap(JSONSerialization.jsonObject(with: file()) as? [String: Any])
        return document["behavior"] as? [String: Any] ?? [:]
    }

    private func does(_ id: String) throws -> [String: Any] { (try behavior()["layers"] as? [String: Any])?[id] as? [String: Any] ?? [:] }
    private func rules() throws -> [String]? { try does("title")["rules"] as? [String] }
    private func notes() throws -> [String] { try behavior()["notes"] as? [String] ?? [] }

    /// Scrolls the inspector to something below. Its list makes a row once it is near.
    @discardableResult
    private func reveal(_ element: XCUIElement, file: StaticString = #filePath, line: UInt = #line) -> XCUIElement {
        let tab = app.buttons["Design"]
        waitFor(tab)
        // Clear of the bars at the bottom, as a row that is half there can't be tapped.
        func isShown() -> Bool { element.exists && element.isHittable && element.frame.maxY < app.frame.maxY - 90 }
        for _ in 0..<12 where !isShown() {
            tab.coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 11))
                .press(forDuration: 0.05, thenDragTo: tab.coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 4)))
        }
        XCTAssert(isShown(), "\(element) isn’t in the inspector", file: file, line: line)
        return element
    }

    /// Adds to what a field has, and saves it with Return.
    private func enter(_ text: String, in name: String) {
        type(more: text, in: name)
        // Not with the text: typed in one go, it can look like a pasted line.
        app.typeText("\n")
    }

    private func type(more text: String, in name: String) {
        // After the words, where a tap puts the cursor at their end.
        reveal(field(name)).coordinate(withNormalizedOffset: CGVector(dx: 0.98, dy: 0.8)).tap()
        field(name).typeText(text)
    }

    private func choose(_ option: String, in picker: String) {
        reveal(button(startingWith: picker)).tap()
        let found = app.buttons[option].firstMatch
        waitFor(found)
        found.tap()
    }

    private func pick(_ row: String) {
        app.collectionViews["Layers"].descendants(matching: .any)[row].firstMatch.tap()
    }

    func testWhatALayerDoes() throws {
        inspect(title)
        enter("Scrolls to the rooms", in: "When used")
        try wait("what it does is saved") { try does("title")["action"] as? String == "Scrolls to the rooms" }
        choose("Loading", in: "Shows state")
        try wait("the state is saved") { try does("title")["shows"] as? String == "loading" }
        choose("Booking", in: "Opens screen")
        try wait("the screen is saved") { try does("title")["goesTo"] as? String == "booking" }
        enter("Only once", in: "Notes")
        try wait("the notes are saved") { try does("title")["notes"] as? String == "Only once" }

        undo.tap()
        try wait("the notes are gone again") { try does("title")["notes"] == nil }
        XCTAssertEqual(try does("title")["goesTo"] as? String, "booking", "each change is a step of its own")

        reveal(app.buttons["Show Loading"]).tap()
        see("Canvas, Rooms, Loading state")
        pick(title)
        reveal(app.buttons["Open Booking"]).tap()
        see("Canvas, Booking")
    }

    func testRules() throws {
        inspect(title)
        enter("Any date from today", in: "New rule")
        try wait("the first is saved") { try rules() == ["Any date from today"] }
        enter("Two weeks at most", in: "New rule")
        try wait("the second is saved") { try rules() == ["Any date from today", "Two weeks at most"] }
        enter(" on", in: "Rule 1")
        try wait("the first is changed") { try rules() == ["Any date from today on", "Two weeks at most"] }
        enter(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 30), in: "Rule 1")
        try wait("clearing one takes it away") { try rules() == ["Two weeks at most"] }
    }

    /// In a field that wraps, iPadOS would type a tab.
    func testTabGoesFromFieldToField() throws {
        inspect(title)
        type(more: "Any date from today", in: "New rule")
        let start = Date()
        app.typeKey(.tab, modifierFlags: [])
        XCTAssertLessThan(Date().timeIntervalSince(start), 30, "Tab doesn't hold the app up")
        try wait("leaving the field saves it") { try rules() == ["Any date from today"] }
        app.typeText("Call ahead")
        app.typeKey(.tab, modifierFlags: .shift)
        try wait("the next field had the keyboard") { try does("title")["notes"] as? String == "Call ahead" }
        app.typeText("Two weeks at most")
        app.typeText("\n")
        try wait("Shift-Tab went back") { try rules() == ["Any date from today", "Two weeks at most"] }
    }

    func testScreenNotes() throws {
        let before = try notes()
        open()
        app.navigationBars.buttons["Inspector"].tap()
        enter("Pull down to refresh", in: "New note")
        try wait("the note is added") { try notes() == before + ["Pull down to refresh"] }
        enter(" it", in: "Note 3")
        try wait("the note is changed") { try notes() == before + ["Pull down to refresh it"] }
    }

    /// A tap in a list leaves the keyboard where it is, and the text half typed.
    func testTextStaysWithItsLayer() throws {
        inspect(title)
        type(more: "Half a rule", in: "New rule")
        pick(dates)
        try wait("it is saved for the layer it was typed for") { try rules() == ["Half a rule"] }
        XCTAssert(try does("dates").isEmpty)
        type(more: "Nothing", in: "When used")
        app.collectionViews["Screens"].descendants(matching: .any)["Booking"].firstMatch.tap()
        see("Canvas, Booking")
        try wait("it is saved in the screen it was typed in") { try does("dates")["action"] as? String == "Nothing" }
    }
}
