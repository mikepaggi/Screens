import AppKit
import SwiftUI

// MARK: - Replies

/// A screen that changed or looks different since the last commit, from the
/// core's `git_screens`.
struct ScreenChange: Decodable, Identifiable, Equatable {
    enum State: String, Decodable { case added, deleted, renamed, modified, affected }
    struct Counts: Decodable, Equatable { let added: Int, changed: Int, removed: Int }
    let path: String
    let oldPath: String?
    let name: String
    let state: State
    let layers: Counts
    /// False when the file changed but nothing in the design did.
    let different: Bool
    /// Changed files other than its own that can change how it looks.
    let causes: [String]
    /// Token modes with changes that don't show in the modes the screen is
    /// set to, by collection.
    let modes: [String: [String]]?
    var id: String { path }

    var stateTitle: String {
        switch state {
        case .added: "New screen"
        case .deleted: "Deleted screen"
        case .renamed: "Renamed"
        case .modified: "Modified"
        case .affected: "Looks different"
        }
    }
}

struct ScreensReply: Decodable { let screens: [ScreenChange] }

/// Which look of a screen: at a breakpoint, in a state, or both.
struct LayoutPlace: Hashable {
    var breakpoint: String?
    var state: String?

    /// For a `git_compare` or `git_render`.
    var request: [String: Any] {
        var out: [String: Any] = [:]
        if let breakpoint { out["breakpoint"] = breakpoint }
        if let state { out["state"] = state }
        return out
    }

    /// In the middle of a sentence: "the base design", "md", "Error at md".
    var name: String {
        guard let state else { return breakpoint ?? "the base design" }
        return breakpoint.map { "\(stateTitle(state)) at \($0)" } ?? stateTitle(state)
    }
}

/// One screen at the last commit and now, or on both sides of a conflicting
/// pull, from the core's `git_compare`.
struct Comparison: Decodable {
    struct Layout: Decodable, Hashable {
        enum State: String, Decodable { case added, removed, changed, same }
        let breakpoint: String?
        let minWidth: Double?
        let screenState: String?
        let state: State

        /// Which layout it is.
        var place: LayoutPlace { LayoutPlace(breakpoint: breakpoint, state: screenState) }

        /// "md, 768 pt and wider: changed".
        var title: String {
            let width = breakpoint.map { bp in minWidth.map { "\(bp), \(formatted($0)) pt and wider" } ?? bp }
            let name = screenState.map { state in width.map { "\(stateTitle(state)) at \($0)" } ?? stateTitle(state) } ?? width ?? "Base design"
            return switch state {
            case .added: "\(name): new"
            case .removed: "\(name): removed"
            case .changed: "\(name): changed"
            case .same: "\(name): same"
            }
        }
    }
    struct Version: Decodable {
        let width: Double
        let height: Double
        let error: String?
        let unreadable: [String]
        var size: CGSize { CGSize(width: width, height: height) }
    }
    let commit: String?
    let screen: ScreenChange
    let layouts: [Layout]
    let breakpoint: String?
    let screenState: String?
    var place: LayoutPlace { LayoutPlace(breakpoint: breakpoint, state: screenState) }
    /// What the picker for `layouts` is called.
    var layoutsTitle: String { layouts.contains { $0.screenState != nil } ? "Layout" : "Breakpoint" }
    /// The mode of every collection, for layers that don't set one.
    let modes: [String: String]?
    let before: Version?
    let after: Version?
    let fields: [FieldChange]
    let layers: [LayerChange]
}

struct FieldChange: Decodable, Hashable {
    let field: String
    let before: String?
    let after: String?

    var name: String {
        // `spans.terms.style.color` as "Text color of terms".
        let parts = field.split(separator: ".", maxSplits: 2).map(String.init)
        if parts.count > 1, parts[0] == "spans" {
            guard parts.count > 2 else { return "Styled words, \(parts[1])" }
            return "\(FieldChange(field: parts[2], before: nil, after: nil).name) of \(parts[1])"
        }
        return switch field {
        case "style.fontFamily": "Font"
        case "style.fontSize": "Font size"
        case "style.fontWeight": "Font weight"
        case "style.fontStyle": "Font style"
        case "style.lineHeight": "Line height"
        case "style.color": "Text color"
        case "style.align": "Text alignment"
        case "style.underline": "Underline"
        case "strokeWidth": "Stroke width"
        case "outline.color": "Outline"
        case "outline.width": "Outline width"
        case "outline.offset": "Outline offset"
        case "states": "States shown"
        case "radius": "Corner radius"
        case "clip": "Clips content"
        case "mirror": "Mirror right to left"
        case "src": "Image file"
        case "image": "Image"
        case "d": "Shape"
        case "fillRule": "Fill rule"
        case "strokeCap": "Line ends"
        case "strokeJoin": "Line corners"
        case "parent": "Inside"
        case "order", "childOrder": "Layer order"
        case _ where field.hasPrefix("breakpoints."): "Breakpoint \(field.dropFirst(12))"
        case "layout.wrap": "Wrap"
        case _ where field.hasPrefix("modes."): modeTitle(String(field.dropFirst(6)))
        case "a11y.role": "Role"
        case "a11y.label": "Accessibility label"
        case "a11y.hint": "Accessibility hint"
        case "a11y.hidden": "Hidden from VoiceOver"
        case "a11y.level": "Heading level"
        case "a11y.order": "Reading order"
        default: field.prefix(1).uppercased() + field.dropFirst()
        }
    }

    /// "Fill: #ffffff → #000000".
    var summary: String {
        if field == "d" { return "The path’s shape changed" }
        return field == "image" ? "The image file changed" : "\(name): \(before ?? "none") → \(after ?? "none")"
    }

    var spoken: String {
        if field == "d" { return "the path’s shape changed" }
        return field == "image" ? "the image file changed" : "\(name) from \(before ?? "none") to \(after ?? "none")"
    }
}

struct LayerChange: Decodable, Identifiable {
    typealias State = LayerState
    let id: String
    let title: String
    let component: String?
    let state: State
    let before: DocRect?
    let after: DocRect?
    let contains: Int
    let hidden: Bool
    let layoutOnly: Bool
    let fields: [FieldChange]

