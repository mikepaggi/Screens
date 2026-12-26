import AppKit
import SwiftUI

// MARK: - Replies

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

extension String {
    var capitalizedFirst: String { prefix(1).uppercased() + dropFirst() }
}

extension OutsideReport {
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
        inUse || NSWorkspace.shared.isVoiceOverEnabled || NSWorkspace.shared.isSwitchControlEnabled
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
        hide()
    }

    private func fetch(budget: Int) -> OutsideReport? {
        try? model.core?.call(["cmd": "outside_changes", "budget": budget], as: OutsideReport.self)
    }

    private func show(_ reply: OutsideReport) {
        guard let group = reply.group else { return hide() }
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
            let shown: [String?] = model.showAll ? model.board.map(\.breakpoint) : [model.breakpoint]
            for bp in shown {
                var request: [String: Any] = ["cmd": "outside_layers", "group": group.id, "screen": screen, "modes": model.viewModes,
                                              "locale": model.viewLocale ?? NSNull()]
                if let bp { request["breakpoint"] = bp }
                if model.stateIsDesigned { request["state"] = model.state }
                var layers = (try? core.call(request, as: OutsideLayersReply.self))?.layers ?? []
                if bp == model.breakpoint, !layers.isEmpty {
                    // Follow layers the person has moved since.
                    let now = Dictionary(model.reply?.screen.flattened().map { ($0.0.id, $0.0.rect) } ?? [], uniquingKeysWith: { a, _ in a })
                    for i in layers.indices where layers[i].state != .removed {
                        if let rect = now[layers[i].id] { layers[i].rect = rect }
                    }
                }
                if !layers.isEmpty { new[bp ?? ""] = layers }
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
        guard let group = report?.group, present else { return }
        let step = 0.5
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
        if sinceUse >= Self.noteTime * (NSApp.isFullKeyboardAccessEnabled ? 3 : 1) { hide() }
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
        close()
        hide()
    }

    /// Undoes the whole group, unless more came in than the note says or the
    /// person has edited since.
    func undo() {
        guard let core = model.core, let report, let group = report.group else { return }
        do {
            try core.call(["cmd": "undo_outside", "group": group.id, "steps": group.steps])
            let what = report.shown.count == 1 ? " on \(report.shown[0].name)" : ""
            hide()
            model.showProjectFromDisk()
            model.announce("Undid the changes made outside the app\(what). \(group.steps == 1 ? "Redo" : "Redo \(group.steps) times") to bring them back.")
        } catch {
            problem = "Not undone: \(error.localizedDescription)."
            NSSound.beep()
            model.announce(problem ?? "")
            model.lookForChanges()
        }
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
            NSSound.beep()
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

// MARK: - Note

/// A short note over the canvas about outside changes, with Undo. It takes no
/// focus by itself, and sits at the side, where it hides little of the design.
struct OutsideNote: View {
    @ObservedObject var outside: OutsideChanges
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            if let report = outside.report {
                NoteBody(outside: outside, model: model, canvas: canvas, report: report)
                    .transition(reduceMotion ? .identity : .opacity)
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: outside.report != nil)
    }
}

private struct NoteBody: View {
    @ObservedObject var outside: OutsideChanges
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    let report: OutsideReport

    private enum Target: Hashable { case undo, dismiss, screen(String), more }
    @FocusState private var focus: Target?
    @State private var hovering = false
    @State private var expanded = false

    private static let few = 3

    /// Other screens are listed; so is the open one, to find its outlines again.
    private var rows: [OutsideReport.Screen] {
        let all = report.shown.sorted { a, b in a.id == model.screenID && b.id != model.screenID }
        if all.count == 1, all[0].id == model.screenID || all[0].id == nil { return [] }
        return expanded ? all : Array(all.prefix(Self.few))
    }
    private var hiddenRows: Int { rows.isEmpty ? 0 : report.shown.count - rows.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            // Large text needs the whole width, so the buttons go below it.
            let layout = TextSize.stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
            layout {
                VStack(alignment: .leading, spacing: 2) {
                    Text(report.headline).font(.ui(.headline))
                    Text(report.caption).font(.ui(.callout)).foregroundStyle(.secondary)
                    if let note = outside.problem ?? (report.group?.undoable == false ? "Undo your own edits first to undo these." : nil) {
                        Text(note).font(.ui(.callout)).foregroundStyle(.secondary)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine)
                if !TextSize.stacks { Spacer(minLength: 0) }
                HStack(spacing: 12) {
                    if report.group?.undoable == true {
                        NoteButton(label: "Undo", hint: "Undoes everything changed outside the app", focus: $focus, target: Target.undo, action: outside.undo) {
                            Text("Undo").fontWeight(.medium).padding(.horizontal, 10).frame(minHeight: 28)
                                .background(.quaternary, in: .capsule)
                        }
                    }
                    NoteButton(label: "Dismiss", hint: "Keeps the changes", focus: $focus, target: Target.dismiss, action: outside.dismiss) {
                        Image(systemName: "xmark").font(.ui(.body).weight(.medium)).frame(width: TextSize.scaled(28), height: TextSize.scaled(28))
                    }
                    .help("Keep the changes and close this note")
                }
            }
            if !rows.isEmpty {
                Divider()
                list
            }
        }
        .padding(.leading, 16)
        .padding([.trailing, .vertical], 10)
        .followsTextSize()
        // Less where a narrow canvas has no room for it.
        .frame(maxWidth: TextSize.panel(320, growth: 0.4))
        // Nearly opaque, as it has small text and a design behind it.
        .background(Color(nsColor: .windowBackgroundColor).opacity(0.92), in: .rect(cornerRadius: 20))
        .glassEffect(.regular, in: .rect(cornerRadius: 20))
        .onHover { hovering = $0 }
        .onKeyPress(.escape) { outside.dismiss(); return .handled }
        .onChange(of: hovering || focus != nil) { _, inUse in outside.inUse = inUse }
        .onChange(of: outside.wantsFocus, initial: true) { _, wanted in
            guard wanted else { return }
            DispatchQueue.main.async {
                if focus == nil { takeFocus() }
                outside.wantsFocus = false
            }
        }
        .onDisappear {
            // The keyboard goes back to the canvas, not nowhere.
            if focus != nil, let view = canvas.view { view.window?.makeFirstResponder(view) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Changes made outside the app")
    }

    private func takeFocus() { focus = report.group?.undoable == true ? .undo : .dismiss }

    private var list: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(rows, id: \.path) { screen in
                    let open = screen.id == model.screenID
                    if screen.id == nil {
                        row(screen, open: false).accessibilityElement(children: .combine)
                    } else {
                        NoteButton(label: "\(screen.name), \(detail(screen))", hint: open ? "Outlines the changes again" : "Opens the screen",
                                   focus: $focus, target: Target.screen(screen.path), action: { outside.go(to: screen) }) { row(screen, open: open) }
                    }
                }
                if hiddenRows > 0 {
                    NoteButton(label: "Show \(hiddenRows) more", hint: nil, focus: $focus, target: Target.more, action: { expanded = true }) {
                        Text("Show \(hiddenRows) More").foregroundStyle(.secondary).padding(.horizontal, 6).frame(minHeight: 24)
                    }
                }
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(maxHeight: 220)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func detail(_ screen: OutsideReport.Screen) -> String {
        [screen.kinds ?? screen.what, screen.place].compactMap { $0 }.joined(separator: " ")
    }

    private func row(_ screen: OutsideReport.Screen, open: Bool) -> some View {
        HStack(spacing: 8) {
            Text(screen.name).lineLimit(1)
            Text(open ? "\(detail(screen)) · open" : detail(screen)).foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 0)
            if !open, screen.id != nil { Image(systemName: "arrow.right").foregroundStyle(.secondary) }
        }
        .padding(.horizontal, 6)
        .frame(minHeight: 24)
    }
}

/// A button that takes the keyboard whether or not Keyboard Navigation is on
/// in System Settings, as the note would otherwise be out of reach.
private struct NoteButton<Target: Hashable, Face: View>: View {
    let label: String
    let hint: String?
    var focus: FocusState<Target?>.Binding
    let target: Target
    let action: () -> Void
    @ViewBuilder let face: Face
    @State private var hovering = false

    var body: some View {
        face
            .contentShape(.rect(cornerRadius: 14))
            .background(.primary.opacity(hovering ? 0.08 : 0), in: .rect(cornerRadius: 14))
            .onHover { hovering = $0 }
            .onTapGesture(perform: action)
            .contentShape(.focusEffect, .rect(cornerRadius: 14))
            .focusable()
            .focused(focus, equals: target)
            .onKeyPress(keys: [.return, .space]) { _ in action(); return .handled }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
            .accessibilityHint(hint ?? "")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(.default, action)
    }
}

// MARK: - Canvas

/// Outlines over the canvas for layers changed outside the app, drawn as in
/// the comparison with the last commit: added is solid with a plus, removed
/// dashed with a minus where the layer used to be, changed dotted with a
/// pencil, all on a white keyline so they show on any design.
final class OutsideOutlines: CALayer {
    private let keyline = CAShapeLayer()
    private var lines: [LayerState: CAShapeLayer] = [:]
    private var badges: [CALayer] = []
    /// The names of removed layers, whose place another layer may have now.
    private var names: [CATextLayer] = []
    private var pulse = 0
    private static let symbols: [LayerState: CGImage] = Dictionary(uniqueKeysWithValues: LayerState.allCases.compactMap { s in badge(s).map { (s, $0) } })
    /// More than this is a change to the whole screen, where badges would
    /// hide the design. The lines still tell the kinds apart.
    private static let mostBadges = 60
    private static let badgeSize: CGFloat = 16

    override init() {
        super.init()
        keyline.fillColor = nil
        keyline.strokeColor = NSColor.white.cgColor
        addSublayer(keyline)
        for state in LayerState.allCases {
            let line = CAShapeLayer()
            line.strokeColor = state.inkColor.cgColor
            // A removed layer leaves nothing to outline but its place.
            line.fillColor = state == .removed ? state.inkColor.withAlphaComponent(0.08).cgColor : nil
            line.lineDashPattern = state.dash.map { NSNumber(value: Double($0)) }
            lines[state] = line
            addSublayer(line)
        }
        opacity = 0
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `marks` are in view points, and `clear` is the part of the canvas
    /// that nothing covers. Call inside a transaction without actions.
    @MainActor
    func update(_ marks: [(rect: CGRect, state: LayerState, title: String)], visible: CGRect, clear: CGRect, scale: CGFloat) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let width: CGFloat = contrast ? 3 : 2
        let all = CGMutablePath()
        var paths = Dictionary(uniqueKeysWithValues: LayerState.allCases.map { ($0, CGMutablePath()) })
        let near = marks.filter { $0.rect.insetBy(dx: -20, dy: -20).intersects(visible) }
        for mark in near {
            let r = mark.rect.insetBy(dx: -2, dy: -2)
            all.addRect(r)
            paths[mark.state]?.addRect(r)
        }
        keyline.path = all
        keyline.lineWidth = width + (contrast ? 3 : 2)
        for (state, line) in lines {
            line.path = paths[state]
            line.lineWidth = width
        }
        paths = [:]
        let badged = marks.count > Self.mostBadges ? [] : near
        while badges.count < badged.count {
            let badge = CALayer()
            badges.append(badge)
            addSublayer(badge)
        }
        while badges.count > badged.count { badges.removeLast().removeFromSuperlayer() }
        let d = Self.badgeSize + 3
        for (badge, mark) in zip(badges, badged) {
            badge.contents = Self.symbols[mark.state]
            badge.contentsScale = scale
            badge.frame = CGRect(x: mark.rect.minX - 2 - d / 2, y: mark.rect.minY - 2 - d / 2, width: d, height: d)
        }
        let gone = badged.filter { $0.state == .removed }
        while names.count < gone.count {
            let name = CATextLayer()
            name.alignmentMode = .center
            name.truncationMode = .end
            name.foregroundColor = NSColor.white.cgColor
            name.backgroundColor = LayerState.removed.inkColor.cgColor
            name.cornerRadius = 4
            names.append(name)
            addSublayer(name)
        }
        while names.count > gone.count { names.removeLast().removeFromSuperlayer() }
        let font = NSFont.systemFont(ofSize: TextSize.canvas(11), weight: .medium), height = TextSize.canvas(16)
        for (name, mark) in zip(names, gone) {
            let text = "Removed: \(mark.title)"
            name.font = font
            name.fontSize = font.pointSize
            name.string = text
            name.contentsScale = scale
            let width = min((text as NSString).size(withAttributes: [.font: font]).width.rounded(.up) + 10, TextSize.canvas(220), max(clear.width - 8, 40))
            // Above the outline, beside its badge, and not under the inspector.
            let x = mark.rect.minX + d / 2 + 2
            name.frame = CGRect(x: x < clear.maxX ? max(min(x, clear.maxX - width - 4), clear.minX + 4) : x, y: mark.rect.minY - 4 - height, width: width, height: height)
        }
    }

    /// Fades the outlines in or out, pulsing twice when `pulse` is new. With
    /// Reduce Motion they just appear and go.
    func show(_ on: Bool, pulse new: Int) {
        let still = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        let was = opacity
        opacity = on ? 1 : 0
        if on, new != pulse {
            removeAllAnimations()
            if !still {
                let beat = CAKeyframeAnimation(keyPath: "opacity")
                beat.values = [0, 1, 0.3, 1, 0.3, 1]
                beat.duration = 2
                add(beat, forKey: "pulse")
            }
        } else if was != opacity, !still {
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = was
            fade.duration = 0.3
            removeAllAnimations()
            add(fade, forKey: "fade")
        }
        pulse = new
    }

    private static func badge(_ state: LayerState) -> CGImage? {
        let size = NSSize(width: badgeSize + 3, height: badgeSize + 3)
        let config = NSImage.SymbolConfiguration(pointSize: 9, weight: .bold).applying(.init(paletteColors: [.white]))
        guard let symbol = NSImage(systemSymbolName: state.symbol, accessibilityDescription: nil)?.withSymbolConfiguration(config) else { return nil }
        let image = NSImage(size: size, flipped: false) { r in
            NSColor.white.setFill()
            NSBezierPath(ovalIn: r).fill()
            state.inkColor.setFill()
            NSBezierPath(ovalIn: r.insetBy(dx: 1.5, dy: 1.5)).fill()
            symbol.draw(at: CGPoint(x: r.midX - symbol.size.width / 2, y: r.midY - symbol.size.height / 2), from: .zero, operation: .sourceOver, fraction: 1)
            return true
        }
        // Sharp on any display.
        var rect = NSRect(origin: .zero, size: size)
        let scaled = NSAffineTransform()
        scaled.scale(by: 3)
        return image.cgImage(forProposedRect: &rect, context: nil, hints: [.ctm: scaled])
    }
}
