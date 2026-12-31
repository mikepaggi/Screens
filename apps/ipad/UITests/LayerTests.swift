import XCTest

/// Copying, grouping, reordering and deleting layers. The Delete key a test presses
/// reaches only text fields, so that key on a layer is tried by hand.
final class LayerTests: AppTest {
    /// The ids of the layers in a frame, in order, as the file has them.
    private func ids(in frame: String) throws -> [String] {
        (try saved(frame)["children"] as? [[String: Any]] ?? []).compactMap { $0["id"] as? String }
    }

    private func pick(_ id: String) throws {
        waitFor(layer(id))
        layer(id).tap()
        try wait("\(id) is picked") { try picked() == id }
    }

    private func press(_ key: String, _ modifiers: XCUIElement.KeyModifierFlags = .command) { app.typeKey(key, modifierFlags: modifiers) }

    private func choose(_ action: String) {
        waitFor(app.buttons[action])
        app.buttons[action].tap()
    }

    /// Opens the Layer button's menu, and picks from it.
    private func fromButton(_ action: String) {
        app.buttons["Layer Actions"].tap()
        choose(action)
    }

    private func row(_ name: String) -> XCUIElement { app.collectionViews["Layers"].descendants(matching: .any)[name].firstMatch }

    func testHoldingALayerOnTheCanvas() throws {
        open()
        let before = try ids(in: "intro")
        layer("title").press(forDuration: 1)
        waitFor(app.buttons["Duplicate"])
        XCTAssertFalse(app.buttons["Ungroup"].isEnabled)
        choose("Duplicate")
        try wait("the copy is after it") { try ids(in: "intro") == ["title", "title-2", "dates"] }
        try wait("the copy is picked") { try picked() == "title-2" }
        undo.tap()
        try wait("one undo takes it back") { try ids(in: "intro") == before }
    }

    func testCopyCutAndPasteFromTheKeyboard() throws {
        open()
        try pick("dates")
        press("c")
        try pick("logo")
        press("v")
        try wait("the copy is beside the logo") { try ids(in: "top").prefix(2) == ["logo", "dates-2"] }
        press("x")
        try wait("it is cut") { try !ids(in: "top").contains("dates-2") }
        try pick("title")
        press("v")
        try wait("it is pasted beside the title") { try ids(in: "intro") == ["title", "dates-2", "dates"] }
    }

    func testGroupAndUngroup() throws {
        open()
        try pick("title")
        press("g")
        try wait("it is in a group") { try ids(in: "intro") == ["group", "dates"] && ids(in: "group") == ["title"] }
        waitFor(row("Group, level 4, expanded"))
        press("g", [.command, .shift])
        try wait("it isn’t") { try ids(in: "intro") == ["title", "dates"] }
    }

    func testOrderAndFrames() throws {
        open()
        try pick("title")
        fromButton("Bring Forward")
        try wait("it is after the dates") { try ids(in: "intro") == ["dates", "title"] }
        press("[")
        try wait("it is before them") { try ids(in: "intro") == ["title", "dates"] }
        fromButton("Move Out of Frame")
        try wait("it is after the frame") { try ids(in: "intro") == ["dates"] && ids(in: "top").prefix(3) == ["logo", "intro", "title"] }
        fromButton("Move Into Frame Above")
        try wait("it is last in the frame") { try ids(in: "intro") == ["dates", "title"] }
    }

    func testDeleteFromTheList() throws {
        open()
        let dates = row("“Friday 14 to Sunday 16 M”, level 4")
        waitFor(dates)
        dates.press(forDuration: 1)
        choose("Delete")
        try wait("it is deleted") { try ids(in: "intro") == ["title"] }
        XCTAssert(dates.waitForNonExistence(timeout: 5))
    }

    /// Which layers there are is the same at every width and in every state, so there it is hidden.
    func testDeleteAtABreakpointAndInAStateHides() throws {
        open()
        press("]", [.command, .control])
        try pick("title")
        app.buttons["Layer Actions"].tap()
        XCTAssertFalse(app.buttons["Delete"].waitForExistence(timeout: 2), "it says that it deletes")
        choose("Hide at md and Wider")
        wait("md hides it") { !layer("title").exists }
        XCTAssertEqual(try ids(in: "intro"), ["title", "dates"])
        press("[", [.command, .control])
        waitFor(layer("title"))
        press("]", [.command, .control, .shift])
        wait("a state is shown") { canvas.label.hasSuffix("state") }
        try pick("dates")
        app.buttons["Layer Actions"].tap()
        let hide = button(startingWith: "Hide in ")
        waitFor(hide)
        hide.tap()
        wait("the state hides it") { !layer("dates").exists }
        XCTAssertEqual(try ids(in: "intro"), ["title", "dates"])
        press("[", [.command, .control, .shift])
        waitFor(layer("dates"))
    }

    /// Keys for a text belong to it, and what was typed is saved before the layer is copied.
    func testWhileTyping() throws {
        inspect("“Choose a room”, level 4")
        type("Pick a room", in: "Text")
        app.typeText(XCUIKeyboardKey.delete.rawValue)
        XCTAssertEqual(field("Text").value as? String, "Pick a roo")
        press("d")
        try wait("both have the text") { try ids(in: "intro") == ["title", "title-2", "dates"] && saved("title-2")["text"] as? String == "Pick a roo" }
        XCTAssertEqual(try saved("title")["text"] as? String, "Pick a roo")
    }

    func testLargestTextHasThemInTheMoreMenu() throws {
        app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
        open()
        try pick("title")
        app.navigationBars.buttons["More"].tap()
        choose("Layer Actions")
        choose("Duplicate")
        try wait("the copy is after it") { try ids(in: "intro") == ["title", "title-2", "dates"] }
    }

    func testAllScreensHasNoLayers() throws {
        open()
        try pick("title")
        let before = try file()
        press("a", [.command, .control])
        wait("all screens are shown") { canvas.label != "Canvas, Rooms" }
        press("x")
        press("d")
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Duplicate"])
        XCTAssertFalse(app.buttons["Duplicate"].isEnabled)
        XCTAssertEqual(try file(), before)
    }
}
