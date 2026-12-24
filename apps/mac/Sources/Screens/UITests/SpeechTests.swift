import AppKit

/// What VoiceOver really says, as `test-ui.sh speech` writes it down. Not part
/// of the other tests: it needs VoiceOver on, and a person to have let scripts
/// read what it says.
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
        let cut = at.first { i in next(i).map { $0.at - all[i].at < 0.4 } ?? false }
        check("VoiceOver says \(name)", cut == nil, cut.map { "“\(all[$0].text)” was replaced at once by “\(next($0)?.text ?? "")”" } ?? "")
    }

    private func focusSidebar() { window?.first("Outline", "Sidebar")?.focus() }

    /// The steps of the scripts in `docs/voiceover-testing.md` that a machine can judge.
    func speech() async {
        guard await wait("this app to be in front (click its window, then nothing else)", { NSApp.isActive }) else { return }
        await sectionSpeech()
        await languageSpeech()
        await conflictSpeech()
        await componentSpeech()
        await historySpeech()
        await commitSpeech()
        await setupSpeech()
        await sheetSpeech()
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
        await checkSpoken("the screen picked and its checks", ["Picked Home B, exploration of Home. Checks: 3 warnings"]) { await press(.right) }
        await checkSpoken("the one before", ["Picked Home. Checks: All checks pass"]) { await press(.left) }
        await checkSpoken("the screen opened", ["Showing Home"]) { await press(.enter) }
    }

    private func languageSpeech() async {
        group("Speech: languages")
        await open(work.appendingPathComponent("languages/mine"))
        await wait("the languages") { model.locales.count == 3 }
        // Too narrow for its German.
        model.set("width", 130, on: "title")
        await pause(1500)
        await checkSpoken("the language and what doesn’t fit", ["Showing German, not saved in the design. Checks: 1 warning"]) { model.setViewLocale("de") }
        await checkSpoken("the direction", ["Showing Arabic, right to left, not saved in the design. Checks: All checks pass"]) { model.setViewLocale("ar") }
        await checkSpoken("the source language", ["Showing English, not saved in the design"]) { model.setViewLocale(nil) }
        await checkSpoken("the layer picked", ["Selected Welcome back, heading, in Content"]) { model.selection = "title" }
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
        await checkSpoken("the screen it goes back to", ["Showing Home"]) { model.closeComponent() }
    }

    private func historySpeech() async {
        group("Speech: local history")
        // The sheet waits while the popover is open.
        model.showingGit = false
        await wait("the popover to close") { front?.role != "Popover" }
        await open(work.appendingPathComponent("moved/code/design"))
        await wait("the sheet") { sheet?.first("Button", "Use “code”") != nil }
        await letHintPass()
        await checkSpoken("which repository it uses now", ["Now using the “code” repository. The local history is in a backup."]) { await press(.enter) }
        model.showingGit = false
    }

    private func commitSpeech() async {
        group("Speech: slow git")
        await open(work.appendingPathComponent("slow/mine"))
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
        await checkSpoken("that the project is made", ["Created app"]) {
            sheet?.first("Button", "Create")?.press()
            await wait("the project") { model.core?.root.lastPathComponent == "app.screens" }
        }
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
        await type("Till")
        await pause(1000)
        await checkSpoken("the screen made", ["Created Till"]) {
            await press(.enter)
            await wait("the sheet to close") { sheet == nil }
        }
        model.sectionSheet = .new(screen: nil)
        await wait("the sheet") { focused?.name == "Name" }
        await letHintPass()
        await type("Later")
        await pause(1000)
        await checkSpoken("the section made", ["Created section Later"]) {
            await press(.enter)
            await wait("the sheet to close") { sheet == nil }
        }
    }
}
