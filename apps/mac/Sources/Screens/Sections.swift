import SwiftUI

/// A section or note picked in the sidebar.
enum SectionRow: Hashable {
    case section(String)
    case note(section: String, id: String)

    var section: String {
        switch self {
        case .section(let id), .note(let id, _): id
        }
    }
}

/// The handle on a section's edge, for its screens per row.
struct SectionEdge: Equatable {
    let section: String
    /// Arrow keys change it, after Return.
    var adjusting = false
}

/// What the section or note sheet makes or changes.
enum SectionSheetTarget: Hashable, Identifiable {
    /// A new section, which can start with a screen.
    case new(screen: String?)
    case rename(String)
    /// A new note after a screen, or before the first one.
    case newNote(section: String, after: String?)
    case note(section: String, id: String)
    var id: Self { self }
}

extension ProjectInfo {
    func section(_ id: String) -> SectionInfo? { sections.first { $0.id == id } }
    func note(_ id: String, in section: String) -> SectionInfo.Note? { self.section(section)?.notes.first { $0.id == id } }

    /// What stands in the screen order: a screen in no section, or a section,
    /// where its first screen is.
    enum Place: Hashable {
        case screen(String)
        case section(String)
    }

    var places: [Place] {
        var seen: Set<String> = []
        return screens.compactMap { screen in
            guard let section = screen.section else { return .screen(screen.id) }
            return seen.insert(section).inserted ? .section(section) : nil
        }
    }

    /// A section's production screens, in order. Explorations follow the
    /// screen they are about, so they have no place of their own.
    func orderedScreens(in section: String) -> [String] {
        (self.section(section)?.screens ?? []).filter { screen($0)?.isExploration == false }
    }
}

// MARK: - Edits

extension DocumentModel {
    /// Up to every screen in one row, and what the file has if that is more.
    func columnChoices(_ section: ProjectInfo.SectionInfo) -> [Int] {
        let all = Array(1...max(section.screens.count, 1))
        return all + [section.columns].compactMap { $0 }.filter { !all.contains($0) }
    }

    var sections: [ProjectInfo.SectionInfo] { project?.sections ?? [] }

    /// The open screen, to start a new section with; nil when it is in one.
    var screenOutsideSections: String? { currentScreen.flatMap { $0.section == nil ? $0.id : nil } }

    /// Runs an edit to the sections, then says what it did.
    @discardableResult
    private func editSections(_ request: [String: Any], _ failure: String, _ done: (ProjectInfo) -> String) -> [String: Any]? {
        guard let core else { return nil }
        do {
            let reply = try core.call(request)
            refreshProject()
            movedPicked += 1
            if let project { announce(done(project), afterSheet: true) }
            return reply
        } catch {
            report(error, failure)
            return nil
        }
    }

    /// Makes a section and picks it in the sidebar. The core names its file.
    func newSection(_ name: String, with screen: String?) -> Bool {
        let request: [String: Any] = ["cmd": "new_section", "name": name, "screens": screen.map { [$0] } ?? []]
        let reply = editSections(request, "Couldn’t create the section") { project in
            let first = screen.flatMap(project.screen).map { " with \($0.name)" } ?? ""
            return "Created section \(name)\(first)"
        }
        guard let reply else { return false }
        if let id = (reply["section"] as? [String: Any])?["id"] as? String { pick(.section(id)) }
        return true
    }

    func renameSection(_ id: String, to name: String) -> Bool {
        editSections(["cmd": "set_section", "section": id, "name": name], "Couldn’t rename the section") { _ in "Renamed to \(name)" } != nil
    }

    /// How many screens a section shows in a row; nil leaves it to the app.
    func setColumns(_ columns: Int?, of id: String) {
        guard let section = project?.section(id), section.columns != columns else { return }
        editSections(["cmd": "set_section", "section": id, "columns": columns ?? NSNull()], "Couldn’t change the section") { _ in
            "\(section.name), \(columns.map(perRow) ?? "automatic screens per row")"
        }
    }

    func perRow(_ columns: Int) -> String { "\(columns) screen\(columns == 1 ? "" : "s") per row" }

    /// Deletes a section with its notes. Its screens stay.
    func removeSection(_ id: String) {
        guard let section = project?.section(id) else { return }
        editSections(["cmd": "remove_section", "section": id], "Couldn’t remove the section") { _ in
            "Removed section \(section.name). Its screens are still in the project"
        }
    }

    func saveNote(_ text: String, after: String?, id: String?, in section: String) -> Bool {
        let note: [String: Any] = ["text": text, "after": after ?? NSNull()]
        var request: [String: Any] = ["cmd": "set_section", "section": section]
        if let id { request["notes"] = [id: note] } else { request["addNote"] = note }
        return editSections(request, "Couldn’t save the note") { project in
            "\(id == nil ? "Added" : "Saved") note, \(place(ofNoteAfter: after, in: project))"
        } != nil
    }

