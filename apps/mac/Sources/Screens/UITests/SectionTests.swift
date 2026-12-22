import AppKit

/// Sections (`Sections.swift`): their rows and notes in the sidebar, moving
/// things in and out of them, and the sheets that name a section or write a note.
extension UITests {
    func sections() async {
        model.open(work.appendingPathComponent("sections/mine"))
        await wait("the screen") { model.reply != nil }
        model.selection = nil
        model.inspectorTab = .design
        await pause(600)
        await sectionRows()
        await movingRows()
        await sectionKeyboard()
        await sectionSheets()
    }

    private var sidebar: Element? { window?.first("Outline", "Sidebar") }

    /// The rows before the layers, as VoiceOver reads them.
    private var rows: [String] {
        let rows = sidebar?.all.filter { ["Heading", "StaticText"].contains($0.role) }.map(\.line) ?? []
        return Array(rows.prefix { $0 != "Heading Layers" })
    }

    private var order: [String] { model.project?.screens.map(\.id) ?? [] }
    private var flow: [String] { model.project?.section("flow")?.screens ?? [] }

    private func undo() async {
        model.undo()
        await pause(200)
    }

    private func sectionRows() async {
        group("Sections: what VoiceOver finds")
        guard let window else { return check("the main window", false) }
        save(window.outline(), as: "sections.txt")
        checkBasics(window)
        let open = [
            "Heading Screens", "StaticText Main flow = Section, 3 screens, expanded", "StaticText Three steps at most = Note",
            "StaticText Home", "StaticText People skip this one = Note", "StaticText Home B = Exploration of Home",
            "StaticText What's new", "StaticText Settings", "StaticText Later = Section, 0 screens, expanded",
        ]
        check("sections stand in the order, with their screens and notes", rows, are: open)
        await screenshots("sections")
        for step in [TextSize.Step.larger, .largest] {
            TextSize.shared.step = step
            await pause(600)
            if let window = self.window { checkBasics(window, in: "\(step)") }
            await screenshot("text-\(step)-sections")
        }
        TextSize.shared.step = .standard
        await pause(500)

        func size() -> CGSize? { sidebar?.first("StaticText", "Three steps at most")?.frame.size }
        let before = size()
        model.pick(.note(section: "flow", id: "goal"))
        await pause(300)
        sidebar?.focus()
        await pause(200)
        check("picking a row keeps its text the same size", size(), is: before)
        model.pick(.section("flow"))
        await pause(300)
        await press(.left)
        await pause(300)
        check("Left Arrow closes a section", rows.prefix(3).map { $0 }, are: ["Heading Screens", "StaticText Main flow = Section, 3 screens, collapsed", "StaticText Settings"])
        await press(.right)
        await pause(300)
        check("Right Arrow opens it", rows, are: open)
        await press(.down)
        await pause(200)
        check("arrows go through notes too", model.sectionRow, is: .note(section: "flow", id: "goal"))
        check("the open screen stays", model.screenID, is: "home")
    }

