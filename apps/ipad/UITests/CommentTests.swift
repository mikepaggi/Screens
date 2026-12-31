import XCTest

final class CommentTests: AppTest {
    func testAddsAndResolvesAComment() throws {
        open()
        layer("title").tap()
        try wait("the title is picked") { try picked() == "title" }
        app.buttons["Add Comment"].firstMatch.tap()
        let on = button(startingWith: "On “Choose a room”")
        waitFor(on)
        on.tap()

        let text = app.textFields["Comment on “Choose a room”"]
        waitFor(text)
        text.tap()
        text.typeText("Say which dates")
        let send = app.buttons["Comment"]
        XCTAssertFalse(send.isEnabled, "It has to ask for a name first")
        let name = app.textFields.matching(NSPredicate(format: "placeholderValue == 'Your name'")).firstMatch
        name.tap()
        name.typeText("Tess")
        XCTAssertEqual(name.label, "Your name", "What is typed takes the place of the prompt")
        send.tap()

        try wait("the comment is saved") { try savedComments().count == 1 }
        let saved = try XCTUnwrap(savedComments().first)
        XCTAssertEqual(saved["text"] as? String, "Say which dates")
        XCTAssertEqual(saved["author"] as? String, "Tess")
        XCTAssertEqual(saved["node"] as? String, "title")
        waitFor(app.staticTexts["1 open comment"])
        XCTAssertEqual(app.buttons["Comments"].value as? String, "1 open")

        app.buttons["Resolve"].tap()
        try wait("the comment is saved as resolved") { try savedComments().first?["resolved"] as? Bool == true }
        waitFor(app.staticTexts["No open comments"])
        XCTAssertEqual(app.buttons["Comments"].value as? String, "No open comments")
    }

    /// One that is already in the project, opened from its pin.
    func testRepliesFromThePin() throws {
        try saveComments([["id": "c1", "text": "Too close to the edge", "author": "Sam", "x": 30, "y": 700]])
        open()
        let pin = layer("comment/c1")
        XCTAssertEqual(pin.label, "Comment, Too close to the edge")
        pin.tap()
        let reply = app.textFields["Reply to comment"]
        waitFor(reply)
        reply.tap()
        reply.typeText("Moved it")
        let name = app.textFields.matching(NSPredicate(format: "placeholderValue == 'Your name'")).firstMatch
        name.tap()
        name.typeText("Tess")
        app.buttons["Reply"].tap()
        try wait("the reply is saved") {
            let replies = try savedComments().first?["replies"] as? [[String: Any]]
            return replies?.first?["text"] as? String == "Moved it" && replies?.first?["author"] as? String == "Tess"
        }
        waitFor(app.staticTexts["Tess, Moved it"])
    }
}