    /// What happened besides the fields: "Hidden, with 3 layers inside".
    var note: String? {
        var parts: [String] = []
        if hidden { parts.append(state == .added ? "Was hidden, now shown" : "Still in the file, now hidden") }
        if contains > 0 { parts.append("With \(contains) layer\(contains == 1 ? "" : "s") inside") }
        return parts.isEmpty ? nil : parts.joined(separator: ". ")
    }
}

private struct RenderReply: Decodable { let png: String }
private struct DiffReply: Decodable { let diff: String }

// MARK: - Model

/// What the comparison sheet opens on: a changed file or an affected screen.
struct CompareTarget: Identifiable {
    let path: String
    var id: String { path }
}

extension DocumentModel {
    /// Opens the comparison with the last commit, in place of the popover.
    func compare(_ path: String) {
        showingGit = false
        comparing = CompareTarget(path: path)
    }

    /// The screen to compare for a changed file. A rename git only sees once
    /// it is staged is listed as two files, and both open the one screen.
    func screenChange(for path: String) -> ScreenChange? {
        gitScreens.first { $0.path == path } ?? gitScreens.first { $0.oldPath == path }
    }

    /// Screens whose own file did not change but that look different.
    var affectedScreens: [ScreenChange] { gitScreens.filter { $0.state == .affected } }

    /// "Button component, Tokens base".
    func causesTitle(_ screen: ScreenChange) -> String {
        screen.causes.map { path in
            git?.changes.first { $0.path == path }.map(gitSpokenTitle) ?? path
        }.joined(separator: ", ")
    }
}

/// Two commits to compare, in place of the last commit and now.
struct CommitRange {
    /// Full hashes, as the core takes them.
    let before: String, after: String
    var titles = (before: "Before", after: "After")
    let captions: (before: String, after: String)

    var request: [String: String] { ["before": before, "after": after] }
}

/// What two commits have different, from the core's `git_screens`.
struct RangeChanges: Decodable {
    let screens: [ScreenChange]
    let files: [GitStatus.Change]
    /// Changed files in the repo that aren't part of the project.
    let others: Int
}

// MARK: - Sheet

extension View {
    /// A sheet for comparing designs: most of the window it opens over, and
    /// at least the room its panes need. Large text takes more of the window.
    func wideSheet() -> some View { modifier(WideSheet()) }
}

private struct WideSheet: ViewModifier {
    /// As it was when the sheet opened, while the window was still the main one.
    @State private var window = NSApp.mainWindow?.frame.size ?? CGSize(width: 1000, height: 600)

    func body(content: Content) -> some View {
        let margin = TextSize.stacks ? CGSize(width: 30, height: 60) : CGSize(width: 100, height: 100)
        content
            .followsTextSize()
            .frame(width: min(max(window.width - margin.width, 900), 1600), height: min(max(window.height - margin.height, 500), 1100))
    }
}

/// The comparison with the last commit, opened from the changes popover.
struct CompareSheet: View {
    @ObservedObject var model: DocumentModel
    let path: String
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        CompareBrowser(model: model, path: path, done: { dismiss() })
            .wideSheet()
    }
}

/// Pickers and then a switch: in one row with the switch at the end, or with
/// the switch below them, or, beside the pull request list, all in a column.
///
/// Goes by the width alone and has one of each control. `ViewThatFits` makes
/// them again for every arrangement it tries, and in this sheet macOS 26 never
/// finished doing that.
private struct DesignBarLayout: Layout {
    private let spacing: CGFloat = 10, rowSpacing: CGFloat = 6

    /// Which subviews go in each row.
    private func rows(_ sizes: [CGSize], width: CGFloat) -> [Range<Int>] {
        let all = sizes.indices, pickers = all.dropLast()
        func fits(_ row: Range<Int>) -> Bool {
            sizes[row].reduce(0) { $0 + $1.width } + spacing * CGFloat(max(row.count - 1, 0)) <= width
        }
        if pickers.isEmpty || fits(all) { return [all] }
        return fits(pickers) ? [pickers, pickers.endIndex..<all.endIndex] : all.map { $0..<$0 + 1 }
    }

    private func height(_ row: Range<Int>, _ sizes: [CGSize]) -> CGFloat { sizes[row].map(\.height).max() ?? 0 }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let rows = rows(sizes, width: proposal.width ?? .infinity)
        let widest = rows.map { sizes[$0].reduce(0) { $0 + $1.width } + spacing * CGFloat($0.count - 1) }.max() ?? 0
        let width = proposal.width.flatMap { $0.isFinite ? $0 : nil } ?? widest
        return CGSize(width: width, height: rows.reduce(0) { $0 + height($1, sizes) } + rowSpacing * CGFloat(max(rows.count - 1, 0)))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let rows = rows(sizes, width: bounds.width)
        var y = bounds.minY
        for row in rows {
            let height = height(row, sizes)
            var x = bounds.minX
            for i in row {
                // The switch goes to the end of a row it shares.
                if i == sizes.count - 1, row.count > 1 { x = bounds.maxX - sizes[i].width }
                subviews[i].place(at: CGPoint(x: x, y: y + height / 2), anchor: .leading, proposal: ProposedViewSize(sizes[i]))
                x += sizes[i].width + spacing
            }
            y += height + rowSpacing
        }
    }
}

/// A changed screen before and after, with the layers that differ, or a
/// changed file's JSON diff, and a menu of the other changes.
///
/// Git can be slow, so all of it is read in the background (`GitReader`).
struct CompareBrowser: View {
    @ObservedObject var model: DocumentModel
    @State var path: String
    /// Nil compares with the last commit.
    var range: CommitRange?
    var changes: RangeChanges?
    /// Shows a Done button.
    var done: (() -> Void)?
    /// Whether the layers get the keyboard when a change opens.
    var takesFocus = true

