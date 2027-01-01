import SwiftUI

// MARK: - Menus

/// Move Up, Move Down, Move to Top and Move to Bottom.
struct MoveItems: View {
    let moves: DocumentModel.Moves

    var body: some View {
        item("Move Up", moves.up)
        item("Move Down", moves.down)
        item("Move to Top", moves.top)
        item("Move to Bottom", moves.bottom)
    }

    private func item(_ title: String, _ move: (() -> Void)?) -> some View {
        Button(title) { move?() }.disabled(move == nil)
    }
}

/// Which section a screen is in, and a note after it.
struct ScreenSectionItems: View {
    @ObservedObject var model: DocumentModel
    let screen: ProjectInfo.ScreenInfo

    var body: some View {
        Menu("Move to Section") {
            ForEach(model.sections) { section in
                Button(section.name) { model.moveScreen(screen.id, toSection: section.id) }
                    .disabled(section.id == screen.section)
            }
            if !model.sections.isEmpty { Divider() }
            Button("New Section…") { model.sectionSheet = .new(screen: screen.id) }
        }
        if let section = screen.section {
            Button("Move Out of Section") { model.moveOutOfSection(screen.id) }
            Button("Add Note After…") { model.sectionSheet = .newNote(section: section, after: model.row(of: screen.id).last) }
        }
    }
}

struct SectionItems: View {
    @ObservedObject var model: DocumentModel
    let row: SectionRow
    /// As VoiceOver actions, which can only be buttons. With a picker among
    /// them, the row loses its name.
    var asActions = false

    var body: some View {
        switch row {
        case .section(let id):
            Button("Rename Section…") { model.sectionSheet = .rename(id) }
            Button("Add Note…") { model.sectionSheet = .newNote(section: id, after: nil) }
            if !asActions, let section = model.project?.section(id), section.screens.count > 1 {
                Picker("Screens per Row", selection: Binding(get: { section.columns }, set: { model.setColumns($0, of: id) })) {
                    Text("Automatic").tag(Int?.none)
                    ForEach(model.columnChoices(section), id: \.self) { Text("\($0)").tag(Optional($0)) }
                }
            }
            Button("Remove Section") { model.removeSection(id) }
        case .note(let section, let id):
            Button("Edit Note…") { model.sectionSheet = .note(section: section, id: id) }
            ForEach(NoteText.of(model.project?.note(id, in: section)?.text ?? "").links, id: \.self) { link in
                Button("Open \(link.absoluteString)") { NSWorkspace.shared.open(link) }
            }
            Button("Delete Note") { model.deleteNote(id, in: section) }
        }
    }
}

/// The Screen menu acts on the section or note picked in the sidebar, or else
/// on the open screen.
struct ScreenMenu: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        // SwiftUI brings a menu up to date only when it opens, but its shortcuts
        // work before that. So these look up what is picked when they are used,
        // and beep where there is nowhere to go, as a dimmed item would ignore
        // its shortcut long after something else was picked.
        Button("Move Up") { move(model.pickedMoves.up) }
            .keyboardShortcut(.upArrow, modifiers: [.command, .control])
        Button("Move Down") { move(model.pickedMoves.down) }
            .keyboardShortcut(.downArrow, modifiers: [.command, .control])
        Button("Move to Top") { move(model.pickedMoves.top) }.disabled(model.pickedMoves.top == nil)
        Button("Move to Bottom") { move(model.pickedMoves.bottom) }.disabled(model.pickedMoves.bottom == nil)
        if let row = model.sectionRow {
            Divider()
            SectionItems(model: model, row: row)
        } else if let screen = model.currentScreen {
            Divider()
            ScreenSectionItems(model: model, screen: screen)
        }
    }

    private func move(_ move: (() -> Void)?) {
        if let move { move() } else { Host.beep() }
    }
}

extension View {
    /// The moves as VoiceOver actions. Only those that would do something.
    func moveActions(_ moves: DocumentModel.Moves) -> some View {
        accessibilityActions {
            if let up = moves.up { Button("Move up", action: up) }
            if let down = moves.down { Button("Move down", action: down) }
        }
    }

    /// Moving a screen between sections as VoiceOver actions.
    func sectionActions(_ model: DocumentModel, _ screen: ProjectInfo.ScreenInfo) -> some View {
        accessibilityActions {
            ForEach(model.sections.filter { $0.id != screen.section }) { section in
                Button("Move to \(section.name)") { model.moveScreen(screen.id, toSection: section.id) }
            }
            if screen.section != nil { Button("Move out of section") { model.moveOutOfSection(screen.id) } }
        }
    }
}

