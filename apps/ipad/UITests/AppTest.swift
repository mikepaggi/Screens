import XCTest

/// Runs the app on a copy of `examples/multi-brand.screens`, which has
/// breakpoints, states and modes. Each test gets its own copy.
class AppTest: XCTestCase {
    let app = XCUIApplication()
    /// The folder the app is given.
    private(set) var folder: URL!
    var project: URL { folder.appending(path: "multi-brand.screens") }

    override func setUpWithError() throws {
        continueAfterFailure = false
        folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        try copyExample(as: "multi-brand.screens")
    }

    override func tearDownWithError() throws {
        app.terminate()
        try FileManager.default.removeItem(at: folder)
    }

    func copyExample(as name: String) throws {
        let example = try XCTUnwrap(Bundle(for: AppTest.self).url(forResource: "multi-brand", withExtension: "screens"))
        try FileManager.default.copyItem(at: example, to: folder.appending(path: name))
    }

    /// Opens a folder, or the project, and waits for its first screen.
    func open(_ url: URL? = nil) {
        launch(url ?? project)
        see("Canvas, Rooms")
        // In iPadOS 26.5's simulator, the first key a test presses can lose its
        // Command or Shift. The canvas has no use for this one.
        app.typeKey("x", modifierFlags: [])
    }

    func launch(_ url: URL?) {
        app.launchEnvironment["SCREENS_TEST_PROJECT"] = url?.path
        app.launch()
    }

    // MARK: What is shown

    var canvas: XCUIElement { app.otherElements.matching(NSPredicate(format: "label BEGINSWITH 'Canvas'")).firstMatch }

    func layer(_ id: String) -> XCUIElement { canvas.descendants(matching: .any).matching(identifier: id).firstMatch }

    /// The names on the canvas, in the order VoiceOver goes through them.
    func namesOnCanvas() throws -> [String] { try canvas.snapshot().children.map(\.label) }

    /// The layer or screen that is picked.
    func picked() throws -> String? { try canvas.snapshot().children.first(where: \.isSelected)?.identifier }

    var zoom: Int {
        let value = app.buttons.matching(NSPredicate(format: "label == 'Zoom' AND value != nil")).firstMatch.value as? String ?? ""
        return Int(value.dropLast()) ?? 0
    }

    /// The line under the title that says how the design is shown.
    func subtitle(_ text: String) -> XCUIElement { app.navigationBars.staticTexts[text] }

    func button(startingWith text: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", text)).firstMatch
    }

    // MARK: Waiting

    func see(_ canvasName: String, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssert(app.otherElements[canvasName].firstMatch.waitForExistence(timeout: 20), "“\(canvasName)” isn’t shown; it is “\(canvas.exists ? canvas.label : "no canvas")”", file: file, line: line)
    }

    /// Waits for something to become true, as the app takes a moment to change.
    func wait(_ what: String, file: StaticString = #filePath, line: UInt = #line, until isTrue: () throws -> Bool) rethrows {
        let end = Date(timeIntervalSinceNow: 10)
        while Date() < end {
            if try isTrue() { return }
            RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
        }
        XCTFail("Not so after 10 seconds: \(what)", file: file, line: line)
    }

    func waitFor(_ element: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssert(element.waitForExistence(timeout: 10), "\(element) isn’t there", file: file, line: line)
    }

    // MARK: What is saved

    /// A screen's comments, as its file has them.
    func savedComments(_ screen: String = "rooms") throws -> [[String: Any]] {
        let data = try Data(contentsOf: project.appending(path: "screens/\(screen).json"))
        let document = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        return document["comments"] as? [[String: Any]] ?? []
    }

    /// Puts comments in a screen's file, before the app opens it.
    func saveComments(_ comments: [[String: Any]], in screen: String = "rooms") throws {
        try changeScreen(screen) { $0["comments"] = comments }
    }

