import XCTest

/// The View panel. What it changes must show in the design, and not be saved.
final class ViewTests: AppTest {
    private func choose(_ choice: String, for picker: String) {
        let button = button(startingWith: "\(picker), ")
        waitFor(button)
        button.tap()
        let item = app.buttons[choice].firstMatch
        waitFor(item)
        item.tap()
        wait("\(picker) is \(choice)") { self.button(startingWith: "\(picker), ").label == "\(picker), \(choice)" }
    }

    func testBreakpointsAndStates() throws {
        open()
        // One card is above the other in the narrow layout, and beside it at md.
        XCTAssertGreaterThan(layer("corner").frame.minY, layer("garden").frame.maxY)
        app.buttons["View"].tap()
        choose("md, 768 points and wider", for: "Breakpoint")
        XCTAssertEqual(layer("corner").frame.minY, layer("garden").frame.minY, accuracy: 1)
        choose("Error", for: "State")
        see("Canvas, Rooms, Error state")
        XCTAssert(layer("retry").exists)
        XCTAssertFalse(layer("garden").exists)
        XCTAssert(subtitle("md · Error").exists)
        choose("All breakpoints", for: "Breakpoint")
        see("Canvas, Rooms, Error state, all breakpoints, editing md, 768 points and wider")
        XCTAssertEqual(try savedDifferences(), [])
    }

    func testModesAndLanguage() throws {
        open()
        let left = layer("logo").frame.minX
        app.buttons["View"].tap()
        choose("Ember", for: "Brand")
        XCTAssertEqual(layer("logo").label, "Ember")
        choose("Dark", for: "Color mode")
        XCTAssert(subtitle("Ember · Dark").exists)
        choose("Right-to-Left Test", for: "Language")
        wait("the logo is on the right") { layer("logo").frame.minX > left + 100 }
        XCTAssert(subtitle("Ember · Dark · Right-to-Left Test").exists)

        // The app remembers these for the project, without writing in it.
        XCTAssertEqual(try savedDifferences(), [])
        app.terminate()
        launch(nil)
        see("Canvas, Rooms")
        XCTAssertEqual(layer("logo").label, "Ember")
    }

    /// The boxes are drawn with the canvas, so a test can find only the switch.
    func testTextBoxes() throws {
        open()
        app.typeKey("t", modifierFlags: [.command, .shift])
        app.buttons["View"].tap()
        let toggle = app.switches["Text boxes"].firstMatch
        waitFor(toggle)
        wait("they are on") { toggle.value as? String == "1" }
        // The switch itself is at the end of its row.
        toggle.coordinate(withNormalizedOffset: CGVector(dx: 0.93, dy: 0.5)).tap()
        wait("they are off") { toggle.value as? String == "0" }
        XCTAssertEqual(try savedDifferences(), [])
    }

    /// The project's files that are no longer as the example has them.
    private func savedDifferences() throws -> [String] {
        let example = try XCTUnwrap(Bundle(for: AppTest.self).url(forResource: "multi-brand", withExtension: "screens"))
        let files = FileManager.default
        let names = Set(try files.subpathsOfDirectory(atPath: example.path)).union(try files.subpathsOfDirectory(atPath: project.path))
        return names.sorted().filter { !files.contentsEqual(atPath: example.appending(path: $0).path, andPath: project.appending(path: $0).path) }
    }
}
