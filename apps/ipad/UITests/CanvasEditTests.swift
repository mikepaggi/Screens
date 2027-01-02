import XCTest

/// Adding, moving and resizing layers on the canvas. Canceling with a second finger and
/// with Escape during a drag is tried by hand: a test's finger is up before its next step.
final class CanvasEditTests: AppTest {
    /// Opens Rooms with a layer that no auto layout places, over its page.
    private func openWithBadge(_ change: (inout [String: Any]) -> Void = { _ in }) throws {
        try changeScreen {
            var badge: [String: Any] = ["id": "badge", "type": "frame", "name": "Badge", "x": 40, "y": 620, "width": 140, "height": 120,
                                        "fill": "{color.surface.subtle}", "a11y": ["role": "group", "label": "Badge"]]
            change(&badge)
            $0["children"] = ($0["children"] as? [Any] ?? []) + [badge]
        }
        open()
    }

    private func ids(in frame: String) throws -> [String] {
        (try saved(frame)["children"] as? [[String: Any]] ?? []).compactMap { $0["id"] as? String }
    }

    private func pick(_ id: String) throws {
        waitFor(layer(id))
        layer(id).tap()
        try wait("\(id) is picked") { try picked() == id }
    }

    private func spot(_ element: XCUIElement, _ x: CGFloat = 0.5, _ y: CGFloat = 0.5, dx: CGFloat = 0, dy: CGFloat = 0) -> XCUICoordinate {
        element.coordinate(withNormalizedOffset: CGVector(dx: x, dy: y)).withOffset(CGVector(dx: dx, dy: dy))
    }

    /// Stays a moment where it ends, or the finger is still moving when it lifts.
    private func drag(_ from: XCUICoordinate, to: XCUICoordinate, hold: TimeInterval = 0.2) {
        from.press(forDuration: 0.05, thenDragTo: to, withVelocity: .default, thenHoldForDuration: hold)
    }

    private func number(_ id: String, _ field: String) throws -> Double { try XCTUnwrap(saved(id)[field] as? Double, "\(field) of \(id)") }

    private func tool(_ name: String) -> XCUIElement { app.otherElements["Tools"].buttons[name] }

    // MARK: Adding

    func testAddsAFrameByDraggingItsSize() throws {
        open()
        let before = try file(), title = layer("title").frame
        tool("Frame").tap()
        waitFor(app.staticTexts["Tap where the frame goes, or drag its size"])
        XCTAssert(tool("Frame").isSelected)
        drag(spot(layer("title"), 0.1, 0.1), to: spot(layer("title"), 0.1, 0.1, dx: 120, dy: 90))
        try wait("the frame is in the one it was drawn in") { try ids(in: "intro").contains("frame") }
        let scale = title.width / 342
        XCTAssertEqual(try number("frame", "width"), 120 / scale, accuracy: 3)
        XCTAssertEqual(try number("frame", "height"), 90 / scale, accuracy: 3)
        XCTAssert(tool("Select").isSelected)
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
    }

    func testAddsATextWithATapAndAComponentWithoutPointing() throws {
        open()
        tool("Text").tap()
        spot(layer("dates"), 0.5, 0.9).tap()
        try wait("the text is after the dates") { try ids(in: "intro") == ["title", "dates", "text"] }
        try wait("it is picked") { try picked() == "text" }
        tool("Component").tap()
        waitFor(app.buttons["Button"])
        app.buttons["Button"].tap()
        waitFor(app.buttons["Place"])
        app.buttons["Place"].tap()
        try wait("the component is in the same frame") { try ids(in: "intro") == ["title", "dates", "text", "button"] }
        XCTAssertEqual(try saved("button")["component"] as? String, "button")
    }

    func testAddsFromTheKeyboard() throws {
        open()
        let before = try file()
        app.typeKey("f", modifierFlags: [])
        waitFor(app.buttons["Place"])
        app.typeKey(".", modifierFlags: .command)
        XCTAssert(app.buttons["Place"].waitForNonExistence(timeout: 5), "Escape leaves the tool")
        XCTAssertEqual(try file(), before)
        try pick("title")
        app.typeKey("t", modifierFlags: [])
        waitFor(app.buttons["Place"])
        app.typeKey("\n", modifierFlags: [])
        try wait("the text is beside the title") { try ids(in: "intro").contains("text") }
    }

    // MARK: Moving

    func testMovesALooseLayerInOneStep() throws {
        // Set to ignore auto layout, or the page would take it.
        try openWithBadge { $0["absolute"] = true }
        let before = try file(), scale = layer("badge").frame.width / 140
        try pick("badge")
        drag(spot(layer("badge"), 0.4, 0.4), to: spot(layer("badge"), 0.4, 0.4, dx: 60, dy: -40))
        try wait("it has moved") { try number("badge", "x") != 40 }
        XCTAssertEqual(try number("badge", "x"), 40 + 60 / scale, accuracy: 3)
        XCTAssertEqual(try number("badge", "y"), 620 - 40 / scale, accuracy: 3)
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
    }

