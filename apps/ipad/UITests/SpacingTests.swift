import XCTest

/// Changing a frame's padding and gap with the handles on the canvas, and without them.
final class SpacingTests: AppTest {
    /// Opens Rooms with a frame that no auto layout places, and picks it.
    private func openWithCard(_ change: (inout [String: Any]) -> Void = { _ in }) throws {
        try changeScreen {
            func text(_ id: String) -> [String: Any] {
                ["id": id, "type": "text", "text": id.capitalized, "style": ["typography": "{typography.body}", "color": "{color.text.primary}"]]
            }
            var card: [String: Any] = ["id": "card", "type": "frame", "name": "Card", "absolute": true, "x": 60, "y": 560, "width": 260, "height": 220,
                                       "fill": "{color.surface.subtle}", "a11y": ["role": "group", "label": "Card"],
                                       "layout": ["direction": "column", "gap": "{space.md}", "padding": "{space.md}"],
                                       "children": [text("one"), text("two")]]
            change(&card)
            $0["children"] = ($0["children"] as? [Any] ?? []) + [card]
        }
        open()
        try pick()
    }

    private func pick() throws {
        waitFor(layer("card"))
        app.collectionViews["Layers"].descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH 'Card, '")).firstMatch.tap()
        waitFor(handle("top"))
    }

    private func handle(_ name: String) -> XCUIElement { canvas.descendants(matching: .any).matching(identifier: "spacing/\(name)").firstMatch }

    private func drag(_ from: XCUIElement, dx: CGFloat = 0, dy: CGFloat = 0, hold: TimeInterval = 0.2) {
        let start = from.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        start.press(forDuration: 0.05, thenDragTo: start.withOffset(CGVector(dx: dx, dy: dy)), withVelocity: .default, thenHoldForDuration: hold)
    }

    private func layout() throws -> [String: Any] { try XCTUnwrap(saved("card")["layout"] as? [String: Any]) }
    private func side(_ name: String) throws -> String? {
        let padding = try layout()["padding"]
        return (padding as? [String: Any])?[name] as? String ?? padding as? String
    }

    private func overrides(_ group: String, _ name: String? = nil) throws -> [String: Any]? {
        let screen = try XCTUnwrap(JSONSerialization.jsonObject(with: file()) as? [String: Any])
        let all = screen[group] as? [String: [String: Any]] ?? [:]
        return all.filter { name == nil || $0.key == name }.values.compactMap { ($0["overrides"] as? [String: [String: Any]])?["card"] }.first
    }

    // MARK: Dragging

    func testDragsTheGapToATokenInOneStep() throws {
        try openWithCard()
        let before = try file(), scale = layer("card").frame.width / 260
        XCTAssertGreaterThanOrEqual(handle("gap").frame.width, 44)
        XCTAssertGreaterThanOrEqual(handle("gap").frame.height, 44)
        // To 33 points, and the token nearest to that.
        drag(handle("gap"), dy: 17 * scale)
        try wait("the gap is a token") { try layout()["gap"] as? String == "{space.xl}" }
        XCTAssertEqual(try layout()["padding"] as? String, "{space.md}")
        wait("the slider says it") { handle("gap").value as? String == "space.xl, 32 points" }
        undo.tap()
        try wait("one undo takes it back") { try file() == before }
    }

    func testDragsEachSide() throws {
        try openWithCard()
        let before = try file(), scale = layer("card").frame.width / 260
        for (name, dx, dy) in [("top", 0.0, 1.0), ("left", 1, 0), ("bottom", 0, -1), ("right", -1, 0)] {
            drag(handle(name), dx: 17 * scale * dx, dy: 17 * scale * dy)
            try wait("\(name) is larger") { try side(name) == "{space.xl}" }
        }
        XCTAssertEqual(try layout()["gap"] as? String, "{space.md}")
        for _ in 0..<4 { undo.tap() }
        try wait("one undo for each takes them back") { try file() == before }
    }

