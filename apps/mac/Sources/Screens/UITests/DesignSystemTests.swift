import AppKit

/// The design system and a token of it (`DesignSystemView.swift`), shown when
/// they are picked in the library.
extension UITests {
    var starterSystem: String { "Starter design system, \(model.project?.designSystem.tokens ?? 0) tokens, \(model.project?.components.count ?? 0) components" }

    private func view(_ name: String) -> Element? { window?.first("Group", name) }

    func designSystem() async {
        group("Design system: what VoiceOver finds")
        await open(work.appendingPathComponent("component/mine"))
        await wait("the project") { model.reply?.screen.id == "home" }
        await switchTab(.right)
        await wait("the library") { window?.all.contains { $0.line == "Heading Design System" } == true }
        await checkSaid("the design system, and what it has", ["Showing \(starterSystem)"]) {
            focusSidebar(NSOutlineView.self)
            await press(.down)
        }
        await wait("the design system") { view("Starter design system") != nil }
        guard let system = view("Starter design system") else { return check("the design system shows", false) }
        save(system.outline(), as: "design-system.txt")
        checkBasics(system)
        let lines = system.reading.map(\.line)
        check("its files and modes are listed", ["Heading Files", "Heading Modes"].allSatisfy(lines.contains), lines.joined(separator: "\n"))
        check("the resolver file is one", lines.contains { $0.contains("tokens/starter.resolver.json") }, lines.joined(separator: "\n"))
        check("a mode says it is the default", lines.contains { $0.contains("Light (default), Dark") }, lines.joined(separator: "\n"))
        check("the canvas behind it can’t be reached", window?.all.contains { $0.name.hasPrefix("Canvas") } == false)
        check("the window says so", mainWindow?.subtitle ?? "", is: "Starter design system")
        await screenshots("design-system")

        group("Token: what VoiceOver finds")
        let path = "color.text.primary", name = "\(path) token"
        model.libraryItem = .token(path)
        await wait("the token") { view(name) != nil }
        await pause(400)
        guard let token = view(name) else { return check("the token shows", false) }
        save(token.outline(), as: "token.txt")
        checkBasics(token)
        let found = token.reading.map(\.line)
        check("its value in both color modes", ["Heading Color mode"].allSatisfy(found.contains)
            && found.contains { $0.hasPrefix("StaticText Light, ") } && found.contains { $0.hasPrefix("StaticText Dark, ") }, found.joined(separator: "\n"))
        check("a layer that uses it, with its screen and field", found.contains { $0.contains(", in Home, Color") }, found.joined(separator: "\n"))
        check("a layer with the same id elsewhere says its own place", found.contains { $0.hasPrefix("StaticText title, in Navigation bar component") }, found.joined(separator: "\n"))
        check("the canvas behind it can’t be reached", window?.all.contains { $0.name.hasPrefix("Canvas") } == false)
        await screenshots("token")

        group("Token: a group’s own value")
        model.libraryItem = .token("color.text.$root")
        await wait("the group’s own token") { view("color.text token") != nil }
        await pause(400)
        check("the library calls it by its group", window?.all.contains { $0.name.hasPrefix("color.text, ") } == true)
        let rooted = window?.all.map(\.line).filter { $0.contains("$root") } ?? []
        check("only its reference says $root", !rooted.isEmpty && rooted.allSatisfy { $0.contains("{color.text.$root}") }, rooted.joined(separator: "\n"))
        check("the window says its group", mainWindow?.subtitle ?? "", is: "color.text")
        await screenshots("token-root")
        model.libraryItem = .token("color.text.soft")
        await wait("a token that refers to it") { view("color.text.soft token") != nil }
        await pause(400)
        check("one that refers to it says its group", view("color.text.soft token")?.reading.contains { $0.line.contains("From color.text, in ") } == true)
        await tab(to: "Filter library")
        await type("soft")
        await pause(400)
        let marked = window?.all.map(\.line).filter { $0.hasSuffix(", inferred") } ?? []
        check("the library says it was inferred", marked.count == 1 && marked[0].contains("color.text.soft, "), marked.joined(separator: "\n"))
        check("its page says how", view("color.text.soft token")?.reading.contains { $0.line.contains("not read from the design system: measured in a screenshot.") } == true)
        if let soft = view("color.text.soft token") { checkBasics(soft, in: "inferred") }
        await screenshots("token-inferred")
        await tab(to: "Filter library")
        await press(.text("a"), .command)
        await press(.delete)
        await pause(400)
        model.libraryItem = .token(path)
        await wait("the first token") { view(name) != nil }
        await pause(400)

        group("Token: motion")
        await tab(to: "Filter library")
        await type("motion")
        await pause(400)
        let motion = window?.all.map(\.line).filter { $0.contains("motion.") } ?? []
        for row in ["motion.fast, 150 ms", "motion.bounce, 0.3, -0.4, 0.4, 1.5", "motion.enter, 150 ms, curve 0.3, -0.4, 0.4, 1.5"] {
            check("the library says \(row)", motion.contains { $0.hasSuffix(row) }, motion.joined(separator: "\n"))
        }
        model.libraryItem = .token("motion.enter")
        await wait("the transition") { view("motion.enter token") != nil }
        await pause(400)
        let entering = view("motion.enter token")
        check("its page says its value", entering?.reading.contains { $0.line.contains("Value, 150 ms, curve 0.3, -0.4, 0.4, 1.5") } == true,
              entering?.reading.map(\.line).joined(separator: "\n") ?? "")
        if let entering { checkBasics(entering, in: "motion") }
        await screenshots("token-motion")
        await tab(to: "Filter library")
        await press(.text("a"), .command)
        await press(.delete)
        await pause(400)
        model.libraryItem = .token(path)
        await wait("the first token") { view(name) != nil }
        await pause(400)

        group("Token: keyboard")
        await tab(to: "Values and uses of \(path)")
        await press(.down)
        await checkSaid("the token it refers to", ["Showing color.neutral.900 token, \(neutralSummary)"]) { await press(.enter) }
        check("Return on a value opens the token it comes from", model.libraryItem, is: .token("color.neutral.900"))
        await screenshot("token-alias")
        model.libraryItem = .token(path)
        await wait("the first token again") { view(name) != nil }
        await pause(400)
        await tab(to: "Values and uses of \(path)")
        // Past the values, to the first use on a screen.
        for _ in 0..<4 { await press(.down); await pause(100) }
        await press(.enter)
        await wait("the screen") { model.libraryItem == nil }
        await checkSoon("Return on a use opens its screen", model.screenID, is: "home")
        await checkSoon("with its layer selected", model.selection != nil)
        await checkSoon("and the keyboard on the canvas", NSApp.keyWindow?.firstResponder is CanvasNSView)
        await checkSoon("in the Layers tab", showsLayers)

        press(tab: "Library")
        await wait("the library again") { !showsLayers }
        model.libraryItem = .token(path)
        await wait("the token") { view(name) != nil }
        await tab(to: "Values and uses of \(path)")
        await checkSaid("the screen it goes back to", ["Showing Home"]) { await press(.escape) }
        check("Escape goes back to the screen", [model.libraryItem == nil, model.screenID == "home"], is: [true, true])
        press(tab: "Layers")
        await checkSoon("the Layers tab comes back", showsLayers)
    }

    private var showsLayers: Bool { window?.all.contains { $0.line == "Heading Layers" } == true }

    private var neutralSummary: String {
        let reply = try? model.core?.call(["cmd": "token", "token": "color.neutral.900"], as: TokenReply.self)
        return reply?.summary.lowercasedFirst ?? "?"
    }
}
