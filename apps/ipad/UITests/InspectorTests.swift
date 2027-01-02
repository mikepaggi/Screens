import XCTest

/// The layers list, and what the inspector says about what is selected.
final class InspectorTests: AppTest {
    private func element(_ label: String) -> XCUIElement { app.descendants(matching: .any)[label].firstMatch }

    private func says(_ title: String, _ value: String, file: StaticString = #filePath, line: UInt = #line) {
        let row = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ AND value == %@", title, value)).firstMatch
        XCTAssert(row.waitForExistence(timeout: 10), "“\(title)” isn’t “\(value)”", file: file, line: line)
    }

    /// Text that is hard to see and cut off at lg, with a color of its own.
    private func addProblems() throws {
        try changeScreen { document in
            var layers = document["children"] as? [[String: Any]] ?? []
            layers.append(["id": "faint", "type": "text", "name": "Faint note", "x": 30, "y": 790, "text": "Prices can change",
                           "style": ["typography": "{typography.body}", "color": "#dddddd"]])
            document["children"] = layers
        }
    }

    func testLayersList() throws {
        open()
        waitFor(element("Logo, level 3"))
        element("Logo, level 3").tap()
        try wait("the logo is selected on the canvas") { try picked() == "logo" }

        // What is picked on the canvas shows in the list, in a group that was closed.
        let group = element("intro, level 3, expanded")
        // Its arrow, before its name.
        group.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.5)).withOffset(CGVector(dx: 60, dy: 0)).tap()
        waitFor(element("intro, level 3, collapsed"))
        XCTAssertFalse(element("“Choose a room”, level 4").exists)
        layer("title").tap()
        waitFor(element("“Choose a room”, level 4"))
        XCTAssert(element("intro, level 3, expanded").exists)

        // The open screen stays picked, so that Tab into its list doesn't leave it.
        XCTAssert(app.collectionViews["Screens"].cells.allElementsBoundByIndex.contains(where: \.isSelected))
        // As on the Mac, the screen's own row selects no layer.
        app.collectionViews["Screens"].descendants(matching: .any)["Rooms"].firstMatch.tap()
        try wait("nothing is selected") { try picked() == nil }
    }

    func testDividerGivesTheListsRoom() {
        open()
        let divider = element("Height of Screens list"), layers = app.collectionViews["Layers"]
        waitFor(divider)
        let fitted = layers.frame.minY
        let handle = divider.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        handle.press(forDuration: 0.05, thenDragTo: handle.withOffset(CGVector(dx: 0, dy: 150)))
        wait("the screens have more room") { abs(layers.frame.minY - fitted - 150) < 20 }
        divider.doubleTap()
        wait("the screens fit again") { abs(layers.frame.minY - fitted) < 2 }
        // The menu does it without dragging.
        divider.press(forDuration: 1)
        let more = app.buttons["More Room for Screens"]
        waitFor(more)
        more.tap()
        wait("the menu gives them more") { layers.frame.minY > fitted + 60 }
    }

    func testProperties() throws {
        open()
        app.buttons["Inspector"].tap()
        says("Size", "390 × 844")
        // Upright, with the sidebar open too, the inspector is over the canvas and
        // a tap there closes it. The list is beside it.
        element("“Choose a room”, level 4").tap()
        says("Text", "Choose a room")
        says("Position", "Set by auto layout")
        says("Width", "342 pt")
        says("Style", "typography.title")
        waitFor(button(startingWith: "Weight, From style (Bold 700)"))
        app.buttons["Accessibility"].tap()
        waitFor(button(startingWith: "Role, Heading"))
        waitFor(button(startingWith: "Heading level 1, Increment"))
        says("1. Harbor", "Image")
        // One without a role of its own says which it gets.
        element("“Friday 14 to Sunday 16 M”, level 4").tap()
        waitFor(button(startingWith: "Role, Automatic (Text)"))
    }

    func testBehaviorLeadsToTheScreen() throws {
        open()
        layer("garden/choose").tap()
        app.buttons["Inspector"].tap()
        says("Type", "Instance of Room card")
        let opens = app.buttons.matching(NSPredicate(format: "label == 'Opens screen'")).firstMatch
        waitFor(app.buttons["Design"])
        // The list makes a row once it is near.
        let from = app.buttons["Design"].coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 15))
        for _ in 0..<4 where !opens.isHittable { from.press(forDuration: 0.05, thenDragTo: app.buttons["Design"].coordinate(withNormalizedOffset: CGVector(dx: 1, dy: 3))) }
        waitFor(opens)
        opens.tap()
        see("Canvas, Booking")
    }

    func testChecksLeadToTheLayer() throws {
        try addProblems()
        open()
        let button = app.navigationBars["Rooms"].buttons["Inspector"]
        XCTAssert((button.value as? String ?? "").hasPrefix("2 errors"), "\(button.value ?? "")")
        button.tap()
        self.button(startingWith: "Checks").tap()
        let contrast = self.button(startingWith: "Error, text contrast is 1.36:1")
        waitFor(contrast)
        contrast.tap()
        try wait("the layer is selected") { try picked() == "faint" }
        // This one is only there in a wider layout.
        self.button(startingWith: "Warning, 1 text is cut off").tap()
        waitFor(subtitle("lg"))
        try wait("the layer is still selected") { try picked() == "faint" }
    }
}
