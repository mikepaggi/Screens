import AppKit
import SwiftUI

// MARK: - Replies

/// Whose version to keep.
enum ConflictSide: String, CaseIterable {
    case mine, theirs
    var title: String { self == .mine ? "Yours" : "Theirs" }
    var other: ConflictSide { self == .mine ? .theirs : .mine }
}

/// What a pull can't decide by itself, from the core's `git_pull`.
struct GitConflicts: Decodable, Identifiable {
    struct File: Decodable, Identifiable {
        /// Relative to the project folder.
        let path: String
        let kind: GitStatus.Change.Kind
        let clashes: [Clash]
        var id: String { path }
    }

    /// One thing both sides changed: a layer, a token, a setting or a file.
    struct Clash: Decodable {
        enum Kind: String, Decodable { case layer, document, token, value, file }
        enum Did: String, Decodable { case changed, added, deleted }
        struct Field: Decodable, Hashable {
            let field: String
            let breakpoint: String?
            let state: String?
            var place: LayoutPlace { LayoutPlace(breakpoint: breakpoint, state: state) }
            let mine: String?
            let theirs: String?

            var name: String {
                let name = FieldChange(field: field.hasPrefix("$") ? String(field.dropFirst()) : field, before: nil, after: nil).name
                if let state { return "\(name) in \(stateTitle(state))" }
                return breakpoint.map { "\(name) at \($0)" } ?? name
            }
        }
        let key: String
        let kind: Kind
        let node: String?
        let title: String
        let mine: Did
        let theirs: Did
        let fields: [Field]

        func did(_ side: ConflictSide) -> Did { side == .mine ? mine : theirs }

        /// What happened, when it is more than fields with two values.
        var note: String? {
            switch (mine, theirs) {
            case (.changed, .changed): kind == .file ? "You both changed this file, and it can’t be merged in parts." : nil
            case (.added, .added): kind == .layer ? "You both added a layer with this id." : "You both added this."
            case (.deleted, _): "You deleted this. They changed it."
            case (_, .deleted): "You changed this. They deleted it."
            default: nil
            }
        }
    }

    let upstream: String
    /// The commits being merged.
    let mine: String
    let theirs: String
    let files: [File]

    var id: String { mine + theirs }
    var count: Int { files.reduce(0) { $0 + $1.clashes.count } }
    var title: String { count == 1 ? "1 conflict to resolve" : "\(count) conflicts to resolve" }
}

/// How the side-by-side panes show the two sides of a conflict.
struct ConflictPanes {
    /// The layers there is a choice about, and the side picked for each.
    let picks: [String: ConflictSide?]

    /// Kept, dropped or not chosen yet, told apart by symbol and line as well
    /// as color.
    struct Mark { let symbol: String, dash: [CGFloat], ink: Color, spoken: String }

    func mark(_ layer: String, isMine: Bool) -> Mark? {
        guard let pick = picks[layer] else { return nil }
        guard let pick else { return Mark(symbol: "questionmark", dash: [2, 2], ink: LayerState.changed.ink, spoken: "not chosen yet") }
        return (pick == .mine) == isMine
            ? Mark(symbol: "checkmark", dash: [], ink: LayerState.added.ink, spoken: "kept")
            : Mark(symbol: "xmark", dash: [7, 4], ink: LayerState.removed.ink, spoken: "not kept")
    }

    func spoken(_ layer: String, isMine: Bool) -> String? { mark(layer, isMine: isMine)?.spoken }
}

// MARK: - Sheet

/// Both versions of what a pull can't merge by itself, and a choice for each
/// layer, token or setting. Nothing in the project changes until Merge.
struct ConflictSheet: View {
    @ObservedObject var model: DocumentModel
    let conflicts: GitConflicts
    @Environment(\.dismiss) private var dismiss

    /// The sides picked so far, by file and clash.
    @State private var choices: [String: [String: ConflictSide]] = [:]
    @State private var selection: Row.ID?
    @State private var comparison: Comparison?
    /// The file `comparison` is of, also when it can't be drawn.
    @State private var compared: String?
    @State private var loading: Task<Void, Never>?
    @State private var slow = false
    @State private var merging = false
    @State private var place = LayoutPlace()
    /// Why the last try to merge failed.
    @State private var failure: String?
    @FocusState private var listFocused: Bool

