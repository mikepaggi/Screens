import AppKit

/// Capturing screens from a running web app that needs a sign-in, with the
/// keyboard alone. `uitests/web-app.py` is the app.
extension UITests {
    private var lines: [String] { sheet?.all.map(\.line) ?? [] }
    private func says(_ text: String) -> Bool { lines.contains { $0.contains(text) } }
    /// What a script finds in the page, which the tests can't see otherwise.
    private func inPage(_ script: String) async -> String {
        (try? await PageCapture.open?.page.callJavaScript("return String(\(script))")) as? String ?? ""
    }
    private func pageSays(_ text: String) async { await waitInPage("the page to say \(text)", "document.body.innerText.includes('\(text)') && document.readyState == 'complete'") }
    private func waitInPage(_ what: String, _ script: String) async {
        for _ in 0..<100 {
            if await inPage(script) == "true" { return }
            await pause(100)
        }
        let found = await inPage("document.body.innerText")
        check("waiting for \(what)", false, found)
    }
    /// Where the keyboard is: a control's name, or in the page, what is there.
    private func place() async -> String {
        if let view = NSApp.keyWindow?.firstResponder as? NSView, String(describing: Swift.type(of: view)).contains("WebView") || view.className.hasPrefix("WK") {
            return "page: " + (await inPage("(e => e.name || e.innerText.split('\\n')[0])(document.activeElement)")).prefix(20)
        }
        return focused.map { $0.role == "TextField" || $0.isControl ? $0.name : "\($0.role) \($0.name)" } ?? "nothing"
    }
    private func places(_ modifiers: NSEvent.ModifierFlags = []) async -> [String] {
        var all: [String] = []
        for _ in 0..<16 {
            await press(.tab, modifiers)
            await pause(80)
            all.append(await place())
        }
        return all
    }
    /// Tab alone skips links in a page, as in Safari. With Option it doesn't.
    private func tabIntoPage(to name: String, _ modifiers: NSEvent.ModifierFlags = []) async {
        var seen: [String] = []
        for _ in 0..<24 {
            seen.append(await place())
            if seen.last == "page: \(name)" { return }
            await press(.tab, seen.last?.hasPrefix("page") == true ? modifiers : [])
            await pause(80)
        }
        check("Tab reaches \(name) in the page", false, seen.joined(separator: ", "))
    }
    private func value(of name: String) -> String {
        sheet?.all.first { ["CheckBox", "Switch"].contains($0.role) && $0.name.hasPrefix(name) }?.state ?? "none"
    }
    private func button(_ name: String) -> Element? { sheet?.first("Button", name) }

