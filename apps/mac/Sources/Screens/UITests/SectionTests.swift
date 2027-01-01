import AppKit

/// Sections (`Sections.swift`): their rows and notes in the sidebar, moving
/// things in and out of them, and the sheets that name a section or write a note.
extension UITests {
    func sections() async {
        await open(work.appendingPathComponent("sections/mine"))
        await wait("the screen") { model.reply != nil }
        model.selection = nil
        model.inspectorTab = .design
        await pause(600)
        await sectionRows()
        await movingRows()
        await sectionKeyboard()
        await sectionAnnouncements()
        await sectionSheets()
        await allScreens()
        await longList()
    }

    /// Many rows scroll by themselves, and the layers stay in view.
    private func longList() async {
        group("Sections: a long list")
        func area(_ name: String) -> CGRect {
            func find(_ e: Element) -> Element? {
                e.children.contains { $0.role == "Outline" && $0.name == name } ? e : e.children.lazy.compactMap(find).first
            }
            return window.flatMap(find)?.frame ?? .zero
        }
        model.pickScreen("home")
        for n in 1...12 { _ = model.saveNote("Note \(n)", after: "whats-new", id: nil, in: "flow") }
        await pause(500)
        let screens = area("Screens"), layers = area("Layers")
        check("which leaves the layers about half", layers.height > 100 && abs(layers.height - screens.height) < 20, "\(screens) and \(layers)")
        let gap = (window?.first("Heading", "Layers")?.frame.minY ?? 0) - screens.maxY
        check("the Layers heading has room above it", gap >= 9, "\(gap)")
        func shown() -> Bool { sidebar?.first("StaticText", "Settings").map { area("Screens").contains($0.frame) } ?? false }
        check("the last screen starts out of sight", !shown())
        model.screenID = "settings"
        await checkSoon("it scrolls into view when opened", shown())
        await screenshot("sections-long")
        await resizing(area)
        model.pick(.section("flow"))
        await pause(300)
        sidebar?.focus()
        await press(.left)
        await pause(300)
        await screenshot("sections-long-closed")
        await checkSoon("closing the section gives its space to the layers", area("Layers").height > layers.height + 50, "\(area("Layers"))")
    }

    /// The steps of the script in `docs/voiceover-testing.md`.
    private func sectionAnnouncements() async {
        group("Sections and All Screens: announcements")
        let undo = { await self.press(.text("z"), .command) }
        let moveDown = { await self.press(.down, [.command, .control]) }
        model.pick(.section("flow"))
        await pause(300)
        sidebar?.focus()
        await pause(300)
        await checkSaid("nothing extra for a row, which VoiceOver reads itself", []) { await press(.down, times: 3) }
        await checkSaid("the checks, when the next screen has other problems", ["Checks: 3 warnings"]) { await press(.down) }
        await checkSaid("the checks again on the way back", ["Checks: All checks pass"]) { await press(.up, times: 2) }
        await checkSaid("where a screen landed", ["Home, moved to position 2 of 3 in Main flow"], after: moveDown)
        await checkSaid("that it was undone", ["Undone"], after: undo)
        await press(.up)
        await pause(200)
        await checkSaid("where a note landed", ["Note, moved after Home"], after: moveDown)
        await checkSaid("that it was undone", ["Undone"], after: undo)
        await press(.up)
        await pause(200)
        await checkSaid("where a section landed", ["Main flow, moved to position 2 of 2"], after: moveDown)
        await checkSaid("that it was undone", ["Undone"], after: undo)
        model.sectionRow = nil
        await pause(200)
        await checkSaid("that every screen is shown", ["Showing all screens"]) { model.showAllScreens = true }
        guard let canvas else { return check("the canvas", false) }
        mainWindow?.makeFirstResponder(canvas)
        await checkSaid("which note → picked", ["Picked note, People skip this one"]) { await press(.right) }
        await checkSaid("which screen → picked, once", ["Picked Home B, exploration of Home. Checks: 3 warnings"]) { await press(.right) }
        await checkSaid("which note ← picked", ["Picked note, People skip this one"]) { await press(.left) }
        await checkSaid("which screen ← picked, once", ["Picked Home. Checks: All checks pass"]) { await press(.left) }
        await checkSaid("which note Tab picked", ["Picked note, People skip this one"]) { await press(.tab) }
        await checkSaid("which screen Shift-Tab picked, once", ["Picked Home"]) { await press(.tab, .shift) }
        await checkSaid("which screen opened", ["Showing Home"]) { await press(.enter) }
    }

