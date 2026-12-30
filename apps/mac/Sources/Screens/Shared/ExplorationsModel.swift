import Foundation

/// What stands in the way of making an exploration final, from the core's
/// `promote` with `check`.
struct PromotionCheck: Decodable {
    /// The production screen it would be.
    let screen: String
    let replaces: Bool
    /// The screen it replaces was changed since this copy of it was made.
    let replacedChanged: Bool
    let ready: Bool
    let diagnostics: [Diagnostic]
}

extension DocumentModel {
    /// "Exploration of Home", or "Exploration" for an idea with no final screen.
    func explorationTitle(_ screen: ProjectInfo.ScreenInfo) -> String {
        guard let of = finalScreen(of: screen) else { return "Exploration" }
        return "Exploration of \(of.name)"
    }

    /// The same for the open screen; nil when that is a production screen.
    var openExploration: String? { currentScreen.flatMap { $0.isExploration ? explorationTitle($0) : nil } }

    /// The production screen an exploration is about.
    func finalScreen(of screen: ProjectInfo.ScreenInfo) -> ProjectInfo.ScreenInfo? {
        screen.explores.flatMap { id in project?.screens.first { $0.id == id } }
    }

    /// Copies a screen to try an idea in, and opens the copy. The core names it.
    func exploreCopy(of id: String) {
        guard let core else { return }
        do {
            let made = try core.call(["cmd": "new_screen", "area": "exploration", "from": id])
            refreshProject()
            guard let new = made["id"] as? String, let screen = project?.screen(new) else { return }
            libraryItem = nil
            screenID = new
            announce("Created \(screen.name), \(explorationTitle(screen).lowercasedFirst)")
        } catch {
            report(error, "Couldn’t copy the screen")
        }
    }

    /// Opens an exploration and the sheet to promote it with.
    func startPromoting(_ id: String) {
        guard project?.screen(id)?.isExploration == true else { return }
        libraryItem = nil
        if screenID != id { screenID = id }
        promoting = id
    }

    func checkPromotion(_ id: String, asNew: Bool) throws -> PromotionCheck? {
        try core?.call(["cmd": "promote", "screen": id, "asNew": asNew, "check": true], as: PromotionCheck.self)
    }

    /// Makes an exploration final and opens the screen it is now. Returns
    /// whether it was done.
    func promote(_ id: String, asNew: Bool) -> Bool {
        guard let core else { return false }
        do {
            let name = project?.screen(id)?.name ?? id
            let reply = try core.call(["cmd": "promote", "screen": id, "asNew": asNew])
            let target = reply["screen"] as? String ?? id
            refreshProject()
            if screenID == target { reload() } else { screenID = target }
            let replaced = reply["replaced"] as? Bool == true
            announce(replaced ? "\(project?.screen(target)?.name ?? target) now has the design of \(name)" : "\(name) is now a production screen", afterSheet: true)
            return true
        } catch {
            report(error, "Couldn’t promote the exploration")
            return false
        }
    }

    /// When the open screen is gone, such as an exploration that was promoted
    /// or undone, opens the screen it was about, or else the first one.
    func leaveMissingScreen(_ before: ProjectInfo?) {
        guard let id = screenID, let project, project.screen(id) == nil else { return }
        let explored = before?.screen(id)?.explores.flatMap(project.screen)
        screenID = (explored ?? project.allScreens.first)?.id
    }
}
