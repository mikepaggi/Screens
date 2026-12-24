import AppKit

/// Working while a project's files are slow to read, such as when a synced
/// folder has to download them. A pipe stands in for such a file: reading it
/// waits until something is written to it.
extension UITests {
    private var project: URL { work.appendingPathComponent("files/mine") }

    /// Puts a pipe where a file is, or will be.
    private func hold(_ file: String) {
        let path = project.appendingPathComponent(file).path
        unlink(path)
        check("a pipe stands in for \(file)", mkfifo(path, 0o600) == 0)
    }

    /// Puts the file there, and lets who waits for the pipe read the same.
    private func release(_ file: String, _ text: String) {
        let path = project.appendingPathComponent(file), pipe = work.appendingPathComponent("files/pipe")
        unlink(pipe.path)
        rename(path.path, pipe.path)
        try? text.write(to: path, atomically: true, encoding: .utf8)
        // For reading too, so opening it never waits.
        let end = Darwin.open(pipe.path, O_RDWR)
        _ = Data(text.utf8).withUnsafeBytes { Darwin.write(end, $0.baseAddress, $0.count) }
        close(end)
    }

    private func says(_ text: String) -> Bool { window?.all.contains { $0.line.contains(text) } == true }

    func slowFiles() async {
        let watch = MainThreadWatch()
        let settings = read("files/mine/screens/settings.json")
        let later = settings.replacingOccurrences(of: "\"id\": \"settings\"", with: "\"id\": \"later\"")
            .replacingOccurrences(of: "\"name\": \"Settings\"", with: "\"name\": \"Later\"")

        group("Slow files: opening a project")
        await open(work.appendingPathComponent("main/mine"))
        // Other parts add screens to it.
        model.screenID = "home"
        hold("screens/later.json")
        model.open(project)
        await checkSoon("the window says it is opening", says("Opening “mine”…"))
        if let window { checkBasics(window, in: "opening") }
        model.selection = "title"
        check("the last project can still be edited", model.set("text", "Still here", on: "title") && read("main/mine/screens/home.json").contains("Still here"))
        await screenshots("slow-files")
        window?.first("Button", "Cancel")?.press()
        await checkSoon("Cancel stops it", !says("Opening “mine”…") && model.opening == nil)
        release("screens/later.json", later)
        await pause(700)
        check("and it stays stopped", model.core?.root.path ?? "", is: work.appendingPathComponent("main/mine").path)

        hold("screens/later.json")
        await checkSaid("that it is opening, then open", ["Opening mine", "Opened Starter"]) {
            model.open(project)
            await wait("the note") { says("Opening “mine”…") }
            await settle { !Announcer.isWaiting }
            release("screens/later.json", later)
            await wait("the project") { model.core?.root == project }
        }
        await checkSoon("it has the slow file", model.project?.screen("later")?.name ?? "", is: "Later")
        check("the note is gone", !says("Opening “mine”…"))

        group("Slow files: changed outside the app")
        hold("screens/settings.json")
        await wait("the change to be found") { model.readingFiles }
        model.selection = "title"
        check("other screens can be edited", model.set("text", "Edited meanwhile", on: "title"))
        // Past several of the times the app looks for changes.
        await pause(1500)
        check("it is still being read", model.readingFiles && model.project?.screen("settings")?.name == "Settings")
        model.screenID = "settings"
        await pause(300)
        let layer = model.reply?.document["children"]?.array?.first?["id"]?.string ?? ""
        check("the changed one can’t, so nothing is lost", !model.set("opacity", 0.9, on: layer))
        check("and it says why", (model.refusal?.reasons ?? []).joined().contains("still being read") || model.errorMessage?.contains("still being read") == true,
              "\(String(describing: model.refusal)) \(model.errorMessage ?? "")")
        model.errorMessage = nil
        model.screenID = "home"
        release("screens/settings.json", settings.replacingOccurrences(of: "\"name\": \"Settings\"", with: "\"name\": \"Preferences\""))
        await checkSoon("the change shows when it is there", model.project?.screen("settings")?.name ?? "", is: "Preferences")
        check("the edit is still there", read("files/mine/screens/home.json").contains("Edited meanwhile"))
        check("the window never stopped", watch.longest < 2, "for \(watch.longest) seconds")
        watch.stop()
        model.outside.dismiss()
    }
}