    /// One choice to make.
    private struct Row: Identifiable {
        struct ID: Hashable { let path: String, key: String }
        let file: GitConflicts.File
        let clash: GitConflicts.Clash
        var id: ID { ID(path: file.path, key: clash.key) }
    }

    private var rows: [Row] { conflicts.files.flatMap { file in file.clashes.map { Row(file: file, clash: $0) } } }
    private var selected: Row? { rows.first { $0.id == selection } }
    private var chosen: Int { rows.filter { choice($0) != nil }.count }

    var body: some View {
        VStack(spacing: 0) {
            header.padding(12)
            if let failure {
                Label(failure.prefix(1).uppercased() + failure.dropFirst(), systemImage: "exclamationmark.triangle")
                    .foregroundStyle(.red)
                    .font(.ui(.callout))
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding([.horizontal, .bottom], 12)
            }
            Divider()
            HStack(spacing: 0) {
                versions.frame(maxWidth: .infinity, maxHeight: .infinity)
                Divider()
                VStack(spacing: 0) {
                    list
                    Divider()
                    allMenu.padding(10)
                }
                .frame(width: TextSize.panel(340))
            }
        }
        .wideSheet()
        // Leaving now would hide why it failed.
        .interactiveDismissDisabled(merging)
        .onDisappear { loading?.cancel() }
        .onAppear {
            selection = rows.first?.id
            listFocused = true
        }
        .onChange(of: selection) { old, new in show(newFile: old?.path != new?.path) }
        .onChange(of: place) { load() }
    }

