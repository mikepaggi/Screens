import AppKit

/// What a person does in git while git is slow, with the stand-in for `git`
/// from `SlowGitTests.swift`: the window goes on, and the project's files can't
/// be edited until git is done with them.
extension UITests {
    private var name: String { "slow/mine" }
    private var project: URL { work.appendingPathComponent(name) }
    private var button: String { window?.all.first { $0.name == "Changes" && $0.isControl }?.state ?? "" }
    private var title: String { model.reply?.screen.node("title")?.text?.content ?? "" }

    private func slow(_ on: Bool) {
        let file = work.appendingPathComponent("slow/wait")
        if on { try? "".write(to: file, atomically: true, encoding: .utf8) } else { try? FileManager.default.removeItem(at: file) }
    }

    private func edit(_ text: String) -> Bool {
        model.selection = "title"
        return model.set("text", text, on: "title")
    }

    /// Runs `action` with a slow git, and checks what can be done meanwhile.
    private func whileSlow(_ state: String, _ action: @escaping @MainActor () async -> Void) async {
        await wait("the last check to end") { !model.gitChecks.running }
        slow(true)
        let task = Task { await action() }
        await checkSoon("the button says so", button, is: state)
        let before = read("\(name)/screens/home.json")
        check("the design can’t be edited", !edit("Lost"))
        check("and it says why", model.errorMessage?.contains("git is working") == true, model.errorMessage ?? "")
        model.errorMessage = nil
        check("so the file is as git left it", read("\(name)/screens/home.json") == before)
        model.screenID = "settings"
        check("other screens can be looked at", model.reply?.screen.id ?? "", is: "settings")
        model.screenID = "home"
        slow(false)
        await task.value
        check("then it is over", model.gitSync == nil && !model.filesHeld)
    }

    func slowActions() async {
        let watch = MainThreadWatch()
        await open(project)
        await wait("git") { model.git != nil && !model.gitChecks.running }
        group("Slow git: choosing a repository")
        slow(true)
        let choice = Task { await model.chooseRepository("keep") }
        await checkSoon("the button says so", button, is: "main, changing the repository")
        check("the design can be edited, as no file changes", edit("Zero"))
        slow(false)
        check("it works", await choice.value ?? "", is: "")
        await model.gitDiscard(nil)
        check("so does discarding after it", title, is: "Hello, slow git")

        let remote = work.appendingPathComponent("slow/remote.git").path, theirs = work.appendingPathComponent("slow/theirs").path
        _ = git(name, "init", "--bare", "--quiet", "--initial-branch=main", remote)
        _ = git(name, "remote", "add", "origin", remote)
        _ = git(name, "push", "--quiet", "-u", "origin", "main")

        group("Slow git: comparing")
        check("an edit to compare", edit("One"))
        await model.gitChecks.fresh()
        await wait("the check to end") { !model.gitChecks.running }
        slow(true)
        model.comparing = CompareTarget(path: "screens/home.json")
        await checkSoon("the sheet says it is comparing", sheet?.all.contains { $0.line.contains("Comparing…") } == true, sheet?.outline() ?? "")
        if let sheet { checkBasics(sheet, in: "comparing") }
        await screenshots("slow-compare")
        slow(false)
        await checkSoon("then it shows both versions", sheet?.all.contains { $0.role == "Image" && $0.name == "Home, after" } == true, sheet?.outline() ?? "")
        await checkSoon("and the layers have the keyboard", focused?.role ?? "", is: "Outline")
        slow(true)
        sheet?.all.first { $0.name == "JSON" }?.press()
        await checkSoon("the file’s changes say so too", sheet?.all.contains { $0.line.contains("Comparing…") } == true, sheet?.outline() ?? "")
        slow(false)
        await checkSoon("then they show", sheet?.all.contains { $0.line.contains("One") } == true, sheet?.outline() ?? "")
        await press(.escape)
        await wait("the sheet to close") { sheet == nil }
        await press(.escape)

        group("Slow git: committing")
        model.gitMessage = "One"
        await whileSlow("main, committing") { await self.model.gitCommit("One") }
        check("it is committed", git(name, "log", "-1", "--format=%s"), is: "One")
        check("without what was refused", git(name, "status", "--porcelain"), is: "")
        check("the message is gone", model.gitMessage, is: "")

        group("Slow git: discarding")
        check("it can be edited again", edit("Two"))
        await model.gitChecks.fresh()
        model.showingGit = true
        await wait("the Changes popover") { front?.first("Button", "Discard All…") != nil }
        slow(true)
        let discard = Task { await model.gitDiscard([]) }
        await checkSoon("the popover says what git is doing", front?.all.contains { $0.line.contains("Discarding changes…") } == true, front?.outline() ?? "")
        await checkSoon("its buttons wait", front?.first("Button", "Discard All…")?.enabled == false, front?.outline() ?? "")
        if let front { checkBasics(front, in: "discarding") }
        await screenshots("slow-discard")
        slow(false)
        await discard.value
        check("nothing was picked, so nothing is gone", title, is: "Two")
        await press(.escape)
        await wait("the popover to close") { !model.showingGit }
        await whileSlow("main, discarding changes") { await self.model.gitDiscard(nil) }
        check("the change is gone", title, is: "One")
        check("with no note about it", model.outside.report == nil)
        model.undo()
        check("undo brings it back", title, is: "Two")

        group("Slow git: switching branch")
        await whileSlow("main, switching branch") { _ = await self.model.gitCreateBranch("other") }
        check("the new branch has the change", [git(name, "branch", "--show-current"), title], is: ["other", "Two"])
        check("it commits", await model.gitCommit("Two"))
        await whileSlow("other, switching branch") { await self.model.gitSwitch(to: "main") }
        check("the design is that branch’s", [git(name, "branch", "--show-current"), title], is: ["main", "One"])
        model.undo()
        check("undo doesn’t mix the two", title, is: "One")

        group("Slow git: pulling")
        _ = git(name, "push", "--quiet")
        _ = git(name, "clone", "--quiet", remote, theirs)
        let file = "slow/theirs/screens/home.json"
        try? read(file).replacingOccurrences(of: "\"One\"", with: "\"Three\"").write(to: work.appendingPathComponent(file), atomically: true, encoding: .utf8)
        _ = git("slow/theirs", "-c", "user.name=T", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", "commit", "--quiet", "-am", "Three")
        _ = git("slow/theirs", "push", "--quiet")
        model.gitPull()
        await wait("the merge") { model.filesHeld }
        slow(true)
        await pause(700)
        check("the design can’t be edited", !edit("Lost"))
        model.errorMessage = nil
        slow(false)
        await wait("the pull") { model.gitSync == nil }
        check("it has their change", title, is: "Three")

        group("Slow git: opening another project during a switch")
        await wait("the check to end") { !model.gitChecks.running }
        slow(true)
        let late = Task { await model.gitSwitch(to: "other") }
        await wait("the switch") { model.filesHeld }
        await open(work.appendingPathComponent("main/mine"))
        model.screenID = "home"
        check("that one can be edited", model.gitSync == nil && edit("Not held"))
        slow(false)
        await late.value
        check("the switch is done", git(name, "branch", "--show-current"), is: "other")
        check("and says nothing here", [model.gitError ?? "", title], is: ["", "Not held"])
        check("the window never stopped", watch.longest < 2, "for \(watch.longest) seconds")
        watch.stop()
    }
}
