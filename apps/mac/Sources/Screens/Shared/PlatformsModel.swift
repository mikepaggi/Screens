import Foundation

/// A platform as people know it: `ipados` is "iPad".
func platformTitle(_ platform: String) -> String {
    switch platform.lowercased() {
    case "ios": "iPhone"
    case "ipados": "iPad"
    case "macos": "Mac"
    case "watchos": "Apple Watch"
    case "tvos": "Apple TV"
    case "visionos": "Apple Vision Pro"
    default: modeTitle(platform)
    }
}

extension ProjectInfo {
    /// The production screens of a screen's view, one for each platform, in the
    /// project's order. Empty where there is only one, and for an exploration:
    /// it is an idea for one of them. The core's `board` shows the same ones.
    func platforms(of id: String) -> [ScreenInfo] {
        guard let screen = screen(id), !screen.isExploration, let view = screen.view else { return [] }
        var seen: Set<String> = []
        let all = screens.filter { $0.view == view && $0.platform.map { seen.insert($0).inserted } == true }
        return all.count > 1 && all.contains { $0.id == id } ? all : []
    }

    /// The screens that share a screen's row in the sidebar: with `combined`,
    /// its view's platforms in the same section, and otherwise itself.
    func row(of id: String, combined: Bool) -> [String] {
        guard combined else { return [id] }
        let section = screen(id)?.section
        let all = platforms(of: id).filter { $0.section == section }.map(\.id)
        return all.isEmpty ? [id] : all
    }

    /// What several platforms' screens are called together: the words their
    /// names start with, as "Main window" for "Main window, Mac" and "Main
    /// window, iPad", or else their view's id as words.
    func viewName(_ ids: [String]) -> String {
        let names = ids.compactMap { screen($0)?.name.split(separator: " ") }
        guard var shared = names.first, let first = ids.first.flatMap(screen) else { return "" }
        for name in names { shared = Array(zip(shared, name).prefix { $0.0.trimmed == $0.1.trimmed }.map(\.0)) }
        let title = shared.joined(separator: " ").trimmingCharacters(in: Self.betweenWords)
        return title.isEmpty ? modeTitle(first.view ?? first.name) : title
    }

    fileprivate static let betweenWords = CharacterSet(charactersIn: " ,:;-–—·/|([")
}

private extension Substring {
    /// Without what joins it to the next word, as in "window," or "window:".
    var trimmed: String { trimmingCharacters(in: ProjectInfo.betweenWords) }
}

/// One view on several platforms: its page switches between them, shows them all
/// to compare, or keeps small ones in a strip under the one being edited. An
/// edit stays on the platform it was made on.
extension DocumentModel {
    static let platformStripKey = "showPlatformStrip"
    static let combinesPlatformsKey = "combinePlatforms"
    private static let lastPlatformsKey = "lastPlatforms"

    /// The open view's platforms, or none when it has only one.
    var platforms: [ProjectInfo.ScreenInfo] { screenID.flatMap { project?.platforms(of: $0) } ?? [] }

    /// Every layout or platform is side by side, each in a frame of its own.
    var showsBoard: Bool { showAll || showAllPlatforms }

    /// Whether the strip is under the canvas: it is turned on, and the open
    /// view has platforms to show in it.
    var showsStrip: Bool { showsPlatformStrip && !showAllScreens && !platforms.isEmpty }

    func isActive(_ frame: BoardFrame) -> Bool { frame.screen == screenID && frame.breakpoint == breakpoint }

    /// The platform bar's single choice, by the screen's id. In All, the open
    /// screen still is the one that takes edits, marked on the canvas.
    enum CanvasPlatform: Hashable {
        case all
        case one(String)
    }

    var canvasPlatform: CanvasPlatform {
        get { showAllPlatforms ? .all : .one(screenID ?? "") }
        set {
            switch newValue {
            case .all: showAllPlatforms = true
            case .one(let id):
                guard showAllPlatforms else { return showPlatform(id) }
                quietly {
                    showPlatform(id)
                    showAllPlatforms = false
                }
                announce("Showing \(currentScreen.map(platformScreenTitle) ?? "one platform")")
            }
        }
    }

    /// Runs changes that VoiceOver should hear as one, or not at all.
    func quietly(_ change: () -> Void) {
        let before = switchingQuietly
        switchingQuietly = true
        change()
        switchingQuietly = before
    }