    private func movingRows() async {
        group("Sections: moving")
        check("the screens start apart", order, is: ["home", "settings", "whats-new"])
        model.moves(ofScreen: "home").down?()
        check("a screen moves within its section, which stays first", order, is: ["whats-new", "settings", "home"])
        check("its exploration goes with it", flow, is: ["whats-new", "home", "home-b"])
        await undo()
        model.moves(ofScreen: "settings").up?()
        check("a screen moves past a whole section", order, is: ["settings", "home", "whats-new"])
        await undo()
        model.moves(of: .section("flow")).down?()
        check("a section moves with its screens", order, is: ["settings", "home", "whats-new"])
        await undo()
        model.moves(of: .note(section: "flow", id: "goal")).down?()
        check("a note moves to after a screen", model.project?.note("goal", in: "flow")?.after, is: "home")
        await undo()

        // Rows: flow, goal, home, why, home-b, whats-new, settings, later.
        func drop(_ from: Int, _ to: Int) {
            if let list = model.project?.screenList(closed: []) { model.dropRow(from, at: to, in: list) }
        }
        drop(6, 5)
        check("a screen dropped among a section's goes in there", [flow, order], is: [["home", "home-b", "settings", "whats-new"], ["home", "settings", "whats-new"]])
        await undo()
        check("one undo takes it out again", [flow, order], is: [["home", "home-b", "whats-new"], ["home", "settings", "whats-new"]])
        drop(5, 7)
        check("one dropped past the section leaves it", [flow, order], is: [["home", "home-b"], ["home", "settings", "whats-new"]])
        await undo()
        drop(6, 8)
        check("one dropped on an empty section goes in there", model.project?.section("later")?.screens, is: ["settings"])
        await undo()
        drop(6, 0)
        check("one dropped at the top stays in none", [model.project?.screen("settings")?.section, order.first], is: [nil, "settings"])
        await undo()
        model.moveOutOfSection("home-b")
        await pause(300)
        check("an exploration in no section is in its own group", Array(rows.suffix(2)), are: ["Heading Exploration", "StaticText Home B = Exploration of Home"])
        await undo()
        check("nothing went wrong on the way", model.errorMessage, is: nil)
    }

    private func openSheet(_ target: SectionSheetTarget) async -> Bool {
        model.sectionSheet = target
        let opened = await wait("the sheet") { sheet?.first("Button", "Cancel") != nil }
        await pause(400)
        return opened
    }

    private func sectionKeyboard() async {
        group("Sections: keyboard")
        model.pick(.note(section: "flow", id: "goal"))
        await pause(300)
        for title in ["File", "Screen"] {
            if let menu = NSApp.mainMenu?.items.first(where: { $0.title == title })?.submenu {
                menu.delegate?.menuNeedsUpdate?(menu)
                menu.update()
            }
        }
        model.sectionRow = nil
        model.screenID = "settings"
        await pause(300)
        await press(.up, [.command, .control])
        await wait("the move") { order.first == "settings" }
        check("⌃⌘↑ moves the open screen, though the menu was last open for a note", order, is: ["settings", "home", "whats-new"])
        await press(.text("z"), .command)
        await wait("undo") { order.first == "home" }

        await press(.text("n"), [.command, .control])
        await wait("the sheet") { sheet != nil }
        await pause(400)
        await type("Account")
        await press(.enter)
        await wait("the section") { model.project?.section("account") != nil }
        await wait("the sheet to close") { sheet == nil }
        check("⌃⌘N makes a section with the open screen", model.project?.section("account")?.screens, is: ["settings"])
        check("it is picked in the sidebar", model.sectionRow, is: .section("account"))
        await pause(300)
        sidebar?.focus()
        await pause(200)
        model.deleteSectionRow()
        check("removing it keeps its screen", [model.project?.section("account")?.id, model.project?.screen("settings")?.id], is: [nil, "settings"])
        check("nothing is picked in its place", model.sectionRow, is: nil)
    }

    private func sectionSheets() async {
        group("Note sheet")
        guard await openSheet(.newNote(section: "flow", after: "home")), let sheet else { return }
        save(sheet.outline(), as: "note-sheet.txt")
        checkBasics(sheet)
        check("it can't be empty", sheet.first("Button", "Add")?.enabled, is: false)
        await screenshots("note")
        await largeText("note")
        // Changing the size remakes the form's rows, which lose the focus.
        await tab(to: "Note")
        await type("Skip it")
        await press(.enter)
        await wait("the sheet to close") { self.sheet == nil }
        let added = model.project?.section("flow")?.notes.first { $0.text == "Skip it" }
        check("Return adds the note after the screen", added?.after, is: "home")

        guard await openSheet(.new(screen: "settings")), let made = self.sheet else { return }
        checkBasics(made, in: "new section")
        await screenshot("new-section")
        await largeText("new-section")
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
        check("Escape makes nothing", model.sections.map(\.id).sorted(), is: ["flow", "later"])
    }
}
