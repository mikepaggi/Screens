import AppKit

/// What VoiceOver really says, as `test-ui.sh speech` writes it down. Not part
/// of the other tests: it needs VoiceOver on, and a person to have let scripts
/// read what it says.
/// How many times VoiceOver's cursor was moved.
@MainActor private var moves = 0

extension UITests {
    private struct Phrase {
        let at: Double
        let text: String
        /// VoiceOver's own hint, some seconds after it enters a list or an area.
        var isHint: Bool { text.hasPrefix("You are currently on") }
    }

    /// Everything VoiceOver has said since the tests started.
    private var phrases: [Phrase] {
        read("spoken.tsv").split(separator: "\n").compactMap { line in
            let parts = line.split(separator: "\t", maxSplits: 1)
            return parts.first.flatMap { Double($0) }.map { Phrase(at: $0, text: parts.count > 1 ? String(parts[1]) : "") }
        }
    }

    /// Lets VoiceOver give its hint about the list or area it just entered, so
    /// that it doesn't fall on the next step. Goes on without one if hints are off.
    private func letHintPass() async {
        let before = phrases.count
        await settle(seconds: 8) { phrases.dropFirst(before).contains(where: \.isHint) }
        await pause(500)
    }

    /// Does something, and checks that VoiceOver then says each of these, in
    /// this order, and isn't on to something else at once. VoiceOver gives only
    /// its last phrase, so one that is replaced at once was cut off or dropped.
    private func checkSpoken(_ name: String, _ wanted: [String], after action: () async -> Void) async {
        guard NSApp.isActive else { return check("VoiceOver says \(name)", false, "another app was in front; run it again and leave the Mac alone") }
        let before = phrases.count
        await action()
        /// The phrases with each text, or nil when one is missing.
        func found() -> [Int]? {
            let new = phrases
            var from = before, at: [Int] = []
            for text in wanted {
                guard from < new.count else { return nil }
                // The message itself, before something that has it in the middle.
                let rest = new[from...]
                guard let i = rest.firstIndex(where: { $0.text == text }) ?? rest.firstIndex(where: { $0.text.contains(text) }) else { return nil }
                at.append(i)
                from = i + 1
            }
            return at
        }
        await settle { found() != nil }
        // Time to say it, before the next step cuts it off.
        await pause(2500)
        let all = phrases
        let heard = all.dropFirst(before).map { "“\($0.text)”" }.joined(separator: "\n        ")
        guard let at = found() else {
            return check("VoiceOver says \(name)", false, "wanted: \(wanted.joined(separator: ", then "))\nfound:  \(heard)"
                + (all.dropFirst(before).contains(where: \.isHint) ? "\nVoiceOver’s own hint came during this step and may have covered it; run it again" : ""))
        }
        /// What came after a phrase, other than a hint, which waits its turn.
        func next(_ i: Int) -> Phrase? { all[(i + 1)...].first { !$0.isHint } }
        // One that starts with the same words says them after all.
        let cut = at.first { i in next(i).map { $0.at - all[i].at < 0.4 && !$0.text.hasPrefix(all[i].text) } ?? false }
        check("VoiceOver says \(name)", cut == nil, cut.map { "“\(all[$0].text)” was replaced at once by “\(next($0)?.text ?? "")”" } ?? "")
    }

    /// Moves VoiceOver's own cursor, as VO with an arrow does, and gives what it says.
    private func voMove(_ move: String) async -> String {
        let before = phrases.count
        let file = work.appendingPathComponent("spoken.tsv.move")
        moves += 1
        try? "\(moves) \(move)".write(to: file, atomically: true, encoding: .utf8)
        await settle(seconds: 1.5) { phrases.count > before }
        await pause(500)
        return phrases.dropFirst(before).filter { !$0.isHint }.map(\.text).joined(separator: " / ")
    }

    /// Moves VoiceOver's cursor on until it has said each of these, in this order.
    private func checkWalk(_ name: String, _ wanted: [String], first: String? = nil, move: String = "right", moves: Int = 30) async {
        var heard: [String] = [], left = wanted[...]
        if let first { heard.append(await voMove(first)) }
        func take() { while let next = left.first, heard.last?.contains(next) == true { left = left.dropFirst() } }
        take()
        for _ in 0..<moves where !left.isEmpty {
            heard.append(await voMove(move))
            take()
        }
        check("VoiceOver reads \(name)", left.isEmpty, "never came to: \(left.joined(separator: ", "))\nread: \(heard.map { "“\($0)”" }.joined(separator: "\n      "))")
    }

