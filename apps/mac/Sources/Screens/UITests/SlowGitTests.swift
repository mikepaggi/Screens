import AppKit
import Combine

/// Working while git is slow (`GitChecks.swift`), with a stand-in for `git`
/// that takes 10 seconds for each command.
extension UITests {
    /// Makes the commands in the project that contain `text` slow, or none.
    private func slow(_ text: String?) {
        let file = work.appendingPathComponent("slow/wait")
        if let text { try? text.write(to: file, atomically: true, encoding: .utf8) } else { try? FileManager.default.removeItem(at: file) }
    }

    private var button: Element? { window?.all.first { $0.name == "Changes" && $0.isControl } }
    private var asked: [String] { read("slow/log").split(separator: "\n").map(String.init) }

    func slowGit() async {
        let project = work.appendingPathComponent("slow/mine")
        let watch = MainThreadWatch()

        group("Slow git: opening a project")
        slow("")
        await open(project)
        await pause(300)
        // Its first check goes on, and must neither count nor get company.
        await open(project)
        check("its screen is there", model.reply?.document["id"]?.string ?? "", is: "home")
        await checkSoon("the button says it is checking", button?.state ?? "", is: "Checking for changes")
        await checkSoon("so does its text", model.gitChecking)
        model.selection = "title"
        check("it can be edited", model.set("text", "Hello, slow git", on: "title") && read("slow/mine/screens/home.json").contains("Hello, slow git"))
        model.showingGit = true
        await checkSoon("the popover says so too", front?.all.contains { $0.line.contains("Checking for changes…") } == true, front?.outline() ?? "")
        if let front { checkBasics(front, in: "checking") }
        await screenshots("slow-git")
        // Past several of the times the app looks for changes.
        await pause(3000)
        check("there is no answer yet", model.git == nil)
        check("the window never stopped", watch.longest < 2, "for \(watch.longest) seconds")

        group("Slow git: when it answers")
        slow(nil)
        await wait("git") { model.git != nil }
        check("it is about this project", model.git?.history?.local ?? false)
        await checkSoon("the button has the state", button?.state.hasPrefix("main, ") == true, button?.state ?? "")
        await checkSoon("the commit message has the keyboard", focused?.name ?? "", is: "Commit message")
        await wait("the check to end") { !model.gitChecks.running }
        let log = asked
        check("git ran one command at a time", log.count > 2 && log.enumerated().allSatisfy { $1 == ($0 % 2 == 0 ? "start" : "end") }, log.joined(separator: " "))

        group("Slow git: after a commit")
        // Only what follows `git status` is slow, so its answer is from before the commit.
        slow("--get-regexp")
        let before = asked.count
        model.gitChecks.start()
        await wait("git status to end") { asked.count >= before + 5 }
        var shown: [Int] = []
        let sink = model.$git.dropFirst().sink { shown.append($0?.changes.count ?? -1) }
        check("it commits", await model.gitCommit("Start"))
        await checkSoon("the button says it is checking", button?.state ?? "", is: "main, checking for changes")
        slow(nil)
        await wait("git") { !shown.isEmpty }
        sink.cancel()
        check("only the state after it shows", shown, is: [0])
        await checkSoon("the button has the state", button?.state ?? "", is: "main, no changes")
        await press(.escape)
        await wait("the check to end") { !model.gitChecks.running }

        group("Slow git: what VoiceOver says")
        model.selection = "title"
        check("an edit to commit", model.set("text", "Slow commit", on: "title"))
        await model.gitChecks.fresh()
        await wait("the check to end") { !model.gitChecks.running }
        slow(" commit ")
        await checkSaid("that it commits, then what", ["Committing…", "Committed \(git("slow/mine", "log", "-1", "--format=%h")): Slow"]) {
            let commit = Task { await model.gitCommit("Slow") }
            await pause(1200)
            slow(nil)
            _ = await commit.value
        }

        group("Slow git: opening another project")
        slow("")
        model.gitChecks.start()
        await pause(200)
        await open(work.appendingPathComponent("main/mine"))
        await wait("its state") { model.git != nil }
        check("it doesn’t wait for the last one", model.git?.upstream ?? "", is: "origin/main")
        slow(nil)
        await pause(1500)
        check("the late answer is dropped", model.git?.upstream ?? "", is: "origin/main")
        watch.stop()
    }
}
