import XCTest

final class ProjectTests: AppTest {
    func testOpensAndGoesBetweenScreens() throws {
        open()
        XCTAssert(app.navigationBars["Multi-brand"].exists)
        app.cells.containing(NSPredicate(format: "label == 'Booking'")).firstMatch.tap()
        see("Canvas, Booking")
        XCTAssert(layer("title").label == "Check your booking")
        XCTAssert(app.navigationBars["Booking"].exists)

        app.cells.containing(NSPredicate(format: "label == 'All'")).firstMatch.tap()
        see("Canvas, all screens")
        // By touching it on the canvas, with every screen in view.
        layer("rooms").tap()
        see("Canvas, Rooms")
    }

    func testOpensTheLastProjectAgain() {
        open()
        app.terminate()
        launch(nil)
        see("Canvas, Rooms")
    }

    func testAsksWhichOfSeveralProjects() throws {
        try copyExample(as: "another.screens")
        launch(folder)
        waitFor(app.navigationBars["Choose a Project"])
        app.buttons["multi-brand"].tap()
        see("Canvas, Rooms")
    }

    func testSaysWhenAFolderHasNoProject() {
        launch(project.appending(path: "tokens"))
        let alert = app.alerts["Couldn’t Open the Project"]
        waitFor(alert)
        XCTAssert(alert.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'There is no Screens project in “tokens”'")).firstMatch.exists)
        alert.buttons["OK"].tap()
        XCTAssert(alert.waitForNonExistence(timeout: 5))
    }
}
