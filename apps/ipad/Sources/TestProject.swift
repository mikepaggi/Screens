import Foundation

/// Opens the project the UI tests made, as if its folder had been picked in Files,
/// whose picker they can't rely on. Only the simulator's app can do this. The one
/// for an iPad opens nothing that a person didn't pick.
@MainActor
enum TestProject {
    /// Whether rows stay put. Holding a row that can be dragged as well as opening a
    /// menu makes XCTest wait a minute for an animation that never says it is over,
    /// before each step. The app itself isn't busy, and the menu opens at once.
    static let stopsDragging: Bool = {
        #if targetEnvironment(simulator)
        ProcessInfo.processInfo.environment["SCREENS_TEST_NO_DRAGGING"] != nil
        #else
        false
        #endif
    }()

    /// False when no test asked for one.
    static func open(in folder: ProjectFolder, _ model: DocumentModel) -> Bool {
        #if targetEnvironment(simulator)
        guard let path = ProcessInfo.processInfo.environment["SCREENS_TEST_PROJECT"] else { return false }
        // Each test starts as a new person would.
        for key in [PersonName.key, "screensListHeight"] { UserDefaults.standard.removeObject(forKey: key) }
        model.setTextBoxes(false)
        folder.pick(URL(filePath: path, directoryHint: .isDirectory), in: model)
        return true
        #else
        return false
        #endif
    }
}