    private enum Mode: String, CaseIterable, Identifiable {
        case visual = "Design", json = "JSON"
        var id: Self { self }
    }
    @State private var mode = Mode.visual
    @State private var comparison: Comparison?
    @State private var failure: String?
    @State private var place = LayoutPlace()
    /// Token modes to compare in, instead of the ones each version is set to.
    @State private var modes: [String: String] = [:]
    @State private var selection: String?
    @State private var loading: Task<Void, Never>?
    /// Says that it is loading once that takes a while.
    @State private var timer: Task<Void, Error>?
    @State private var slow = false
    /// Whether what is loading opens another change.
    @State private var opening = false
    /// What `comparison` is of.
    @State private var shown: Key?
    private struct Key: Equatable { let path: String, place: LayoutPlace, modes: [String: String] }
    private var key: Key { Key(path: path, place: place, modes: modes) }

    @AppStorage("compareHighlights") private var highlights = true

    /// One thing to review. Screens come first, as the sidebar orders them.
    private struct Item: Identifiable {
        let path: String
        let title: String
        var id: String { path }
    }

    private var items: [Item] {
        let screens = (changes?.screens ?? model.gitScreens).map { Item(path: $0.path, title: $0.name) }
        let files = files
            .filter { screen(for: $0.path) == nil }
            .map { Item(path: $0.path, title: model.gitSpokenTitle($0)) }
        return screens + files
    }

    private var files: [GitStatus.Change] { changes?.files ?? model.git?.changes ?? [] }

    private func screen(for path: String) -> ScreenChange? {
        guard let changes else { return model.screenChange(for: path) }
        return changes.screens.first { $0.path == path } ?? changes.screens.first { $0.oldPath == path }
    }

    /// Only screens have a design to show.
    private var isScreen: Bool { comparison != nil }