    func capturePages() async {
        let shop = work.appendingPathComponent("capture/shop.screens")
        let port = read("capture/port")
        await open(shop)

        group("Capture pages: before it opens")
        model.importingScreens = true
        await wait("the screens") { sheet?.all.contains { $0.role == "CheckBox" && $0.name.hasPrefix("Cart") } == true }
        check("it says first that what a page shows goes to git", says("real names and numbers"), lines.joined(separator: "\n"))
        for name in ["Cart", "Orders"] {
            if let box = sheet?.all.first(where: { $0.role == "CheckBox" && $0.name.hasPrefix(name) }) {
                await tab(to: box.name)
                await press(.space)
            }
        }
        await tab(to: "Address")
        await press(.text("a"), [.command])
        await type("not an address:")
        await checkSoon("an address that isn't one can't be opened", button("Open App")?.enabled, is: false)
        await press(.text("a"), [.command])
        await type("localhost:\(port)")
        await checkSaid("that it opens", ["Opening the app"]) {
            await press(.enter)
            await wait("the page to sign in on") { button("Capture This Page")?.enabled == true }
        }
        await pageSays("Password")

        group("Capture pages: a page that needs a sign-in")
        if let sheet { save(sheet.outline(), as: "capture-pages.txt") }
        check("it says again what goes to git", says("real names and numbers"))
        await screenshots("capture-sign-in")
        await checkSaid("that the app went elsewhere", ["Couldn’t capture Cart. The app went to /login instead. If that is to sign in, do so in the page, then capture again."]) {
            await tab(to: "Capture 1 Chosen")
            await press(.space)
            await wait("the answer") { says("/login instead") }
        }
        check("nothing was added", !FileManager.default.fileExists(atPath: shop.appendingPathComponent("screens/cart.json").path))
        check("one with a value in its address waits", says("needs a value"))

        group("Capture pages: signing in with the keyboard")
        await tabIntoPage(to: "email")
        await type("me@example.com")
        await press(.tab)
        await type("secret")
        let typed = await inPage("document.forms[0].password.value")
        check("typing goes in the page's fields", typed, is: "secret")
        await press(.enter)
        await pageSays("Home")
        check("Return in the page captured nothing", !says("Added"))
        await checkTabsThroughPage()

        group("Capture pages: capturing")
        for name in ["At every breakpoint", "In dark appearance"] {
            await tab(to: name)
            let before = value(of: name)
            check("\(name) is on", before, is: "1")
            await press(.space)
            await checkSoon("Space turns \(name) off", value(of: name), is: "0")
            await press(.space)
            await checkSoon("and on again", value(of: name), is: "1")
        }
        await checkSaid("what came of it", ["Captured Cart. 1 thing left out, 1 accessibility problem in the app, dark values added for 1 token"]) {
            await tab(to: "Capture 1 Chosen")
            await press(.space)
            await wait("the screen") { says("Added") }
        }
        let cart = read("capture/shop.screens/screens/cart.json")
        check("it is in the project, linked to its code", cart.contains("\"route\": \"/cart\"") && cart.contains("app/cart/page.tsx"), cart)
        check("with auto layout", cart.contains("\"direction\": \"column\"") && cart.contains("\"hug\""))
        check("and in the section", read("capture/shop.screens/sections/imported.json").contains("\"cart\""))
        check("with its breakpoints", cart.contains("\"breakpoints\"") && cart.contains("\"md\""), cart)
        let dark = read("capture/shop.screens/tokens/color-mode/captured-dark.tokens.json")
        check("and the token has the page's color in dark", dark.contains("#3a3a40"), dark)
        check("the page is as it was", await inPage("innerWidth + ' ' + matchMedia('(prefers-color-scheme: dark)').matches"), is: "390 false")
        check("the password is nowhere", !cart.contains("secret"))
        check("what was left out is listed", says("Left out: 1 kind of things"), lines.joined(separator: "\n"))
        await checkSoon("nothing is left to capture by itself", button("Capture 1 Chosen") == nil)

        // It asks for a new window, and opens here.
        await tabIntoPage(to: "Order 7", [.shift, .option])
        await press(.enter)
        await pageSays("On its way")
        await checkSaid("the page that was opened by hand", ["Captured Orders / [id]. Nothing was left out"]) {
            await tab(to: "Capture This Page")
            await press(.space)
            await wait("the screen") { !says("needs a value") }
        }
        await checkSaid("that it isn't replaced", ["Couldn’t capture Orders / [id]. /orders/[id] is in the project already, as orders-id."]) {
            await press(.space)
            await wait("the answer") { says("is in the project already") }
        }
        if let sheet { checkBasics(sheet, in: "capture") }
        await screenshots("capture-results")
        await largeText("capture-results")

        await press(.escape)
        await wait("the sheet closing") { sheet == nil }
        check("the last one is shown", model.currentScreen?.name ?? "", is: "Orders / [id]")
        model.undo()
        await checkSoon("one undo takes back one screen", model.project?.screens.contains { $0.name == "Orders / [id]" }, is: false)
        check("and leaves the other", model.project?.screens.contains { $0.id == "cart" }, is: true)

        group("Capture pages: no app there")
        model.importingScreens = true
        await wait("the sheet") { button("Open App") != nil }
        await tab(to: "Address")
        await press(.text("a"), [.command])
        await type("localhost:59998")
        await press(.enter)
        // Reading the window just as the page fails to open can hang for 15
        // seconds or more, so this waits for that without looking.
        await wait("the page failing to open") { PageCapture.open?.problem != nil }
        await pause(500)
        await checkSoon("it asks whether the app runs", says("Is the app running?"), lines.joined(separator: "\n"))
        await press(.escape)
        await wait("the sheet closing") { sheet == nil }
    }