    /// One finger moves the canvas unless it is on the selected layer.
    func testOneFingerStillMovesTheCanvas() throws {
        try openWithBadge { $0["absolute"] = true }
        let before = try file(), start = layer("badge").frame
        // Not picked.
        drag(spot(layer("badge"), 0.4, 0.4), to: spot(layer("badge"), 0.4, 0.4, dx: 50, dy: -50))
        wait("the canvas has moved") { layer("badge").frame.minX - start.minX > 20 }
        // On another layer than the one picked.
        try pick("badge")
        let now = layer("badge").frame
        drag(spot(layer("title")), to: spot(layer("title"), dx: -50, dy: 50))
        wait("it has moved again") { now.minX - layer("badge").frame.minX > 20 }
        // On the page, which is as large as the screen, so there is nothing beside it.
        app.collectionViews["Layers"].descendants(matching: .any)["Page, level 1, expanded"].firstMatch.tap()
        let last = layer("badge").frame
        drag(spot(layer("title")), to: spot(layer("title"), dx: 50, dy: 50))
        wait("and again") { layer("badge").frame.minX - last.minX > 20 }
        XCTAssertEqual(try file(), before)
    }

    func testMovesWithinAFrame() throws {
        open()
        let before = try file()
        try pick("title")
        drag(spot(layer("title"), 0.3, 0.5), to: spot(layer("dates"), 0.3, 0.8))
        try wait("it is after the dates") { try ids(in: "intro") == ["dates", "title"] }
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
    }

    func testMovesIntoAndOutOfFrames() throws {
        try openWithBadge()
        try pick("badge")
        drag(spot(layer("badge"), 0.4, 0.4), to: spot(layer("dates"), 0.4, 0.9))
        try wait("auto layout has it") { try ids(in: "intro") == ["title", "dates", "badge"] }
        XCTAssertNil(try saved("badge")["x"])
        drag(spot(layer("badge"), 0.4, 0.4), to: spot(layer("logo"), 0.5, 0.1))
        try wait("the frame around that has it") { try ids(in: "top").prefix(2) == ["badge", "logo"] }
        XCTAssertEqual(try ids(in: "intro"), ["title", "dates"])
    }

    // MARK: Resizing

    private func handle(_ name: String) -> XCUIElement { canvas.descendants(matching: .any).matching(identifier: "size/\(name)").firstMatch }

    func testResizesWithAHandleInOneStep() throws {
        try openWithBadge()
        let before = try file(), scale = layer("badge").frame.width / 140
        try pick("badge")
        XCTAssertGreaterThanOrEqual(handle("width").frame.width, 44)
        XCTAssertGreaterThanOrEqual(handle("width").frame.height, 44)
        // The corner changes both.
        drag(spot(layer("badge"), 1, 1, dx: 8, dy: 8), to: spot(layer("badge"), 1, 1, dx: 58, dy: 38))
        try wait("it is larger") { try number("badge", "width") != 140 }
        XCTAssertEqual(try number("badge", "width"), 140 + 50 / scale, accuracy: 3)
        XCTAssertEqual(try number("badge", "height"), 120 + 30 / scale, accuracy: 3)
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
    }

    /// A side leaves the other as it was, such as a text's width, which fills its frame.
    /// A finger that starts slowly may be about to hold, for the menu. That must not pick
    /// the layer behind the handle, which is mostly outside the layer.
    func testASlowDragKeepsTheLayer() throws {
        try openWithBadge { $0["absolute"] = true }
        try pick("badge")
        let corner = spot(layer("badge"), 1, 1, dx: 8, dy: 8)
        corner.press(forDuration: 0.05, thenDragTo: corner.withOffset(CGVector(dx: 50, dy: 40)), withVelocity: 60, thenHoldForDuration: 0.2)
        try wait("it is wider") { try number("badge", "width") > 150 }
        try wait("it is still picked") { try picked() == "badge" }
    }

    func testResizesOneSide() throws {
        open()
        try pick("title")
        drag(spot(handle("width")), to: spot(handle("width"), dx: -60))
        try wait("the width is a number") { try saved("title")["width"] is Double }
        XCTAssertNil(try saved("title")["height"])
        XCTAssertFalse(handle("height").exists)
    }

    func testARefusedResizeSaysWhyAndChangesNothing() throws {
        try openWithBadge { $0["a11y"] = ["role": "button", "label": "Badge"] }
        let before = try file()
        try pick("badge")
        drag(spot(layer("badge"), 1, 1, dx: 8, dy: 8), to: spot(layer("badge"), 0.1, 0.1))
        waitFor(app.alerts["Change not applied"])
        app.alerts.buttons["OK"].tap()
        XCTAssertEqual(try file(), before)
        wait("it has its size again") { layer("badge").frame.width > 100 }
    }

    // MARK: Canceling

