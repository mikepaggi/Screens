import AppKit
import Combine
import Foundation

/// State for one open project window.
@MainActor
final class DocumentModel: ObservableObject {
    @Published private(set) var core: Core?
    @Published private(set) var project: ProjectInfo?
    @Published var screenID: String? {
        didSet {
            // Only real screens can be opened on the canvas.
            if let id = screenID, project?.screens.contains(where: { $0.id == id }) == false {
                screenID = oldValue
                return
            }
            if oldValue != screenID { selection = nil; reload(fit: true) }
        }
    }
    /// A component shown in the inspector (components are not drawn on the canvas yet).
    @Published var componentID: String?
    @Published private(set) var reply: ScreenReply?
    @Published var selection: String? {
        didSet {
            if oldValue != selection {
                if selection != nil { componentID = nil }
                announceSelection()
            }
        }
    }
    @Published var errorMessage: String?
    /// Bumped whenever the canvas must redraw.
    @Published private(set) var revision = 0
    /// Set by the canvas when it should fit the screen in view.
    @Published var fitRequest = 0

    private var timer: Timer?

    var selectedNode: DocNode? { selection.flatMap { reply?.screen.node($0) } }
    var selectedComponent: ProjectInfo.ComponentInfo? {
        componentID.flatMap { id in project?.components.first { $0.id == id } }
    }
    var errors: Int { reply?.diagnostics.filter(\.isError).count ?? 0 }
    var warnings: Int { (reply?.diagnostics.count ?? 0) - errors }

    func open(_ url: URL) {
        do {
            let core = try Core(path: url)
            self.core = core
            project = try core.call(["cmd": "project"], as: ProjectInfo.self)
            UserDefaults.standard.set(url.path, forKey: "lastProject")
            NSDocumentController.shared.noteNewRecentDocumentURL(url)
            screenID = project?.screens.first?.id
            reload(fit: true)
            startWatching()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    func reload(fit: Bool = false) {
        guard let core, let screenID else { reply = nil; return }
        do {
            reply = try core.call(["cmd": "screen", "screen": screenID], as: ScreenReply.self)
            if let sel = selection, reply?.screen.node(sel) == nil { selection = nil }
            revision += 1
            if fit { fitRequest += 1 }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// Agents, the CLI and git edit the same files; pick their changes up.
    private func startWatching() {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            Task { @MainActor in self?.pollForChanges() }
        }
    }

    private func pollForChanges() {
        guard let core else { return }
        guard let r = try? core.call(["cmd": "reload_if_changed"], as: ChangedReply.self), r.changed else { return }
        project = try? core.call(["cmd": "project"], as: ProjectInfo.self)
        if let id = screenID, project?.screens.contains(where: { $0.id == id }) != true {
            screenID = project?.screens.first?.id
        }
        reload()
    }

    // MARK: Editing

    func select(at point: CGPoint) {
        guard let core, let screenID else { return }
        selection = (try? core.call(["cmd": "hit", "screen": screenID, "x": point.x, "y": point.y], as: HitReply.self))?.node
    }

    /// Moves the selection by whole points. Nodes placed by auto layout refuse.
    func moveSelection(dx: Double, dy: Double) {
        guard let core, let screenID, let selection, dx != 0 || dy != 0 else { return }
        do {
            try core.call(["cmd": "move", "screen": screenID, "node": selection, "dx": dx, "dy": dy])
            reload()
        } catch {
            errorMessage = error.localizedDescription
            NSSound.beep()
        }
    }

    /// Sets a field on the selection (`nil` removes it).
    func set(_ field: String, _ value: Any?) {
        guard let core, let screenID, let selection else { return }
        do {
            try core.call(["cmd": "set", "screen": screenID, "node": selection, "field": field, "value": value ?? NSNull()])
            reload()
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// Tab order: the reading order VoiceOver uses.
    func selectNext(backwards: Bool = false) {
        guard let order = reply?.readingOrder.map(\.node), !order.isEmpty else { return }
        let ids = order.map { $0.components(separatedBy: "/").first ?? $0 }.reduce(into: [String]()) { acc, id in
            if acc.last != id { acc.append(id) }
        }
        guard let current = selection, let i = ids.firstIndex(of: current) else {
            selection = backwards ? ids.last : ids.first
            return
        }
        let next = (i + (backwards ? ids.count - 1 : 1)) % ids.count
        selection = ids[next]
    }

    func exportPNG(to url: URL) {
        guard let core, let screenID else { return }
        do {
            try core.call(["cmd": "export_png", "screen": screenID, "path": url.path, "scale": 2.0])
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func announceSelection() {
        guard let node = selectedNode else { return }
        let entry = reply?.readingOrder.first { $0.node == node.id }
        let role = entry?.role ?? node.kind
        let name = entry?.name ?? node.displayName
        let message = "Selected \(name), \(role)"
        NSAccessibility.post(
            element: NSApp.mainWindow as Any,
            notification: .announcementRequested,
            userInfo: [.announcement: message, .priority: NSAccessibilityPriorityLevel.high.rawValue]
        )
    }
}
