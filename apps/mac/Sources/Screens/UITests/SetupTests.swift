import AppKit

/// The welcome screen and the New Project sheet, for a repository with two
/// apps. The panels that choose a folder belong to macOS, so the tests skip them.
extension UITests {
    private var repo: URL { work.appendingPathComponent("app") }
    private func says(_ text: String) -> Bool { window?.all.contains { $0.line.contains(text) } == true }

    private func fileItem(_ title: String) -> NSMenuItem? {
        NSApp.mainMenu?.items.first { $0.title == "File" }?.submenu?.items.first { $0.title == title }
    }

    func projectSetup() async {
        group("New project: the welcome screen")
        model.welcoming = true
        await wait("the welcome screen") { window?.first("Button", "New Project…") != nil }
        if let window { checkBasics(window, in: "welcome") }
        await screenshots("welcome")
        window?.first("Button", "New Project…")?.press()
        await wait("the sheet") { sheet?.first("Button", "Choose Folder…") != nil }

        group("New project: the sheet")
        guard let setup = model.newProject, let start = sheet else { return check("the sheet is open", false) }
        checkBasics(start, in: "folder")
        await screenshots("new-project-folder")
        await checkSaid("where it looks, then what it found", [
            "Looking in app", "Found shop, Next.js, Web; Shop, Xcode project, iOS, iPadOS; 2 design tokens",
        ]) {
            setup.look(in: repo)
            await wait("what was found") { setup.ready }
        }
        await wait("the settings") { sheet?.first("Button", "Create") != nil }
        if let sheet {
            checkBasics(sheet, in: "settings")
            save(sheet.outline(), as: "new-project.txt")
        }
        check("both apps are found", setup.foundApps.map(\.file).sorted(), are: ["ios/Shop.xcodeproj/project.pbxproj", "web/package.json"])
        check("each says which file it is from", says("Found in web/package.json") && says("Found in ios/Shop.xcodeproj/project.pbxproj"))
        check("their platforms are chosen", setup.chosenPlatforms, is: [.ios, .web, .ipados])
        check("the app's tokens are imported", setup.tokens, is: .import)
        check("the project goes to the top of the repository", URL(fileURLWithPath: setup.folder).deletingLastPathComponent().lastPathComponent, is: "app")
        await screenshots("new-project")

        await checkSoon("the keyboard starts at the name", focused?.name ?? "", is: "Name")
        // `tabStops` can't, as every radio button is the same group to it.
        var stops: [String] = []
        for _ in 0..<24 {
            await press(.tab)
            await pause(80)
            stops.append(focused?.name ?? "")
            if stops.last == "Name" { break }
        }
        let buttons = stops.firstIndex(of: "Back").map { Array(stops[$0...].prefix(3)) } ?? []
        check("Tab goes through the form, then the buttons", buttons, are: ["Back", "Cancel", "Create"])
        check("and to each button once", stops.filter { $0 == "Back" }.count, is: 1)
        check("and back to the name", stops.last ?? "", is: "Name")
        await press(.text("a"), .command)
        await type("Till")
        await checkSoon("the folder follows the name", URL(fileURLWithPath: setup.folder).lastPathComponent, is: "Till.screens")
        await press(.text("a"), .command)
        await press(.text(" "))
        await checkSoon("a project needs a name", says("Give the project a name."))
        check("and can't be created without one", !setup.ready)
        await press(.text("a"), .command)
        await type("Till")

        if let ios = setup.foundApps.first(where: { $0.file.hasPrefix("ios") }) { setup.use(ios, false) }
        await wait("the suggestion for the web app") { setup.ready }
        check("leaving out an app leaves out its platforms", setup.chosenPlatforms, is: [.web])
        check("the name stays", setup.name, is: "Till")
        setup.design(for: .android, true)
        await wait("the suggestion with Android") { setup.ready }
        check("Android asks for a larger target", setup.reply?.suggestion.setup.minTouchTarget ?? 0, is: 48)
        await checkSoon("and the sheet says so", says("48 points"))
        setup.design(for: .android, false)
        await wait("the suggestion without Android") { setup.ready }
        setup.design(for: .macos, true)
        await wait("the suggestion with a Mac") { setup.ready }
        setup.first = .macos
        await wait("the suggestion for a Mac first") { setup.ready }
        check("the first platform sets the screen", setup.reply?.suggestion.setup.screen.width ?? 0, is: 1280)
        check("nothing is written yet", !FileManager.default.fileExists(atPath: setup.folder))
        check("importing is offered, and off", sheet?.all.first { $0.name.hasPrefix("Then choose screens to import") }?.state, is: "0")
        setup.importsScreens = true

        // What was found is said on its own when looking takes longer than the sheet does to close.
        await checkSaid("that the project is made", said.count > 2
            ? ["Creating Till", "Created Till", "Import Screens from App. No screens found"]
            : ["Creating Till", "Created Till. Import Screens from App. No screens found"]) {
            sheet?.first("Button", "Create")?.press()
            await wait("the project") { model.core?.root.lastPathComponent == "Till.screens" }
            await wait("the sheet closing") { model.newProject == nil }
            await wait("the app's screens to import") { model.importingScreens && sheet?.first("Button", "Copy for Agent") != nil }
            await wait("what it found to be said") { said.last?.hasSuffix("No screens found") == true }
        }
        check("it opens on its first screen", model.screenID ?? "", is: "home")
        check("the welcome screen is gone", !model.welcoming)
        await press(.escape)
        await wait("that sheet closing") { !model.importingScreens && sheet == nil }
        await checkSoon("nothing says it is still opening", !says("Opening “"))
        await checkSoon("the canvas has the keyboard", NSApp.mainWindow?.firstResponder is CanvasNSView)
        check("it links to the code", read("app/Till.screens/screens.json").contains("\"codeRoot\": \"..\""))
        check("it has the app's tokens", read("app/Till.screens/tokens/theme.tokens.json").contains("brand"))

        group("New project: discarding before the first commit")
        model.showingGit = true
        await wait("the changes") { front?.first("Button", "Discard All…") != nil }
        check("everything can't be discarded", front?.first("Button", "Discard All…")?.enabled, is: false)
        check("and the popover says why", front?.all.contains { $0.line.contains("This project has never been committed") } == true)
        check("nor can the project's settings", front?.first("Button", "Discard changes to Project settings")?.enabled, is: false)
        check("a new screen can", front?.all.contains { $0.role == "Button" && $0.name.hasPrefix("Discard changes to") && $0.enabled } == true)
        if let front { checkBasics(front, in: "new project's changes") }
        await screenshots("new-project-changes")
        await checkSoon("the commit message has the keyboard", focused?.name ?? "", is: "Commit message")
        let reached = await tabStops().map(\.name)
        check("Tab reaches the buttons that are on", reached.contains("Discard changes to Home screen"), reached.joined(separator: ", "))
        check("and passes those that are off", !reached.contains("Discard All…") && !reached.contains("Discard changes to Project settings"), reached.joined(separator: ", "))
        await largeText("new-project-changes")
        await model.gitDiscard(nil)
        check("asking anyway deletes nothing", read("app/Till.screens/screens.json").contains("codeRoot"))
        await press(.escape)
        await wait("Escape closing the popover") { !model.showingGit && front?.first("Button", "Discard All…") == nil }

        group("New project: where there is one")
        await wait("New Screen… in the menu") { fillMenu("File"); return fileItem("New Screen…")?.isEnabled == true }
        await press(.text("n"), .command)
        await wait("New Screen in the new project") { model.creatingScreen && sheet != nil }
        await press(.escape)
        await wait("that sheet closing") { !model.creatingScreen && sheet == nil }
        // The sheet takes a moment to go, and the keys go to it until then.
        await wait("the project's window") { sheet == nil && NSApp.keyWindow?.title == "Till" }
        await wait("New Project… in the menu") { fillMenu("File"); return fileItem("New Project…")?.isEnabled == true }
        await press(.text("n"), [.command, .shift])
        await wait("the sheet") { sheet?.first("Button", "Choose Folder…") != nil }
        model.newProject?.look(in: repo)
        await wait("what was found") { model.newProject?.ready == true }
        await checkSoon("the project there can be opened instead", sheet?.first("Button", "Open Till.screens") != nil)
        model.newProject?.name = "Till"
        await checkSoon("a project is never replaced", says("This folder already has"))
        check("so it can't be created", model.newProject?.ready, is: false)
        if let sheet { checkBasics(sheet, in: "in the way") }
        await screenshots("new-project-taken")
        await largeText("new-project")
        await press(.escape)
        await wait("the sheet closing") { model.newProject == nil }

        group("New project: colors that can't be imported")
        await wait("New Project… in the menu") { fillMenu("File"); return fileItem("New Project…")?.isEnabled == true }
        await press(.text("n"), [.command, .shift])
        await wait("the sheet") { sheet?.first("Button", "Choose Folder…") != nil }
        await checkSaid("that they can't be", ["Looking in native", "Found Shop, Xcode project, iOS, iPadOS. Some files look like design tokens, but can’t be imported"]) {
            model.newProject?.look(in: work.appendingPathComponent("native"))
            await wait("what was found") { model.newProject?.ready == true }
        }
        await checkSoon("the sheet names the asset catalog", says("ios/Assets.xcassets has 2 color sets."))
        check("the starter tokens are used", model.newProject?.tokens, is: .starter)
        let link = "Bring In a Design System’s Tokens"
        for _ in 0..<24 where focused?.name != link {
            await press(.tab)
            await pause(80)
        }
        check("the keyboard gets to the link", focused?.name ?? "", is: link)
        if let sheet { checkBasics(sheet, in: "no tokens to import") }
        await screenshots("new-project-no-tokens")
        await press(.escape)
        await wait("the sheet closing") { model.newProject == nil }

        group("New project: a token file for each theme")
        await wait("New Project… in the menu") { fillMenu("File"); return fileItem("New Project…")?.isEnabled == true }
        await press(.text("n"), [.command, .shift])
        await wait("the sheet") { sheet?.first("Button", "Choose Folder…") != nil }
        await checkSaid("each token once", ["Looking in themed", "Found till, Next.js, Web; 1 design token"]) {
            model.newProject?.look(in: work.appendingPathComponent("themed"))
            await wait("what was found") { model.newProject?.ready == true }
        }
        let dark = "The dark theme of tokens/light.tokens.json"
        await checkSoon("the sheet says which file is the dark theme", says(dark))
        if let sheet { checkBasics(sheet, in: "a dark theme") }
        check("the suggested files come first, the light one before the dark",
              model.newProject?.tokenFiles.map(\.file) ?? [], are: ["tokens/light.tokens.json", "tokens/dark.tokens.json"])
        let isDark = { (name: String?) in name?.contains("tokens/dark.tokens.json") == true }
        for _ in 0..<24 where !isDark(focused?.name) {
            await press(.tab)
            await pause(80)
        }
        check("the keyboard gets to the dark file", isDark(focused?.name))
        check("its name says that it is the dark theme", focused?.line.contains(dark) == true)
        await screenshots("new-project-dark-theme")
        if let setup = model.newProject, let light = setup.reply?.found.tokens.first(where: { $0.darkFor == nil }) {
            setup.import(light, false)
            await checkSoon("not without the light one", !says(dark))
            setup.import(light, true)
        }
        await checkSoon("and again with it", says(dark))
        sheet?.first("Button", "Create")?.press()
        await wait("the project") { model.core?.root.lastPathComponent == "till.screens" }
        await wait("the sheet closing") { model.newProject == nil }
        check("the light file has the tokens", read("themed/till.screens/tokens/light.tokens.json").contains("page"))
        check("the dark one is a mode", read("themed/till.screens/tokens/color-mode/light-dark.tokens.json").contains("page"))
    }
}