    func testACanceledDragSavesNothing() throws {
        app.launchEnvironment["SCREENS_TEST_CANCELS_DRAGS"] = "1"
        try openWithBadge { $0["absolute"] = true }
        let before = try file(), start = layer("badge").frame
        try pick("badge")
        drag(spot(layer("badge"), 0.4, 0.4), to: spot(layer("badge"), 0.4, 0.4, dx: 60, dy: -40), hold: 3)
        XCTAssertEqual(layer("badge").frame, start)
        drag(spot(layer("badge"), 1, 1, dx: 8, dy: 8), to: spot(layer("badge"), 1, 1, dx: 58, dy: 38), hold: 3)
        XCTAssertEqual(layer("badge").frame, start)
        tool("Frame").tap()
        drag(spot(layer("title"), 0.1, 0.1), to: spot(layer("title"), 0.1, 0.1, dx: 120, dy: 90), hold: 3)
        XCTAssertEqual(try file(), before)
        XCTAssertFalse(undo.isEnabled)
    }

    // MARK: Without dragging

    func testKeysMoveAndResize() throws {
        try openWithBadge()
        try pick("badge")
        app.typeKey(.rightArrow, modifierFlags: [])
        try wait("it moves by a point") { try number("badge", "x") == 41 }
        app.typeKey(.downArrow, modifierFlags: .shift)
        try wait("with Shift by ten") { try number("badge", "y") == 630 }
        app.typeKey(.leftArrow, modifierFlags: .option)
        try wait("with Option it is narrower") { try number("badge", "width") == 139 }
        app.typeKey(.downArrow, modifierFlags: [.option, .shift])
        try wait("and taller") { try number("badge", "height") == 130 }
        // Auto layout places this one.
        let before = try file()
        try pick("title")
        app.typeKey(.rightArrow, modifierFlags: [])
        app.typeKey(.downArrow, modifierFlags: [])
        XCTAssertEqual(try file(), before)
    }

    func testMenuAndSliders() throws {
        try openWithBadge()
        try pick("badge")
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Position and Size"])
        app.buttons["Position and Size"].tap()
        let right = app.buttons["Move Right by 10"]
        waitFor(right)
        right.tap()
        right.tap()
        try wait("it has moved twice") { try number("badge", "x") == 60 }
        app.buttons["Make Wider by 10"].tap()
        try wait("it is wider") { try number("badge", "width") == 150 }
        XCTAssertEqual(handle("width").label, "Width, Badge")
        wait("the slider says it") { handle("width").value as? String == "150 points" }
        XCTAssertEqual(handle("height").value as? String, "120 points")
    }

    // MARK: At a breakpoint and in a state

    func testABreakpointAndAStateChangeOnlyThemselves() throws {
        try openWithBadge { $0["absolute"] = true }
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(subtitle("md"))
        try pick("badge")
        drag(spot(layer("badge"), 0.4, 0.4), to: spot(layer("badge"), 0.4, 0.4, dx: 60, dy: -40))
        func inBreakpoint() throws -> [String: Any]? {
            let screen = try XCTUnwrap(JSONSerialization.jsonObject(with: file()) as? [String: Any])
            return ((screen["breakpoints"] as? [String: [String: Any]])?["md"]?["overrides"] as? [String: [String: Any]])?["badge"]
        }
        try wait("md has the place") { try inBreakpoint()?["x"] is Double }
        drag(spot(layer("badge"), 1, 1, dx: 8, dy: 8), to: spot(layer("badge"), 1, 1, dx: 58, dy: 38))
        try wait("and the size") { try inBreakpoint()?["width"] is Double && inBreakpoint()?["height"] is Double }
        XCTAssertEqual(try number("badge", "x"), 40)
        XCTAssertEqual(try number("badge", "width"), 140)
        app.typeKey("[", modifierFlags: [.command, .control])
        app.typeKey("]", modifierFlags: [.command, .control, .shift])
        wait("a state is shown") { canvas.label.hasSuffix("state") }
        try pick("badge")
        drag(spot(layer("badge"), 1, 1, dx: 8, dy: 8), to: spot(layer("badge"), 1, 1, dx: 58, dy: 38))
        try wait("the state has the size") {
            let screen = try XCTUnwrap(JSONSerialization.jsonObject(with: file()) as? [String: Any])
            return (screen["states"] as? [String: [String: Any]] ?? [:]).values.contains { ($0["overrides"] as? [String: [String: Any]])?["badge"]?["width"] is Double }
        }
        XCTAssertEqual(try number("badge", "width"), 140)
    }

    /// As on the Mac, a pointer drags a layer without picking it first.
    func testAPointerDragsAnyLayer() throws {
        try openWithBadge { $0["absolute"] = true }
        spot(layer("badge"), 0.4, 0.4).click(forDuration: 0.05, thenDragTo: spot(layer("badge"), 0.4, 0.4, dx: 60, dy: -40))
        try wait("it has moved") { try number("badge", "x") > 60 }
        try wait("it is picked") { try picked() == "badge" }
    }
}