    /// The divider between the screens and the layers.
    private func resizing(_ area: (String) -> CGRect) async {
        let fitted = area("Screens").height
        func mouse(_ type: NSEvent.EventType, _ y: CGFloat, clicks: Int = 1) {
            guard let window = mainWindow, let top = window.screen?.frame.maxY else { return }
            let point = window.convertPoint(fromScreen: CGPoint(x: area("Screens").midX, y: top - y))
            guard let event = NSEvent.mouseEvent(
                with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1) else { return }
            window.sendEvent(event)
        }
        func drag(_ distance: CGFloat) async {
            let y = area("Screens").maxY
            mouse(.leftMouseDown, y)
            for part in 1...5 {
                mouse(.leftMouseDragged, y + distance * CGFloat(part) / 5)
                await pause(30)
            }
            mouse(.leftMouseUp, y + distance)
            await pause(300)
        }
        await drag(100)
        await checkSoon("dragging the divider gives the screens more room", abs(area("Screens").height - fitted - 100) < 6, "\(fitted) to \(area("Screens").height)")
        await screenshot("sections-resized")
        await drag(900)
        await checkSoon("some of the layers always show", area("Layers").height > 60, "\(area("Layers"))")
        for click in 1...2 {
            let y = area("Screens").maxY
            mouse(.leftMouseDown, y, clicks: click)
            mouse(.leftMouseUp, y, clicks: click)
        }
        await checkSoon("a double click fits the screens again", abs(area("Screens").height - fitted) < 2, "\(area("Screens").height), not \(fitted)")
        sidebar?.focus()
        await pause(200)
        await press(.tab)
        await checkSoon("Tab reaches the divider", focused?.title, is: "Slider Height of Screens list")
        await press(.up, times: 2)
        await checkSoon("↑ makes the screens shorter", abs(area("Screens").height - fitted + 40) < 2, "\(fitted) to \(area("Screens").height)")
        await press(.down)
        await checkSoon("↓ makes them taller", abs(area("Screens").height - fitted + 20) < 2, "\(fitted) to \(area("Screens").height)")
        await screenshot("sections-divider-focus")
        await press(.enter)
        await checkSoon("Return fits them again", abs(area("Screens").height - fitted) < 2, "\(area("Screens").height), not \(fitted)")
    }

    /// Clicks the canvas where a screen is.
    private func click(_ id: String, count: Int = 1) async {
        guard let canvas, let window = mainWindow, let at = model.allScreens?.screens.first(where: { $0.id == id })?.rect else { return }
        let r = canvas.boardRect(at)
        let point = canvas.convert(CGPoint(x: r.midX, y: r.midY), to: nil)
        for n in 1...count {
            for type in [NSEvent.EventType.leftMouseDown, .leftMouseUp] {
                guard let event = NSEvent.mouseEvent(
                    with: type, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: n, pressure: 1) else { continue }
                if type == .leftMouseDown { canvas.mouseDown(with: event) } else { canvas.mouseUp(with: event) }
            }
        }
        await pause(300)
    }

