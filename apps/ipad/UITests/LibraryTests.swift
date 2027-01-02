import XCTest

/// The sidebar's Library, and the pages of a component, a token and the design system.
final class LibraryTests: AppTest {
    private var list: XCUIElement { app.collectionViews["Library"] }

    /// A page shown in place of the canvas, by what VoiceOver calls it.
    private func page(_ name: String) -> XCUIElement { app.otherElements[name].firstMatch }

    private func row(startingWith text: String, in list: XCUIElement) -> XCUIElement {
        list.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@", text)).firstMatch
    }

    private func openLibrary() {
        open()
        app.segmentedControls.buttons["Library"].tap()
        waitFor(list)
    }

    /// Finds something by typing in the filter, as the list is long.
    private func pick(_ name: String, startingWith label: String? = nil) {
        let filter = field("Filter library")
        filter.tap()
        if filter.value as? String != "Filter library", app.buttons["Clear"].exists { app.buttons["Clear"].tap() }
        filter.typeText(name + "\n")
        let row = row(startingWith: label ?? name, in: list)
        waitFor(row)
        row.tap()
    }

    func testListsTheDesignSystemComponentsAndTokens() throws {
        openLibrary()
        for name in ["Design System", "Components", "Button", "Detail row", "Room card"] {
            XCTAssert(list.descendants(matching: .any)[name].firstMatch.waitForExistence(timeout: 5), "\(name) isn’t listed")
        }
        // Opening it changes nothing until something is picked.
        XCTAssert(canvas.exists)
        field("Filter library").tap()
        app.typeText("zzz")
        waitFor(app.staticTexts["No matches"])
    }

    func testAComponentAndWhereItIsUsed() throws {
        let before = try file()
        openLibrary()
        pick("Room card")
        let page = page("Room card component")
        waitFor(page)
        XCTAssertFalse(canvas.exists, "the canvas behind it can be reached")
        XCTAssertFalse(app.otherElements["Tools"].exists)
        waitFor(app.navigationBars["Room card"])
        XCTAssert(page.images["Picture of Room card"].waitForExistence(timeout: 10))

        // A use is outlined where it is, then opened.
        let uses = app.collectionViews["Uses of Room card"]
        row(startingWith: "corner, in Rooms", in: uses).tap()
        let picture = page.images["Picture of Rooms"]
        waitFor(picture)
        XCTAssertEqual(picture.value as? String, "corner is outlined")
        page.buttons["Open Rooms"].tap()
        see("Canvas, Rooms")
        try wait("the layer is picked") { try picked() == "corner" }
        // A layer is in the Layers tab.
        waitFor(app.collectionViews["Layers"])
        XCTAssertEqual(try file(), before)
    }

    func testAComponentInTheInspector() {
        openLibrary()
        pick("Button")
        waitFor(page("Button component"))
        app.navigationBars.buttons["Inspector"].tap()
        for words in ["components/button.json", "primary | secondary", "Pressed"] {
            let text = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@ OR value CONTAINS %@", words, words)).firstMatch
            XCTAssert(text.waitForExistence(timeout: 5), "The inspector doesn’t say \(words)")
        }
    }

    func testATokenAndWhereItIsUsed() throws {
        openLibrary()
        pick("color.accent.default")
        let values = app.collectionViews["Values and uses of color.accent.default"]
        waitFor(values)
        // One value for each color mode, then what it comes from.
        waitFor(row(startingWith: "Light, ", in: values))
        waitFor(row(startingWith: "Dark, ", in: values))
        row(startingWith: "Dark, ", in: values).tap()
        waitFor(page("color.brand.400 token"))
        // Back the way a token leads on: to one that refers to it.
        let back = row(startingWith: "color.accent.default", in: app.collectionViews["Values and uses of color.brand.400"])
        waitFor(back)
        back.tap()
        waitFor(page("color.accent.default token"))
        // To a component that uses it.
        let use = row(startingWith: "Button, in Button component", in: values)
        for _ in 0..<6 where !use.exists || !use.isHittable { values.swipeUp(velocity: .slow) }
        use.tap()
        waitFor(page("Button component"))
    }