    private var header: some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 1) {
                Text(conflicts.title).font(.ui(.headline))
                Text("You and \(conflicts.upstream) changed the same things. Everything else is merged for you.")
                    .font(.ui(.callout))
                    .foregroundStyle(.secondary)
                    .lineLimit(TextSize.scale > 1 ? 3 : 1)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            if merging, model.gitSyncSlow { SlowNote("Merging…") }
            Text("\(chosen) of \(rows.count) chosen")
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .fixedSize()
            Button("Cancel") { dismiss() }
                .keyboardShortcut(.cancelAction)
                .sizedButtons()
                .disabled(merging)
                .help("Leave everything as it is. Pull again to come back to this")
            Button("Merge") { merge() }
                .keyboardShortcut(.return, modifiers: .command)
                .sizedButtons(prominent: true)
                .disabled(chosen < rows.count || merging)
                .help("Pull with the versions chosen (Cmd-Return)")
        }
    }

    // MARK: Versions

    @ViewBuilder
    private var versions: some View {
        if let comparison, let selected {
            VStack(spacing: 0) {
                if comparison.layouts.count > 1 {
                    HStack {
                        SizedPicker(comparison.layoutsTitle, selection: $place,
                                    value: comparison.layouts.first { $0.place == place }?.title ?? "Base design") {
                            ForEach(comparison.layouts, id: \.self) { Text($0.title).tag($0.place) }
                        }
                        .labeledContentStyle(.automatic)
                        .fixedSize()
                        Spacer(minLength: 0)
                    }
                    .controlSize(TextSize.control(.small))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    Divider()
                }
                ComparePanes(model: model, comparison: comparison, modes: [:], highlights: true,
                             selection: pickedLayer(in: selected.file), range: range, conflict: panes(selected.file))
            }
        } else if let selected, selected.file.kind == .screen, compared != selected.file.path {
            if slow { SlowNote("Comparing…") }
        } else if let selected {
            values(selected)
        }
    }

    private var range: CommitRange {
        CommitRange(before: conflicts.mine, after: conflicts.theirs, titles: ("Yours", "Theirs"),
                    captions: ("Your commits", conflicts.upstream))
    }

    private func panes(_ file: GitConflicts.File) -> ConflictPanes {
        var picks: [String: ConflictSide?] = [:]
        for clash in file.clashes {
            if let node = clash.node { picks.updateValue(choices[file.path]?[clash.key], forKey: node) }
        }
        return ConflictPanes(picks: picks)
    }

    /// The selected row as a layer in the design, so a click there picks the
    /// row and the other way around.
    private func pickedLayer(in file: GitConflicts.File) -> Binding<String?> {
        Binding(get: { selected?.clash.node }, set: { node in
            guard let node, let clash = file.clashes.first(where: { $0.node == node }) else { return }
            selection = Row.ID(path: file.path, key: clash.key)
        })
    }

    /// Both versions as text, for what has no design to draw.
    private func values(_ row: Row) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                Text(row.clash.title).font(.ui(.title3).weight(.semibold)).accessibilityAddTraits(.isHeader)
                if let note = row.clash.note { Text(note).foregroundStyle(.secondary) }
                ForEach(ConflictSide.allCases, id: \.self) { side in
                    let pick = choice(row)
                    VStack(alignment: .leading, spacing: 6) {
                        Label(side == .mine ? "Yours" : "Theirs, \(conflicts.upstream)",
                              systemImage: pick == nil ? "questionmark.circle" : pick == side ? "checkmark.circle.fill" : "xmark.circle")
                            .font(.ui(.headline))
                        if row.clash.fields.isEmpty || row.clash.did(side) == .deleted {
                            Text(row.clash.did(side).rawValue.capitalized).foregroundStyle(.secondary)
                        } else {
                            ForEach(row.clash.fields, id: \.self) { field in
                                Text("\(field.name): \((side == .mine ? field.mine : field.theirs) ?? "none")")
                                    .font(.ui().monospaced())
                                    .textSelection(.enabled)
                            }
                        }
                    }
                    .padding(12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 8))
                    .accessibilityElement(children: .combine)
                    .accessibilityValue(pick == nil ? "Not chosen yet" : pick == side ? "Kept" : "Not kept")
                }
            }
            .padding(20)
        }
        .modifier(KeyboardScrolling())
    }

    // MARK: Choices

    private var list: some View {
        List(selection: $selection) {
            ForEach(conflicts.files) { file in
                SizedSection(title(file)) {
                    ForEach(file.clashes.map { Row(file: file, clash: $0) }) { row in
                        ConflictRow(clash: row.clash, choice: Binding(get: { choice(row) }, set: { choose($0, row) }), selected: row.id == selection)
                            .tag(row.id)
                    }
                }
            }
        }
        .listStyle(.inset)
        .focused($listFocused)
        .onKeyPress(.leftArrow) { choose(.mine) }
        .onKeyPress(.rightArrow) { choose(.theirs) }
        .accessibilityLabel("Conflicts")
    }

    private var allMenu: some View {
        HStack {
            Text("← yours, → theirs")
                .font(.ui(.caption1))
                .foregroundStyle(.secondary)
                .accessibilityLabel("In the list, Left Arrow keeps yours and Right Arrow keeps theirs")
            Spacer()
            Menu {
                ForEach(ConflictSide.allCases, id: \.self) { side in
                    Button("Keep All of \(side.title)") {
                        for row in rows { choices[row.file.path, default: [:]][row.clash.key] = side }
                        model.announce("Keeping \(side.title.lowercased()) for all \(rows.count)")
                    }
                }
            } label: {
                Text("Choose All").font(.control())
            }
            .fixedSize()
            .controlSize(TextSize.control(.small))
        }
    }

    private func title(_ file: GitConflicts.File) -> String {
        switch file.kind {
        case .screen: model.project?.allScreens.first { $0.file == file.path }?.name ?? file.path
        case .component: (model.project?.components.first { $0.file == file.path }?.name).map { "\($0) component" } ?? file.path
        default: file.path
        }
    }

    private func choice(_ row: Row) -> ConflictSide? { choices[row.file.path]?[row.clash.key] }

    private func choose(_ side: ConflictSide?, _ row: Row) {
        choices[row.file.path, default: [:]][row.clash.key] = side
        selection = row.id
    }

    private func choose(_ side: ConflictSide) -> KeyPress.Result {
        guard let selected else { return .ignored }
        choose(side, selected)
        model.announce("Keeping \(side.title.lowercased()) for \(selected.clash.title). \(chosen) of \(rows.count) chosen")
        return .handled
    }

    private func merge() {
        merging = true
        failure = nil
        Task {
            failure = await model.gitResolve(conflicts, choices)
            merging = false
            if failure == nil { dismiss() }
        }
    }

    // MARK: Loading

    /// Shows the selected conflict, in the layout it is about.
    private func show(newFile: Bool) {
        guard let selected else { return }
        let fields = selected.clash.fields
        let base = LayoutPlace()
        let at = fields.contains { $0.place == base } ? base : fields.first?.place ?? base
        if newFile || (at != base && at != place) {
            let same = place == at
            place = at
            if same { load() }
        }
    }

    private func load() {
        loading?.cancel()
        slow = false
        guard let reader = model.gitReader, let file = selected?.file, file.kind == .screen else {
            comparison = nil
            compared = nil
            return
        }
        if compared != file.path { comparison = nil }
        let place = place, commits = range.request
        func compare(_ place: LayoutPlace) async -> Comparison? {
            var request: [String: Any] = ["cmd": "git_compare", "path": file.path, "commits": commits]
            request.merge(place.request) { $1 }
            return try? await reader.call(request, as: Comparison.self)
        }
        loading = Task {
            let timer = Task {
                try await Task.sleep(for: .milliseconds(500))
                slow = true
            }
            var new = await compare(place)
            if new == nil { new = await compare(LayoutPlace()) }
            timer.cancel()
            guard !Task.isCancelled else { return }
            slow = false
            // A screen that can't be drawn still has its values to choose from.
            comparison = new
            compared = file.path
        }
    }
}