    private func allScreens() async {
        group("All Screens: what VoiceOver finds")
        model.sectionRow = nil
        model.screenID = "home"
        model.showAllScreens = true
        await pause(600)
        guard let window else { return check("the main window", false) }
        save(window.outline(), as: "all-screens.txt")
        checkBasics(window)
        let found = window.all.first { $0.name == "Canvas, all screens" }?.all.dropFirst().map(\.line) ?? []
        check("sections, screens and notes are in reading order", Array(found), are: [
            "Button Main flow, section, 3 screens", "Slider Screens per row = 3", "Button Three steps at most, note", "Button Home = picked",
            "Button People skip this one, note", "Button Home B, exploration of Home", "Button What's new", "Button Settings", "Button Later, section, 0 screens",
        ])
        check("the window says so", mainWindow?.subtitle, is: "All screens")
        await screenshots("all-screens")
        for step in [TextSize.Step.larger, .largest] {
            TextSize.shared.step = step
            await pause(600)
            if let window = self.window { checkBasics(window, in: "all screens, \(step)") }
            await screenshot("text-\(step)-all-screens")
        }
        TextSize.shared.step = .standard
        await pause(500)
        await checkCanvasText("all screens")

        group("All Screens: keyboard and pointer")
        guard let canvas else { return check("the canvas", false) }
        mainWindow?.makeFirstResponder(canvas)
        await press(.right)
        await checkSoon("→ picks the note after the screen", model.sectionRow, is: .note(section: "flow", id: "why"))
        check("the open screen stays", model.screenID, is: "home")
        await press(.right)
        await checkSoon("→ then picks the next screen in the row", [model.screenID, model.sectionRow?.section], is: ["home-b", nil])
        await press(.left, times: 2)
        await checkSoon("← goes back", [model.screenID, model.sectionRow?.section], is: ["home", nil])
        await press(.down)
        await checkSoon("↓ picks one in the next row", model.screenID, is: "settings")
        model.pickScreen("home")
        func picked() -> String? {
            if let edge = model.sectionEdge { return "\(edge.section) edge" }
            return model.pickedNote?.id ?? model.pickedRow?.section ?? model.screenID
        }
        await press(.tab, .shift, times: 3)
        var visited = [picked() ?? ""]
        for _ in 0..<10 {
            await press(.tab)
            guard mainWindow?.firstResponder === canvas, let id = picked(), id != visited.last else { break }
            visited.append(id)
        }
        check("Tab goes through everything and then leaves the canvas", visited, are: ["flow", "flow edge", "goal", "home", "why", "home-b", "whats-new", "settings", "later"])
        check("and is not stuck there", mainWindow?.firstResponder !== canvas)
        model.pickScreen("settings")
        mainWindow?.makeFirstResponder(canvas)
        await press(.enter)
        await pause(300)
        await checkSoon("Return opens the picked screen", [String(model.showAllScreens), model.screenID ?? ""], are: ["false", "settings"])

        let back = "Back to All Screens"
        await checkSoon("one screen has a button back", self.window?.first("Button", back) != nil)
        self.window?.first("Button", back)?.press()
        await wait("every screen, from the back button") { model.showAllScreens }
        await pause(400)
        await checkSoon("it keeps the screen picked and gives the canvas the keyboard",
              [model.screenID == "settings", mainWindow?.firstResponder === canvas], is: [true, true])
        await checkSoon("it is gone with every screen shown", self.window?.first("Button", back) == nil)
        await press(.enter)
        await pause(300)
        await screenshot("back-button")

        if let menu = NSApp.mainMenu?.items.first(where: { $0.title == "View" })?.submenu {
            menu.delegate?.menuNeedsUpdate?(menu)
            menu.update()
        }
        await press(.text("a"), [.command, .control])
        await wait("every screen") { model.showAllScreens }
        await pause(400)
        await click("home-b")
        await checkSoon("a click picks a screen and stays", [String(model.showAllScreens), model.screenID ?? ""], are: ["true", "home-b"])
        await click("home", count: 2)
        await checkSoon("a double click opens it", [String(model.showAllScreens), model.screenID ?? ""], are: ["false", "home"])

        model.pick(.section("flow"))
        await pause(300)
        sidebar?.focus()
        await press(.up)
        await pause(300)
        await checkSoon("its row is above the first section and shows every screen", model.showAllScreens)
        await press(.down)
        await pause(200)
        await checkSoon("a section can be picked without leaving", [model.showAllScreens, model.sectionRow == .section("flow")], is: [true, true])
        await press(.down, times: 2)
        await pause(300)
        await checkSoon("a screen's row opens it", [String(model.showAllScreens), model.screenID ?? ""], are: ["false", "home"])

        await canvasNotes()
        await canvasSections()
        model.showAllScreens = true
        model.selection = "title"
        await checkSoon("picking a layer goes to its screen", model.showAllScreens, is: false)
        model.selection = nil
        model.showAll = true
        model.showAllScreens = true
        check("it takes the place of all breakpoints", model.showAll, is: false)
        model.showAllScreens = false
        await pause(400)
    }

