import XCTest

/// Changing a design from the inspector, and undoing it.
final class EditTests: AppTest {
    private var undo: XCUIElement { app.otherElements["Undo and redo"].buttons["Undo"] }
    private var redo: XCUIElement { app.otherElements["Undo and redo"].buttons["Redo"] }

    /// The layer with an id, as the screen's file has it.
    private func saved(_ id: String, in screen: String = "rooms") throws -> [String: Any] {
        let data = try Data(contentsOf: project.appending(path: "screens/\(screen).json"))
        func find(_ any: Any) -> [String: Any]? {
            guard let node = any as? [String: Any] else { return nil }
            if node["id"] as? String == id { return node }
            return (node["children"] as? [Any] ?? []).lazy.compactMap(find).first
        }
        let document = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        return try XCTUnwrap((document["children"] as? [Any] ?? []).lazy.compactMap(find).first, "No layer \(id)")
    }

    private func file(_ screen: String = "rooms") throws -> Data {
        try Data(contentsOf: project.appending(path: "screens/\(screen).json"))
    }

    /// Opens the inspector on a layer, picked in the list, which stays beside it.
    private func inspect(_ row: String) {
        open()
        app.navigationBars.buttons["Inspector"].tap()
        let layer = app.collectionViews["Layers"].descendants(matching: .any)[row].firstMatch
        waitFor(layer)
        layer.tap()
    }

    private func field(_ name: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ AND elementType IN %@", name,
            [XCUIElement.ElementType.textField, .textView].map(\.rawValue))).firstMatch
    }

    /// Puts other text in a field, without saving it.
    private func type(_ text: String, in name: String) {
        let field = field(name)
        waitFor(field)
        field.tap()
        // The simulator can lose Command-A, which leaves the old text in.
        for _ in 0..<3 where field.value as? String != text {
            field.typeKey("a", modifierFlags: .command)
            field.typeText(text)
        }
        XCTAssertEqual(field.value as? String, text)
    }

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
