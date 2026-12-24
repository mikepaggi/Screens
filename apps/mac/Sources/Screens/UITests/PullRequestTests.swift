import AppKit

/// The pull requests sheet (`PullRequests.swift`), with a stand-in for `gh`.
extension UITests {
    /// What the stand-in was asked, one command to a line.
    private var asked: [String] {
        read("gh-replies/log").components(separatedBy: "\n")
    }

    private func asked(_ start: String) -> [String] { asked.filter { $0.hasPrefix(start) } }

    private func openPulls() async -> Bool {
        model.openPulls()
        let opened = await wait("the pull requests") { sheet?.first("Button", "Refresh")?.enabled == true && sheet?.first("Outline", "Pull requests") != nil }
        await pause(300)
        return opened
    }

    func pullRequestsSheet() async {
        await open(work.appendingPathComponent("pulls/mine"))
        // Without the sheet, or the pull request in it, the rest means nothing.
        if await newPullRequest() { await reviewPullRequest() }
        await signedOut()
    }

    private func newPullRequest() async -> Bool {
        group("New pull request: what VoiceOver finds")
        guard await openPulls(), let sheet else { return false }
        check("focus starts in the title", focused?.title, is: "TextField Title")
        save(sheet.outline(), as: "pull-request-new.txt")
        checkBasics(sheet)
        check("reading order", sheet.reading.map(\.line), are: [
            "Heading Pull Requests", "Button Refresh", "Button Done",
            "Outline Pull requests", "Heading This branch", "StaticText = New from my-work", "Heading Open",
            "StaticText = Rename settings, #8 by me, Draft", "StaticText = Say hello again, #7 by agent, Checks passed",
            "StaticText = Title", "TextField Title", "StaticText = Description", "TextField Description",
            "StaticText = Into", "PopUpButton Into = main",
            "StaticText = Draft, not ready for review", "CheckBox Draft, not ready for review = 0",
            "StaticText = Pushes my-work and opens a pull request on GitHub, where everyone with access can see it.",
            "Button Open Pull Request (dimmed)",
        ])
        await screenshots("pull-request-new")
        await largeText("pull-request-new")
        // Changing the size remakes the form's rows, which lose the focus.
        await tab(to: "Title")

        group("New pull request: keyboard")
        await checkTab("reaches every control", ["TextField Title", "TextField Description", "PopUpButton Into",
                                                 "CheckBox Draft, not ready for review", "Button Refresh", "Button Done", "Outline Pull requests"])
        let lists = asked("pr list").count
        await press(.text("r"), .command)
        check("⌘R asks again", await wait("the list") { asked("pr list").count > lists })
        await pause(400)
        await press(.enter, .command)
        await pause(200)
        check("⌘↩ waits for a title", asked("pr create"), is: [])
        await tab(to: "Title")
        await type("Short")
        await press(.tab)
        await type("Why")
        await tab(to: "Draft, not ready for review")
        await press(.space)
        await checkSaid("that it opened", ["Opened the pull request"]) {
            await press(.enter, .command)
            await wait("the new pull request") { sheetSays("my-work into main") }
        }
        guard sheetSays("my-work into main") else { return false }
        await checkSoon("⌘↩ opens it", asked("pr create"), is: ["pr create --title=Short --body=Why --base=main --draft"])
        check("the branch is pushed first", git("pulls/remote.git", "rev-parse", "my-work"), is: git("pulls/mine", "rev-parse", "HEAD"))
        await checkFocusKept("opening it")
        return true
    }

