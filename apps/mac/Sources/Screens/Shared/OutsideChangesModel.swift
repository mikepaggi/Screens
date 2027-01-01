import Combine
import Foundation

/// What was changed outside the app since the person last looked, from the
/// core's `outside_changes`. The app sees files change, not who changed them,
/// so nothing here says "agent".
struct OutsideReport: Decodable, Equatable {
    struct Group: Decodable, Equatable {
        let id: Int
        /// How many undo steps it is.
        let steps: Int
        let files: [String]
        /// False once the person has edited the project since.
        let undoable: Bool
    }
    struct Screen: Decodable, Equatable, Identifiable {
        struct Counts: Decodable, Equatable {
            let added: Int, changed: Int, removed: Int
            /// Layers that only made room for another change.
            let moved: Int
            var edited: Int { added + changed + removed }
        }
        struct Named: Decodable, Equatable { let title: String, state: LayerState }
        struct Layout: Decodable, Equatable { let breakpoint: String?, screenState: String?, state: String }
        /// Nil when there is nothing to open: deleted, or it can't be read.
        let id: String?
        let path: String
        let name: String
        let state: ScreenChange.State
        let different: Bool
        let layers: Counts
        let named: [Named]
        let fields: [String]
        let layouts: [Layout]
        let modes: [String: [String]]?
        /// Nothing shows in the modes the screen is set to.
        let onlyInModes: Bool
        let unreadable: Bool
    }
    let group: Group?
    let done: Bool
    let screens: [Screen]
}

/// A layer to outline on the canvas.
struct OutsideMark: Decodable, Equatable {
    let id: String
    let title: String
    let state: LayerState
    /// In its frame's points. For a removed layer, where it was.
    var rect: DocRect
}

private struct OutsideLayersReply: Decodable { let layers: [OutsideMark] }

// MARK: - Wording

private func layerCount(_ n: Int) -> String { "\(n) layer\(n == 1 ? "" : "s")" }

extension OutsideReport.Screen {
    /// "3 layers changed", "New screen".
    var what: String {
        if unreadable { return "Can’t be read" }
        switch state {
        case .added: return "New screen"
        case .deleted: return "Deleted"
        default: break
        }
        if !different { return "Looks the same" }
        if layers.edited > 0 { return "\(layerCount(layers.edited)) changed" }
        if layers.moved > 0 { return "\(layerCount(layers.moved)) moved or resized" }
        return fields.isEmpty ? "Changed" : "\(fields.sorted().map { $0.hasPrefix("modes.") ? "mode" : $0 }.joined(separator: ", ")) changed".capitalizedFirst
    }

    /// Which state, breakpoint or mode to look in, when it doesn't show in the base
    /// design as it is set: "at md", "in Dark".
    var place: String? {
        guard different, state != .added, state != .deleted else { return nil }
        if layouts.first?.state == "same", let layout = layouts.first(where: { $0.state != "same" }) {
            let bp = layout.breakpoint.map { "at \($0)" }
            return [layout.screenState.map { "in \(stateTitle($0))" }, bp].compactMap { $0 }.joined(separator: " ")
        }
        if onlyInModes, let modes {
            return "in \(modes.values.flatMap { $0 }.sorted().map(modeTitle).joined(separator: ", "))"
        }
        return nil
    }

    /// "2 changed, 1 added, 1 removed": only when there is more than one kind.
    var kinds: String? {
        let parts = [(layers.changed, "edited"), (layers.added, "added"), (layers.removed, "removed")]
            .filter { $0.0 > 0 }.map { "\($0.0) \($0.1)" }
        if parts.count > 1 || layers.edited > 0 && layers.changed == 0 { return parts.joined(separator: ", ") }
        return nil
    }
}

extension OutsideReport.Screen {
    /// What was done to it and where, for its row in the note.
    var detail: String { [kinds ?? what, place].compactMap { $0 }.joined(separator: " ") }
}

extension OutsideReport {
    /// The screens the note lists, and how many more there are. Other screens are
    /// listed; so is the open one, to find its outlines again.
    func rows(open: String?, expanded: Bool) -> (shown: [Screen], more: Int) {
        let all = shown.sorted { a, b in a.id == open && b.id != open }
        if all.count == 1, all[0].id == open || all[0].id == nil { return ([], 0) }
        let rows = expanded ? all : Array(all.prefix(3))
        return (rows, all.count - rows.count)
    }