    func deleteNote(_ id: String, in section: String) {
        editSections(["cmd": "set_section", "section": section, "notes": [id: NSNull()]], "Couldn’t delete the note") { _ in "Deleted note" }
    }

    /// Puts a note after another screen of its section, or before them all.
    func moveNote(_ id: String, in section: String, after: String?) {
        guard let note = project?.note(id, in: section), note.after != after else { return }
        editSections(["cmd": "set_section", "section": section, "notes": [id: ["after": after ?? NSNull()] as [String: Any]]], "Couldn’t move the note") { project in
            "Note, moved \(place(ofNoteAfter: after, in: project))"
        }
    }

    private func place(ofNoteAfter screen: String?, in project: ProjectInfo) -> String {
        screen.map { "after \(project.screen($0)?.name ?? $0)" } ?? "to the start of the section"
    }

    /// Puts a screen in a section, or in none, at a place among the screens there.
    func placeScreen(_ id: String, in section: String?, at index: Int) {
        guard let screen = project?.screen(id) else { return }
        let request: [String: Any] = ["cmd": "place_screen", "screen": id, "section": section ?? NSNull(), "index": max(0, index)]
        editSections(request, "Couldn’t move the screen") { project in
            let of = section.flatMap(project.section).map { " in \($0.name)" }
            let position: (at: Int, count: Int)? = section.map { s in
                let shown = project.section(s)?.screens ?? []
                return (shown.firstIndex(of: id) ?? 0, shown.count)
            } ?? project.places.firstIndex(of: .screen(id)).map { ($0, project.places.count) }
            let out = section == nil && screen.section != nil ? " out of its section" : ""
            guard let position else { return "\(screen.name), moved\(out)" }
            return "\(screen.name), moved\(out) to position \(position.at + 1) of \(position.count)\(of ?? "")"
        }
    }

    /// Moves a screen to the end of a section.
    func moveScreen(_ id: String, toSection section: String) {
        placeScreen(id, in: section, at: project?.orderedScreens(in: section).count ?? 0)
    }

    /// Takes a screen out of its section, to right after it.
    func moveOutOfSection(_ id: String) {
        guard let project, let section = project.screen(id)?.section else { return }
        let left = project.orderedScreens(in: section).filter { $0 != id }
        let at = project.places.firstIndex(of: .section(section)) ?? project.places.count
        placeScreen(id, in: nil, at: left.isEmpty ? at : at + 1)
    }

    /// Moves a section among the screens and sections in the order.
    func placeSection(_ id: String, at index: Int) {
        guard let project, let section = project.section(id) else { return }
        let others = project.places.filter { $0 != .section(id) }
        let own = Set(section.screens)
        let screens = project.screens.filter { !own.contains($0.id) }
        // The core counts screens, so this is the first one of what it goes before.
        let next = others.indices.contains(index) ? others[index] : nil
        let at = screens.firstIndex { next == ($0.section.map { .section($0) } ?? .screen($0.id)) } ?? screens.count
        editSections(["cmd": "reorder_section", "section": id, "index": at], "Couldn’t move the section") { project in
            let place = project.places.firstIndex(of: .section(id)) ?? 0
            return "\(section.name), moved to position \(place + 1) of \(project.places.count)"
        }
    }

    // MARK: What is picked

    /// Picks a section or note, in place of a layer or component.
    func pick(_ row: SectionRow) {
        componentID = nil
        selection = nil
        sectionRow = row
    }

    /// Lets go of a section or note that is gone, as after an undo.
    func leaveMissingSectionRow() {
        switch sectionRow {
        case .section(let id)? where project?.section(id) == nil: sectionRow = nil
        case .note(let section, let id)? where project?.note(id, in: section) == nil: sectionRow = nil
        default: break
        }
    }

    /// Deletes the picked section or note.
    func deleteSectionRow() {
        switch sectionRow {
        case .section(let id)?: removeSection(id)
        case .note(let section, let id)?: deleteNote(id, in: section)
        case nil: break
        }
    }

    /// What Move Up and the like would do to a screen, section or note: nil
    /// for the ways it can't go.
    struct Moves {
        var up, down, top, bottom: (() -> Void)?
    }

    private func moves(from index: Int?, of count: Int, _ move: @escaping (Int) -> Void) -> Moves {
        guard let i = index else { return Moves() }
        let up = i > 0, down = i < count - 1
        return Moves(up: up ? { move(i - 1) } : nil, down: down ? { move(i + 1) } : nil,
                     top: up ? { move(0) } : nil, bottom: down ? { move(count - 1) } : nil)
    }