    /// Making, moving, resizing and removing sections on the canvas.
    private func canvasSections() async {
        group("All Screens: sections")
        model.sectionRow = nil
        model.screenID = "home"
        model.showAllScreens = true
        await pause(500)
        guard let canvas, let window = mainWindow else { return check("the canvas", false) }
        mainWindow?.makeFirstResponder(canvas)
        func mouse(_ type: NSEvent.EventType, _ p: CGPoint, clicks: Int = 1) {
            guard let event = NSEvent.mouseEvent(
                with: type, location: canvas.convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: clicks, pressure: 1) else { return }
            switch type {
            case .leftMouseDown: canvas.mouseDown(with: event)
            case .leftMouseDragged: canvas.mouseDragged(with: event)
            default: canvas.mouseUp(with: event)
            }
        }
        /// Once the mouse is up, Escape leaves All Screens, so one that comes late must not.
        func cancelDrag() async {
            await press(.escape)
            await settle { canvas.canvasDrag == nil }
        }
        func drag(_ from: CGPoint, _ to: CGPoint, shot: String? = nil, cancel: Bool = false) async {
            mouse(.leftMouseDown, from)
            for part in 1...4 {
                mouse(.leftMouseDragged, CGPoint(x: from.x + (to.x - from.x) * CGFloat(part) / 4, y: from.y + (to.y - from.y) * CGFloat(part) / 4))
            }
            await pause(100)
            if let shot { await screenshots(shot) }
            if cancel { await cancelDrag() }
            mouse(.leftMouseUp, to)
            await pause(300)
        }
        func section(_ id: String) -> AllScreensReply.Section? { model.allScreens?.sections.first { $0.id == id } }
        func frame(_ id: String) -> CGRect { section(id).map { canvas.boardRect($0.rect) } ?? .zero }
        func screen(_ id: String) -> CGRect { model.allScreens?.screens.first { $0.id == id }.map { canvas.boardRect($0.rect) } ?? .zero }
        func center(_ r: CGRect) -> CGPoint { CGPoint(x: r.midX, y: r.midY) }
        func name(_ id: String) -> CGPoint { CGPoint(x: frame(id).minX + 10, y: frame(id).minY - 10) }

        // Screens.
        await drag(center(screen("settings")), center(frame("later")), shot: "all-screens-drag")
        await checkSoon("a screen dragged onto an empty section goes in", [flow, model.project?.section("later")?.screens ?? []], is: [["home", "home-b", "whats-new"], ["settings"]])
        await undo()
        await drag(center(screen("settings")), CGPoint(x: screen("whats-new").minX + 3, y: screen("whats-new").midY))
        await checkSoon("one dragged between two in a section goes there", flow, is: ["home", "home-b", "settings", "whats-new"])
        await undo()
        await drag(center(screen("whats-new")), CGPoint(x: screen("settings").minX - 20, y: screen("settings").midY))
        await checkSoon("one dragged out is in none, before what it was dropped by", [flow, order], is: [["home", "home-b"], ["home", "whats-new", "settings"]])
        await undo()
        await drag(center(screen("home")), CGPoint(x: screen("home").midX + 8, y: screen("home").midY + 8))
        check("one dropped where it was stays, with nothing to undo", [flow, order], is: [["home", "home-b", "whats-new"], ["home", "settings", "whats-new"]])
        await drag(center(screen("settings")), center(frame("later")), cancel: true)
        await checkSoon("Escape cancels a drag", model.project?.section("later")?.screens, is: [])
        check("and All Screens stays", model.showAllScreens)

        // Notes.
        func note(_ id: String) -> CGPoint { model.allScreens?.notes.first { $0.id == id }.map { CGPoint(x: canvas.noteFrame($0).minX + 12, y: canvas.noteFrame($0).minY + 12) } ?? .zero }
        func after(_ id: String) -> String? { model.project?.note(id, in: "flow")?.after }
        /// A picked note is larger, over the ones beside it.
        func unpick() async {
            model.pickScreen("settings")
            await pause(200)
        }
        await unpick()
        if let goal = model.allScreens?.notes.first(where: { $0.id == "goal" }) {
            let before = canvas.noteFrame(goal), at = note("goal")
            mouse(.leftMouseDown, at)
            check("a note keeps its shape when pressed", canvas.noteFrame(goal), is: before)
            mouse(.leftMouseDragged, CGPoint(x: at.x + 40, y: at.y + 30))
            check("and while it is dragged", canvas.noteFrame(goal), is: before)
            await cancelDrag()
            mouse(.leftMouseUp, at)
            // One already picked may be larger, and stays so.
            await pause(200)
            let picked = canvas.noteFrame(goal)
            mouse(.leftMouseDown, at)
            mouse(.leftMouseDragged, CGPoint(x: at.x + 40, y: at.y + 30))
            check("as does a picked one", canvas.noteFrame(goal), is: picked)
            await cancelDrag()
            mouse(.leftMouseUp, at)
            await pause(200)
        }
        let beside = CGPoint(x: screen("whats-new").midX + 6, y: screen("whats-new").midY)
        await unpick()
        await drag(note("goal"), beside, shot: "all-screens-drag-note")
        await checkSoon("a note dragged past a screen follows it", after("goal"), is: "whats-new")
        await undo()
        await unpick()
        if let all = model.allScreens, let project = model.project, let why = all.notes.first(where: { $0.id == "why" }) {
            let drop = all.drop(.note(section: "flow", id: "goal"), at: CGPoint(x: why.rect.maxX + 5, y: why.rect.midY), moved: 0, in: project)
            check("the line by another note is where the note will be", drop?.line.minX, is: why.rect.minX - 60)
        }
        await drag(note("goal"), CGPoint(x: note("why").x + 20, y: note("why").y + 20), shot: "all-screens-drag-note-beside")
        await checkSoon("a note dragged onto another follows the same screen", after("goal"), is: "home")
        await settle { self.model.allScreens?.notes.map(\.screensBefore) == [1, 1] }
        let pair = model.allScreens?.notes.map(\.rect) ?? []
        check("and stands beside it, not over or under it", pair.count == 2 && pair[0].minY == pair[1].minY && pair[0].maxX < pair[1].minX)
        await unpick()
        await screenshot("all-screens-notes-beside")
        await undo()
        await unpick()
        await drag(note("why"), CGPoint(x: screen("home-b").midX + 6, y: screen("home-b").midY))
        await checkSoon("a note can follow an exploration", after("why"), is: "home-b")
        await undo()
        await unpick()
        await drag(note("why"), CGPoint(x: screen("home").minX + 4, y: screen("home").midY))
        await checkSoon("one dragged before the first screen is at the start", after("why"), is: nil)
        await undo()
        await unpick()
        await drag(note("why"), center(screen("settings")), shot: "all-screens-drag-note-out")
        check("one dragged out of its section stays", after("why"), is: "home")
        await unpick()
        await drag(note("why"), beside, cancel: true)
        check("Escape cancels that too", after("why"), is: "home")

        // Sections.
        await drag(name("flow"), CGPoint(x: screen("settings").maxX + 20, y: screen("settings").midY), shot: "all-screens-drag-section")
        await checkSoon("a section dragged by its name moves with its screens", order, is: ["settings", "home", "whats-new"])
        await undo()
        await press(.down, [.command, .control])
        await checkSoon("⌃⌘↓ moves the picked section", order, is: ["settings", "home", "whats-new"])
        await undo()

        /// The sections from top to bottom, in the sidebar as it is on screen.
        func listed() -> [String] {
            (self.window?.all ?? []).filter { $0.role == "StaticText" && $0.name.contains(", section, ") }.map { String($0.name.prefix { $0 != "," }) }
        }
        func onCanvas() -> [String] {
            (model.allScreens?.sections ?? []).sorted { $0.rect.minY < $1.rect.minY }.map { model.project?.section($0.id)?.name ?? $0.id }
        }
        await drag(name("later"), CGPoint(x: name("later").x, y: frame("flow").minY - 20), shot: "all-screens-drag-empty")
        check("an empty section stays last, in both", [listed(), onCanvas()], is: [["Main flow", "Later"], ["Main flow", "Later"]])
        model.moveScreen("settings", toSection: "later")
        await pause(300)
        // By its name, and only until its lower edge is past the middle of the next.
        let far = frame("later").midY - frame("flow").maxY + 6
        await drag(name("flow"), CGPoint(x: name("flow").x, y: name("flow").y + far))
        await checkSoon("a section dragged down is after the next one, on the canvas", onCanvas(), are: ["Later", "Main flow"])
        await checkSoon("and in the sidebar", listed(), are: ["Later", "Main flow"])
        await screenshots("all-screens-sections-moved")
        let back = frame("later").midY - frame("flow").minY - 6
        await drag(name("flow"), CGPoint(x: name("flow").x, y: name("flow").y + back))
        await checkSoon("dragged up, it is first again", onCanvas(), are: ["Main flow", "Later"])
        await checkSoon("and in the sidebar too", listed(), are: ["Main flow", "Later"])
        await undo()
        await checkSoon("undo changes both", [listed(), onCanvas()], is: [["Later", "Main flow"], ["Later", "Main flow"]])
        await undo()
        await undo()
        await checkSoon("and all of it can be undone", [flow, model.project?.section("later")?.screens ?? []], is: [["home", "home-b", "whats-new"], []])

        // Its edge.
        guard let flowSection = section("flow"), flowSection.edges.count == 3 else { return check("the section's edges", false) }
        let edge = CGPoint(x: frame("flow").maxX, y: frame("flow").midY)
        let two = canvas.boardRect(CGRect(x: flowSection.edges[1], y: 0, width: 0, height: 0)).minX
        await drag(edge, CGPoint(x: two + 4, y: edge.y), shot: "all-screens-drag-edge")
        await checkSoon("dragging the edge changes the screens in a row", model.project?.section("flow")?.columns, is: 2)
        check("and they wrap", screen("whats-new").minY > screen("home").minY)
        await undo()
        await checkSoon("undo puts them back", model.project?.section("flow")?.columns, is: nil)
        model.pickScreen("home")
        await press(.tab, .shift, times: 2)
        await checkSoon("Tab reaches the edge", model.sectionEdge, is: SectionEdge(section: "flow"))
        await press(.enter)
        await checkSaid("the new number", ["Main flow, 2 screens per row"]) { await press(.left) }
        await screenshots("all-screens-edge")
        await press(.left)
        await checkSoon("Return, then arrows change it", model.project?.section("flow")?.columns, is: 1)
        await checkSaid("that there are no fewer", ["Already 1 screen per row"]) { await press(.left) }
        await press(.enter)
        await press(.right)
        await checkSoon("after Return again, arrows pick", [model.project?.section("flow")?.columns, model.sectionEdge == nil ? 0 : 1], is: [1, 0])
        let slider = self.window?.all.first { $0.name == "Screens per row" }
        check("VoiceOver has it as a slider", slider?.line, is: "Slider Screens per row = 1")
        model.setColumns(nil, of: "flow")
        await pause(300)

        // Names and menus.
        if let settings = model.allScreens?.screens.first(where: { $0.id == "settings" }) {
            model.pickScreen("settings")
            let menu = canvas.allScreensMenu(for: .screen(settings)), move = menu.items.first { $0.title == "Move to Section" }?.submenu
            check("a screen's menu moves it to a section, or a new one", move?.items.map(\.title) ?? [], are: ["Main flow", "Later", "New Section…"])
            move?.performActionForItem(at: 2)
            await wait("the sheet, from the menu") { sheet?.first("Button", "Create") != nil }
            await pause(400)
            await type("Account")
            await press(.enter)
            await wait("the sheet to close") { sheet == nil }
            await checkSoon("New Section makes one with the screen, on the canvas", section("account")?.columns, is: 1)
            check("and picks it", model.sectionRow, is: .section("account"))
            await undo()
        }
        mouse(.leftMouseDown, name("flow"))
        mouse(.leftMouseUp, name("flow"))
        await checkSoon("a click on its name picks a section", model.sectionRow, is: .section("flow"))
        await screenshots("all-screens-section")
        await press(.enter)
        await wait("the sheet, from Return") { sheet?.first("Button", "Rename") != nil }
        await pause(400)
        await type("Start")
        await press(.enter)
        await wait("the sheet to close") { sheet == nil }
        await checkSoon("Return renames it", model.project?.section("flow")?.name, is: "Start")
        await undo()
        let menu = section("flow").map { canvas.allScreensMenu(for: .section($0)) }
        check("its menu", menu?.items.map(\.title) ?? [], are: ["Rename Section…", "Add Note…", "Move Down", "Screens per Row", "Remove Section"])
        check("the numbers in it", menu?.items.first { $0.title == "Screens per Row" }?.submenu?.items.map(\.title) ?? [], are: ["Automatic", "1", "2", "3"])
        await pause(300)
        mainWindow?.makeFirstResponder(canvas)
        model.pick(.section("flow"))
        await press(.delete)
        await checkSoon("Delete removes it and keeps its screens", [model.project?.section("flow")?.id, model.project?.screen("home")?.id], is: [nil, "home"])
        await undo()
        await checkSoon("undo brings it back", flow, is: ["home", "home-b", "whats-new"])
        model.showAllScreens = false
        model.sectionRow = nil
        model.screenID = "home"
        await pause(300)
    }