    var body: some View {
        VStack(spacing: 0) {
            header.padding(12)
            Divider()
            if let failure {
                message("Can’t compare", failure, symbol: "exclamationmark.triangle")
            } else if let comparison, mode == .visual {
                HStack(spacing: 0) {
                    VStack(spacing: 0) {
                        designBar(comparison).padding(.horizontal, 12).padding(.vertical, 8)
                        Divider()
                        ComparePanes(model: model, comparison: comparison, modes: modes, highlights: highlights, selection: $selection, range: range)
                    }
                    Divider()
                    LayerChangeList(comparison: comparison, selection: $selection, takesFocus: takesFocus)
                        .frame(width: TextSize.panel(290, growth: 0.15))
                }
            } else if comparison == nil, loading != nil {
                Group { if slow { SlowNote("Comparing…") } else { Color.clear } }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else {
                JSONChanges(model: model, path: path, screen: comparison?.screen, range: range)
            }
        }
        .onAppear { load(fresh: true) }
        .onChange(of: path) { load(fresh: true) }
        .onChange(of: place) { loadOther() }
        .onChange(of: modes) { loadOther() }
        .onDisappear(perform: stop)
        // Edits, an agent's included, and commits made while this is open.
        // Two commits stay as they are.
        .onChange(of: model.revision) { if range == nil { load() } }
        .onChange(of: model.git) { if range == nil { load() } }
    }

    private var header: some View {
        HStack(spacing: 10) {
            ControlGroup {
                Button { step(-1) } label: { Label("Previous Change", systemImage: "chevron.left") }
                    .keyboardShortcut("[")
                    .help("Previous change (⌘[)")
                    .disabled(items.first?.path == path)
                Button { step(1) } label: { Label("Next Change", systemImage: "chevron.right") }
                    .keyboardShortcut("]")
                    .help("Next change (⌘])")
                    .disabled(items.last?.path == path)
            }
            .labelStyle(.iconOnly)
            .fixedSize()
            SizedPicker("Change to review", selection: $path, value: items.first { $0.path == path }?.title ?? comparison?.screen.name ?? path) {
                ForEach(items) { Text($0.title).tag($0.path) }
                // Committed or put back while this is open.
                if !items.contains(where: { $0.path == path }) {
                    Text(comparison?.screen.name ?? path).tag(path)
                }
            }
            .labelsHidden()
            .fixedSize()
            if let comparison {
                Text(summary(comparison))
                    .foregroundStyle(.secondary)
                    .font(TextSize.stacks ? .ui(.callout) : .ui())
                    .lineLimit(TextSize.stacks ? 2 : 1)
            }
            if slow, comparison != nil { SlowNote("Updating…") }
            Spacer(minLength: 8)
            if isScreen {
                NeutralTabs(label: "Show changes as", tabs: Mode.allCases, title: \.rawValue, selection: $mode, accented: true)
                    .fixedSize()
            }
            if let done {
                Button("Done", action: done)
                    .keyboardShortcut(.cancelAction)
                    .sizedButtons()
            }
        }
    }

    /// What the design view shows: which breakpoint, and the outlines.
    private func designBar(_ comparison: Comparison) -> some View {
        Group {
            if TextSize.scale > 1 {
                // Rows of large text would leave no room for the design.
                viewMenu(comparison)
            } else {
                DesignBarLayout {
                    layoutPickers(comparison)
                    outlineToggle
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .controlSize(TextSize.control(.small))
    }

    /// The same choices in one menu.
    private func viewMenu(_ comparison: Comparison) -> some View {
        let chosen = [comparison.layouts.count > 1 ? place == LayoutPlace() ? "Base design" : place.name : nil].compactMap { $0 }
            + model.collections.compactMap { modes[$0.name].map(modeTitle) }
        let title = chosen.isEmpty ? "As designed" : chosen.joined(separator: ", ")
        return Menu {
            Group { layoutPickers(comparison) }.pickerStyle(.menu)
            Divider()
            outlineToggle
        } label: {
            Text(title).font(.ui()).lineLimit(1)
        }
        .fixedSize(horizontal: false, vertical: true)
        .accessibilityLabel("Show")
        .accessibilityValue(title)
    }

    private func layoutTitle(_ comparison: Comparison) -> String {
        comparison.layouts.first { $0.place == place }?.title ?? "Base design"
    }

    private var outlineToggle: some View {
        Toggle("Outline Changes", isOn: $highlights)
            .help("Outline the layers that are different")
    }

    @ViewBuilder
    private func layoutPickers(_ comparison: Comparison) -> some View {
        if comparison.layouts.count > 1 {
            SizedPicker(comparison.layoutsTitle, selection: $place, value: layoutTitle(comparison)) {
                ForEach(comparison.layouts, id: \.self) { Text($0.title).tag($0.place) }
            }
            .fixedSize()
        }
        ForEach(model.collections) { c in
            let title = { (mode: String) in
                comparison.screen.modes?[c.name]?.contains(mode) == true ? "\(modeTitle(mode)): changed" : modeTitle(mode)
            }
            SizedPicker(c.title, selection: Binding(
                get: { modes[c.name] ?? "" }, set: { modes[c.name] = $0.isEmpty ? nil : $0 }),
                value: modes[c.name].map(title) ?? "As designed") {
                Text("As designed").tag("")
                ForEach(c.modes, id: \.self) { Text(title($0)).tag($0) }
            }
            .fixedSize()
        }
    }

    /// "Modified · 2 changed, 1 added", for the layout shown.
    private func summary(_ c: Comparison) -> String {
        let counts = [("changed", LayerChange.State.changed), ("added", .added), ("removed", .removed)].compactMap { word, state in
            let n = c.layers.filter { $0.state == state }.count
            return n == 0 ? nil : "\(n) \(word)"
        }
        return ([c.screen.stateTitle] + (counts.isEmpty ? [] : [counts.joined(separator: ", ")])).joined(separator: " · ")
    }

    private func step(_ by: Int) {
        guard let i = items.firstIndex(where: { $0.path == path }), items.indices.contains(i + by) else { return }
        path = items[i + by].path
    }

    private func stop() {
        loading?.cancel()
        loading = nil
        timer?.cancel()
        slow = false
    }

    /// Loads another layout or mode, unless loading just picked it.
    private func loadOther() {
        if !opening, shown == key { stop() } else if shown != key { load() }
    }

    /// `fresh` starts on another change: its first layout that is different.
    private func load(fresh: Bool = false) {
        guard let reader = model.gitReader else { return }
        stop()
        if fresh {
            opening = true
            selection = nil
            modes = [:]
        }
        // A mode can be renamed while this is open.
        let valid = modes.filter { name, mode in model.collections.contains { $0.name == name && $0.modes.contains(mode) } }
        if valid != modes { modes = valid }
        // A changed component or token file has no design of its own.
        let isFile = screen(for: path) == nil && files.contains { $0.path == self.path && $0.kind != .screen }
        guard !isFile else {
            opening = false
            comparison = nil
            shown = nil
            failure = nil
            return
        }
        let path = path, range = range, fresh = opening
        func compared(_ place: LayoutPlace, _ modes: [String: String]) async throws -> Comparison {
            var request: [String: Any] = ["cmd": "git_compare", "path": path, "modes": modes]
            request.merge(place.request) { $1 }
            if let range { request["commits"] = range.request }
            return try await reader.call(request, as: Comparison.self)
        }
        timer = Task {
            try await Task.sleep(for: .milliseconds(500))
            slow = true
            if fresh {
                // The last one is of something else.
                comparison = nil
                failure = nil
                model.announce("Comparing")
            }
        }
        loading = Task {
            var place = place, modes = modes
            let result: Result<Comparison, Error>
            do {
                var new: Comparison
                if fresh {
                    new = try await compared(LayoutPlace(), modes)
                    place = new.layouts.first { $0.state != .same }?.place ?? LayoutPlace()
                    if place != LayoutPlace() { new = try await compared(place, modes) }
                    // Start in a mode with changes when there is nothing to see
                    // as designed, such as a new color for dark mode.
                    if new.fields.isEmpty, new.layers.isEmpty,
                       let (name, changed) = (new.screen.modes ?? [:]).min(by: { $0.key < $1.key }), let mode = changed.first {
                        modes = [name: mode]
                        new = try await compared(place, modes)
                    }
                } else {
                    do { new = try await compared(place, modes) } catch {
                        // The layout is gone from both versions.
                        new = try await compared(LayoutPlace(), modes)
                        place = LayoutPlace()
                    }
                }
                result = .success(new)
            } catch {
                result = .failure(error)
            }
            // Something else is loading, or this is closed.
            guard !Task.isCancelled else { return }
            stop()
            opening = false
            switch result {
            case .success(let new):
                let before = comparison.map(summary)
                shown = Key(path: path, place: place, modes: modes)
                self.place = place
                self.modes = modes
                comparison = new
                failure = nil
                if let selection, !new.layers.contains(where: { $0.id == selection }) { self.selection = nil }
                let now = summary(new)
                if fresh || now != before { model.announce("\(new.screen.name), \(now)") }
            case .failure(let error):
                comparison = nil
                shown = nil
                failure = error.localizedDescription
            }
        }
    }

    private func message(_ title: String, _ text: String, symbol: String) -> some View {
        SizedUnavailableView(title, systemImage: symbol, text: text)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Says that something is being read from git, which takes a while.
struct SlowNote: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        HStack(spacing: 8) {
            ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true)
            Text(text).font(.ui()).foregroundStyle(.secondary).fixedSize()
        }
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Before and after

/// Both versions at one scale, in one scroll view, so they stay lined up.
struct ComparePanes: View {
    @ObservedObject var model: DocumentModel
    let comparison: Comparison
    let modes: [String: String]
    let highlights: Bool
    @Binding var selection: String?
    /// Nil compares with the last commit.
    var range: CommitRange?
    /// Set to show the two sides of a pull, mine as `before`.
    var conflict: ConflictPanes?
    /// Nil fits both versions in the sheet.
    @State private var zoom: CGFloat?
    @State private var images: [String: NSImage] = [:]
    /// What the images are of, whatever their size and version.
    @State private var drawn: Subject?
    private struct Subject: Equatable { let path: String, place: LayoutPlace, modes: [String: String] }
    @Environment(\.displayScale) private var displayScale

    private static let gap: CGFloat = 32
    private var headingHeight: CGFloat { TextSize.scaled(44) }

    /// What the two images depend on.
    private struct RenderKey: Equatable {
        let path: String, place: LayoutPlace, modes: [String: String], scale: CGFloat, commit: String?, range: [String: String]?, revision: Int, git: GitStatus?
    }

    var body: some View {
        GeometryReader { geo in
            let scale = zoom ?? fit(in: geo.size)
            ScrollView([.horizontal, .vertical]) {
                HStack(alignment: .top, spacing: Self.gap) {
                    pane("before", comparison.before, scale: scale)
                    pane("after", comparison.after, scale: scale)
                }
                .padding(Self.gap)
                .frame(minWidth: geo.size.width, minHeight: geo.size.height)
            }
            .modifier(KeyboardScrolling(target: selectionCenter(scale: scale), targetID: selection))
            .background(Color(nsColor: .underPageBackgroundColor))
            .overlay(alignment: .bottomTrailing) { zoomControl(scale).padding(12) }
            .task(id: RenderKey(path: comparison.screen.path, place: comparison.place, modes: modes, scale: scale * displayScale,
                                commit: comparison.commit, range: range?.request,
                                // Two commits stay as they are.
                                revision: range == nil ? model.revision : 0, git: range == nil ? model.git : nil)) {
                // Waits out a resize or a run of zoom steps. The last images
                // stay up meanwhile, stretched to size.
                if !images.isEmpty { try? await Task.sleep(for: .milliseconds(80)) }
                if !Task.isCancelled { await render(scale: scale * displayScale) }
            }
        }
        .onChange(of: comparison.screen.path) { zoom = nil }
    }

    private var largest: CGSize {
        let sizes = [comparison.before, comparison.after].compactMap { $0?.size }
        return CGSize(width: max(sizes.map(\.width).max() ?? 0, 1), height: max(sizes.map(\.height).max() ?? 0, 1))
    }

    /// A version that can't be drawn takes as much room as the other.
    private func size(_ version: Comparison.Version?) -> CGSize {
        guard let version, version.error == nil else { return largest.width > 1 ? largest : CGSize(width: 390, height: 600) }
        return version.size
    }

    private func fit(in area: CGSize) -> CGFloat {
        let (b, a) = (size(comparison.before), size(comparison.after))
        let width = (area.width - 3 * Self.gap) / (b.width + a.width)
        let height = (area.height - 2 * Self.gap - headingHeight) / max(b.height, a.height)
        return min(max(min(width, height), 0.05), 1)
    }

    private func render(scale: CGFloat) async {
        guard let reader = model.gitReader else { return }
        let subject = Subject(path: comparison.screen.path, place: comparison.place, modes: modes)
        // Images of something else don't stay up for long.
        let clear = Task {
            try await Task.sleep(for: .milliseconds(300))
            if drawn != subject { images = [:] }
        }
        defer { clear.cancel() }
        var new: [String: NSImage] = [:]
        for (name, version) in [("before", comparison.before), ("after", comparison.after)] {
            guard let version, version.error == nil else { continue }
            // Big enough to read at any zoom without a huge image.
            let capped = min(scale, 6000 / max(version.width, version.height, 1))
            var request: [String: Any] = ["cmd": "git_render", "path": comparison.screen.path, "version": name, "scale": capped, "modes": modes]
            request.merge(comparison.place.request) { $1 }
            if let range { request["commits"] = range.request }
            let reply = try? await reader.call(request, as: RenderReply.self)
            guard !Task.isCancelled else { return }
            new[name] = reply.flatMap { Data(base64Encoded: $0.png) }.flatMap(NSImage.init(data:))
        }
        images = new
        drawn = subject
    }

    private func marks(_ name: String) -> [LayerChange] {
        comparison.layers.filter { layer in
            guard (name == "before" ? layer.before : layer.after) != nil else { return false }
            // Only what there is to choose; the other differences are merged.
            if let conflict { return conflict.picks[layer.id] != nil }
            // Layers that only made room are outlined when picked.
            return layer.id == selection || (highlights && !layer.layoutOnly)
        }
    }

    @ViewBuilder
    private func pane(_ name: String, _ version: Comparison.Version?, scale: CGFloat) -> some View {
        let isBefore = name == "before"
        let size = size(version), shown = CGSize(width: size.width * scale, height: size.height * scale)
        let title = if let range { isBefore ? range.titles.before : range.titles.after } else { isBefore ? "Before" : "After" }
        let caption = if let range { isBefore ? range.captions.before : range.captions.after } else {
            isBefore ? (comparison.commit.map { "Last commit, \($0)" } ?? "No commits yet") : "Now"
        }
        VStack(alignment: .leading, spacing: 6) {
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.ui(.headline))
                HStack(spacing: 4) {
                    Text(caption)
                    if let files = version?.unreadable, !files.isEmpty {
                        Label("\(files.count) unreadable file\(files.count == 1 ? "" : "s")", systemImage: "exclamationmark.triangle")
                            .help("Parts may be missing, as these files can’t be read: \(files.joined(separator: ", "))")
                            .accessibilityLabel("Parts may be missing, as these files can’t be read: \(files.joined(separator: ", "))")
                    }
                }
                .font(.ui(.caption1))
                .foregroundStyle(.secondary)
                .lineLimit(1)
            }
            .frame(height: headingHeight - 6, alignment: .topLeading)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            if let version, version.error == nil {
                let marks = marks(name)
                ZStack(alignment: .topLeading) {
                    Group {
                        if let image = images[name] {
                            Image(nsImage: image).resizable().interpolation(.high)
                        } else {
                            Color(nsColor: .windowBackgroundColor)
                                .overlay { if images.isEmpty { ProgressView().controlSize(.small) } }
                        }
                    }
                    .shadow(color: .black.opacity(0.18), radius: 6, y: 2)
                    Outlines(layers: marks, isBefore: isBefore, selection: selection, scale: scale, conflict: conflict)
                }
                .frame(width: shown.width, height: shown.height)
                .contentShape(.rect)
                .onTapGesture { pick(at: $0, isBefore: isBefore, scale: scale) }
                .accessibilityElement(children: .ignore)
                .accessibilityAddTraits(.isImage)
                .accessibilityLabel("\(comparison.screen.name), \(title.lowercased())")
                .accessibilityValue(marks.isEmpty ? "No layers outlined"
                                    : "Outlined: \(marks.map { "\($0.title), \(conflict?.spoken($0.id, isMine: isBefore) ?? $0.state.rawValue)" }.joined(separator: "; "))")
            } else {
                missing(version?.error, isBefore: isBefore)
                    .frame(width: max(shown.width, 160), height: max(shown.height, 120))
            }
        }
    }

    /// The middle of the selected layer in the scroll view's content: where
    /// the layer is now, or was when it is gone.
    private func selectionCenter(scale: CGFloat) -> CGPoint? {
        guard let layer = comparison.layers.first(where: { $0.id == selection }), let rect = layer.after ?? layer.before else { return nil }
        let left = layer.after == nil ? Self.gap : 2 * Self.gap + size(comparison.before).width * scale
        return CGPoint(x: left + (rect.x + rect.w / 2) * scale,
                       y: Self.gap + headingHeight + (rect.y + rect.h / 2) * scale)
    }

    /// Picks the smallest different layer under the pointer. The list does
    /// the same from the keyboard.
    private func pick(at point: CGPoint, isBefore: Bool, scale: CGFloat) {
        let p = CGPoint(x: point.x / scale, y: point.y / scale)
        let hit = comparison.layers
            .filter { conflict == nil || conflict?.picks[$0.id] != nil }
            .compactMap { layer in (isBefore ? layer.before : layer.after).map { (layer.id, $0.cgRect, layer.layoutOnly) } }
            .filter { $0.1.contains(p) }
        let best = (hit.contains { !$0.2 } ? hit.filter { !$0.2 } : hit)
            .min { $0.1.width * $0.1.height < $1.1.width * $1.1.height }
        selection = best?.0
    }

    private func missing(_ error: String?, isBefore: Bool) -> some View {
        let (title, text): (String, String)
        let old = range?.captions.before ?? "The last commit"
        if let error {
            let reason = "\(error.prefix(1).uppercased() + error.dropFirst())."
            (title, text) = ("Can’t be read", conflict == nil ? "\(reason) The JSON view shows the file." : reason)
        } else if conflict != nil {
            let what = comparison.layouts.contains { $0.state != (isBefore ? .added : .removed) } ? comparison.place.name : "this screen"
            (title, text) = ("Not here", isBefore ? "Your version doesn’t have \(what)." : "Their version doesn’t have \(what).")
        } else if comparison.layouts.contains(where: { $0.state != (isBefore ? .added : .removed) }) {
            let name = comparison.place.name, kind = comparison.screenState == nil ? "breakpoint" : "state"
            (title, text) = isBefore ? ("New \(kind)", "\(old) didn’t have \(name).") : ("\(kind.capitalizedFirst) removed", "The screen no longer has \(name).")
        } else {
            (title, text) = isBefore ? ("New screen", "\(old) didn’t have it.") : ("Deleted", "The screen is no longer in the project.")
        }
        return VStack(spacing: 4) {
            Text(title).font(.ui(.headline))
            Text(text).font(.ui(.callout)).foregroundStyle(.secondary)
        }
        .multilineTextAlignment(.center)
        .padding(12)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background {
            RoundedRectangle(cornerRadius: 8).strokeBorder(.secondary, style: StrokeStyle(lineWidth: 1, dash: [6, 4]))
        }
        .accessibilityElement(children: .combine)
    }

    private func zoomControl(_ scale: CGFloat) -> some View {
        HStack(spacing: 2) {
            Button { step(scale / 1.25) } label: { Label("Zoom Out", systemImage: "minus").frame(width: TextSize.scaled(24, upTo: barScale), height: TextSize.scaled(24, upTo: barScale)).contentShape(.rect) }
                .keyboardShortcut("-")
                .help("Zoom Out (⌘−)")
            Button { zoom = nil } label: { Text("\(Int((scale * 100).rounded()))%").monospacedDigit().frame(minWidth: TextSize.scaled(44, upTo: barScale), minHeight: TextSize.scaled(24, upTo: barScale)).contentShape(.rect) }
                .keyboardShortcut("0")
                .help("Zoom to Fit (⌘0)")
                .accessibilityLabel("Zoom to Fit")
                .accessibilityValue("\(Int((scale * 100).rounded()))%")
            Button { step(scale * 1.25) } label: { Label("Zoom In", systemImage: "plus").frame(width: TextSize.scaled(24, upTo: barScale), height: TextSize.scaled(24, upTo: barScale)).contentShape(.rect) }
                .keyboardShortcut("=")
                .help("Zoom In (⌘+)")
        }
        .font(.ui(upTo: barScale))
        .labelStyle(.iconOnly)
        .buttonStyle(.plain)
        .padding(4)
        .glassEffect(.regular.tint(Color(nsColor: .windowBackgroundColor).opacity(0.8)).interactive(), in: .capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Zoom controls")
    }

    private func step(_ scale: CGFloat) { zoom = min(max(scale, 0.05), 4) }
}

/// Outlines over a version's layers. Added is a solid line with a plus,
/// removed a dashed one with a minus, changed a dotted one with a pencil, all
/// on a white keyline so they show on any design.
private struct Outlines: View {
    let layers: [LayerChange]
    let isBefore: Bool
    let selection: String?
    let scale: CGFloat
    var conflict: ConflictPanes?
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        Canvas { context, size in
            // The picked layer goes on top.
            for layer in layers.sorted(by: { $0.id != selection && $1.id == selection }) {
                guard let r = isBefore ? layer.before : layer.after else { continue }
                let picked = layer.id == selection
                let width: CGFloat = (picked ? 3 : 1.5) + (contrast == .increased ? 1 : 0)
                let rect = CGRect(x: r.x * scale, y: r.y * scale, width: r.w * scale, height: r.h * scale).insetBy(dx: -2, dy: -2)
                let mark = conflict?.mark(layer.id, isMine: isBefore)
                let color = mark?.ink ?? layer.state.ink
                if picked { context.fill(Path(rect), with: .color(color.opacity(0.14))) }
                context.stroke(Path(rect), with: .color(.white), style: StrokeStyle(lineWidth: width + 2))
                context.stroke(Path(rect), with: .color(color), style: StrokeStyle(lineWidth: width, dash: mark?.dash ?? layer.state.dash))
                // Kept inside the design, which clips what is drawn here.
                let d: CGFloat = 16
                let badge = CGRect(x: min(max(rect.minX - d / 2, 0), max(size.width - d, 0)),
                                   y: min(max(rect.minY - d / 2, 0), max(size.height - d, 0)), width: d, height: d)
                context.fill(Path(ellipseIn: badge.insetBy(dx: -1.5, dy: -1.5)), with: .color(.white))
                context.fill(Path(ellipseIn: badge), with: .color(color))
                context.draw(Text(Image(systemName: mark?.symbol ?? layer.state.symbol)).font(.system(size: 9, weight: .bold)).foregroundStyle(.white),
                             at: CGPoint(x: badge.midX, y: badge.midY))
            }
        }
        .allowsHitTesting(false)
    }
}

/// What happened to a layer, always shown with a symbol and a line style as
/// well as a color.
enum LayerState: String, Decodable, CaseIterable {
    case added, changed, removed

    var symbol: String {
        switch self {
        case .added: "plus"
        case .changed: "pencil"
        case .removed: "minus"
        }
    }

    var dash: [CGFloat] {
        switch self {
        case .added: []
        case .changed: [2, 2]
        case .removed: [7, 4]
        }
    }

    /// For outlines, which sit on the design's colors, not the app's. Each is
    /// 6:1 or more against the white keyline and the badge's white symbol.
    var ink: Color { Color(nsColor: inkColor) }

    var inkColor: NSColor {
        switch self {
        case .added: NSColor(srgbRed: 0x11 / 255, green: 0x6F / 255, blue: 0x2C / 255, alpha: 1)
        case .changed: NSColor(srgbRed: 0x0B / 255, green: 0x57 / 255, blue: 0xD0 / 255, alpha: 1)
        case .removed: NSColor(srgbRed: 0xB8 / 255, green: 0x1E / 255, blue: 0x29 / 255, alpha: 1)
        }
    }

    /// For the list, on the app's own background.
    var color: Color {
        switch self {
        case .added: Palette.added
        case .changed: Palette.changed
        case .removed: Palette.removed
        }
    }
}

// MARK: - Layer list

/// The layers that differ, grouped by what happened to them.
private struct LayerChangeList: View {
    let comparison: Comparison
    @Binding var selection: String?
    /// The list has the keyboard from the start, so the arrow keys step
    /// through the layers.
    let takesFocus: Bool
    @FocusState private var focused: Bool

    private var groups: [(title: String, layers: [LayerChange])] {
        let all = comparison.layers
        return [
            ("Changed", all.filter { $0.state == .changed && !$0.layoutOnly }),
            ("Added", all.filter { $0.state == .added }),
            ("Removed", all.filter { $0.state == .removed }),
            ("Only moved or resized", all.filter(\.layoutOnly)),
        ].filter { !$0.layers.isEmpty }
    }

    var body: some View {
        if comparison.fields.isEmpty, comparison.layers.isEmpty {
            nothing.frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            List(selection: $selection) {
                if !comparison.fields.isEmpty {
                    SizedSection("Screen") {
                        ForEach(comparison.fields, id: \.self) { f in
                            Text(f.summary).font(.ui(.callout)).accessibilityLabel(f.spoken)
                        }
                        .selectionDisabled()
                    }
                }
                ForEach(groups, id: \.title) { group in
                    SizedSection("\(group.title) (\(group.layers.count))") {
                        ForEach(group.layers) { LayerChangeRow(layer: $0).tag($0.id) }
                    }
                }
            }
            .listStyle(.inset)
            .focused($focused)
            .onAppear { if takesFocus { focused = true } }
            .accessibilityLabel("Layers that are different")
        }
    }

    private var nothing: some View {
        let unreadable = [comparison.before, comparison.after].contains { $0?.error != nil }
        let elsewhere = comparison.layouts.contains { $0.state != .same }
        let text = if unreadable {
            "One version can’t be read, so there are no layers to compare."
        } else if let modes = comparison.screen.modes, !modes.isEmpty {
            "Nothing changed here. There are changes in \(modesWithChanges(modes)), which you can choose above."
        } else if elsewhere {
            "This \(comparison.screenState == nil ? "breakpoint" : "state") is the same. Choose another one to see what is different."
        } else if comparison.screen.state == .affected {
            "The screen looks the same as before."
        } else {
            "The design is the same. A change to the file may not show, such as a comment, or a token with the same value."
        }
        return SizedUnavailableView(unreadable ? "Can’t compare layers" : "No layers are different",
                                    systemImage: unreadable ? "exclamationmark.triangle" : "equal.circle", text: text)
    }
}

/// "Color mode: Dark".
private func modesWithChanges(_ modes: [String: [String]]) -> String {
    modes.sorted { $0.key < $1.key }
        .map { "\(modeTitle($0.key)): \($0.value.map(modeTitle).joined(separator: ", "))" }
        .joined(separator: "; ")
}

private struct LayerChangeRow: View {
    let layer: LayerChange

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: "\(layer.state.symbol).circle.fill")
                .font(.ui())
                .foregroundStyle(layer.state.color)
            VStack(alignment: .leading, spacing: 2) {
                Text(layer.title).font(.ui()).lineLimit(2)
                Group {
                    if let note = layer.note { Text(note) }
                    ForEach(layer.fields, id: \.self) { Text($0.summary) }
                }
                .font(.ui(.caption1))
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.vertical, 2)
        .help(layer.id)
        .spokenRow("\(layer.title), \(layer.state.rawValue)", ([layer.note].compactMap { $0 } + layer.fields.map(\.spoken)).joined(separator: ". "))
    }
}

// MARK: - JSON

/// Lets the arrow, Page Up, Page Down, Home and End keys scroll a scroll view
/// that has more than fits, and gives it a focus ring to show it can. Also
/// brings `target` to the middle whenever `targetID` changes.
struct KeyboardScrolling: ViewModifier {
    var target: CGPoint?
    var targetID: String?
    /// Takes the keyboard even when everything fits, for a view with nothing
    /// else to give it to.
    var always = false
    @State private var position = ScrollPosition()
    @State private var shown = CGRect.zero
    @State private var content = CGSize.zero