    /// The screens worth naming: ones that look different or whose file came,
    /// went or broke.
    var shown: [Screen] { screens.filter { $0.different || $0.unreadable } }

    /// "3 layers changed on Home", "4 screens changed".
    var headline: String {
        guard let first = shown.first else { return "\(fileNames(group?.files ?? [])) changed" }
        if shown.count > 1 {
            return "\(shown.count) screens \(shown.allSatisfy { $0.state == .affected } ? "look different" : "changed")"
        }
        if first.unreadable { return "\(first.name) can’t be read" }
        switch first.state {
        case .added: return "\(first.name) was added"
        case .deleted: return "\(first.name) was deleted"
        default: return [first.what, "on \(first.name)", first.place].compactMap { $0 }.joined(separator: " ")
        }
    }

    /// Where it was done, and in which shared files: one edited token can
    /// change many screens.
    var caption: String {
        let shared = (group?.files ?? []).filter { !$0.hasPrefix("screens/") && !$0.hasPrefix("explorations/") }
        var text = "Outside the app"
        if !shown.isEmpty, !shared.isEmpty { text += ", in \(fileNames(shared))" }
        if shown.isEmpty { text += ". The design looks the same." }
        if shown.count == 1, let kinds = shown[0].kinds { text += ": \(kinds)" }
        return text
    }

    /// What VoiceOver says, once.
    var spoken: String {
        var parts = ["\(headline). \(caption)"]
        if shown.count > 1 {
            parts += shown.prefix(3).map { [$0.name, $0.kinds ?? $0.what, $0.place].compactMap { $0 }.joined(separator: " ") }
            if shown.count > 3 { parts.append("and \(shown.count - 3) more") }
        } else if let named = shown.first?.named, !named.isEmpty {
            parts.append(named.map { "\($0.title) \($0.state.rawValue)" }.joined(separator: ", "))
        }
        return parts.joined(separator: ". ")
    }
}

/// "base.tokens", "base.tokens and button", "5 files".
private func fileNames(_ files: [String]) -> String {
    let names = files.map { URL(fileURLWithPath: $0).deletingPathExtension().lastPathComponent }
    return names.count > 2 ? "\(names.count) files" : names.joined(separator: " and ")
}

// MARK: - Model

/// Shows what was changed outside the app, until the person has seen it.
///
/// Every outside change joins one group while the person is away or has not
/// had time to see it. The clocks below only run while the window is in front,
/// so work an agent does meanwhile is still there on return.
@MainActor
final class OutsideChanges: ObservableObject {
    /// What the note is about; nil when there is no note.
    @Published private(set) var report: OutsideReport?
    /// Layers to point out on the open screen, by breakpoint ("" for base).
    @Published private(set) var marks: [String: [OutsideMark]] = [:]
    /// Why Undo did nothing.
    @Published private(set) var problem: String?
    /// What was just undone, while it can be brought back from the note. Only
    /// for an app without a Redo command.
    @Published private(set) var undone: Undone?

    struct Undone: Equatable {
        let steps: Int
        /// " on Home", when it was one screen.
        let place: String
    }

    /// Set to move the keyboard to the note, which clears it. Nothing else
    /// does: a key meant for the canvas must not press Undo.
    @Published var wantsFocus = false

    /// Whether the outlines are up. They go before the note does.
    private(set) var outlined = false
    /// Bumped when the outlines should catch the eye again.
    private(set) var pulse = 0
    /// Set by the canvas, to draw the outlines without redrawing the design.
    var onChange: () -> Void = {}

    /// The window is in front.
    var present = false
    /// The pointer or the keyboard is on the note.
    var inUse = false {
        didSet { if inUse != oldValue, inUse, report != nil { outline(pulsing: false) } }
    }

    /// Seconds to wait for more changes before VoiceOver hears of them.
    private static let settled = 1.5
    private static let outlineTime = 4.0
    /// Seconds in front before the group counts as seen and the note goes.
    private static let noteTime = 10.0