/// A section in the sidebar: its name, and an arrow that closes it.
struct SectionLabel: View {
    let section: ProjectInfo.SectionInfo
    let isOpen: Bool
    let toggle: () -> Void

    private var count: String { section.screens.count == 1 ? "1 screen" : "\(section.screens.count) screens" }

    var body: some View {
        HStack(alignment: TextSize.scale > 1 ? .firstTextBaseline : .center, spacing: 4) {
            Button(action: toggle) {
                Image(systemName: "chevron.right")
                    .font(.ui(.caption2).bold())
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: TextSize.panel(14, growth: 0.5), height: TextSize.scaled(20))
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)
            NeutralLabel(title: section.name, symbol: "rectangle.3.group")
        }
        .spokenRow(section.name, "section", count, isOpen ? "expanded" : "collapsed")
        .accessibilityActions { Button(isOpen ? "Collapse" : "Expand", action: toggle) }
    }
}

struct NoteLabel: View {
    let note: ProjectInfo.SectionInfo.Note
    let section: String

    var body: some View {
        let text = NoteText.of(note.text)
        NeutralLabel(title: text.spoken, symbol: "note.text", styled: text.styled)
            .lineLimit(3)
            .help(text.spoken)
            .spokenRow(text.spoken, "note")
            .accessibilityHint("In \(section)")
    }
}

// MARK: - Sheet

/// Names a section, or writes a note.
struct SectionSheet: View {
    @ObservedObject var model: DocumentModel
    let target: SectionSheetTarget
    @Environment(\.dismiss) private var dismiss
    /// The section's name, or the note's text.
    @State private var text = ""
    @State private var includesScreen = true
    @State private var after: String?
    @FocusState private var focused: Bool

    private var trimmed: String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The section a note is in.
    private var section: ProjectInfo.SectionInfo? {
        switch target {
        case .newNote(let id, _), .note(let id, _): model.project?.section(id)
        default: nil
        }
    }

    private var title: String {
        switch target {
        case .new: "New Section"
        case .rename: "Rename Section"
        case .newNote: "Add Note"
        case .note: "Edit Note"
        }
    }

    private var action: String {
        switch target {
        case .new: "Create"
        case .rename: "Rename"
        case .newNote: "Add"
        case .note: "Save"
        }
    }

    var body: some View {
        Form {
            Section(title) {
                if let section {
                    TextField("Note", text: $text, prompt: Text("Three steps at most"), axis: .vertical)
                        .lineLimit(3...8)
                        .focused($focused)
                        .onSubmit(save)
                    Text("Markdown works for bold, italics, lists, links and code. Option-Return starts a new line.")
                        .font(.ui(.callout))
                        .foregroundStyle(.secondary)
                    SizedPicker("Place", selection: $after, value: name(after)) {
                        Text(name(nil)).tag(String?.none)
                        ForEach(section.screens, id: \.self) { Text(name($0)).tag(Optional($0)) }
                    }
                } else {
                    TextField("Name", text: $text, prompt: Text("Onboarding flow"))
                        .focused($focused)
                        .onSubmit(save)
                }
                if case .new(let id?) = target, let screen = model.project?.screen(id) {
                    Toggle("Start with \(screen.name)", isOn: $includesScreen)
                }
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
        .frame(width: TextSize.panel(380, growth: 0.6))
        .sheetName(title)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button(action, action: save).sizedButtons(prominent: true).disabled(trimmed.isEmpty)
            }
        }
        .onAppear(perform: fill)
        // Gone, as when an agent removed it.
        .onChange(of: model.project?.sections) { if !exists { dismiss() } }
    }

    private var exists: Bool {
        switch target {
        case .new: true
        case .rename(let id), .newNote(let id, _): model.project?.section(id) != nil
        case .note(let section, let id): model.project?.note(id, in: section) != nil
        }
    }

    private func name(_ screen: String?) -> String {
        screen.map { "After \(model.project?.screen($0)?.name ?? $0)" } ?? "Start of section"
    }

    private func fill() {
        switch target {
        case .new: break
        case .rename(let id): text = model.project?.section(id)?.name ?? ""
        case .newNote(_, let screen): after = screen
        case .note(let section, let id):
            let note = model.project?.note(id, in: section)
            text = note?.text ?? ""
            after = note?.after
        }
        focused = true
    }

    private func save() {
        guard !trimmed.isEmpty else { return }
        let saved = switch target {
        case .new(let screen): model.newSection(trimmed, with: includesScreen ? screen : nil)
        case .rename(let id): model.renameSection(id, to: trimmed)
        case .newNote(let section, _): model.saveNote(trimmed, after: after, id: nil, in: section)
        case .note(let section, let id): model.saveNote(trimmed, after: after, id: id, in: section)
        }
        if saved { dismiss() }
    }
}