    private var overflows: Bool { content.height > shown.height + 1 || content.width > shown.width + 1 }

    func body(content view: Content) -> some View {
        view
            .scrollPosition($position)
            .onScrollGeometryChange(for: CGRect.self, of: \.visibleRect) { shown = $1 }
            .onScrollGeometryChange(for: CGSize.self, of: \.contentSize) { content = $1 }
            .focusable(overflows || always)
            .onKeyPress(keys: [.upArrow, .downArrow, .leftArrow, .rightArrow, .pageUp, .pageDown, .home, .end]) { press in
                guard press.modifiers.isDisjoint(with: [.command, .option, .control]) else { return .ignored }
                let page = shown.height * 0.9
                var to = shown.origin
                switch press.key {
                case .upArrow: to.y -= 40
                case .downArrow: to.y += 40
                case .leftArrow: to.x -= 40
                case .rightArrow: to.x += 40
                case .pageUp: to.y -= page
                case .pageDown: to.y += page
                case .home: to.y = 0
                default: to.y = content.height
                }
                scroll(to: to)
                return .handled
            }
            .onChange(of: targetID) {
                guard let target else { return }
                scroll(to: CGPoint(x: target.x - shown.width / 2, y: target.y - shown.height / 2))
            }
    }

    /// Jumps rather than glides, so it suits Reduce Motion too.
    private func scroll(to point: CGPoint) {
        position.scrollTo(point: CGPoint(x: min(max(point.x, 0), max(content.width - shown.width, 0)),
                                         y: min(max(point.y, 0), max(content.height - shown.height, 0))))
    }
}

/// The JSON diff of a file, or of a screen and the changed files it uses.
private struct JSONChanges: View {
    @ObservedObject var model: DocumentModel
    let path: String
    /// Nil for a file that is not a screen.
    let screen: ScreenChange?
    /// Nil compares with the last commit.
    var range: CommitRange?
    /// Nil until git has said.
    @State private var files: [File]?
    @State private var slow = false

