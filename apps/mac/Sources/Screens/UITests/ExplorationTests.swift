import AppKit

/// Explorations (`Explorations.swift`): the sidebar group, what marks one on
/// the canvas, Explore a Copy, and the Promote sheet.
extension UITests {
    func explorations() async {
        await open(work.appendingPathComponent("explorations/mine"))
        await wait("the screen") { model.reply != nil }
        model.screenID = "home-b"
        model.selection = nil
        model.inspectorTab = .design
        await pause(600)
        await explorationWindow()
        await exploreACopy()
        await promoteSheet()
    }

    private func explorationWindow() async {
        group("Explorations: what VoiceOver finds")
        guard let window else { return check("the main window", false) }
        save(window.outline(), as: "explorations.txt")
        checkBasics(window)
        let rows = window.first("Outline", "Sidebar")?.all.filter { ["Heading", "StaticText"].contains($0.role) } ?? []
        check("they are a group after the screens, and name the final one", rows.prefix(7).map(\.line), are: [
            "Heading Screens", "StaticText All", "StaticText Home", "StaticText Settings", "StaticText What's new",
            "Heading Exploration", "StaticText Home B = Exploration of Home",
        ])
        check("the canvas says it is one", window.all.contains { $0.name == "Canvas, Home B, exploration of Home" })
        check("the inspector leads to the final screen", window.first("Button", "Open the final screen, Home") != nil)
        await screenshots("exploration")
        // The library lists where components are used, explorations too.
        if let use = try? JSONDecoder().decode(ComponentPlace.Use.self, from: Data(#"{"id": "sign-in"}"#.utf8)) {
            model.screenID = "home"
            model.componentID = "button"
            await pause(400)
            model.show(use, on: "home-b", at: nil)
            check("a component's use in one opens it", [model.screenID, model.selection, model.componentID], is: ["home-b", "sign-in", nil])
            model.selection = nil
            await pause(300)
        }
        model.showAll = true
        await pause(500)
        await screenshot("exploration-all")
        model.showAll = false
        await pause(500)
    }

    private func exploreACopy() async {
        group("Explore a Copy: keyboard")
        // SwiftUI fills a menu in when it is about to open, and its shortcuts
        // do nothing in this process before that.
        if let menu = NSApp.mainMenu?.items.first(where: { $0.title == "File" })?.submenu {
            menu.delegate?.menuNeedsUpdate?(menu)
            menu.update()
        }
        await press(.text("n"), [.command, .option])
        await wait("the copy") { model.screenID == "home-c" }
        check("⌥⌘N copies the open screen, for the same final screen", model.currentScreen.map(model.explorationTitle), is: "Exploration of Home")
        check("its file is in explorations", read("explorations/mine/explorations/home-c.json").contains("Good to see you"))
        await press(.text("z"), .command)
        await wait("undo") { model.project?.screen("home-c") == nil }
        check("undo takes it away and opens the final screen", model.screenID, is: "home")
        check("nothing went wrong on the way", model.errorMessage, is: nil)
    }

    private func openPromote() async -> Bool {
        model.startPromoting("home-b")
        let opened = await wait("the Promote sheet") { sheet?.first("Button", "Cancel") != nil }
        await pause(400)
        return opened
    }

    private func promoteSheet() async {
        group("Promote sheet: what VoiceOver finds")
        model.componentID = "button"
        guard await openPromote(), let sheet else { return }
        check("it opens over the exploration, not a component", model.componentID, is: nil)
        save(sheet.outline(), as: "promote-sheet.txt")
        checkBasics(sheet)
        func says(_ text: String) -> Bool { self.sheet?.all.contains { ($0.name + $0.state).contains(text) } == true }
        check("it warns that the final screen changed", says("Home was changed after this copy was made"))
        check("it lists what to fix", says("uses raw value #f5f6f8"))
        check("it can't be promoted yet", self.sheet?.first("Button", "Replace")?.enabled, is: false)
        await screenshots("promote")
        await largeText("promote")

        group("Promote sheet: keyboard")
        let before = git("explorations/mine", "status", "--porcelain")
        await press(.enter)
        await pause(300)
        check("Return waits until it is ready", self.sheet != nil)
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
        check("Escape changes nothing", git("explorations/mine", "status", "--porcelain"), is: before)

        guard await openPromote() else { return }
        self.sheet?.all.first { $0.role == "Button" && !["Replace", "Cancel"].contains($0.name) }?.press()
        await wait("the sheet to close") { self.sheet == nil }
        await checkSoon("choosing a problem selects its layer", model.selection, is: "card")
        model.set("fill", "{color.surface.default}", on: "card")

        guard await openPromote() else { return }
        await checkSoon("it is ready once that is fixed", self.sheet?.first("Button", "Replace")?.enabled, is: true)
        await screenshot("promote-ready")
        await press(.enter)
        await wait("the sheet to close") { self.sheet == nil }
        await checkSoon("Return replaces the final screen and opens it", model.screenID, is: "home")
        await checkSoon("it has the design, and its own name", [model.reply?.screen.name, model.sources["title"]?["text"]?.string], is: ["Home", "Good to see you"])
        await checkSoon("the exploration is gone", model.project?.explorations.map(\.id), is: [])
        await press(.text("z"), .command)
        await wait("undo") { model.project?.screen("home-b") != nil }
        await checkSoon("one undo brings both back", read("explorations/mine/screens/home.json").contains("Welcome back"))
    }
}
