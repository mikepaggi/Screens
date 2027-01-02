import XCTest

/// The names and order that VoiceOver gets. This doesn't replace listening to it.
final class AccessibilityTests: AppTest {
    func testReadsTheDesignInOrder() throws {
        open()
        XCTAssertEqual(try namesOnCanvas(), [
            "Harbor", "Choose a room", "Friday 14 to Sunday 16 May, 2 guests",
            "Garden room", "Garden room", "Ground floor, one double bed", "Breakfast included", "$140 a night", "Choose garden room",
            "Corner suite", "Corner suite", "Top floor, one king bed and a sofa", "Breakfast and late checkout included", "$210 a night", "Choose corner suite",
        ])
        XCTAssertEqual(layer("logo").elementType, .image)
        XCTAssertEqual(layer("title").value as? String, "level 1")
        XCTAssertEqual(layer("garden/name").value as? String, "level 2")
        XCTAssertEqual(layer("garden/choose").elementType, .button)
    }

    func testReadsAllScreensAndBreakpointsInOrder() throws {
        open()
        app.typeKey("b", modifierFlags: [.command, .option])
        see("Canvas, Rooms, all breakpoints, editing Base design")
        XCTAssertEqual(try namesOnCanvas().prefix(4), ["Base design", "Breakpoint md, 768 points and wider", "Breakpoint lg, 1024 points and wider", "Harbor"])
        XCTAssertEqual(try picked(), "layout/")
        app.typeKey("a", modifierFlags: [.command, .control])
        see("Canvas, all screens")
        XCTAssertEqual(try namesOnCanvas(), ["Rooms", "Booking"])
        XCTAssertEqual(try picked(), "rooms")
    }

    func testViewButtonSaysWhatIsShown() {
        open()
        let button = app.navigationBars["Rooms"].buttons["View"]
        XCTAssertEqual(button.value as? String, "As designed")
        app.typeKey("]", modifierFlags: [.command, .control])
        wait("the View button says md") { button.value as? String == "md" }
    }

    func testNamesControlsInOrder() throws {
        try saveComments([["id": "c1", "text": "Too close to the edge", "author": "Sam", "x": 30, "y": 700]])
        open()
        func names(_ of: XCUIElement) -> [String] { of.buttons.allElementsBoundByIndex.map(\.label).filter { !$0.isEmpty } }
        XCTAssertEqual(names(app.navigationBars["Multi-brand"]), ["Add", "Open Project", "Hide Sidebar"])
        XCTAssertEqual(names(app.navigationBars["Rooms"]), ["View", "Add Comment", "Comments", "Export", "Inspector"])
        XCTAssertEqual(names(app.otherElements["Undo and redo"]), ["Undo", "Redo"])
        XCTAssertEqual(names(app.otherElements["Zoom controls"]), ["Move Around", "Zoom Out", "Zoom", "Zoom In"])
        XCTAssertEqual(try namesOnCanvas().last, "Comment, Too close to the edge")

        // The sidebar's tabs and lists, the design, the buttons over it, then the panel beside it.
        app.buttons["Comments"].tap()
        waitFor(app.staticTexts["1 open comment"])
        func labels(_ of: XCUIElementSnapshot) -> [String] { of.children.flatMap { [$0.label] + labels($0) } }
        var rest = labels(try app.snapshot())[...]
        // "Layers" is a tab, then a list, so each is looked for after the one before it.
        for name in ["Layers", "Library", "Screens", "Height of Screens list", "Layers", "Canvas, Rooms", "Zoom controls", "1 open comment", "Resolve", "Copy for Agent"] {
            guard let place = rest.firstIndex(of: name) else { return XCTFail("“\(name)” isn’t where it belongs") }
            rest = rest[(place + 1)...]
        }
    }
}