    /// Edits another platform of the open view, in the same state.
    func showPlatform(_ id: String) {
        guard id != screenID, platforms.contains(where: { $0.id == id }) else { return }
        switchingPlatforms = true
        quietly { screenID = id }
        switchingPlatforms = false
        if !switchingQuietly, let currentScreen { announce("Editing \(platformScreenTitle(currentScreen))") }
    }

    func stepPlatform(_ by: Int) {
        let all = platforms
        guard let at = all.firstIndex(where: { $0.id == screenID }), all.indices.contains(at + by) else { return Host.beep() }
        showPlatform(all[at + by].id)
    }

    /// "Home, iPad", or just the name when that already says the platform or
    /// the view has no other.
    func platformScreenTitle(_ screen: ProjectInfo.ScreenInfo) -> String {
        guard let platform = screen.platform.map(platformTitle), project?.platforms(of: screen.id).isEmpty == false,
              !screen.name.localizedCaseInsensitiveContains(platform) else { return screen.name }
        return "\(screen.name), \(platform)"
    }

    func setPlatformStrip(_ on: Bool) {
        guard on != showsPlatformStrip else { return }
        showsPlatformStrip = on
        UserDefaults.standard.set(on, forKey: Self.platformStripKey)
        announce(on ? "Showing the platform strip" : "Platform strip hidden")
    }

    func setCombinesPlatforms(_ on: Bool) {
        guard on != combinesPlatforms else { return }
        combinesPlatforms = on
        UserDefaults.standard.set(on, forKey: Self.combinesPlatformsKey)
        announce(on ? "One row for each view in the sidebar" : "One row for each platform in the sidebar")
    }

    // MARK: The sidebar's rows

    /// The screens a screen's row stands for, itself among them.
    func row(of id: String) -> [String] { project?.row(of: id, combined: combinesPlatforms) ?? [id] }

    /// The screen a row opens: the platform last worked on, or else the first.
    /// While a project opens, the open screen is still the last project's.
    func screen(openedBy id: String, opening: Bool = false) -> String {
        let row = row(of: id)
        guard row.count > 1, let project, let view = project.screen(id)?.view else { return id }
        if !opening, let screenID, row.contains(screenID) { return screenID }
        let last = lastPlatforms[view]
        return row.first { project.screen($0)?.platform == last } ?? row[0]
    }

    func openRow(_ id: String) {
        let opened = screen(openedBy: id), before = screenID
        openScreen(opened)
        // The row has the view's name, so say which platform it opened.
        if before != opened, row(of: id).count > 1, let platform = currentScreen?.platform {
            announce("Showing \(platformTitle(platform))", follows: true)
        }
    }

    /// The platform last worked on, by view, in this project. Kept in the app.
    private var lastPlatforms: [String: String] {
        let all = UserDefaults.standard.dictionary(forKey: Self.lastPlatformsKey) as? [String: [String: String]] ?? [:]
        return viewModesKey.flatMap { all[$0] } ?? [:]
    }

    func rememberPlatform() {
        guard let key = viewModesKey, let screen = currentScreen, let view = screen.view, let platform = screen.platform,
              !platforms.isEmpty, lastPlatforms[view] != platform else { return }
        var all = UserDefaults.standard.dictionary(forKey: Self.lastPlatformsKey) as? [String: [String: String]] ?? [:]
        all[key, default: [:]][view] = platform
        UserDefaults.standard.set(all, forKey: Self.lastPlatformsKey)
    }

    // MARK: The strip

    /// A small picture of a platform's screen as a PNG, in the state shown on
    /// the canvas if it has a look for that.
    func platformPicture(_ id: String, scale: Double) -> Data? {
        guard let core else { return nil }
        var request: [String: Any] = ["cmd": "render", "screen": id, "scale": scale, "modes": viewModes]
        if let viewLocale { request["locale"] = viewLocale }
        func draw(_ request: [String: Any]) -> Data? {
            (try? core.call(request, as: PictureReply.self)).flatMap { Data(base64Encoded: $0.png) }
        }
        if let state, let picture = draw(request.merging(["state": state]) { $1 }) { return picture }
        return draw(request)
    }

    private struct PictureReply: Decodable { let png: String }
}
