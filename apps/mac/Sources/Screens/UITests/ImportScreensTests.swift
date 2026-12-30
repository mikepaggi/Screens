import AppKit

/// The Import Screens from App sheet, for a project beside a web app of three
/// pages, one of them drawn already. It only copies.
extension UITests {
    private var lines: [String] { sheet?.all.map(\.line) ?? [] }
    private func says(_ text: String) -> Bool { lines.contains { $0.contains(text) } }
    private var copied: String { NSPasteboard.general.string(forType: .string) ?? "" }
    private func box(_ name: String) -> Element? { sheet?.all.first { $0.role == "CheckBox" && $0.name.hasPrefix(name) } }
    private var copyButton: Element? { sheet?.first("Button", "Copy for Agent") }

    func importScreens() async {
        // The person's own clipboard comes back at the end.
        let clipboard = (NSPasteboard.general.pasteboardItems ?? []).map { item in
            let copy = NSPasteboardItem()
            for type in item.types { if let data = item.data(forType: type) { copy.setData(data, forType: type) } }
            return copy
        }
        defer {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.writeObjects(clipboard)
        }
        await open(work.appendingPathComponent("import/shop.screens"))
        let before = git("import", "status", "--porcelain")

        group("Import Screens from App")
        await wait("the menu item") {
            fillMenu("File")
            return importItem?.isEnabled == true
        }
        await checkSaid("what was found", ["Import Screens from App. Found 3 screens, 1 in the project already"]) {
            if let item = importItem, let menu = item.menu { menu.performActionForItem(at: menu.index(of: item)) }
            await wait("the screens") { box("Cart") != nil }
        }
        check("the one that is drawn can't be chosen", box("Home") == nil && says("in the project"), lines.joined(separator: "\n"))
        check("nothing is chosen, so nothing can be copied", copyButton?.enabled, is: false)
        if let sheet {
            checkBasics(sheet, in: "import")
            save(sheet.outline(), as: "import-screens.txt")
        }
        await screenshots("import-screens")

        if let cart = box("Cart") {
            await tab(to: cart.name)
            await press(.space)
        }
        await checkSoon("Space chooses the one with the keyboard", box("Cart")?.state ?? "", is: "1")
        await checkSoon("a chosen screen can be copied", copyButton?.enabled, is: true)
        await tab(to: "Copy for Agent")
        await checkSaid("that it copied one", ["Copied a request for 1 screen"]) {
            await press(.space)
            await wait("the copy") { says("Copied. Paste it") }
        }
        check("the request names it, and no other", copied.contains("`app/cart/page.tsx`") && !copied.contains("app/orders"), copied)
        check("and the project", copied.contains(model.core?.root.path ?? "-"), copied)
        await screenshots("import-screens-copied")
        await largeText("import-screens")

        sheet?.all.first { $0.role == "Button" && $0.name.hasPrefix("Select all of") }?.press()
        await checkSoon("another choice hasn't been copied yet", !says("Copied. Paste it"))
        await checkSaid("that it copied both", ["Copied a request for 2 screens"]) { await press(.enter) }
        check("Return copies the rest", copied.contains("app/cart/page.tsx") && copied.contains("app/orders/[id]/page.tsx") && !copied.contains("`app/page.tsx`"), copied)
        await checkTabRounds(in: "import-screens")
        await press(.escape)
        await wait("the sheet closing") { sheet == nil && NSApp.keyWindow === mainWindow }
        check("nothing was written", git("import", "status", "--porcelain"), is: before)

        group("Import Screens from App: no app linked")
        await open(work.appendingPathComponent("platform/mine"))
        model.importingScreens = true
        await checkSoon("it says what to do", says("codeRoot"), lines.joined(separator: "\n"))
        if let sheet { checkBasics(sheet, in: "no app") }
        await screenshot("import-screens-none")
        await press(.escape)
        await wait("the sheet closing") { sheet == nil }
    }

    private var importItem: NSMenuItem? {
        NSApp.mainMenu?.items.first { $0.title == "File" }?.submenu?.items.first { $0.title == "Import Screens from App…" }
    }
}