    /// Goes through everything Tab reaches, and checks that VoiceOver says the
    /// name of each stop, with `wanted` among them.
    private func checkTabSpoken(_ name: String, _ wanted: [String]) async {
        guard let start = focused else { return check("something has the keyboard in \(name)", false) }
        var stops: [String] = [], silent: [String] = []
        for _ in 0..<40 {
            let before = phrases.count
            await press(.tab)
            await pause(200)
            let name = focused?.name ?? ""
            await settle(seconds: 2) { phrases.dropFirst(before).contains { !name.isEmpty && $0.text.contains(name) } }
            // VoiceOver's cursor falls behind when Tab is pressed any faster.
            await pause(1000)
            guard let now = focused else { break }
            var said = phrases.dropFirst(before).filter { !$0.isHint }.map(\.text).joined(separator: " / ")
            // The last stop's hint can start just then and cover this one, so
            // go back and come again, once.
            if !now.name.isEmpty, !said.contains(now.name), phrases.dropFirst(before).contains(where: \.isHint) {
                await press(.tab, .shift)
                await pause(1000)
                let again = phrases.count
                await press(.tab)
                await pause(1200)
                if focused == now {
                    said = phrases.dropFirst(again).filter { !$0.isHint }.map(\.text).joined(separator: " / ")
                }
            }
            stops.append(now.name)
            // SwiftUI's radio buttons don't say which of them has the keyboard.
            if now.role == "Group" { continue }
            if now.name.isEmpty || !said.contains(now.name) { silent.append("\(now.line): “\(said)”") }
            if now == start { break }
        }
        check("VoiceOver says the name of every stop in \(name)", silent.isEmpty, silent.joined(separator: "\n"))
        let missing = wanted.filter { !stops.contains($0) }
        check("Tab reaches what the script lists in \(name)", missing.isEmpty, "not \(missing) in \(stops)")
    }

    private func focusSidebar() { window?.first("Outline", "Screens")?.focus() }

    /// Whether VoiceOver has moved to this app. At times it stays in the one
    /// before, and then every check fails; coming to the front again can help.
    private func followed() async -> Bool {
        for _ in 0..<4 {
            let before = phrases.count
            for view in ["Layers", "Canvas"] {
                window?.all.first { $0.name.hasPrefix(view) && ["Outline", "LayoutArea"].contains($0.role) }?.focus()
                await pause(1200)
            }
            if phrases.dropFirst(before).contains(where: { $0.text.contains("Canvas") || $0.text.contains("Layers") }) { return true }
            NSApp.hide(nil)
            await pause(1000)
            NSApp.unhide(nil)
            NSApp.activate(ignoringOtherApps: true)
            await wait("this app to be in front again") { NSApp.isActive }
            await pause(1500)
        }
        return false
    }

    /// The steps of the scripts in `docs/voiceover-testing.md` that a machine can judge.
    func speech() async {
        guard await wait("this app to be in front (click its window, then nothing else)", { NSApp.isActive }) else { return }
        guard await followed() else {
            return check("VoiceOver follows this app", false, "it stays in another one; turn it off and on, and run this again")
        }
        let part = ProcessInfo.processInfo.environment["SCREENS_UI_TESTS_PART"] ?? ""
        let parts: [(String, () async -> Void)] = [
            ("sections", sectionSpeech), ("platforms", platformSpeech), ("languages", languageSpeech), ("conflicts", conflictSpeech), ("pulls", pullSpeech),
            ("component", componentSpeech), ("history", historySpeech), ("synced", syncedSpeech), ("slow", slowSpeech),
            ("setup", setupSpeech), ("import", importSpeech), ("capture", captureSpeech), ("sheets", sheetSpeech), ("images", imageSpeech),
            ("comments", commentSpeech), ("inspector", inspectorSpeech),
        ]
        check("there is a part called \(part)", part.isEmpty || parts.contains { $0.0 == part })
        for (name, run) in parts where part.isEmpty || part == name { await run() }
    }