    /// Picking, editing, adding and deleting notes on the canvas.
    private func canvasNotes() async {
        group("All Screens: notes")
        let text = NoteText.of("**Bold**, *italic* and `code`\n- [Site](https://example.com)\n* [File](file:///etc/hosts)\n2 * 3 * 4")
        check("VoiceOver gets the words without the symbols", text.spoken, is: "Bold, italic and code\nSite\nFile\n2 * 3 * 4")
        check("only web and email links can be opened", text.links.map(\.absoluteString), are: ["https://example.com"])

        model.showAllScreens = true
        await pause(400)
        guard let canvas, let why = model.allScreens?.notes.first(where: { $0.id == "why" }) else { return check("the note", false) }
        func click(count: Int) {
            guard let window = mainWindow else { return }
            let r = canvas.noteFrame(why), point = canvas.convert(CGPoint(x: r.midX, y: r.midY), to: nil)
            for n in 1...count {
                guard let event = NSEvent.mouseEvent(
                    with: .leftMouseDown, location: point, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: n, pressure: 1) else { return }
                canvas.mouseDown(with: event)
                canvas.mouseUp(with: event)
            }
        }
        // How much fits depends on how wide earlier parts left the sidebars.
        canvas.zoom(by: 0.14 / canvas.zoom)
        await pause(200)
        click(count: 1)
        await checkSoon("a click picks a note, in the sidebar too", model.sectionRow, is: why.row)
        await screenshots("all-screens-note")
        for note in model.allScreens?.notes ?? [] {
            let card = NoteCard(model.noteText(note), in: canvas.boardRect(note.rect), picked: false)
            check("\(note.id) can be read at 14%", card.text != nil)
            let picked = NoteCard(model.noteText(note), in: canvas.boardRect(note.rect), picked: true)
            check("and when it is picked", picked.text != nil)
        }
        let zoom = canvas.zoom
        canvas.zoom(by: 0.4)
        await pause(300)
        check("the picked note can be read zoomed far out", canvas.noteFrame(why).width >= 220)
        await screenshot("all-screens-note-far")
        canvas.zoom(by: zoom / canvas.zoom)
        click(count: 2)
        await wait("the note's sheet") { sheet?.first("Button", "Save") != nil }
        await pause(400)
        await press(.escape)
        await wait("the sheet to close") { sheet == nil }
        await pause(300)

        mainWindow?.makeFirstResponder(canvas)
        await press(.enter)
        await wait("the sheet, from Return") { sheet?.first("Button", "Save") != nil }
        await pause(400)
        await type("- *Never* skip")
        await press(.enter, .option)
        await type("- See [why](https://example.com)")
        await press(.enter)
        await wait("the sheet to close") { sheet == nil }
        let saved = { self.model.project?.note("why", in: "flow")?.text }
        await checkSoon("Return edits it, with Option-Return for a new line", saved(), is: "- *Never* skip\n- See [why](https://example.com)")
        await checkSoon("the keyboard is back on the canvas", mainWindow?.firstResponder === canvas)
        await pause(300)
        let button = { self.window?.all.first { $0.name.hasSuffix("skip\nSee why, note") && $0.role == "Button" } }
        check("VoiceOver finds it by its words", button() != nil)
        await screenshots("all-screens-markdown")
        check("its menu opens its link", canvas.allScreensMenu(for: .note(why)).items.map(\.title), are: [
            "Edit Note…", "Open https://example.com", "Move Up", "Move Down", "Delete Note",
        ])
        await undo()

        _ = model.saveNote("A second. \(String(repeating: "Long notes end in dots. ", count: 12))", after: "home", id: nil, in: "flow")
        await wait("a second note after the screen") { model.allScreens?.notes.count == 3 }
        model.pickScreen("home")
        mainWindow?.makeFirstResponder(canvas)
        await press(.right)
        await settle { self.model.pickedNote != nil }
        let first = model.pickedNote?.id
        await press(.right)
        await settle { self.model.pickedNote?.id != first }
        check("→ goes to the note beside it", [first, model.pickedNote?.id].compactMap { $0 }.sorted(), are: ["note", "why"])
        await screenshot("all-screens-two-notes")
        await press(.right)
        await checkSoon("→ goes on to the next screen from there", model.screenID, is: "home-b")
        model.pickScreen("home")
        await undo()

        let screen = model.allScreens?.screens.first { $0.id == "home" }
        let add = screen.map { canvas.allScreensMenu(for: .screen($0)).items.first { $0.title == "Add Note After…" } } ?? nil
        check("a screen's menu adds a note", add != nil)
        model.pickNote(why)
        mainWindow?.makeFirstResponder(canvas)
        await press(.delete)
        await checkSoon("Delete removes the picked note", model.project?.note("why", in: "flow") == nil)
        check("and picks the open screen", [model.screenID, model.sectionRow?.section], is: ["home", nil])
        await undo()
        await checkSoon("undo brings it back", model.allScreens?.notes.map(\.id) ?? [], are: ["goal", "why"])
        model.showAllScreens = false
        await pause(300)
    }