    /// What the files depend on. Two commits stay as they are.
    private struct Key: Equatable { let path: String, screen: ScreenChange?, revision: Int, git: GitStatus? }

    private struct File: Identifiable {
        let path: String
        let lines: [DiffLine]
        var id: String { path }
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                if screen?.state == .affected {
                    Text("This screen’s own file didn’t change. It uses these files, which did.")
                        .foregroundStyle(.secondary)
                        .padding(.bottom, 8)
                }
                ForEach(files ?? []) { file in
                    Text(file.path)
                        .font(.ui(.headline))
                        .padding(.vertical, 8)
                        .accessibilityAddTraits(.isHeader)
                    ForEach(file.lines) { DiffLineView(line: $0) }
                }
                if files == nil, slow { SlowNote("Comparing…") }
                if files?.isEmpty == true { Text(range == nil ? "No changes since the last commit." : "No changes to show.").foregroundStyle(.secondary) }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .modifier(KeyboardScrolling())
        .background(Color(nsColor: .textBackgroundColor))
        .onChange(of: path) { files = nil }
        .task(id: Key(path: path, screen: screen, revision: range == nil ? model.revision : 0, git: range == nil ? model.git : nil)) { await load() }
    }

    private func load() async {
        guard let reader = model.gitReader else { return }
        let timer = Task {
            try await Task.sleep(for: .milliseconds(500))
            slow = true
        }
        defer {
            timer.cancel()
            slow = false
        }
        // A rename that isn't staged is two files to git: one gone, one new.
        let own = screen.map { [$0.path, $0.oldPath].compactMap { $0 } } ?? [path]
        var new: [File] = []
        for path in own + (screen?.causes ?? []) {
            var request: [String: Any] = ["cmd": "git_diff", "path": path]
            if let range { request["commits"] = range.request }
            let diff = try? await reader.call(request, as: DiffReply.self).diff
            guard !Task.isCancelled else { return }
            if let diff, !diff.isEmpty { new.append(File(path: path, lines: DiffLine.parse(diff))) }
        }
        files = new
    }
}

/// One line of a unified diff.
private struct DiffLine: Identifiable {
    enum Kind { case added, removed, context, gap, note }
    let id: Int
    let kind: Kind
    let text: String