    private unowned let model: DocumentModel
    private var comparing: Task<Void, Never>?
    private var announced: Int?
    private var closed = false
    private var sinceChange = 0.0, sinceUse = 0.0, sinceOutline = 0.0

    init(_ model: DocumentModel) { self.model = model }

    /// The note waits while it is in use, and for people who may need any
    /// amount of time to get to it.
    private var held: Bool {
        inUse || Host.needsUnlimitedTime
    }

    /// Compares what changed, a little at a time so the app stays usable, and
    /// shows it when done.
    func refresh() {
        comparing?.cancel()
        comparing = Task { [weak self] in
            while !Task.isCancelled {
                guard let self, let reply = fetch(budget: 8) else { return }
                if reply.done {
                    comparing = nil
                    show(reply)
                    return
                }
                try? await Task.sleep(for: .milliseconds(4))
            }
        }
    }

    /// After the open screen, breakpoint or the person's own edits changed.
    func documentChanged() {
        guard report != nil, comparing == nil, let reply = fetch(budget: 0), reply.done else { return }
        guard let group = reply.group else { return hide() }
        // More came in: `refresh` shows it, with new outlines.
        guard group.id == report?.group?.id, group.steps == report?.group?.steps else { return }
        if reply != report { report = reply }
        loadMarks()
    }

    func reset() {
        comparing?.cancel()
        comparing = nil
        undone = nil
        hide()
    }

    private func fetch(budget: Int) -> OutsideReport? {
        try? model.core?.call(["cmd": "outside_changes", "budget": budget], as: OutsideReport.self)
    }

    private func show(_ reply: OutsideReport) {
        guard let group = reply.group else { return hide() }
        undone = nil
        let more = group.id != report?.group?.id || group.steps != report?.group?.steps
        report = reply
        problem = nil
        loadMarks()
        guard more else { return }
        closed = false
        sinceChange = 0
        sinceUse = 0
        outline()
    }

    private func loadMarks() {
        var new: [String: [OutsideMark]] = [:]
        if let core = model.core, let group = report?.group, let screen = model.screenID {
            // By the frame each is in; see `BoardFrame.id`.
            let shown = model.showsBoard ? model.board.map { ($0.id, $0.screen, $0.breakpoint) } : [(model.breakpoint ?? "", screen, model.breakpoint)]
            for (frame, screen, bp) in shown {
                var request: [String: Any] = ["cmd": "outside_layers", "group": group.id, "screen": screen, "modes": model.viewModes,
                                              "locale": model.viewLocale ?? NSNull()]
                if let bp { request["breakpoint"] = bp }
                if model.stateIsDesigned { request["state"] = model.state }
                var layers = (try? core.call(request, as: OutsideLayersReply.self))?.layers ?? []
                if screen == model.screenID, bp == model.breakpoint, !layers.isEmpty {
                    // Follow layers the person has moved since.
                    let now = Dictionary(model.reply?.screen.flattened().map { ($0.0.id, $0.0.rect) } ?? [], uniquingKeysWith: { a, _ in a })
                    for i in layers.indices where layers[i].state != .removed {
                        if let rect = now[layers[i].id] { layers[i].rect = rect }
                    }
                }
                if !layers.isEmpty { new[frame] = layers }
            }
        }
        if new != marks { marks = new }
        onChange()
    }

    /// Outlines the changed layers for a few seconds.
    func outline(pulsing: Bool = true) {
        sinceOutline = 0
        outlined = true
        if pulsing { pulse += 1 }
        onChange()
    }

    /// Called twice a second.
    func tick() {
        let step = 0.5
        if undone != nil, present {
            sinceUse = held ? 0 : sinceUse + step
            if sinceUse >= Self.noteTime * (Host.needsMoreTime ? 3 : 1) { undone = nil }
        }
        guard let group = report?.group, present else { return }
        sinceChange += step
        if sinceChange >= Self.settled, announced != group.id, let report {
            announced = group.id
            model.announce("\(report.spoken). To review or undo, choose Show Outside Changes in the View menu.", priority: .medium)
        }
        if sinceChange >= Self.noteTime { close() }
        sinceOutline = inUse ? 0 : sinceOutline + step
        if outlined, sinceOutline >= Self.outlineTime {
            outlined = false
            onChange()
        }
        sinceUse = held ? 0 : sinceUse + step
        // Longer with Keyboard Navigation on, to tab to it. Show Outside
        // Changes also brings it back.
        if sinceUse >= Self.noteTime * (Host.needsMoreTime ? 3 : 1) { hide() }
    }