    private func sectionSpeech() async {
        group("Speech: sections and All Screens")
        await open(work.appendingPathComponent("sections/mine"))
        await wait("the screen") { model.reply != nil }
        await pause(1500)
        let moveDown = { await self.press(.down, [.command, .control]) }
        await checkSpoken("a section's name and details", ["Main flow, section, 3 screens, expanded"]) {
            model.pick(.section("flow"))
            await pause(200)
            focusSidebar()
        }
        await letHintPass()
        await checkSpoken("a note's words", ["Three steps at most, note"]) { await press(.down) }
        await checkSpoken("a screen's name", ["Home"]) { await press(.down) }
        await checkSpoken("where a screen landed", ["Home, moved to position 2 of 3 in Main flow"], after: moveDown)
        await checkSpoken("that it was undone", ["Undone"]) { await press(.text("z"), .command) }
        await checkSpoken("that every screen is shown", ["Showing all screens"]) { model.showAllScreens = true }
        await checkSpoken("the canvas", ["Canvas, all screens"]) { if let canvas { mainWindow?.makeFirstResponder(canvas) } }
        await letHintPass()
        await checkSpoken("the note picked", ["Picked note, People skip this one"]) { await press(.right) }
        await checkSpoken("the screen picked and its checks", ["Picked Home B, exploration of Home. Checks: 3 warnings"]) { await press(.right) }
        await checkSpoken("the note before", ["Picked note, People skip this one"]) { await press(.left) }
        await checkSpoken("the screen before", ["Picked Home. Checks: All checks pass"]) { await press(.left) }
        await checkSpoken("the note at the start", ["Picked note, Three steps at most"]) { await press(.tab, .shift) }
        await checkSpoken("a section's edge", ["Picked edge of Main flow, 3 screens per row. Return to change"]) { await press(.tab, .shift) }
        await checkSpoken("how to change it", ["Changing screens per row, 3. Use the arrow keys, then Return"]) { await press(.enter) }
        await checkSpoken("the new number", ["Main flow, 2 screens per row"]) { await press(.left) }
        await checkSpoken("that it is done", ["Done, 2 screens per row"]) { await press(.enter) }
        await checkSpoken("that the number was undone", ["Undone"]) { await press(.text("z"), .command) }
        model.pickScreen("home")
        await pause(2500)
        await checkSpoken("the screen opened", ["Showing Home"]) { await press(.enter) }
    }

    private func platformSpeech() async {
        group("Speech: platforms")
        await open(work.appendingPathComponent("platforms/mine"))
        await wait("the project") { model.reply != nil && model.platforms.count == 3 }
        model.setPlatformStrip(false)
        model.setCombinesPlatforms(true)
        model.canvasPlatform = .one("home")
        fillMenu("View")
        await pause(1500)
        await checkSpoken("the row a view's platforms share", ["Home, iPhone, iPad, and Mac"]) {
            model.pick(.section("flow"))
            await pause(200)
            focusSidebar()
            await letHintPass()
            await press(.down)
        }
        await letHintPass()
        await checkSpoken("the canvas, with its platform", ["Canvas, Home, iPhone"]) { if let canvas { mainWindow?.makeFirstResponder(canvas) } }
        await letHintPass()
        await checkSpoken("the next platform and its checks", ["Editing Home, iPad. Checks: 2 warnings"]) { await press(.text("]"), [.command, .control, .option]) }
        await checkSpoken("the one before", ["Editing Home, iPhone"]) { await press(.text("["), [.command, .control, .option]) }
        await checkSpoken("that all of them show", ["Showing all platforms, editing Home, iPhone"]) { await press(.text("p"), [.command, .control]) }
        await checkSpoken("that one does", ["Showing Home, iPhone"]) { await press(.text("p"), [.command, .control]) }
        await checkSpoken("the strip", ["Showing the platform strip"]) { model.setPlatformStrip(true) }
        await checkSpoken("a platform in it", ["Home, Mac"]) { _ = await tab(to: "Home, Mac") }
        await letHintPass()
        await checkSpoken("that it is now edited", ["Editing Home, Mac"]) { await press(.space) }
        await checkSpoken("a row that moved with all of them", ["Home, moved to position 2 of 2 in Main flow"]) { await press(.down, [.command, .control]) }
        await checkSpoken("that it was undone", ["Undone"]) { await press(.text("z"), .command) }
        model.setPlatformStrip(false)
    }

