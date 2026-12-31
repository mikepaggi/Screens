import XCTest

/// Export, up to the system's share sheet with the right file. What the files
/// have in them is tested in Rust.
final class ExportTests: AppTest {
    private func choose(_ item: String) {
        app.buttons["Export"].tap()
        waitFor(app.buttons[item])
        app.buttons[item].tap()
    }

    /// The share sheet is another process's, but it says which file it has.
    private func seeShared(_ name: String, file: StaticString = #filePath, line: UInt = #line) {
        let shown = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", name)).firstMatch
        XCTAssert(shown.waitForExistence(timeout: 20), "“\(name)” isn’t shared", file: file, line: line)
    }

    func testPicturesAreNamedForWhatIsShown() {
        open()
        app.typeKey("]", modifierFlags: [.command, .control])
        waitFor(subtitle("md"))
        app.typeKey("e", modifierFlags: [.command, .shift])
        seeShared("rooms@md")
    }

    /// The buttons for these don't fit beside the others then.
    func testLargestTextHasAMoreMenu() {
        app.launchArguments += ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"]
        open()
        let more = app.navigationBars.buttons["More"]
        waitFor(more)
        more.tap()
        waitFor(app.buttons["Export Screen as PNG…"])
        app.buttons["Show Checks"].tap()
        // The inspector's tabs are a menu then, which says what is picked.
        let tabs = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Inspector' AND (label CONTAINS 'Checks' OR value CONTAINS 'Checks')")).firstMatch
        waitFor(tabs)
    }

    func testSharesALayer() throws {
        open()
        app.buttons["Export"].tap()
        waitFor(app.buttons["Export Layer as SVG…"])
        XCTAssertFalse(app.buttons["Export Layer as SVG…"].isEnabled)
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.7, dy: 0.95)).tap()
        XCTAssert(app.buttons["Export Layer as SVG…"].waitForNonExistence(timeout: 5))
        layer("logo").tap()
        try wait("the logo is selected") { try picked() == "logo" }
        choose("Export Layer as SVG…")
        seeShared("logo")
    }
}
