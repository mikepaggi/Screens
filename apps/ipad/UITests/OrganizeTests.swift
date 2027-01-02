import XCTest

/// Creating screens, and editing sections, notes, states and breakpoints. What
/// the app did is read from the project's files.
final class OrganizeTests: AppTest {
    private var screensList: XCUIElement { app.collectionViews["Screens"] }

    override func setUpWithError() throws {
        try super.setUpWithError()
        // Or each menu opened from a row takes two minutes: see `TestProject`.
        app.launchEnvironment["SCREENS_TEST_NO_DRAGGING"] = "1"
    }

    /// A row of the list of screens, by how its name starts.
    private func row(_ name: String) -> XCUIElement {
        screensList.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", name)).firstMatch
    }

    private func tap(_ button: String) {
        let found = app.buttons[button].firstMatch
        waitFor(found)
        found.tap()
    }

    private func add(_ what: String) {
        app.navigationBars.buttons["Add"].tap()
        tap(what)
    }

    /// Opens a row's menu, and picks from it.
    private func hold(_ name: String, _ action: String) {
        waitFor(row(name))
        row(name).press(forDuration: 1)
        tap(action)
    }

    /// Saves a sheet once it holds still: it moves as the keyboard grows, out from under a tap.
    private func save(_ sheet: String, _ action: String) {
        let button = app.navigationBars[sheet].buttons[action]
        waitFor(button)
        var last = CGRect.null
        wait("\(action) holds still") {
            defer { last = button.frame }
            return button.isEnabled && button.frame == last
        }
        button.tap()
    }

    private func enter(_ text: String, in name: String) {
        waitFor(field(name))
        field(name).tap()
        field(name).typeText(text)
    }

    private func json(_ path: String) throws -> [String: Any] {
        try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: project.appending(path: path))) as? [String: Any])
    }

    private func order() throws -> [String] { try XCTUnwrap(json("screens.json")["screens"] as? [String]) }

    /// The project's only section, as its file has it.
    private func section() throws -> [String: Any]? {
        let names = (try? FileManager.default.contentsOfDirectory(atPath: project.appending(path: "sections").path)) ?? []
        return try names.first { $0.hasSuffix(".json") }.map { try json("sections/\($0)") }
    }

    private func states() throws -> [String: Any] { try json("screens/rooms.json")["states"] as? [String: Any] ?? [:] }
    private func breakpoints() throws -> Set<String> { Set((try json("screens/rooms.json")["breakpoints"] as? [String: Any] ?? [:]).keys) }

    func testNewScreen() throws {
        open()
        add("New Screen…")
        let create = app.navigationBars["New Screen"].buttons["Create"]
        waitFor(create)
        XCTAssertFalse(create.isEnabled, "it has no name yet")
        enter("Rooms", in: "Name")
        waitFor(app.staticTexts["A screen with this name already exists."])
        XCTAssertFalse(create.isEnabled)
        enter(" list", in: "Name")
        save("New Screen", "Create")
        see("Canvas, Rooms list")
        waitFor(row("Rooms list"))
        XCTAssertEqual(try json("screens/rooms-list.json")["name"] as? String, "Rooms list")
    }

    func testMovingAScreen() throws {
        open()
        hold("Rooms", "Move Down")
        try wait("it is last") { try order() == ["booking", "rooms"] }
        app.typeKey(.upArrow, modifierFlags: [.command, .control])
        try wait("it is first again") { try order() == ["rooms", "booking"] }
    }

    func testDraggingAScreen() throws {
        app.launchEnvironment["SCREENS_TEST_NO_DRAGGING"] = nil
        open()
        waitFor(row("Booking"))
        let booking = row("Booking").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        let above = row("Rooms").coordinate(withNormalizedOffset: CGVector(dx: 0.6, dy: 0.1))
        booking.press(forDuration: 0.9, thenDragTo: above, withVelocity: .slow, thenHoldForDuration: 1)
        try wait("it is first") { try order() == ["booking", "rooms"] }
    }

    func testSectionsAndNotes() throws {
        open()
        add("New Section…")
        enter("Search", in: "Name")
        save("New Section", "Create")
        waitFor(row("Search, section, 1 screen"))
        XCTAssertEqual(try section()?["screens"] as? [String], ["rooms"])

        hold("Booking", "Move to Section")
        tap("Search")
        try wait("both are in it") { try section()?["screens"] as? [String] == ["booking", "rooms"] }

        hold("Search", "Rename Section…")
        enter(" and book", in: "Name")
        save("Rename Section", "Rename")
        try wait("it has the new name") { try section()?["name"] as? String == "Search and book" }

        hold("Search and book", "Add Note…")
        enter("Two steps", in: "Note")
        save("Add Note", "Add")
        waitFor(row("Two steps, note"))

        hold("Two steps", "Delete Note")
        wait("the note is gone") { !row("Two steps, note").exists }

        hold("Booking", "Move Out of Section")
        try wait("one is left in it") { try section()?["screens"] as? [String] == ["rooms"] }

        hold("Search and book", "Remove Section")
        try wait("it is gone") { try section() == nil }
        XCTAssertEqual(try order(), ["rooms", "booking"], "its screens stay")
        undo.tap()
        waitFor(row("Search and book, section"))
    }

    func testStates() throws {
        open()
        app.buttons["View"].tap()
        tap("Edit States")
        tap("New State…")
        enter("Sold out", in: "Name")
        enter("Every room is taken", in: "When")
        save("New State", "Create")
        see("Canvas, Rooms, Sold out state")
        XCTAssertEqual((try states()["sold-out"] as? [String: Any])?["when"] as? String, "Every room is taken")

        // What it says is in the inspector, and saved when the keyboard goes.
        app.navigationBars.buttons["Inspector"].tap()
        enter("No rooms left", in: "Announce")
        app.typeText("\n")
        try wait("it is saved") { (try states()["sold-out"] as? [String: Any])?["announce"] as? String == "No rooms left" }

        app.buttons["View"].tap()
        tap("Edit States")
        tap("Rename Sold out…")
        enter(" today", in: "Name")
        save("Rename Sold out", "Save")
        see("Canvas, Rooms, Sold out today state")
        XCTAssertNil(try states()["sold-out"])

        app.buttons["View"].tap()
        tap("Edit States")
        tap("Remove Sold out today and Its Changes")
        try wait("it is gone") { try states()["sold-out-today"] == nil }
        // The panel is still open, over the button for undo.
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.95)).tap()
        see("Canvas, Rooms")
    }

    func testBreakpoints() throws {
        open()
        XCTAssertEqual(try breakpoints(), ["md", "lg"])
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(subtitle("md"))
        app.buttons["View"].tap()
        tap("Edit Breakpoints")
        tap("Remove md and Its Changes")
        try wait("it is gone") { try breakpoints() == ["lg"] }
        tap("Edit Breakpoints")
        button(startingWith: "Add md").tap()
        try wait("it is back") { try breakpoints() == ["md", "lg"] }
        waitFor(subtitle("md"))
    }
}
