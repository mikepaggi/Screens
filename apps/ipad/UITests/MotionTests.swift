import XCTest

/// Images that move. A test can't see them move, only what the button says, which
/// follows what the canvas drew.
final class MotionTests: AppTest {
    /// A square that is on the left for a second, then on the right.
    private func addAnimation() throws {
        func half(_ name: String, x: Int, from: Int, to: Int) -> [String: Any] {
            let fixed = { (k: Any) -> [String: Any] in ["a": 0, "k": k] }
            let shapes: [[String: Any]] = [
                ["ty": "rc", "p": fixed([x, 20]), "s": fixed([20, 40]), "r": fixed(0)],
                ["ty": "fl", "c": fixed([1, 0, 0, 1]), "o": fixed(100)],
                ["ty": "tr", "p": fixed([0, 0]), "a": fixed([0, 0]), "s": fixed([100, 100]), "r": fixed(0), "o": fixed(100)],
            ]
            return ["ty": 4, "nm": name, "ip": from, "op": to, "st": 0, "sr": 1, "ks": [String: Any](), "shapes": [["ty": "gr", "it": shapes]]]
        }
        let lottie: [String: Any] = ["v": "5.5.7", "fr": 30, "ip": 0, "op": 60, "w": 40, "h": 40, "assets": [Any](),
                                     "layers": [half("left", x: 10, from: 0, to: 30), half("right", x: 30, from: 30, to: 60)]]
        try JSONSerialization.data(withJSONObject: lottie).write(to: project.appending(path: "assets/move.json"))
        try changeScreen { screen in
            var layers = try XCTUnwrap(screen["children"] as? [[String: Any]])
            layers.append(["id": "moving", "type": "image", "name": "Moving", "x": 30, "y": 660, "width": 80, "height": 80,
                           "src": "assets/move.json", "a11y": ["label": "Moving"]])
            screen["children"] = layers
        }
    }

    func testPauseAndPlay() throws {
        try addAnimation()
        open()
        waitFor(app.buttons["Pause Motion"])
        app.buttons["Pause Motion"].tap()
        waitFor(app.buttons["Play Motion"])
        app.typeKey("p", modifierFlags: [.command, .option])
        waitFor(app.buttons["Pause Motion"])

        // How it plays, to read.
        layer("moving").tap()
        app.typeKey("i", modifierFlags: [.command, .option])
        let length = app.descendants(matching: .any).matching(NSPredicate(format: "label == 'Length' AND value == '2 seconds'")).firstMatch
        waitFor(length)

        // Nothing moves on the other screen.
        app.typeKey("i", modifierFlags: [.command, .option])
        app.staticTexts["Booking"].firstMatch.tap()
        see("Canvas, Booking")
        XCTAssert(app.buttons["Pause Motion"].waitForNonExistence(timeout: 5))
        XCTAssertFalse(app.buttons["Play Motion"].exists)
    }
}
