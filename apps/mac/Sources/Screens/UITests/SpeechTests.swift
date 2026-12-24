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
                guard from < new.count, let i = new[from...].firstIndex(where: { $0.text.contains(text) }) else { return nil }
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
        await press(.escape)
        await wait("the sheet to close") { sheet == nil }
    }
}