    /// Changes a screen's file, as something outside the app would.
    func changeScreen(_ screen: String = "rooms", _ change: (inout [String: Any]) throws -> Void) throws {
        let file = project.appending(path: "screens/\(screen).json")
        var document = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(contentsOf: file)) as? [String: Any])
        try change(&document)
        try JSONSerialization.data(withJSONObject: document).write(to: file)
    }

    // MARK: Editing

    var undo: XCUIElement { app.otherElements["Undo and redo"].buttons["Undo"] }
    var redo: XCUIElement { app.otherElements["Undo and redo"].buttons["Redo"] }

    /// The layer with an id, as the screen's file has it.
    func saved(_ id: String, in screen: String = "rooms") throws -> [String: Any] {
        let data = try Data(contentsOf: project.appending(path: "screens/\(screen).json"))
        func find(_ any: Any) -> [String: Any]? {
            guard let node = any as? [String: Any] else { return nil }
            if node["id"] as? String == id { return node }
            return (node["children"] as? [Any] ?? []).lazy.compactMap(find).first
        }
        let document = try XCTUnwrap(JSONSerialization.jsonObject(with: data) as? [String: Any])
        return try XCTUnwrap((document["children"] as? [Any] ?? []).lazy.compactMap(find).first, "No layer \(id)")
    }

    func file(_ screen: String = "rooms") throws -> Data {
        try Data(contentsOf: project.appending(path: "screens/\(screen).json"))
    }

    /// Opens the inspector on a layer, picked in the list, which stays beside it.
    func inspect(_ row: String) {
        open()
        app.navigationBars.buttons["Inspector"].tap()
        let layer = app.collectionViews["Layers"].descendants(matching: .any)[row].firstMatch
        waitFor(layer)
        layer.tap()
    }

    func field(_ name: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ AND elementType IN %@", name,
            [XCUIElement.ElementType.textField, .textView].map(\.rawValue))).firstMatch
    }

    /// Puts other text in a field, without saving it.
    func type(_ text: String, in name: String) {
        let field = field(name)
        waitFor(field)
        // Not selected with Command-A: XCTest can then wait a minute for every step
        // after, for an animation it never sees end. The simulator can lose keys.
        for _ in 0..<3 where field.value as? String != text {
            // At the end, where the last line ends.
            field.coordinate(withNormalizedOffset: CGVector(dx: 0.98, dy: 0.8)).tap()
            let old = (field.value as? String ?? "").count
            field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: old) + text)
        }
        XCTAssertEqual(field.value as? String, text)
    }

    // MARK: Strings

    /// A string's words in a language's file.
    func string(_ language: String, _ id: String = "choose") throws -> String? {
        let data = try Data(contentsOf: project.appending(path: "strings/\(language).arb"))
        return (try JSONSerialization.jsonObject(with: data) as? [String: Any])?[id] as? String
    }

    /// Opens it with the title in two languages, showing German.
    func openInGerman() throws {
        try FileManager.default.createDirectory(at: project.appending(path: "strings"), withIntermediateDirectories: true)
        for (language, words) in [("en", "Choose a room"), ("de", "Zimmer wählen")] {
            try JSONSerialization.data(withJSONObject: ["@@locale": language, "choose": words]).write(to: project.appending(path: "strings/\(language).arb"))
        }
        let screen = project.appending(path: "screens/rooms.json")
        try String(contentsOf: screen, encoding: .utf8).replacingOccurrences(of: "\"Choose a room\"", with: "\"{strings.choose}\"")
            .write(to: screen, atomically: true, encoding: .utf8)
        open()
        show("German")
        wait("the German") { layer("title").label == "Zimmer wählen" }
    }

    /// Chooses a language in the View panel, and closes it.
    func show(_ name: String) {
        app.buttons["View"].tap()
        let language = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Language'")).firstMatch
        waitFor(language)
        language.tap()
        waitFor(app.buttons[name])
        app.buttons[name].tap()
        // The first tap outside only closes the panel.
        canvas.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.98)).tap()
        XCTAssert(language.waitForNonExistence(timeout: 5))
    }
}