    private func reviewPullRequest() async {
        group("Review a pull request: keyboard")
        await tab(to: "Pull requests")
        await press(.down, times: 2)
        guard await wait("the changes", { sheetSays("agent/title into main") && sheet?.first("Button", "Approve")?.enabled == true }) else { return }
        await pause(400)
        await checkSoon("focus stays in the list while moving through it", focused?.title, is: "Outline Pull requests")
        await tab(to: "Pull requests")
        await checkTab("reaches every control", [
            "Outline Pull requests", "Button Description", "Link View on GitHub", "PopUpButton Change to review", "RadioButton Design",
            "PopUpButton Breakpoint", "PopUpButton Color mode", "PopUpButton Density", "CheckBox Outline Changes",
            "Button Zoom Out", "Button Zoom to Fit", "Button Zoom In", "Outline Layers that are different",
            "TextField Review comment", "Button Approve", "Button Merge…", "Button Refresh", "Button Done",
        ])

        group("Review a pull request: what VoiceOver finds")
        guard let sheet else { return }
        save(sheet.outline(), as: "pull-request-review.txt")
        checkBasics(sheet)
        check("reading order", sheet.reading.map(\.title), are: [
            "Heading Pull Requests", "StaticText", "Button Refresh", "Button Done",
            "Outline Pull requests", "Heading Open", "StaticText", "StaticText", "StaticText",
            "Heading Say hello again", "Button Description", "Link View on GitHub", "StaticText", "StaticText", "StaticText",
            "Button Previous Change", "Button Next Change", "PopUpButton Change to review", "StaticText",
            "RadioGroup Show changes as", "RadioButton Design", "RadioButton JSON",
            "StaticText", "PopUpButton Breakpoint", "StaticText", "PopUpButton Color mode", "StaticText", "PopUpButton Density",
            "CheckBox Outline Changes", "Group Zoom controls", "Button Zoom Out", "Button Zoom to Fit", "Button Zoom In",
            "Heading Before, main", "Heading After, agent/title", "Image Home, before", "Image Home, after",
            "Outline Layers that are different", "Heading Changed (1)", "StaticText Hello again, changed, Text from Welcome back to Hello again",
            "TextField Review comment", "Button Comment", "Button Request Changes", "Button Approve", "PopUpButton Merge",
            "Button Merge…", "MenuButton",
        ])
        await screenshots("pull-request-review")
        await largeText("pull-request-review")

        group("Review a pull request: using it")
        await tab(to: "Description")
        await press(.space)
        let description = { self.window?.all.first { $0.state.hasPrefix("Friendlier than before.") } }
        await wait("the description") { description() != nil }
        await pause(400)
        let top = description()?.frame.minY ?? 0
        await press(.down)
        await pause(200)
        await checkSoon("↓ scrolls a long description", (description()?.frame.minY ?? 0) < top)
        await press(.escape)
        await pause(400)
        await checkSoon("Escape closes only the description", self.sheet?.first("Button", "Approve") != nil)

        await tab(to: "Review comment")
        await type("Nice")
        await tab(to: "Comment")
        await checkSaid("that it commented", ["Commented on #7"]) {
            await press(.space)
            await wait("the comment") { sheetSays("Commented on #7") }
        }
        await checkSoon("Space sends the comment", asked("pr review"), is: ["pr review 7 --comment --body=Nice"])
        await checkFocusKept("commenting")

        await tab(to: "Approve")
        await checkSaid("that it approved", ["Approved #7"]) {
            await press(.space)
            await wait("the approval") { sheetSays("Approved #7") }
        }
        await checkSoon("Space approves", asked("pr review").last, is: "pr review 7 --approve --body=")
        await checkFocusKept("approving")

        await tab(to: "Merge…")
        await press(.space)
        await wait("the question") { self.window?.first("Button", "Squash and Merge") != nil }
        await press(.escape)
        await pause(500)
        check("Escape cancels the merge", asked("pr merge"), is: [])
        await tab(to: "Merge…")
        await press(.space)
        await wait("the question") { self.window?.first("Button", "Squash and Merge") != nil }
        await checkSaid("that it merged", ["Merged #7. Pull on main to get it"]) {
            await press(.enter)
            await wait("the merge") { sheetSays("Merged #7. Pull on main to get it") }
        }
        let head = git("pulls/remote.git", "rev-parse", "agent/title")
        await checkSoon("Return merges the commit shown", asked("pr merge"), is: ["pr merge 7 --squash --match-head-commit=\(head)"])
        await checkFocusKept("merging")

        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
        await checkSoon("Escape closes the sheet, and focus goes back to the window", focused != nil)

        guard await openPulls() else { return }
        await checkSoon("focus starts in the list when this branch has a pull request", focused?.title, is: "Outline Pull requests")
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
    }

    private func signedOut() async {
        group("Signed out of GitHub")
        FileManager.default.createFile(atPath: work.appendingPathComponent("gh-replies/signed-out").path, contents: nil)
        model.openPulls()
        await wait("the reason") { sheetSays("Not signed in to GitHub") }
        guard let sheet else { return }
        checkBasics(sheet)
        check("says what to do", sheetSays("Run “gh auth login” in a terminal, then refresh."))
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
    }

    private func sheetSays(_ text: String) -> Bool {
        sheet?.all.contains { $0.name.contains(text) || $0.state.contains(text) } == true
    }

    /// After an action the focus is still on something in the sheet, so the
    /// next key press goes where the person was.
    private func checkFocusKept(_ after: String) async {
        await pause(500)
        check("focus stays in the sheet after \(after)", focused.map { $0.isControl } ?? false, focused?.line ?? "no focus")
    }
}
