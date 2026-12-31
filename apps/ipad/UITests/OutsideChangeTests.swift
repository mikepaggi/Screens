import XCTest

/// The note about what was changed outside the app, with Undo and Redo. The
/// outlines are drawn with the canvas, so they aren't something a test can find.
final class OutsideChangeTests: AppTest {
    private var note: XCUIElement { app.otherElements["Changes made outside the app"].firstMatch }

    /// Changes the first text, and gives the file as it was.
    @discardableResult
    private func changeOutside(_ screen: String, to text: String) throws -> Data {
        let before = try saved(screen)
        try changeScreen(screen) { document in
            func change(_ nodes: inout [[String: Any]]) -> Bool {
                for i in nodes.indices {
                    if nodes[i]["type"] as? String == "text" {
                        nodes[i]["text"] = text
                        return true
                    }
                    if var children = nodes[i]["children"] as? [[String: Any]], change(&children) {
                        nodes[i]["children"] = children
                        return true
                    }
                }
                return false
            }
            var nodes = try XCTUnwrap(document["children"] as? [[String: Any]])
            XCTAssert(change(&nodes), "No text on \(screen)")
            document["children"] = nodes
        }
        return before
    }

    private func saved(_ screen: String) throws -> Data {
        try Data(contentsOf: project.appending(path: "screens/\(screen).json"))
    }

    func testUndoAndRedo() throws {
        open()
        let before = try changeOutside("rooms", to: "Pick a room")
        waitFor(note.buttons["Undo"])
        XCTAssertEqual(layer("title").label, "Pick a room")
        let changed = try saved("rooms")
        note.buttons["Undo"].tap()
        waitFor(note.buttons["Redo"])
        XCTAssertEqual(try saved("rooms"), before)
        wait("the canvas has the old words") { layer("title").label == "Choose a room" }
        note.buttons["Redo"].tap()
        wait("the canvas has the new words") { layer("title").label == "Pick a room" }
        XCTAssertEqual(try saved("rooms"), changed)
    }

    func testGoesToAChangedScreen() throws {
        open()
        try changeOutside("rooms", to: "Pick a room")
        try changeOutside("booking", to: "Book it")
        let row = note.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Booking'")).firstMatch
        waitFor(row)
        row.tap()
        see("Canvas, Booking")
        note.buttons["Dismiss"].tap()
        XCTAssert(note.waitForNonExistence(timeout: 5))
    }

    func testFromTheKeyboard() throws {
        open()
        let before = try changeOutside("rooms", to: "Pick a room")
        waitFor(note)
        note.buttons["Dismiss"].tap()
        XCTAssert(note.waitForNonExistence(timeout: 5))
        // Brings the note back, and Return is for Undo.
        app.typeKey("o", modifierFlags: [.command, .option])
        waitFor(note.buttons["Undo"])
        RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.5))
        // The keys that get through; see `KeyboardTests`.
        app.typeKey("\n", modifierFlags: [])
        waitFor(note.buttons["Redo"])
        XCTAssertEqual(try saved("rooms"), before)
        app.typeKey(".", modifierFlags: .command)
        XCTAssert(note.waitForNonExistence(timeout: 5))
    }
}
