import XCTest

/// Changing a design from the inspector, and undoing it.
final class EditTests: AppTest {
    func testTextIsSavedOnceAndUndone() throws {
        inspect("“Choose a room”, level 4")
        let before = try file()
        XCTAssertFalse(undo.isEnabled)
        type("Pick a room", in: "Text")
        wait("the canvas shows it while it is typed") { layer("title").label == "Pick a room" }
        XCTAssertEqual(try file(), before)
        app.typeText("\n")
        try wait("it is saved") { try saved("title")["text"] as? String == "Pick a room" }
        wait("it can be undone") { undo.isEnabled }
        undo.tap()
        try wait("the file is as it was") { try file() == before }
        wait("the canvas is too") { layer("title").label == "Choose a room" }
        XCTAssertFalse(undo.isEnabled)
        redo.tap()
        try wait("it is back") { try saved("title")["text"] as? String == "Pick a room" }
        app.typeKey("z", modifierFlags: .command)
        try wait("Command-Z undoes it too") { try file() == before }
        app.typeKey("z", modifierFlags: [.command, .shift])
        try wait("Shift-Command-Z redoes it") { try saved("title")["text"] as? String == "Pick a room" }
    }

    func testANumberAndSizing() throws {
        inspect("Logo, level 3")
        type("abc", in: "Width in points")
        app.typeText("\n")
        wait("the number is back") { field("Width in points").value as? String == "160" }
        type("120", in: "Width in points")
        app.typeText("\n")
        try wait("the width is saved") { try saved("logo")["width"] as? Double == 120 }
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Width sizing'")).firstMatch.tap()
        waitFor(app.buttons["Fill"])
        app.buttons["Fill"].tap()
        try wait("it fills") { try saved("logo")["width"] as? String == "fill" }
        XCTAssertFalse(field("Width in points").exists)
    }

    /// Both screens can have a layer with the same id. Picking another screen
    /// in the list leaves the field with what was typed.
    func testALateSaveGoesWhereItWasTyped() throws {
        let other = try file("booking")
        inspect("“Choose a room”, level 4")
        type("Pick a room", in: "Text")
        app.collectionViews["Screens"].descendants(matching: .any)["Booking"].firstMatch.tap()
        see("Canvas, Booking")
        try wait("the first screen has it") { try saved("title")["text"] as? String == "Pick a room" }
        XCTAssertEqual(try file("booking"), other)
    }

    func testABreakpointChangesOnlyItself() throws {
        inspect("“Choose a room”, level 4")
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(app.staticTexts["Changes here apply from 768 points wide and up, and leave narrower layouts alone."])
        type("Pick a room", in: "Text")
        app.typeText("\n")
        wait("md has it") { layer("title").label == "Pick a room" }
        XCTAssertEqual(try saved("title")["text"] as? String, "Choose a room")
        app.typeKey("[", modifierFlags: [.command, .control])
        wait("the base design doesn’t") { layer("title").label == "Choose a room" }
        app.typeKey("]", modifierFlags: [.command, .control])
        let reset = app.buttons["Reset Layer to Narrower Layout"]
        waitFor(reset)
        reset.tap()
        wait("md is like the base design") { layer("title").label == "Choose a room" }
    }

    func testAStateChangesOnlyItself() throws {
        inspect("“Choose a room”, level 4")
        app.typeKey("]", modifierFlags: [.command, .control, .shift])
        wait("a state is shown") { canvas.label.hasSuffix("state") }
        type("No rooms", in: "Text")
        app.typeText("\n")
        wait("the state has it") { layer("title").label == "No rooms" }
        try wait("it is saved in the state") { try inStates("title", "text") as? [String] == ["No rooms"] }
        XCTAssertEqual(try saved("title")["text"] as? String, "Choose a room")
        app.typeKey("[", modifierFlags: [.command, .control, .shift])
        wait("the normal design doesn’t") { layer("title").label == "Choose a room" }
    }

