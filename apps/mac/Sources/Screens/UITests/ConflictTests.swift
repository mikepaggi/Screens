import AppKit

/// The sheet a conflicting pull opens (`Conflicts.swift`), on a pull with two
/// layers and a screen's name to choose.
extension UITests {
    private var commit: String { git("conflict/mine", "rev-parse", "HEAD") }

    /// "Yours", "Theirs" or "-" for each row, from its radio buttons.
    private var chosen: [String] {
        (sheet?.all ?? []).filter { $0.role == "RadioGroup" }.map { group in
            group.children.first { $0.state == "1" }?.name ?? "-"
        }
    }

    private func openConflicts() async -> Bool {
        model.gitPull()
        return await wait("the conflict sheet") { focused?.name == "Conflicts" && sheet?.first("Image", "Home, theirs") != nil }
    }

    func conflictSheet() async {
        group("Conflict sheet: what VoiceOver finds")
        await open(work.appendingPathComponent("conflict/mine"))
        guard await openConflicts(), let sheet else { return }
        check("focus starts in the list", focused?.title, is: "Outline Conflicts")
        save(sheet.outline(), as: "conflict-sheet.txt")
        checkBasics(sheet)
        check("reading order", sheet.reading.map(\.line), are: [
            "Heading 3 conflicts to resolve, You and origin/main changed the same things. Everything else is merged for you.",
            "StaticText = 0 of 3 chosen", "Button Cancel", "Button Merge (dimmed)",
            "StaticText = Breakpoint", "PopUpButton Breakpoint = Base design: changed",
            "Group Zoom controls", "Button Zoom Out", "Button Zoom to Fit = 41%", "Button Zoom In",
            "Heading Yours, Your commits", "Heading Theirs, origin/main",
            "Image Home, yours = Outlined: Title from theirs, not chosen yet; Subtitle from theirs, not chosen yet",
            "Image Home, theirs = Outlined: Title from theirs, not chosen yet; Subtitle from theirs, not chosen yet",
            "Outline Conflicts", "Heading Home",
            "StaticText Title from mine, Not chosen yet. Text: yours Title from mine, theirs Title from theirs",
            "RadioGroup Version of Title from mine to keep", "RadioButton Yours = 0", "RadioButton Theirs = 0",
            "StaticText Subtitle from mine, Not chosen yet. Text: yours Subtitle from mine, theirs Subtitle from theirs",
            "RadioGroup Version of Subtitle from mine to keep", "RadioButton Yours = 0", "RadioButton Theirs = 0",
            "Heading Settings from mine",
            "StaticText Settings from mine itself, Not chosen yet. Name: yours Settings from mine, theirs Settings from theirs",
            "RadioGroup Version of Settings from mine itself to keep", "RadioButton Yours = 0", "RadioButton Theirs = 0",
            "StaticText = In the list, Left Arrow keeps yours and Right Arrow keeps theirs", "MenuButton Choose All",
        ])

        group("Conflict sheet: keyboard")
        let stops = ["Outline Conflicts", "Button Zoom Out", "Button Zoom to Fit", "Button Zoom In",
                     "MenuButton Choose All", "Button Cancel", "PopUpButton Breakpoint"]
        // They come with the picture, which can still be drawing.
        await wait("the zoom buttons") { self.sheet?.first("Button", "Zoom In") != nil }
        await pause(300)
        await checkTab("reaches every control", stops)
        await focusList()
        await press(.down)
        await checkTab("isn’t stuck on the second conflict", stops)
        await focusList()
        await press(.up)

        await tab(to: "Zoom In")
        await press(.space)
        await checkSoon("Space zooms in", self.sheet?.first("Button", "Zoom to Fit")?.state != "41%")
        await tab(to: "Breakpoint")
        await press(.space)
        await pause(300)
        await press(.down)
        await press(.enter)
        await pause(300)
        await checkSoon("the breakpoint menu works", self.sheet?.first("PopUpButton", "Breakpoint")?.state.hasPrefix("md") == true,
              self.sheet?.first("PopUpButton", "Breakpoint")?.line ?? "")
        await tab(to: "Choose All")
        await press(.space)
        await pause(300)
        await press(.down, times: 2)
        await press(.enter)
        await pause(300)
        await checkSoon("Choose All keeps all of theirs", chosen, is: ["Theirs", "Theirs", "Theirs"])

        let before = commit
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
        check("Escape changes nothing", [commit, git("conflict/mine", "status", "--porcelain")], is: [before, ""])
        await wait("the Changes popover") { focused?.name == "Branch" }
        await checkSoon("focus goes back to the Changes popover", focused?.title, is: "MenuButton Branch")

        await checkSaid("that it pulls, then what to resolve", ["Pulling…", "3 conflicts to resolve"]) { _ = await openConflicts() }
        guard self.sheet != nil else { return }
        await checkSaid("what ← keeps", ["Keeping yours for Title from mine. 1 of 3 chosen"]) { await press(.left) }
        await checkSoon("← keeps yours", chosen, is: ["Yours", "-", "-"])
        await screenshots("conflicts")
        await largeText("conflicts")
        await checkSaid("what → keeps", ["Keeping theirs for Subtitle from mine. 2 of 3 chosen"]) {
            await press(.down)
            await press(.right)
        }
        await checkSoon("↓ then → keeps theirs for the next one", chosen, is: ["Yours", "Theirs", "-"])
        await press(.enter, .command)
        await pause(300)
        check("⌘↩ waits until everything is chosen", [self.sheet != nil, commit == before], is: [true, true])
        await checkSaid("what ← keeps for the last", ["Keeping yours for Settings from mine. 3 of 3 chosen"]) {
            await press(.down)
            await press(.left)
        }
        await checkSoon("Merge is ready once everything is chosen", self.sheet?.first("Button", "Merge")?.enabled == true)
        await checkSaid("what was pulled", ["Pulled 1 commit from origin/main"]) {
            await press(.enter, .command)
            await wait("the merge") { self.sheet == nil }
        }
        check("⌘↩ merges the two sides", git("conflict/mine", "log", "-1", "--format=%P").split(separator: " ").count, is: 2)
        let home = read("conflict/mine/screens/home.json"), settings = read("conflict/mine/screens/settings.json")
        check("the files have the sides chosen",
              [home.contains("Title from mine"), home.contains("Subtitle from theirs"), settings.contains("Settings from mine")],
              is: [true, true, true])
        check("nothing else is in them", !(home + settings).contains("Title from theirs") && !(home + settings).contains("<<<<"))
        await wait("the Changes popover") { focused?.name == "Branch" }
        await press(.escape)
        await pause(300)
    }

    private func focusList() async { await tab(to: "Conflicts") }
}