    /// Within its section, or among the sections and screens in none.
    func moves(ofScreen id: String) -> Moves {
        guard let project, let screen = project.screen(id), !screen.isExploration else { return Moves() }
        if let section = screen.section {
            let screens = project.orderedScreens(in: section)
            return moves(from: screens.firstIndex(of: id), of: screens.count) { self.placeScreen(id, in: section, at: $0) }
        }
        return moves(from: project.places.firstIndex(of: .screen(id)), of: project.places.count) { self.placeScreen(id, in: nil, at: $0) }
    }

    /// For the section or note picked in the sidebar, or else the open screen.
    var pickedMoves: Moves { sectionRow.map(moves(of:)) ?? screenID.map(moves(ofScreen:)) ?? Moves() }

    func moves(of row: SectionRow) -> Moves {
        guard let project else { return Moves() }
        switch row {
        case .section(let id):
            return moves(from: project.places.firstIndex(of: .section(id)), of: project.places.count) { self.placeSection(id, at: $0) }
        case .note(let section, let id):
            guard let note = project.note(id, in: section) else { return Moves() }
            let stops: [String?] = [nil] + (project.section(section)?.screens ?? [])
            return moves(from: stops.firstIndex(of: note.after), of: stops.count) { self.moveNote(id, in: section, after: stops[$0]) }
        }
    }
}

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
            Button("Add Note After…") { model.sectionSheet = .newNote(section: section, after: screen.id) }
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
        if let move { move() } else { NSSound.beep() }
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

// MARK: - Sidebar rows

/// A row of the sidebar's Screens group.
enum ScreenListRow: Hashable, Identifiable {
    case screen(String)
    case section(String)
    case note(section: String, id: String)
    var id: Self { self }
}

extension ProjectInfo {
    /// The Screens group: screens and sections in order, and in each open
    /// section its screens and notes.
    func screenList(closed: Set<String>) -> [ScreenListRow] {
        // Sections of explorations alone have no place in the order.
        let last = sections.map { Place.section($0.id) }.filter { !places.contains($0) }
        return (places + last).flatMap { place -> [ScreenListRow] in
            switch place {
            case .screen(let id): return [.screen(id)]
            case .section(let id):
                guard let section = section(id), !closed.contains(id) else { return [.section(id)] }
                func notes(_ after: String?) -> [ScreenListRow] {
                    section.notes.filter { $0.after == after }.map { .note(section: id, id: $0.id) }
                }
                return [.section(id)] + notes(nil) + section.screens.flatMap { [.screen($0)] + notes($0) }
            }
        }
    }

    /// The section a row belongs to, itself for a section's own row.
    func section(of row: ScreenListRow) -> String? {
        switch row {
        case .screen(let id): screen(id)?.section
        case .section(let id), .note(let id, _): id
        }
    }
}

extension DocumentModel {
    /// Drag reordering in the Screens group. A row dropped between two rows of
    /// a section goes into that section, and one dropped at its end stays in
    /// the section it was in. From the keyboard, the Screen menu does the same.
    func dropRow(_ from: Int, at to: Int, in rows: [ScreenListRow]) {
        guard let project, rows.indices.contains(from), to != from, to != from + 1 else { return }
        let row = rows[from]
        let before = rows[..<to].filter { $0 != row }, after = rows[to...].filter { $0 != row }
        let own = project.section(of: row)
        var target: String?
        if let last = before.last, let above = project.section(of: last) {
            let inside = after.first.map { $0 != .section(above) && project.section(of: $0) == above } ?? false
            // Right under the name of a section that is closed or empty is in it too.
            if inside || own == above || last == .section(above) { target = above }
        }
        /// The production screens of the target above the drop.
        let screens = before.filter { if case .screen(let id) = $0 { project.screen(id)?.isExploration == false && project.screen(id)?.section == target } else { false } }
        /// The sections and screens in none above it.
        let places = before.filter { row in
            switch row {
            case .section: true
            case .screen(let id): project.screen(id)?.section == nil
            case .note: false
            }
        }
        switch row {
        case .screen(let id):
            placeScreen(id, in: target, at: target == nil ? places.count : screens.count)
        case .section(let id):
            // It has no place in the order without a production screen.
            guard project.places.contains(.section(id)) else { return NSSound.beep() }
            placeSection(id, at: places.count)
        case .note(let section, let id):
            guard target == section else { return NSSound.beep() }
            let screen = before.last { if case .screen = $0 { true } else { false } }
            if case .screen(let after)? = screen, project.screen(after)?.section == section {
                moveNote(id, in: section, after: after)
            } else {
                moveNote(id, in: section, after: nil)
            }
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
