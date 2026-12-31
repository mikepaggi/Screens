import Foundation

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
        let request: [String: Any] = ["cmd": "new_section", "name": name, "screens": screen.map(row(of:)) ?? []]
        let reply = editSections(request, "Couldn’t create the section") { project in
            let first = screen.map { " with \(self.rowName($0, in: project))" } ?? ""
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

    /// The rows of a section, or of the order for nil, each as its first screen.
    /// Only what has a place in the order.
    private func orderedRows(in section: String?, of project: ProjectInfo) -> [ProjectInfo.Place] {
        let all = section.map { project.orderedScreens(in: $0).map(ProjectInfo.Place.screen) } ?? project.places
        return all.filter { if case .screen(let id) = $0 { project.row(of: id, combined: combinesPlatforms).first == id } else { true } }
    }

    /// The name of a screen's row in the sidebar.
    func rowName(_ id: String, in project: ProjectInfo) -> String {
        let row = project.row(of: id, combined: combinesPlatforms)
        return row.count > 1 ? project.viewName(row) : project.screen(id)?.name ?? id
    }

    /// Puts a screen in a section, or in none, at a place among the rows there.
    /// The platforms that share its row go along, unless it is moved `alone`:
    /// then `index` counts screens, as on All Screens, which shows each.
    func placeScreen(_ id: String, in section: String?, at index: Int, alone: Bool = false) {
        guard let project, let screen = project.screen(id) else { return }
        let moving = alone ? [id] : row(of: id)
        var index = max(0, index)
        if !alone {
            let isLeft = { (place: ProjectInfo.Place) in !moving.contains { place == .screen($0) } }
            let all = (section.map { project.orderedScreens(in: $0).map(ProjectInfo.Place.screen) } ?? project.places).filter(isLeft)
            let rows = orderedRows(in: section, of: project).filter(isLeft)
            // The core counts screens, so this is the first one of the row it goes before.
            index = rows.indices.contains(index) ? all.firstIndex(of: rows[index]) ?? all.count : all.count
        }
        let request: [String: Any] = ["cmd": "place_screen", "screen": moving[0], "with": Array(moving.dropFirst()),
                                      "section": section ?? NSNull(), "index": index]
        let name = alone ? screen.name : rowName(id, in: project)
        editSections(request, "Couldn’t move the screen") { project in
            let of = section.flatMap(project.section).map { " in \($0.name)" }
            let position: (at: Int, count: Int)?
            if let section {
                let shown = (project.section(section)?.screens ?? []).filter { alone || self.row(of: $0).first == $0 }
                position = (shown.firstIndex(of: alone ? id : self.row(of: id)[0]) ?? 0, shown.count)
            } else {
                let places = alone ? project.places : self.orderedRows(in: nil, of: project)
                position = places.firstIndex(of: .screen(alone ? id : self.row(of: id)[0])).map { ($0, places.count) }
            }
            let out = section == nil && screen.section != nil ? " out of its section" : ""
            guard let position else { return "\(name), moved\(out)" }
            return "\(name), moved\(out) to position \(position.at + 1) of \(position.count)\(of ?? "")"
        }
    }

    /// Moves a screen to the end of a section.
    func moveScreen(_ id: String, toSection section: String) {
        placeScreen(id, in: section, at: project?.orderedScreens(in: section).count ?? 0)
    }

    /// Takes a screen out of its section, to right after it.
    func moveOutOfSection(_ id: String) {
        guard let project, let section = project.screen(id)?.section else { return }
        let moving = row(of: id), places = orderedRows(in: nil, of: project)
        let left = project.orderedScreens(in: section).filter { !moving.contains($0) }
        let at = places.firstIndex(of: .section(section)) ?? places.count
        placeScreen(id, in: nil, at: left.isEmpty ? at : at + 1)
    }

    /// Moves a section among the rows and sections in the order, or the screens
    /// and sections with `eachScreen`.
    func placeSection(_ id: String, at index: Int, eachScreen: Bool = false) {
        guard let project, let section = project.section(id) else { return }
        let others = (eachScreen ? project.places : orderedRows(in: nil, of: project)).filter { $0 != .section(id) }
        let own = Set(section.screens)
        let screens = project.screens.filter { !own.contains($0.id) }
        // The core counts screens, so this is the first one of what it goes before.
        let next = others.indices.contains(index) ? others[index] : nil
        let at = screens.firstIndex { next == ($0.section.map { .section($0) } ?? .screen($0.id)) } ?? screens.count
        editSections(["cmd": "reorder_section", "section": id, "index": at], "Couldn’t move the section") { project in
            let places = eachScreen ? project.places : self.orderedRows(in: nil, of: project)
            let place = places.firstIndex(of: .section(id)) ?? 0
            return "\(section.name), moved to position \(place + 1) of \(places.count)"
        }
    }

    // MARK: What is picked

    /// Picks a section or note, in place of a layer or component.
    func pick(_ row: SectionRow) {
        libraryItem = nil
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
        let rows = orderedRows(in: screen.section, of: project)
        return moves(from: rows.firstIndex(of: .screen(row(of: id)[0])), of: rows.count) { self.placeScreen(id, in: screen.section, at: $0) }
    }

    /// For the section or note picked in the sidebar, or else the open screen.
    var pickedMoves: Moves { sectionRow.map(moves(of:)) ?? screenID.map(moves(ofScreen:)) ?? Moves() }

    func moves(of row: SectionRow) -> Moves {
        guard let project else { return Moves() }
        switch row {
        case .section(let id):
            let rows = orderedRows(in: nil, of: project)
            return moves(from: rows.firstIndex(of: .section(id)), of: rows.count) { self.placeSection(id, at: $0) }
        case .note(let section, let id):
            guard let note = project.note(id, in: section) else { return Moves() }
            // After the last screen of each row.
            let stops: [String?] = [nil] + (project.section(section)?.screens ?? []).filter { self.row(of: $0).first == $0 }.map { self.row(of: $0).last }
            return moves(from: stops.firstIndex(of: note.after.flatMap { self.row(of: $0).last }), of: stops.count) { self.moveNote(id, in: section, after: stops[$0]) }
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
    /// section its screens and notes. With `combined`, a view's platforms share
    /// the row of the first, with the notes after any of them.
    func screenList(closed: Set<String>, combined: Bool = false) -> [ScreenListRow] {
        // Sections of explorations alone have no place in the order.
        let last = sections.map { Place.section($0.id) }.filter { !places.contains($0) }
        return (places + last).flatMap { place -> [ScreenListRow] in
            switch place {
            case .screen(let id): return row(of: id, combined: combined).first == id ? [.screen(id)] : []
            case .section(let id):
                guard let section = section(id), !closed.contains(id) else { return [.section(id)] }
                func notes(_ after: String?) -> [ScreenListRow] {
                    section.notes.filter { $0.after == after }.map { .note(section: id, id: $0.id) }
                }
                return [.section(id)] + notes(nil) + section.screens.flatMap { id -> [ScreenListRow] in
                    let row = row(of: id, combined: combined)
                    return row.first == id ? [.screen(id)] + row.flatMap(notes) : []
                }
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
            guard project.places.contains(.section(id)) else { return Host.beep() }
            placeSection(id, at: places.count)
        case .note(let section, let id):
            guard target == section else { return Host.beep() }
            let screen = before.last { if case .screen = $0 { true } else { false } }
            if case .screen(let after)? = screen, project.screen(after)?.section == section {
                moveNote(id, in: section, after: self.row(of: after).last)
            } else {
                moveNote(id, in: section, after: nil)
            }
        }
    }
}
