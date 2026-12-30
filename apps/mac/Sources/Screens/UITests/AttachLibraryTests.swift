import AppKit

/// Attaching the design system in another folder (`AttachLibrary.swift`),
/// finding it again when it is gone, and detaching it.
extension UITests {
    private var lines: [String] { window?.all.map(\.line) ?? [] }
    private func shows(_ text: String) -> Bool { lines.contains { $0.contains(text) } }

    /// Opens the sheet as the folder panel would, which can't be tested.
    private func choose(_ folder: URL?) async {
        model.attachingLibrary = AttachLibrary(model, folder: folder)
        await wait("the sheet") { sheet?.first("Button", "Cancel") != nil }
    }

    private func closed() async {
        await wait("the sheet closing") { model.attachingLibrary == nil && sheet == nil && NSApp.keyWindow === mainWindow }
    }

    func sharedLibrary() async {
        let folder = work.appendingPathComponent("shared/system"), manifest = "shared/mine/screens.json"
        await open(work.appendingPathComponent("shared/mine"))
        await wait("the project") { model.reply?.screen.id == "home" }
        let before = read(manifest)

        group("Attach Design System")
        press(tab: "Library")
        model.libraryItem = .designSystem
        await checkSoon("a project without one can attach it", window?.first("Button", "Attach Design System…") != nil)
        await choose(folder)
        check("the folder is shown from the project", sheet?.all.contains { $0.line.contains("../system") } == true)
        check("with what it has", sheet?.all.contains { $0.line.contains("Button") || $0.line.contains("button") } == true)
        check("and the token the project has too", sheet?.all.contains { $0.line.contains("space.md") } == true)
        if let sheet {
            checkBasics(sheet, in: "attach")
            save(sheet.outline(), as: "attach-library.txt")
        }
        await screenshots("attach-library")
        await largeText("attach-library")
        await checkTabRounds(in: "attach-library")
        check("nothing is written yet", read(manifest), is: before)
        await checkSaid("what was attached", ["Attached ../system. Checks: All checks pass"]) {
            await press(.enter)
            await closed()
        }
        let attached = read(manifest)
        check("Return attaches it", attached.contains("\"path\": \"../system\""))
        await checkSoon("the screen has no errors now", model.errors, is: 0)

        group("Attached design system")
        await checkSoon("the page says where it is from", shows("../system, Read-only. The project has its own value for 1 token"), lines.joined(separator: "\n"))
        check("the sidebar says what is shared", shows("Heading Components (shared)") && shows("Heading space (shared)"), lines.joined(separator: "\n"))
        check("apart from the project’s own", lines.contains("Heading space"), lines.joined(separator: "\n"))
        if let page = window?.first("Group", "Starter design system") {
            checkBasics(page, in: "attached")
            save(page.outline(), as: "attached-library.txt")
        } else { check("the page is there", false) }
        await screenshots("attached-library")
        model.libraryItem = .token("space.md")
        await checkSoon("a token the project changes says so", shows("The project’s own value"), lines.joined(separator: "\n"))
        await screenshot("attached-token")

        group("Detach Design System")
        model.libraryItem = .designSystem
        await wait("the page") { window?.first("Button", "Detach…") != nil }
        window?.first("Button", "Detach…")?.press()
        await wait("the sheet") { sheet?.first("Button", "Detach Anyway") != nil }
        check("the errors it brings are listed", sheet?.all.contains { $0.line.contains("does not exist") } == true)
        check("the rest are counted", sheet?.all.contains { $0.line.contains(" more") } == true)
        if let sheet { checkBasics(sheet, in: "detach") }
        await screenshots("detach-library")
        await largeText("detach-library")
        await checkTabRounds(in: "detach-library")
        await press(.escape)
        await closed()
        check("Escape leaves it", read(manifest), is: attached)

        group("Missing design system")
        let moved = work.appendingPathComponent("shared/moved")
        try? FileManager.default.moveItem(at: folder, to: moved)
        await checkSoon("the page says it is gone", shows("can’t be found"), lines.joined(separator: "\n"))
        check("and offers to find it", window?.first("Button", "Locate…") != nil)
        await screenshots("missing-library")
        model.closeLibraryItem()
        model.inspectorTab = .checks
        await checkSoon("the checks say why there are errors", shows("Tokens and components that come from it are errors"), lines.joined(separator: "\n"))
        await screenshot("missing-library-checks")
        await choose(moved)
        check("what it replaces is shown", sheet?.all.contains { $0.line.contains("Replaces") } == true)
        await press(.enter)
        await closed()
        check("the new place is written", read(manifest).contains("\"path\": \"../moved\""))
        await checkSoon("the errors are gone", model.errors, is: 0)
        await checkSoon("and so is the note", !shows("Tokens and components that come from it are errors"))
        await press(.text("z"), .command)
        await checkSoon("one undo takes it back", read(manifest), is: attached)
        model.inspectorTab = .design
        press(tab: "Layers")
    }
}