    func testATokenOpensTheLayerThatUsesIt() throws {
        openLibrary()
        pick("color.text.primary")
        let values = app.collectionViews["Values and uses of color.text.primary"]
        waitFor(values)
        let use = values.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS ', in Rooms, '")).firstMatch
        for _ in 0..<8 where !use.exists || !use.isHittable { values.swipeUp(velocity: .slow) }
        use.tap()
        see("Canvas, Rooms")
        try wait("a layer is picked") { try picked() != nil }
    }

    func testBackToTheScreen() {
        openLibrary()
        pick("Button")
        waitFor(page("Button component"))
        page("Button component").buttons["Back to Rooms"].tap()
        see("Canvas, Rooms")
        XCTAssert(list.exists, "the library stays open")

        // iPadOS takes this for Escape.
        pick("Button")
        waitFor(page("Button component"))
        app.typeKey(".", modifierFlags: .command)
        see("Canvas, Rooms")

        pick("Button")
        waitFor(page("Button component"))
        app.segmentedControls.buttons["Layers"].tap()
        see("Canvas, Rooms")
        waitFor(app.collectionViews["Layers"])
    }

    func testTheDesignSystem() {
        openLibrary()
        row(startingWith: "Harbor and Ember", in: list).tap()
        let page = page("Harbor and Ember design system")
        waitFor(page)
        for words in ["Files", "Modes"] { XCTAssert(page.staticTexts[words].waitForExistence(timeout: 5), "\(words) isn’t there") }
        XCTAssert(row(startingWith: "tokens/multi-brand.resolver.json", in: page).exists)
    }

    func testModesChangeTheValueInView() {
        openLibrary()
        pick("color.accent.default")
        let values = app.collectionViews["Values and uses of color.accent.default"]
        let value = row(startingWith: "Value, ", in: values)
        waitFor(value)
        let light = value.label
        app.buttons["View"].tap()
        // The library shows no screen, so there is no breakpoint or state to choose.
        waitFor(button(startingWith: "Color mode, "))
        XCTAssertFalse(button(startingWith: "Breakpoint, ").exists)
        button(startingWith: "Color mode, ").tap()
        app.buttons["Dark"].firstMatch.tap()
        wait("the value is the dark one") { value.exists && value.label != light }
    }

    /// From the component's page to a use of it, and on to its screen, with a keyboard alone.
    func testTheKeyboardAlone() throws {
        openLibrary()
        pick("Room card")
        let page = page("Room card component")
        waitFor(page)
        let uses = app.collectionViews["Uses of Room card"]
        let focused = NSPredicate(format: "hasFocus == true")
        for _ in 0..<12 where !uses.descendants(matching: .any).matching(focused).firstMatch.exists {
            app.typeKey("\t", modifierFlags: [])
            print("FOCUS", app.descendants(matching: .any).matching(focused).allElementsBoundByIndex.map { "\($0.elementType.rawValue) \($0.label)" })
        }
        XCTAssert(uses.descendants(matching: .any).matching(focused).firstMatch.exists, "Tab doesn’t reach the uses")
        let picture = page.images["Picture of Rooms"]
        for _ in 0..<3 where !picture.exists || picture.value as? String != "corner is outlined" {
            app.typeKey(.downArrow, modifierFlags: [])
            print("DOWN", app.descendants(matching: .any).matching(focused).allElementsBoundByIndex.map { "\($0.elementType.rawValue) \($0.label)" }, picture.exists)
            _ = picture.waitForExistence(timeout: 2)
        }
        XCTAssertEqual(picture.value as? String, "corner is outlined")
        app.typeKey("\n", modifierFlags: [])
        see("Canvas, Rooms")
        try wait("the layer is picked") { try picked() == "corner" }
    }
}