/// Yours or Theirs. Not a segmented control: on a selected row that is blue on
/// blue, and with Increase Contrast the chosen side all but disappears. Here it
/// is black on white there, and the reverse of the text color elsewhere, so it
/// shows by how light it is and not by its color.
private struct SidePicker: View {
    let title: String
    @Binding var choice: ConflictSide?
    /// Whether it is on the selected row, which is a dark or a strong color.
    let onSelection: Bool
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        HStack(spacing: 0) {
            ForEach(ConflictSide.allCases, id: \.self) { side in
                let chosen = choice == side
                Button { choice = side } label: {
                    Text(side.title)
                        .font(.ui(.subheadline).weight(chosen ? .semibold : .regular))
                        .foregroundStyle(!chosen ? AnyShapeStyle(.primary) : AnyShapeStyle(onSelection ? .black : Color(nsColor: .textBackgroundColor)))
                        .padding(.horizontal, 12)
                        .frame(height: TextSize.scaled(20))
                        .background(!chosen ? .clear : onSelection ? .white : Color(nsColor: .labelColor), in: .rect(cornerRadius: 5))
                        .contentShape(.rect)
                }
            }
        }
        .buttonStyle(.plain)
        .background(.primary.opacity(0.1), in: .rect(cornerRadius: 5))
        .overlay { RoundedRectangle(cornerRadius: 5).strokeBorder(.primary.opacity(contrast == .increased ? 0.8 : 0), lineWidth: 1) }
        // The list's arrow keys choose, so Tab goes past it.
        .focusable(false)
        .accessibilityRepresentation {
            Picker(title, selection: $choice) {
                ForEach(ConflictSide.allCases, id: \.self) { Text($0.title).tag(ConflictSide?.some($0)) }
            }
            .pickerStyle(.radioGroup)
            .horizontalRadioGroupLayout()
            .labelsHidden()
        }
    }
}

/// One conflict: what it is, both values, and the choice.
private struct ConflictRow: View {
    let clash: GitConflicts.Clash
    @Binding var choice: ConflictSide?
    /// The green is hard to see on a selected row, so the symbol goes white
    /// with the text there.
    let selected: Bool

    private var title: String { clash.kind == .document ? "\(clash.title) itself" : clash.title }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: choice == nil ? "questionmark.circle" : "checkmark.circle.fill")
                    .font(.ui())
                    .foregroundStyle(choice == nil ? AnyShapeStyle(.secondary) : selected ? AnyShapeStyle(.primary) : AnyShapeStyle(Palette.added))
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.ui()).lineLimit(2)
                    Group {
                        if let note = clash.note { Text(note) }
                        ForEach(clash.fields, id: \.self) { field in
                            Text("\(field.name): \(field.mine ?? "none") or \(field.theirs ?? "none")")
                        }
                    }
                    .font(.ui(.caption1))
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                }
            }
            .spokenRow(title, spoken)
            SidePicker(title: "Version of \(title) to keep", choice: $choice, onSelection: selected)
        }
        .padding(.vertical, 4)
        .help(clash.node ?? clash.title)
    }

    private var spoken: String {
        let state = choice.map { "Keeping \($0.title.lowercased())" } ?? "Not chosen yet"
        let fields = clash.fields.map { "\($0.name): yours \($0.mine ?? "none"), theirs \($0.theirs ?? "none")" }
        return ([state] + [clash.note].compactMap { $0 } + fields).joined(separator: ". ")
    }
}
