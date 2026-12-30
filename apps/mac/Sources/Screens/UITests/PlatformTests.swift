import AppKit

/// The Add Platform sheet, for a project whose controls are 44 points tall.
extension UITests {
    private func says(_ text: String) -> Bool { sheet?.all.contains { $0.line.contains(text) } == true }

    func addPlatform() async {
        await open(work.appendingPathComponent("platform/mine"))
        let manifest = "platform/mine/screens.json"
        let before = read(manifest)

        group("Add Platform")
        let adding = AddPlatform(model)
        model.addingPlatform = adding
        await wait("the sheet") { sheet?.first("Button", "Add") != nil }
        if let sheet { checkBasics(sheet, in: "add platform") }
        await screenshots("add-platform-start")
        check("nothing can be added before a platform is chosen", sheet?.first("Button", "Add")?.enabled, is: false)
        adding.choose(.macos)
        await checkSoon("a Mac needs nothing new", says("Nothing needs to change for macOS."))
        await checkSoon("so there is nothing to add", sheet?.first("Button", "Add")?.enabled, is: false)
        adding.choose(.android)
        let raise = "Raise the smallest touch target from 44 to 48 points"
        await checkSoon("Android asks for a larger target", says(raise))
        await checkSoon("the screens it brings warnings to are listed", says("Settings") && says("48x48pt is recommended"))
        if let sheet {
            checkBasics(sheet, in: "Android")
            save(sheet.outline(), as: "add-platform.txt")
        }
        await screenshots("add-platform")
        await largeText("add-platform")
        await checkTabRounds(in: "add-platform")

        await checkSaid("what is left, when a change is left out", ["0 changes"]) { sheet?.first("CheckBox", raise)?.press() }
        await checkSoon("its warnings go", !says("48x48pt is recommended"))
        await checkSoon("and nothing is left to add", sheet?.first("Button", "Add")?.enabled, is: false)
        await checkSaid("the change and its screens", ["1 change. New warnings in Settings and What's new"]) {
            sheet?.first("CheckBox", raise)?.press()
        }
        check("nothing is written yet", read(manifest), is: before)

        await checkSaid("what was added", ["Added Android"]) {
            await press(.enter)
            await wait("the sheet closing") { model.addingPlatform == nil && sheet == nil }
        }
        check("Return adds it", read(manifest).contains("\"minTouchTarget\": 48"))
        await wait("the project's window") { sheet == nil && NSApp.keyWindow === mainWindow }
        await press(.text("z"), .command)
        await checkSoon("one undo takes it back", read(manifest), is: before)
    }
}