    private func languageSpeech() async {
        group("Speech: languages")
        await open(work.appendingPathComponent("languages/mine"))
        await wait("the languages") { model.locales.count == 3 }
        // Too narrow for its German.
        model.set("width", 130, on: "title")
        await pause(1500)
        await checkSpoken("the language and what doesn’t fit", ["Showing German, not saved in the design. Checks: 1 warning"]) { model.setViewLocale("de") }
        if let canvas { mainWindow?.makeFirstResponder(canvas) }
        await letHintPass()
        await checkWalk("the canvas in German", ["Willkommen zurück", "Sign in to pick up where you left off."], first: "into item", moves: 10)
        await checkSpoken("the direction", ["Showing Arabic, right to left, not saved in the design. Checks: All checks pass"]) { model.setViewLocale("ar") }
        await checkSpoken("the source language", ["Showing English, not saved in the design"]) { model.setViewLocale(nil) }
        await checkSpoken("the layer picked", ["Selected Welcome back, heading, in Content"]) { model.selection = "title" }
        for (locale, field) in [(nil, "Text"), ("de", "Text (German)")] as [(String?, String)] {
            model.setViewLocale(locale)
            await wait("the field") { window?.first("TextField", field) != nil }
            await pause(2500)
            await checkSpoken("the field \(field)", [field]) { window?.first("TextField", field)?.focus() }
            await letHintPass()
            await checkSpoken("the string's button beside \(field)", ["String of Text"]) { await press(.tab) }
        }
        model.setViewLocale(nil)
        await pause(2500)
        await wait("the button") { window?.first("Button", "String of Text") != nil }
        window?.first("Button", "String of Text")?.press()
        await wait("the popover") { front?.first("Button", "Use Plain Text Here") != nil }
        await letHintPass()
        await checkWalk("the string's popover", ["welcome", "Use Plain Text Here", "Plain text can’t be translated."], first: "to first item", moves: 12)
        await press(.escape)
        await wait("the popover to close") { front?.role != "Popover" }

        await pause(2500)
        await checkSpoken("that words are a link", ["“Sign in” is a link"]) { check("the link is made", model.addSpan("Sign in", as: .link, to: "subtitle") == nil) }
        model.selection = nil
        if let canvas { mainWindow?.makeFirstResponder(canvas) }
        await letHintPass()
        await checkWalk("a text, then the link in it", ["Sign in to pick up where you left off.", "link Sign in"], first: "into item", moves: 10)
        model.selection = "subtitle"
        await wait("the link's row") { window?.first("Button", "Sign in, Link") != nil }
        await scroll(to: window?.first("Button", "Sign in, Link"))
        await letHintPass()
        await checkSpoken("the link's row", ["Sign in, Link"]) { window?.first("Button", "Sign in, Link")?.focus() }
        model.undo()
        model.selection = nil
    }

    private func inspectorSpeech() async {
        group("Speech: the inspector")
        await open(work.appendingPathComponent("languages/mine"))
        await wait("the screen") { model.reply != nil }
        model.selection = "title"
        model.inspectorTab = .accessibility
        await wait("the role") { window?.first("PopUpButton", "Role")?.state == "Heading" }
        await pause(2500)
        await checkSpoken("the role", ["Heading"]) { window?.first("PopUpButton", "Role")?.focus() }
        await letHintPass()
        await checkWalk("the heading level, then the reading order", ["Heading level 1", "Heading 1", "Text"])
        model.inspectorTab = .design
        model.selection = nil
    }

    private func conflictSpeech() async {
        group("Speech: conflicts")
        await open(work.appendingPathComponent("conflict/mine"))
        await pause(1500)
        await checkSpoken("that it pulls, then what to resolve", ["Pulling…", "3 conflicts to resolve"]) {
            model.gitPull()
            await wait("the conflict sheet") { focused?.name == "Conflicts" }
        }
        await letHintPass()
        await checkSpoken("a conflict's name and both sides", [
            "Subtitle from mine, Not chosen yet. Text: yours Subtitle from mine, theirs Subtitle from theirs",
        ]) { await press(.down) }
        await checkSpoken("the side kept", ["Keeping yours for Subtitle from mine. 1 of 3 chosen"]) { await press(.left) }
        await checkTabSpoken("the conflict sheet", ["Zoom In", "Choose All", "Cancel", "Breakpoint"])
        await press(.down)
        await press(.left)
        await press(.up, times: 2)
        await press(.left)
        await pause(1500)
        await checkSpoken("what was pulled, once the sheet is closed", ["Pulled 1 commit from origin/main"]) {
            await press(.enter, .command)
            await wait("the sheet to close") { sheet == nil }
        }
        model.showingGit = false
    }

