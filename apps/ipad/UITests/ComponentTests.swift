import XCTest

/// Making a component from a layer, and placing it.
final class ComponentTests: AppTest {
    private var create: XCUIElement { app.navigationBars["Create Component"].buttons["Create"] }

    private func pick(_ id: String) throws {
        waitFor(layer(id))
        layer(id).tap()
        try wait("\(id) is picked") { try picked() == id }
    }

    private func component(_ id: String) -> [String: Any]? {
        guard let data = try? Data(contentsOf: project.appending(path: "components/\(id).json")) else { return nil }
        return try? JSONSerialization.jsonObject(with: data) as? [String: Any]
    }

    private func name(_ text: String) {
        let field = app.textFields["Name"]
        waitFor(field)
        field.tap()
        field.typeKey("a", modifierFlags: .command)
        field.typeText(text)
    }

    func testMakesAComponentAndPlacesAnother() throws {
        open()
        try pick("dates")
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Create Component…"])
        app.buttons["Create Component…"].tap()
        name("Stay dates")
        waitFor(app.staticTexts["components/stay-dates.json"])
        create.tap()
        try wait("the layer is an instance of it") { try saved("dates")["component"] as? String == "stay-dates" }
        XCTAssertEqual(component("stay-dates")?["name"] as? String, "Stay dates")
        try wait("the instance is picked") { try picked() == "dates" }

        // The new component is among those to place, where a tap says.
        app.buttons["Component"].firstMatch.tap()
        waitFor(app.buttons["Stay dates"])
        app.buttons["Stay dates"].tap()
        waitFor(app.buttons["Place"])
        layer("dates").coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.9)).tap()
        try wait("another is placed") { try saved("stay-dates")["component"] as? String == "stay-dates" }

        undo.tap()
        undo.tap()
        try wait("it is a text again") { try saved("dates")["type"] as? String == "text" }
        XCTAssertNil(component("stay-dates"), "the component’s file is left")
    }

    func testFromTheKeyboardWithANameThatIsTaken() throws {
        open()
        let before = try file()
        try pick("title")
        app.typeKey("k", modifierFlags: [.command, .option])
        name("Button")
        waitFor(app.staticTexts["A component with this name already exists."])
        XCTAssertFalse(create.isEnabled)
        app.typeKey(".", modifierFlags: .command)
        XCTAssert(app.textFields["Name"].waitForNonExistence(timeout: 5))
        XCTAssertEqual(try file(), before)
    }

    func testNotFromAnInstance() throws {
        open()
        try pick("garden")
        app.buttons["Layer Actions"].tap()
        waitFor(app.buttons["Create Component…"])
        XCTAssertFalse(app.buttons["Create Component…"].isEnabled)
    }
}