    /// What each state that changes a layer's field has for it.
    private func inStates(_ node: String, _ field: String) throws -> [Any] {
        let screen = try XCTUnwrap(JSONSerialization.jsonObject(with: file()) as? [String: Any])
        return (screen["states"] as? [String: [String: Any]] ?? [:]).values.compactMap {
            ($0["overrides"] as? [String: [String: Any]])?[node]?[field]
        }
    }

    // MARK: Modes

    /// The menu for a collection's mode, once it is in sight: it can be below
    /// what the inspector shows, also after a change adds a row above it.
    private func menu(for collection: String) -> XCUIElement {
        let menu = button(startingWith: "\(collection), ")
        let from = app.buttons["Design"].coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 15))
        for _ in 0..<4 where !(menu.waitForExistence(timeout: 2) && menu.isHittable) {
            from.press(forDuration: 0.05, thenDragTo: app.buttons["Design"].coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 8)))
        }
        return menu
    }

    /// Picks a mode for the selected layer.
    private func choose(_ mode: String, for collection: String) {
        let menu = menu(for: collection)
        waitFor(menu)
        menu.tap()
        waitFor(app.buttons[mode])
        app.buttons[mode].tap()
        says(collection, mode)
    }

    private func says(_ collection: String, _ mode: String) {
        wait("\(collection) is \(mode)") { menu(for: collection).label == "\(collection), \(mode)" }
    }

    func testAModeIsSavedOnALayer() throws {
        inspect("garden, level 4")
        let before = try file()
        choose("Dark", for: "Color mode")
        try wait("it is saved") { try saved("garden")["modes"] as? [String: String] == ["color-mode": "dark"] }
        XCTAssertNil(try saved("corner")["modes"])
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
        redo.tap()
        try wait("it is back") { try saved("garden")["modes"] != nil }
        choose("Inherited", for: "Color mode")
        try wait("nothing is left of it") { try file() == before }
    }

    func testAModeIsInheritedAndCanDifferInAState() throws {
        inspect("top, level 2, expanded")
        choose("Compact", for: "Density")
        try wait("the frame has it") { try saved("top")["modes"] as? [String: String] == ["density": "compact"] }
        app.typeKey("]", modifierFlags: [.command, .control, .shift])
        wait("a state is shown") { canvas.label.hasSuffix("state") }
        says("Density", "Same as Normal Design (Compact)")
        choose("Comfortable", for: "Density")
        try wait("the state has its own") { try inStates("top", "modes") as? [[String: String]] == [["density": "comfortable"]] }
        XCTAssertEqual(try saved("top")["modes"] as? [String: String], ["density": "compact"])
        app.typeKey("[", modifierFlags: [.command, .control, .shift])
        app.collectionViews["Layers"].descendants(matching: .any)["intro, level 3, expanded"].firstMatch.tap()
        says("Density", "Inherited (Compact)")
    }

    /// A button can't be too small to tap.
    func testARefusedChangeSaysWhy() throws {
        inspect("Logo, level 3")
        app.buttons["Accessibility"].tap()
        let role = button(startingWith: "Role")
        waitFor(role)
        role.tap()
        waitFor(app.buttons["Button"])
        app.buttons["Button"].tap()
        try wait("the role is saved") { (try saved("logo")["a11y"] as? [String: Any])?["role"] as? String == "button" }
        let before = try file()
        app.buttons["Design"].tap()
        type("4", in: "Height in points")
        func says(_ title: String) -> XCUIElement {
            app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", title)).firstMatch
        }
        waitFor(says("This change can’t be saved."))
        app.typeText("\n")
        waitFor(says("Change not applied."))
        XCTAssertEqual(field("Height in points").value as? String, "40")
        XCTAssertEqual(try file(), before)
    }

    /// The core reads the file again before it writes.
    func testKeepsAnEditMadeElsewhere() throws {
        inspect("“Choose a room”, level 4")
        type("Pick a room", in: "Text")
        try changeScreen { $0["description"] = "Changed on the computer" }
        app.typeText("\n")
        try wait("the text is saved") { try saved("title")["text"] as? String == "Pick a room" }
        let document = try XCTUnwrap(JSONSerialization.jsonObject(with: file()) as? [String: Any])
        XCTAssertEqual(document["description"] as? String, "Changed on the computer")
    }
}
