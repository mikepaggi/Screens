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
        model.open(work.appendingPathComponent(project))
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
        model.open(work.appendingPathComponent(project))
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
        await press(.enter)
        await wait("the switch") { self.sheet == nil }
        await checkSoon("Return uses the code’s repository", [hasOwn, model.git?.history?.local ?? true], is: [false, false])
        check("the project’s files are there to commit", git("moved/code", "status", "--porcelain", "-uall").contains("design/screens/home.json"))
        await wait("the Changes popover") { front?.first("MenuButton", "Local History") != nil }
        check("the popover names it", front?.all.contains { $0.line.contains("In the “code” repository") } == true)
        if let front { checkBasics(front, in: "code repository") }

        check("the local history goes back", model.chooseRepository("restore") ?? "", is: "")
        check("with its commit", git(project, "log", "--format=%s"), is: "Start")
        await press(.escape)
        await pause(300)
    }
}