    static func parse(_ diff: String) -> [DiffLine] {
        var started = false
        var out: [DiffLine] = []
        for line in diff.split(separator: "\n", omittingEmptySubsequences: false) {
            if line.hasPrefix("@@") {
                started = true
                // "@@ -10,7 +10,8 @@ ..." starts at line 10 of the new file.
                let start = line.split(separator: " ").first { $0.hasPrefix("+") }?.dropFirst().split(separator: ",").first ?? ""
                out.append(DiffLine(id: out.count, kind: .gap, text: start == "0" ? "Deleted" : "Line \(start)"))
            } else if !started {
                // The paths are in the heading. Binary files have no lines.
                if line.hasPrefix("Binary files") { out.append(DiffLine(id: out.count, kind: .note, text: "A binary file, with no lines to show")) }
                if line.hasPrefix("rename from ") { out.append(DiffLine(id: out.count, kind: .note, text: "Renamed from \(line.dropFirst(12))")) }
            } else if let mark = line.first {
                let kind: Kind = switch mark {
                case "+": .added
                case "-": .removed
                case "\\": .note
                default: .context
                }
                out.append(DiffLine(id: out.count, kind: kind, text: String(line.dropFirst())))
            }
        }
        return out
    }
}

private struct DiffLineView: View {
    let line: DiffLine

    var body: some View {
        switch line.kind {
        case .gap, .note:
            Text(line.text)
                .font(.ui(.caption1))
                .foregroundStyle(.secondary)
                .padding(.vertical, 4)
        case .added: row("+", Palette.added, "Added")
        case .removed: row("−", Palette.removed, "Removed")
        case .context: row(" ", .primary, nil)
        }
    }

    private func row(_ sign: String, _ color: Color, _ word: String?) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text(sign).frame(width: TextSize.scaled(10))
            Text(line.text).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(.ui(.callout).monospaced())
        .foregroundStyle(color)
        .background(word == nil ? Color.clear : color.opacity(0.08))
        .accessibilityElement(children: .ignore)
        .accessibilityAddTraits(.isStaticText)
        .accessibilityLabel([word, line.text.trimmingCharacters(in: .whitespaces)].compactMap { $0 }.joined(separator: ": "))
    }
}