    /// The next outside change starts another group.
    private func close() {
        guard !closed, let group = report?.group else { return }
        closed = true
        _ = try? model.core?.call(["cmd": "close_outside", "group": group.id])
    }

    private func hide() {
        guard report != nil || !marks.isEmpty || outlined else { return }
        report = nil
        problem = nil
        marks = [:]
        outlined = false
        inUse = false
        wantsFocus = false
        onChange()
    }

    // MARK: Actions

    /// Keeps the changes. They are in the files already, so nothing is written.
    func dismiss() {
        undone = nil
        close()
        hide()
    }

    /// Undoes the whole group, unless more came in than the note says or the
    /// person has edited since. With `offersRedo`, the note stays to bring
    /// them back.
    func undo(offersRedo: Bool = false) {
        guard let core = model.core, let report, let group = report.group else { return }
        do {
            _ = try Host.write(core.root) { try core.call(["cmd": "undo_outside", "group": group.id, "steps": group.steps]) }
            let what = report.shown.count == 1 ? " on \(report.shown[0].name)" : ""
            hide()
            model.showProjectFromDisk()
            if offersRedo {
                undone = Undone(steps: group.steps, place: what)
                sinceUse = 0
            }
            let redo = offersRedo ? "Choose Redo" : group.steps == 1 ? "Redo" : "Redo \(group.steps) times"
            model.announce("Undid the changes made outside the app\(what). \(redo) to bring them back.")
        } catch {
            problem = "Not undone: \(error.localizedDescription)."
            Host.beep()
            model.announce(problem ?? "")
            model.lookForChanges()
        }
    }

    /// Brings back what `undo` took away.
    func redo() {
        guard let core = model.core, let undone else { return }
        self.undone = nil
        do {
            _ = try Host.write(core.root) { for _ in 0..<undone.steps { try core.call(["cmd": "redo"]) } }
            model.announce("Brought back the changes made outside the app\(undone.place)")
        } catch {
            model.report(error, "Couldn’t bring back the changes")
        }
        model.showProjectFromDisk()
    }

    /// Opens a screen where its changes show.
    func go(to screen: OutsideReport.Screen) {
        guard let id = screen.id else { return }
        model.showAllScreens = false
        if model.screenID != id { model.screenID = id }
        func changed(_ bp: String?) -> Bool { screen.layouts.contains { $0.breakpoint == bp && $0.state != "same" } }
        if !model.showAll, !changed(model.breakpoint), let first = screen.layouts.first(where: { $0.state != "same" }) {
            model.breakpoint = first.breakpoint
        }
        loadMarks()
        // Nothing to see as designed, such as a new color for dark mode.
        if marks.isEmpty, let (name, modes) = screen.modes?.min(by: { $0.key < $1.key }), let mode = modes.first {
            model.setViewMode(mode, of: name)
            loadMarks()
        }
        model.announce("\(screen.name), \(screen.what)")
        outline()
    }

    /// Shows the last changes again and moves the keyboard to them.
    func review() {
        if report == nil, let reply = fetch(budget: 1000), reply.group != nil {
            report = reply
            loadMarks()
        }
        guard report != nil else {
            Host.beep()
            model.announce("Nothing was changed outside the app")
            return
        }
        announced = report?.group?.id
        sinceUse = 0
        outline()
        wantsFocus = true
    }

    // MARK: Marks in the sidebar

    /// What happened to a layer in the list, while the note is up.
    func state(ofLayer id: String) -> LayerState? {
        marks[model.breakpoint ?? ""]?.first { $0.id == id }?.state
    }

    func state(ofScreen id: String) -> LayerState? {
        report?.shown.first { $0.id == id }.map { $0.state == .added ? .added : .changed }
    }
}