    private var sidebar: Element? { window?.first("Outline", "Screens") }

    /// The rows of the Screens list, as VoiceOver reads them.
    private var rows: [String] {
        sidebar?.all.filter { ["Heading", "StaticText"].contains($0.role) }.map(\.line) ?? []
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
            "Heading Screens", "StaticText All", "StaticText Main flow, section, 3 screens, expanded", "StaticText Three steps at most, note",
            "StaticText Home", "StaticText People skip this one, note", "StaticText Home B, exploration of Home",
            "StaticText What's new", "StaticText Settings", "StaticText Later, section, 0 screens, expanded",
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

        func size() -> CGSize? { sidebar?.first("StaticText", "Three steps at most, note")?.frame.size }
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
        await checkSoon("Left Arrow closes a section", rows.prefix(4).map { $0 }, are: ["Heading Screens", "StaticText All", "StaticText Main flow, section, 3 screens, collapsed", "StaticText Settings"])
        await press(.right)
        await pause(300)
        await checkSoon("Right Arrow opens it", rows, are: open)
        await press(.down)
        await pause(200)
        await checkSoon("arrows go through notes too", model.sectionRow, is: .note(section: "flow", id: "goal"))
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
        check("an exploration in no section is in its own group", Array(rows.suffix(2)), are: ["Heading Exploration", "StaticText Home B, exploration of Home"])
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
        await checkSoon("⌃⌘↑ moves the open screen, though the menu was last open for a note", order, is: ["settings", "home", "whats-new"])
        await press(.text("z"), .command)
        await wait("undo") { order.first == "home" }

        await press(.text("n"), [.command, .control])
        await wait("the sheet") { sheet != nil }
        await pause(400)
        await type("Account")
        await press(.enter)
        await wait("the section") { model.project?.section("account") != nil }
        await wait("the sheet to close") { sheet == nil }
        await checkSoon("⌃⌘N makes a section with the open screen", model.project?.section("account")?.screens, is: ["settings"])
        await checkSoon("it is picked in the sidebar", model.sectionRow, is: .section("account"))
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
        let added = { self.model.project?.section("flow")?.notes.first { $0.text == "Skip it" } }
        await checkSoon("Return adds the note after the screen", added()?.after, is: "home")
        if let id = added()?.id { model.deleteNote(id, in: "flow") }

        guard await openSheet(.new(screen: "settings")), let made = self.sheet else { return }
        checkBasics(made, in: "new section")
        await screenshot("new-section")
        await largeText("new-section")
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
        check("Escape makes nothing", model.sections.map(\.id).sorted(), is: ["flow", "later"])
    }
}
