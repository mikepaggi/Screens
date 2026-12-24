import AppKit

/// The sheet that asks which repository to use (`Repository.swift`), for a
/// project with local history that was moved into a code repository.
extension UITests {
    private var project: String { "moved/code/design" }
    private var hasOwn: Bool { FileManager.default.fileExists(atPath: work.appendingPathComponent("\(project)/.git").path) }

    func repositorySheet() async {
        group("Repository sheet: what VoiceOver finds")
        // Git can answer long after the project opened, in the middle of something.
        model.showingGit = true
        await open(work.appendingPathComponent(project))
        await wait("git") { model.git != nil }
        await pause(1200)
        check("it waits while a popover is open", self.sheet == nil && model.choosingRepository == nil)
        model.showingGit = false
        guard await wait("the sheet", { sheet?.first("Button", "Use “code”") != nil }), let sheet else { return }
        save(sheet.outline(), as: "repository-sheet.txt")
        checkBasics(sheet)
        let lines = sheet.reading.map(\.line)
        check("it starts with the question", lines.first ?? "", is: "Heading Use the “code” repository?")
        check("it says what only the backup will have", lines.contains { $0.contains("1 commit and 1 branch") }, lines.joined(separator: "\n"))
        await screenshots("repository")
        await largeText("repository")

        group("Repository sheet: keyboard")
        await checkTab("reaches every button", ["Button Not Now", "Button Keep Separate", "Button Use “code”"])
        await press(.escape)
        await wait("the sheet to close") { self.sheet == nil }
        check("Escape changes nothing", hasOwn)
        await checkSoon("Escape is Not Now", model.git?.history?.surrounding?.choice, is: .later)
        await open(work.appendingPathComponent(project))
        await wait("git") { model.git != nil }
        await pause(700)
        check("it doesn’t ask again", self.sheet == nil)

        model.showingGit = true
        await wait("the Changes popover") { front?.first("Button", "Change repository") != nil }
        check("the popover says which one is used", front?.all.contains { $0.line.contains("Local history, for this project only") } == true)
        if let front { checkBasics(front, in: "local history") }
        await screenshots("local-history")
        front?.first("Button", "Change repository")?.press()
        guard await wait("the sheet again", { self.sheet?.first("Button", "Use “code”") != nil }) else { return }
        await checkSaid("which repository it uses now", ["Now using the “code” repository. The local history is in a backup."]) {
            await press(.enter)
            await wait("the switch") { self.sheet == nil }
        }
        await checkSoon("Return uses the code’s repository", [hasOwn, model.git?.history?.local ?? true], is: [false, false])
        check("the project’s files are there to commit", git("moved/code", "status", "--porcelain", "-uall").contains("design/screens/home.json"))
        await wait("the Changes popover") { front?.first("MenuButton", "Local History") != nil }
        check("the popover names it", front?.all.contains { $0.line.contains("In the “code” repository") } == true)
        // It takes its new size once everything in it is up to date.
        await wait("the check to end") { !model.gitChecks.running && !model.gitChecking }
        await pause(500)
        if let front { checkBasics(front, in: "code repository") }

        await checkSaid("that the local history is back", ["The local history is back."]) {
            check("the local history goes back", await model.chooseRepository("restore") ?? "", is: "")
        }
        check("with its commit", git(project, "log", "--format=%s"), is: "Start")
        await press(.escape)
        await pause(300)
    }
    func syncWarning() async {
        group("Synced folder: warning")
        let synced = work.appendingPathComponent("synced/design")
        await open(synced)
        guard await wait("the alert", { front?.first("Button", "Show in Finder") != nil }), let alert = front else { return }
        save(alert.outline(), as: "sync-warning.txt")
        checkBasics(alert)
        check("it names the service", alert.all.contains { $0.line.contains("Dropbox syncs this project") }, alert.outline())
        await screenshot("sync-warning")
        await press(.enter)
        await checkSoon("Return closes it", model.syncWarning == nil && front?.first("Button", "Show in Finder") == nil)
        await checkSoon("it is remembered", model.git?.history?.synced?.told, is: true)
        await open(synced)
        await wait("git") { model.git != nil }
        await pause(700)
        check("it isn’t shown again", model.syncWarning == nil)

        model.showingGit = true
        await wait("the Changes popover") { front?.role == "Popover" }
        await checkSoon("the popover still says it", front?.all.contains { $0.line.contains("Warning: Dropbox syncs this project") } == true)
        if let front { checkBasics(front, in: "synced") }
        await pause(400) // It fades in.
        await screenshot("synced-popover")
        await press(.escape)
        await pause(300)
    }
}