    /// An app that signs in through another site, and one whose pages aren't done
    /// when they have loaded.
    func captureLatePages() async {
        let shop = work.appendingPathComponent("late/shop.screens")
        let port = read("capture/port")
        await open(shop)

        for (group, control) in [("in the same window", "Sign in with Badge"), ("in a window of its own", "Badge in a window")] {
            self.group("Capture pages: signing in through another site, \(group)")
            model.importingScreens = true
            await wait("the screens") { sheet?.all.contains { $0.role == "CheckBox" && $0.name.hasPrefix("Stock") } == true }
            for name in ["Stock", "Account"] {
                if let box = sheet?.all.first(where: { $0.role == "CheckBox" && $0.name.hasPrefix(name) }) {
                    await tab(to: box.name)
                    await press(.space)
                }
            }
            await tab(to: "Address")
            await press(.text("a"), [.command])
            await type("localhost:\(port)")
            await press(.enter)
            await wait("the page to sign in on") { button("Capture This Page")?.enabled == true }
            await pageSays("Password")
            await tabIntoPage(to: control, .option)
            await press(control.hasPrefix("Sign") ? .enter : .space)
            await pageSays("Allow Shop")
            check("the other site is open", await inPage("location.hostname"), is: "127.0.0.1")
            await tabIntoPage(to: "Allow Shop", .option)
            await press(.space)
            if !control.hasPrefix("Sign") {
                // Its window would close now, so the page is empty.
                await waitInPage("the end of signing in", "location.pathname == '/sso/back' && document.readyState == 'complete'")
                await tab(to: "Open")
                await press(.space)
            }
            await pageSays("Home")
            check("the app is open again, signed in", await inPage("location.hostname + location.pathname"), is: "localhost/")
            if control.hasPrefix("Sign") {
                await press(.escape)
                await wait("the sheet closing") { sheet == nil }
            }
        }

        group("Capture pages: what comes after the page has loaded")
        await tab(to: "Capture 2 Chosen")
        await press(.space)
        // Each page is read once for each width and appearance.
        for _ in 0..<600 where button("Capture This Page")?.enabled != true || !(says("Added") || says("Not captured")) { await pause(100) }
        let stock = read("late/shop.screens/screens/stock.json")
        check("the data is in the screen", stock.contains("Twelve oak chairs"), stock)
        check("and what was there before it isn't", !stock.contains("Loading stock"), stock)
        check("a web component has the words it shows", stock.contains("two days ago") && !stock.contains("2026-12-29"), stock)
        check("what is closed isn't in it", stock.contains("Filter") && !stock.contains("kind of wood"), stock)
        check("a page that goes to the sign-in late isn't captured", !FileManager.default.fileExists(atPath: shop.appendingPathComponent("screens/account.json").path))
        check("and it says where the app went", says("The app went to /login instead"), lines.joined(separator: "\n"))
        await press(.escape)
        await wait("the sheet closing") { sheet == nil }
    }

    /// The focus goes into the page, through it, and out again, both ways.
    private func checkTabsThroughPage() async {
        for (key, modifiers) in [("Tab", NSEvent.ModifierFlags()), ("Shift-Tab", .shift)] {
            let all = await places(modifiers)
            for name in ["Address", "Capture This Page", "Done"] {
                check("\(key) reaches \(name)", all.contains(name), all.joined(separator: ", "))
            }
            check("\(key) goes into the page", all.contains { $0.hasPrefix("page") }, all.joined(separator: ", "))
        }
        await tabIntoPage(to: "Cart", .option)
        await tabIntoPage(to: "Order 7", .option)
        await press(.tab, .option)
        await pause(80)
        let after = await place()
        check("and Option-Tab goes on after the page's last link", !after.hasPrefix("page"), after)
    }
}