    /// The handles leave room for those of the size, for the frame, and for moving around.
    func testStaysClearOfTheOtherHandles() throws {
        try openWithCard()
        let sizes = ["width", "height"].map { name in canvas.descendants(matching: .any).matching(identifier: "size/\(name)").firstMatch.frame }
        for name in ["top", "right", "bottom", "left", "gap"] {
            for size in sizes { XCTAssertFalse(handle(name).frame.insetBy(dx: 1, dy: 1).intersects(size), name) }
        }
        let before = try saved("card"), card = layer("card")
        let side = card.coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 0.5)).withOffset(CGVector(dx: 8, dy: 0))
        side.press(forDuration: 0.05, thenDragTo: side.withOffset(CGVector(dx: -30, dy: 0)), withVelocity: .default, thenHoldForDuration: 0.2)
        try wait("the side still resizes") { try saved("card")["width"] as? Double != 260 }
        XCTAssertEqual(try picked(), "card", "what is behind the handle isn't picked")
        let free = card.coordinate(withNormalizedOffset: CGVector(dx: 0.25, dy: 0.7))
        free.press(forDuration: 0.05, thenDragTo: free.withOffset(CGVector(dx: 30, dy: -30)), withVelocity: .default, thenHoldForDuration: 0.2)
        try wait("the frame still moves") { try saved("card")["x"] as? Double != 60 }
        XCTAssertEqual(try saved("card")["layout"] as? NSDictionary, before["layout"] as? NSDictionary)
        // Beside the frame, one finger moves the canvas.
        let saved = try file(), at = card.frame.minX
        drag(layer("title"), dx: 50, dy: 30)
        wait("the canvas has moved") { card.frame.minX - at > 20 }
        XCTAssertEqual(try file(), saved)
    }

    /// A small frame has no handles, so it can still be moved. Its sliders stay.
    func testASmallFrameStillMoves() throws {
        try openWithCard {
            $0["width"] = 100
            $0["height"] = 60
            $0["layout"] = ["direction": "row", "gap": "{space.xs}", "padding": "{space.xs}"]
        }
        let before = try saved("card")
        drag(layer("card"), dx: 40, dy: -40)
        try wait("it has moved") { try saved("card")["x"] as? Double != 60 }
        XCTAssertEqual(try saved("card")["layout"] as? NSDictionary, before["layout"] as? NSDictionary)
        XCTAssert(handle("left").exists)
    }

    func testACanceledDragSavesNothing() throws {
        app.launchEnvironment["SCREENS_TEST_CANCELS_DRAGS"] = "1"
        try openWithCard()
        let before = try file(), start = layer("two").frame
        drag(handle("top"), dy: 60, hold: 3)
        XCTAssertEqual(layer("two").frame, start)
        XCTAssertEqual(try file(), before)
        XCTAssertFalse(undo.isEnabled)
    }

    func testAPointerDragsAHandle() throws {
        try openWithCard()
        let scale = layer("card").frame.width / 260, from = handle("gap").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        from.click(forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 0, dy: 17 * scale)))
        try wait("the gap is larger") { try layout()["gap"] as? String == "{space.xl}" }
    }

    // MARK: Without dragging

    func testMenuAndKeys() throws {
        try openWithCard()
        app.typeKey(.upArrow, modifierFlags: [.command, .option])
        try wait("the gap is the next token") { try layout()["gap"] as? String == "{space.lg}" }
        app.typeKey(.downArrow, modifierFlags: [.command, .option, .shift])
        try wait("the padding is the one before") { try layout()["padding"] as? String == "{space.control}" }
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Spacing"])
        app.buttons["Spacing"].tap()
        let left = app.buttons["Increase Left Padding"]
        waitFor(left)
        left.tap()
        left.tap()
        try wait("the left side has gone up twice") { try side("left") == "{space.lg}" }
        XCTAssertEqual(try side("right"), "{space.control}")
    }

    func testSlidersSayWhatTheyAre() throws {
        try openWithCard()
        XCTAssertEqual(handle("gap").label, "Gap, Card")
        XCTAssertEqual(handle("top").label, "Top padding, Card")
        XCTAssertEqual(handle("top").value as? String, "space.md, 16 points")
        // Not for a text.
        layer("title").tap()
        try wait("the title is picked") { try picked() == "title" }
        XCTAssertFalse(handle("gap").exists)
    }

    // MARK: At a breakpoint, in a state, and refused

    func testABreakpointAndAStateChangeOnlyThemselves() throws {
        try openWithCard()
        let base = try layout() as NSDictionary
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(subtitle("md"))
        if !handle("gap").exists { try pick() }
        // The canvas is smaller here, and a drag of less than 10 points on it isn't one.
        drag(handle("gap"), dy: 32 * layer("card").frame.width / 260)
        try wait("md has the gap") { try (overrides("breakpoints", "md")?["layout"] as? [String: Any])?["gap"] as? String == "{space.2xl}" }
        XCTAssertEqual(try layout() as NSDictionary, base)
        app.typeKey("[", modifierFlags: [.command, .control])
        app.typeKey("]", modifierFlags: [.command, .control, .shift])
        wait("a state is shown") { canvas.label.hasSuffix("state") }
        if !handle("top").exists { try pick() }
        drag(handle("top"), dy: 17 * layer("card").frame.width / 260)
        try wait("the state has the padding") { try (overrides("states")?["layout"] as? [String: Any])?["padding"] != nil }
        XCTAssertEqual(try layout() as NSDictionary, base)
    }

    func testARefusedChangeSaysWhyAndChangesNothing() throws {
        // A button whose gap is most of its height.
        try openWithCard {
            $0["height"] = nil
            $0["layout"] = ["direction": "column", "gap": "{space.2xl}"]
            $0["a11y"] = ["role": "button", "label": "Card"]
            $0["children"] = ["line-1", "line-2"].map {
                ["id": $0, "type": "rect", "width": 200, "height": 4, "fill": "{color.text.primary}", "a11y": ["hidden": true]]
            }
        }
        let before = try file(), height = layer("card").frame.height
        drag(handle("gap"), dy: -44 * layer("card").frame.width / 260)
        func isExplained() {
            waitFor(app.alerts.firstMatch)
            XCTAssert(app.alerts.staticTexts.matching(NSPredicate(format: "label CONTAINS '24x24'")).firstMatch.exists, app.alerts.firstMatch.debugDescription)
            app.alerts.buttons["OK"].tap()
        }
        isExplained()
        XCTAssertEqual(try file(), before)
        wait("it has its size again") { abs(layer("card").frame.height - height) < 1 }
        XCTAssertFalse(undo.isEnabled)
        // Without dragging, down to the first size that is too small.
        for _ in 0..<8 where !app.alerts.firstMatch.exists { app.typeKey(.downArrow, modifierFlags: [.command, .option]) }
        isExplained()
        XCTAssertGreaterThanOrEqual(try gapPoints(), 16)
    }

    private func gapPoints() throws -> Int {
        let value = try XCTUnwrap(handle("gap").value as? String)
        return Int(value.split(separator: " ").dropLast().last ?? "") ?? 0
    }
}