    private func componentSpeech() async {
        group("Speech: component")
        await open(work.appendingPathComponent("component/mine"))
        await pause(1500)
        await checkSpoken("the component and where it is used", ["Showing Button component, used in 4 screens, 1 component, 1 template"]) {
            model.componentID = "button"
        }
        await tab(to: "Uses of Button")
        await letHintPass()
        var rows: [String] = []
        for _ in 0..<12 {
            let before = phrases.count
            await press(.down)
            await settle(seconds: 1.5) { phrases.count > before }
            await pause(400)
            rows += phrases.dropFirst(before).map(\.text)
        }
        for row in ["sign-in, in Home", "Offer, in Offers, Inside Card", "Wide, in Offers, Hidden at base design"] {
            check("VoiceOver says the use \(row)", rows.contains { $0.contains(row) }, rows.joined(separator: "\n"))
        }
        await checkSpoken("a transition", ["Showing motion.enter token, not used anywhere"]) { model.libraryItem = .token("motion.enter") }
        await tab(to: "Values and uses of motion.enter")
        await letHintPass()
        await checkSpoken("its time and easing", ["150 ms, curve 0.3, -0.4, 0.4, 1.5"]) { await press(.down) }
        await checkSpoken("the screen it goes back to", ["Showing Home"]) { model.closeLibraryItem() }
    }

    private func historySpeech() async {
        group("Speech: local history")
        // The sheet waits while the popover is open.
        model.showingGit = false
        await wait("the popover to close") { front?.role != "Popover" }
        await open(work.appendingPathComponent("moved/code/design"))
        await wait("the sheet") { sheet?.first("Button", "Use “code”") != nil }
        await letHintPass()
        await checkTabSpoken("the repository sheet", ["Not Now", "Keep Separate", "Use “code”"])
        await checkSpoken("which repository it uses now", ["Now using the “code” repository. The local history is in a backup."]) { await press(.enter) }
        model.showingGit = false
    }

    private func syncedSpeech() async {
        group("Speech: synced folder")
        model.showingGit = false
        await checkSpoken("the warning", ["Dropbox syncs this project"]) {
            await open(work.appendingPathComponent("synced/design"))
            await wait("the alert") { front?.first("Button", "Show in Finder") != nil }
            await pause(2500)
        }
        await checkTabSpoken("the warning", ["Show in Finder"])
        await press(.enter)
        await wait("the alert to close") { model.syncWarning == nil }
        await pause(1500)
        model.showingGit = true
        await wait("the Changes popover") { front?.role == "Popover" }
        await letHintPass()
        await checkWalk("the warning in Changes", ["Warning: Dropbox syncs this project"], first: "to first item", moves: 12)
        model.showingGit = false
        await wait("the popover to close") { front?.role != "Popover" }
    }

    private func slowSpeech() async {
        group("Speech: slow files and git")
        // A pipe stands in for a file that is still to arrive.
        let file = work.appendingPathComponent("slow/mine/screens/settings.json"), pipe = work.appendingPathComponent("slow/pipe")
        let text = read("slow/mine/screens/settings.json")
        unlink(file.path)
        check("a pipe stands in for a file", mkfifo(file.path, 0o600) == 0)
        await checkSpoken("that it is opening", ["Opening mine"]) { model.open(work.appendingPathComponent("slow/mine")) }
        await checkSpoken("Cancel, which Tab reaches", ["Cancel"]) { await tab(to: "Cancel") }
        await checkSpoken("that it is open", ["Opened Starter"]) {
            rename(file.path, pipe.path)
            try? text.write(to: file, atomically: true, encoding: .utf8)
            let end = Darwin.open(pipe.path, O_RDWR)
            _ = Data(text.utf8).withUnsafeBytes { Darwin.write(end, $0.baseAddress, $0.count) }
            close(end)
            await wait("the project") { model.core?.root.path.hasSuffix("slow/mine") == true }
        }
        await wait("git") { model.git != nil && !model.gitChecks.running }
        await pause(1500)
        let slow = work.appendingPathComponent("slow/wait")
        await checkSpoken("that it commits, then what", ["Committing…", "Committed"]) {
            try? " commit ".write(to: slow, atomically: true, encoding: .utf8)
            let commit = Task { await model.gitCommit("Start") }
            await pause(3000)
            try? FileManager.default.removeItem(at: slow)
            _ = await commit.value
        }
    }

    private func pullSpeech() async {
        group("Speech: pull requests")
        await open(work.appendingPathComponent("pulls/mine"))
        await wait("git") { model.git != nil }
        await pause(1500)
        await checkSpoken("the title's field", ["Title"]) {
            model.openPulls()
            await wait("the form") { focused?.name == "Title" }
        }
        await letHintPass()
        await checkTabSpoken("a new pull request", ["Description", "Into", "Draft, not ready for review"])
        await tab(to: "Title")
        await type("New")
        await pause(1500)
        await checkSpoken("that it opened", ["Opened the pull request"]) { await press(.enter, .command) }
        await wait("the new one") { sheet?.all.contains { ($0.name + $0.state).contains("my-work into main") } == true }
        await pause(1500)
        await tab(to: "Pull requests")
        await letHintPass()
        await checkSpoken("a pull request in the list", ["Say hello again, #7 by agent, Checks passed"]) { await press(.down, times: 2) }
        await wait("its changes") { sheet?.first("Button", "Approve")?.enabled == true && sheet?.all.contains { ($0.name + $0.state).contains("agent/title into main") } == true }
        await pause(1000)
        await tab(to: "Pull requests")
        await letHintPass()
        await checkTabSpoken("a review", ["Description", "Review comment", "Approve", "Merge…"])
        await tab(to: "Review comment")
        await type("Nice")
        await tab(to: "Comment")
        await pause(1500)
        await checkSpoken("that it commented", ["Commented on #7"]) { await press(.space) }
        await tab(to: "Merge…")
        await pause(1500)
        await checkSpoken("the question before a merge", ["Merge #7 into main?"]) {
            await press(.space)
            await wait("the question") { window?.first("Button", "Squash and Merge") != nil }
        }
        await checkSpoken("that it merged", ["Merged #7. Pull on main to get it"]) { await press(.enter) }
        await checkSpoken("where it is after the sheet", ["Closing dialog"]) {
            await press(.escape)
            await wait("the sheet to close") { sheet == nil }
        }
    }

    private func setupSpeech() async {
        group("Speech: new project")
        let setup = NewProject()
        model.newProject = setup
        await wait("the sheet") { sheet?.first("Button", "Choose Folder…") != nil }
        await letHintPass()
        await checkSpoken("the first field, then what it found", [
            "Name edit text", "Found shop, Next.js, Web; Shop, Xcode project, iOS, iPadOS; 2 design tokens",
        ]) {
            setup.look(in: work.appendingPathComponent("app"))
            await wait("what was found") { setup.ready }
        }
        await letHintPass()
        // VoiceOver can take the keyboard with it, so this needs it on.
        await checkSoon("the keyboard is at the name", focused?.name ?? "", is: "Name")
        await checkTabSpoken("the settings", ["Change folder", "Android", "Design first", "Create"])
        await tab(to: "Name")
        await pause(1500)
        await checkSpoken("that the project is made", ["Created app"]) {
            sheet?.first("Button", "Create")?.press()
            await wait("the project") { model.core?.root.lastPathComponent == "app.screens" }
        }

        group("Speech: changes before the first commit")
        await letHintPass()
        await checkSpoken("the popover and the field it starts in", ["In Changes"]) {
            model.showingGit = true
            await wait("the changes") { front?.first("Button", "Discard All…") != nil }
        }
        await letHintPass()
        await checkWalk("why everything can't be discarded", ["This project has never been committed", "Discard All… dimmed"], first: "left", move: "left")
        await press(.escape)
        await wait("the popover to close") { !model.showingGit }
    }

    private func importSpeech() async {
        group("Speech: Import Screens from App")
        await open(work.appendingPathComponent("import/shop.screens"))
        await pause(1500)
        await checkSpoken("what was found", ["Import Screens from App. Found 3 screens, 1 in the project already"]) {
            model.importingScreens = true
            await wait("the screens") { sheet?.all.contains { $0.role == "CheckBox" } == true }
        }
        await letHintPass()
        guard let cart = sheet?.all.first(where: { $0.role == "CheckBox" && $0.name.hasPrefix("Cart") }) else { return check("there is a cart", false) }
        await tab(to: cart.name)
        await letHintPass()
        await checkSpoken("that it is chosen", ["checked"]) { await press(.space) }
        await tab(to: "Copy for Agent")
        await letHintPass()
        await checkSpoken("that it copied", ["Copied a request for 1 screen"]) { await press(.space) }
        await tab(to: cart.name)
        await letHintPass()
        await checkWalk("the screens", ["app/orders/[id]/page.tsx"], first: "right")
        await checkWalk("the one in the project", ["in the project"], first: "left", move: "left")
        await press(.escape)
        await wait("the sheet to close") { sheet == nil }
    }

    private func captureSpeech() async {
        group("Speech: capturing pages")
        await open(work.appendingPathComponent("capture/shop.screens"))
        await pause(1500)
        model.importingScreens = true
        await wait("the screens") { sheet?.all.contains { $0.role == "CheckBox" && $0.name.hasPrefix("Cart") } == true }
        await letHintPass()
        sheet?.all.first { $0.role == "CheckBox" && $0.name.hasPrefix("Cart") }?.press()
        await tab(to: "Address")
        await press(.text("a"), [.command])
        await type("localhost:\(read("capture/port"))")
        await letHintPass()
        await checkSpoken("that it opens", ["Opening the app"]) {
            await press(.enter)
            await wait("the page") { sheet?.first("Button", "Capture This Page")?.enabled == true }
        }
        await letHintPass()
        await tab(to: "Capture 1 Chosen")
        await letHintPass()
        await checkSpoken("that it has to sign in", ["The app went to /login instead"]) { await press(.space) }
        // The page asks for nothing but the form.
        _ = try? await PageCapture.open?.page.callJavaScript("document.forms[0].submit()")
        await pause(1500)
        await checkSpoken("what came of it", ["Captured Cart. 1 thing left out, 1 accessibility problem in the app, dark values added for 1 token"]) { await press(.space) }
        await letHintPass()
        await tab(to: "Reload")
        await letHintPass()
        await checkWalk("the pages and what was left out", ["Sign in on the page", "At every breakpoint on", "In dark appearance on", "Cart", "Added", "One screen from 3 widths", "Dark values added for 1 token", "Left out: 1 kind of things"], first: "right")
        await letHintPass()
        await checkSpoken("the app's page, from the keyboard", ["Pay now"]) { await press(.tab, times: 4) }
        await press(.escape)
        await wait("the sheet to close") { sheet == nil }
    }

    private func imageSpeech() async {
        group("Speech: images that move")
        await open(work.appendingPathComponent("images/mine"))
        model.inspectorTab = .design
        model.screenID = "loading"
        await wait("the animation") { model.reply?.screen.id == "loading" && window?.first("Button", "Pause Motion") != nil }
        await pause(1500)
        await checkSpoken("the button that pauses", ["Pause Motion"]) { window?.first("Button", "Pause Motion")?.focus() }
        await letHintPass()
        await checkSpoken("that it paused", ["Motion paused"]) { window?.first("Button", "Pause Motion")?.press() }
        await checkSpoken("that it plays again", ["Motion playing"]) { window?.first("Button", "Play Motion")?.press() }
        if let canvas { mainWindow?.makeFirstResponder(canvas) }
        await letHintPass()
        fillMenu("View")
        await checkSpoken("that the shortcut paused it", ["Motion paused"]) { await press(.text("p"), [.command, .option]) }
        await checkSpoken("that the shortcut plays it", ["Motion playing"]) { await press(.text("p"), [.command, .option]) }
        await checkSpoken("the layer picked", ["Selected Finding rooms, image"]) { model.selection = "moving" }
        await wait("Playback") { window?.first("TextField", "Still frame, in seconds") != nil }
        await pause(1500)
        await checkSpoken("the still frame's field", ["Still frame, in seconds"]) { window?.first("TextField", "Still frame, in seconds")?.focus() }
        await letHintPass()
        await checkWalk("Playback backwards from there", ["Loop", "Length"], first: "left", move: "left", moves: 8)
    }

    /// What a sheet did is said as it closes, when VoiceOver has more to say.
    private func sheetSpeech() async {
        group("Speech: other sheets")
        await open(work.appendingPathComponent("platform/mine"))
        await pause(1500)
        let adding = AddPlatform(model)
        model.addingPlatform = adding
        await wait("the sheet") { sheet?.first("Button", "Add") != nil }
        await letHintPass()
        await checkSpoken("what a platform brings", ["1 change. New warnings in Settings and What's new"]) { adding.choose(.android) }
        await checkSpoken("the platform added", ["Added Android"]) {
            await press(.enter)
            await wait("the sheet to close") { sheet == nil }
        }
        model.creatingScreen = true
        await wait("the sheet") { focused?.name == "Name" }
        await letHintPass()
        check("VoiceOver calls the sheet New Screen", phrases.suffix(4).contains { $0.text.contains("New Screen") }, phrases.suffix(4).map(\.text).joined(separator: "\n"))
        await letHintPass()
        await type("Till")
        await pause(1000)
        await checkSpoken("the screen made", ["Created Till"]) {
            await press(.enter)
            await wait("the sheet to close") { sheet == nil }
        }
        model.sectionSheet = .new(screen: nil)
        await wait("the sheet") { focused?.name == "Name" }
        await letHintPass()
        check("VoiceOver calls the sheet New Section", phrases.suffix(4).contains { $0.text.contains("New Section") }, phrases.suffix(4).map(\.text).joined(separator: "\n"))
        await letHintPass()
        await type("Later")
        await pause(1000)
        await checkSpoken("the section made", ["Created section Later"]) {
            await press(.enter)
            await wait("the sheet to close") { sheet == nil }
        }
    }

    /// Comments on a design: writing one on a layer, the list, a thread, and
    /// resolving, reopening and deleting.
    private func commentSpeech() async {
        group("Speech: comments")
        await open(work.appendingPathComponent("main/mine"))
        await wait("the screen") { model.reply != nil }
        await pause(1500)
        // The announcement before it says the same, and is at times cut off by this.
        await checkSpoken("where the comment goes", ["Comment on “Hello again”"]) {
            model.commentRequest = "title"
            await wait("the box") { focused?.role == "TextField" && front?.role == "Popover" }
        }
        await letHintPass()
        await type("Too long")
        await pause(1500)
        await checkSpoken("that it was added", ["Comment added"]) { await press(.enter, .command) }
        await wait("the box to close") { front?.role != "Popover" }
        await pause(1500)
        model.showingComments = true
        await wait("the list") { front?.first("Button", "Copy for Agent") != nil }
        await letHintPass()
        await checkWalk("how many comments there are", ["1 open comment", "scroll area"], first: "to first item", moves: 6)
        await checkWalk("a comment in the list", ["Too long", "Resolve", "Delete"], first: "into item", moves: 6)
        await checkSpoken("the reply field when a thread opens", ["popover 6 items Reply to comment"]) {
            model.threadRequest = model.comments.first?.id
            await wait("the thread") { front?.first("Button", "Delete thread") != nil }
        }
        await letHintPass()
        await checkWalk("a thread", ["Resolve", "Delete thread", "Too long", "Reply to comment"], first: "to first item", moves: 6)
        await tab(to: "Reply to comment")
        await letHintPass()
        await type("Agreed")
        await pause(1500)
        await checkSpoken("that the reply was added", ["Reply added"]) { await press(.enter, .command) }
        await letHintPass()
        await checkWalk("where the thread's words are", ["scroll area"], first: "to first item", moves: 6)
        await checkWalk("the comment, then its reply", ["Too long", "Agreed"], first: "into item", moves: 4)
        await tab(to: "Reply to comment")
        await type("Shorter")
        await pause(1500)
        await checkSpoken("that a second reply was added", ["Reply added"]) { await press(.enter, .command) }
        await letHintPass()
        await checkWalk("where the words are now", ["scroll area"], first: "to first item", moves: 6)
        await checkWalk("the second reply", ["Too long", "Agreed", "Shorter"], first: "into item", moves: 6)
        await tab(to: "Resolve")
        await pause(1500)
        await checkSpoken("that it was resolved", ["Resolved"]) { await press(.space) }
        await wait("the thread to close") { front?.role != "Popover" }
        await pause(1500)
        guard let id = model.comments.first?.id else { return check("the comment is still there", false) }
        await checkSpoken("that it was reopened", ["Reopened"]) { model.resolveComment(id, false) }
        await checkSpoken("that it was deleted", ["Comment deleted"]) { model.removeComment(id) }
    }
}
