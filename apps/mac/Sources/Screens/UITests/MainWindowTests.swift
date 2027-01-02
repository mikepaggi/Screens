import AppKit
import SwiftUI

/// The main window: the sidebar, the bars over the canvas, the inspector, the
/// popovers over them and Settings, at the default text size and the largest.
extension UITests {
    func mainWindow() async {
        await open(work.appendingPathComponent("main/mine"))
        await wait("the screen") { model.reply != nil }
        model.addComment("Is this the right greeting for people who come back?", at: .point(CGPoint(x: 40, y: 80)))
        model.selection = "title"
        await pause(600)
        await mainWindowTree()
        await mainWindowKeyboard()
        for (name, layer) in [("main-frame", "card"), ("main-text", "title")] {
            model.selection = layer
            await screenshots(name)
        }
        model.showingGit = true
        await pause(500)
        await screenshots("main-changes")
        model.showingGit = false
        await pause(500)
        await tokenPicker()
        await textSize()
        await canvasText()
        await selectionOutline()
        await spacingHandles()
        await commentKeyboard()
        await newScreenKeyboard()
    }

    /// A color that can't be read adds a warning. In the inspector it would
    /// move the picker's row, and that closes the popover.
    private func tokenPicker() async {
        group("Main window: a token picker stays open")
        let strict = model.strictTokens
        if strict { model.setStrictTokens(false) }
        model.selection = "title"
        model.inspectorTab = .design
        let saved = model.sources["title"]?["style.color"]?.string
        let isOpen = { self.front?.role == "Popover" }
        let warns = { (title: String) in self.front?.all.contains { $0.line.contains(title) } == true }
        await wait("the color") { window?.first("Button", "Color") != nil }
        window?.first("Button", "Color")?.press()
        await wait("the tokens") { isOpen() && front?.first("TextField", "Color CSS color") != nil }

        front?.first("TextField", "Color CSS color")?.focus()
        await pause(200)
        await type("#ffffff")
        await checkSoon("typing white on white warns in the popover", isOpen() && warns("This change can’t be saved"), front?.outline() ?? "")
        await pause(600)
        check("which leaves the popover open", isOpen())
        if let front { checkBasics(front, in: "color tokens") }
        await screenshot("picker-warning")

        // What the color well does when it comes to rest.
        model.set("style.color", "#ffffff", on: "title")
        await checkSoon("a refused color says so in the popover", isOpen() && warns("Change not applied"), front?.outline() ?? "")
        await pause(600)
        check("which stays open too", isOpen())
        await press(.escape)
        await wait("the popover closing") { !isOpen() }

        window?.first("Button", "Color")?.press()
        await wait("the tokens") { isOpen() }
        guard let token = front?.all.first(where: { $0.role == "Button" && $0.name.hasPrefix("color.text.onAccent") }) else {
            return check("the list has color.text.onAccent", false, front?.outline() ?? "")
        }
        token.press()
        await wait("the popover closing") { !isOpen() }
        await checkSoon("choosing an unreadable token says why in the inspector", warns("Change not applied"), window?.outline() ?? "")
        check("and the color stays as it was", model.sources["title"]?["style.color"]?.string, is: saved)

        // In the smallest window the warning pushes the row out of sight, where
        // a popover can't open. A person would scroll to it.
        let small = mainWindow?.frame
        if let small { mainWindow?.setFrame(CGRect(origin: small.origin, size: CGSize(width: small.width, height: 850)), display: true) }
        await pause(300)
        window?.first("Button", "Color")?.press()
        await wait("the tokens") { isOpen() }
        await pause(600)
        check("the picker opens again with that warning showing", isOpen())
        model.set("style.color", "{color.accent.default}", on: "title")
        await pause(600)
        check("a readable color ends the warning", model.refusal == nil)
        check("and the popover stays open", isOpen())
        await press(.escape)
        await wait("the popover closing") { !isOpen() }
        model.set("style.color", saved, on: "title")
        if let small { mainWindow?.setFrame(small, display: true) }
        if strict { model.setStrictTokens(true) }
    }

    private func mainWindowTree() async {
        group("Main window: what VoiceOver finds")
        guard let window else { return check("the main window", false) }
        save(window.outline(), as: "main.txt")
        checkBasics(window)
        let rows = ["Screens", "Layers"].flatMap { window.first("Outline", $0)?.all ?? [] }.filter { ["Heading", "StaticText", "Unknown"].contains($0.role) }
        check("sidebar rows say what they are", rows.map(\.line), are: [
            "Heading Screens", "StaticText All", "StaticText Home", "StaticText Preferences", "StaticText What's new",
            "Heading Layers", "StaticText Page, level 1, expanded", "StaticText Intro, level 2, expanded",
            "StaticText Logo mark, level 3", "StaticText Content, level 3, expanded", "StaticText “Hello again”, level 4",
            "StaticText “Sign in to pick up where”, level 4", "StaticText What's new, level 4, expanded",
            "StaticText “Shared libraries”, level 5", "StaticText “Your team's design syste”, level 5",
            "StaticText Actions, level 2, expanded", "StaticText sign-in, level 3", "StaticText create-account, level 3",
        ])
        for place in places {
            await place.show()
            await pause(500)
            if let front { checkBasics(front, in: place.name) }
            await place.hide()
        }
    }

    private func mainWindowKeyboard() async {
        group("Main window: keyboard")
        guard let canvas = canvas else { return check("the canvas", false) }
        mainWindow?.makeFirstResponder(canvas)
        model.selection = nil
        await pause(200)
        check("the canvas has a name", focused?.name ?? "", is: "Canvas, Home")
        var visited: [String] = []
        for _ in 0..<30 {
            let before = model.selection
            await press(.tab)
            // A busy Mac can take longer than the pause after a key. One that
            // really stays put shows up below, as the same layer twice.
            for _ in 0..<20 where mainWindow?.firstResponder === canvas && model.selection == before { await pause(50) }
            guard mainWindow?.firstResponder === canvas, let layer = model.selection else { break }
            visited.append(layer)
        }
        check("Tab goes through the layers and then leaves the canvas", visited.count > 5 && Set(visited).count == visited.count && mainWindow?.firstResponder !== canvas,
              visited.joined(separator: ", "))
        await press(.tab, .shift)
        await checkSoon("Shift-Tab comes back to it", mainWindow?.firstResponder === canvas)
        await screenshot("main-focus-canvas")
        model.selection = "title"
        await pause(300)

        // From the canvas around the window, leaving it with Control-Tab.
        var stops: [String] = []
        await press(.tab, .control)
        // The canvas gives up the keyboard before the next control is said to
        // have it.
        await checkSoon("Control-Tab leaves the canvas", mainWindow?.firstResponder !== canvas && focused != nil,
                        mainWindow?.firstResponder === canvas ? "the canvas still has the keyboard" : "nothing has the focus")
        for _ in 0..<50 {
            guard let now = focused, mainWindow?.firstResponder !== canvas else { break }
            stops.append(now.title)
            await press(.tab)
            await settle { focused != nil && focused != now }
        }
        check("Tab reaches every control, and the canvas again", stops, are: [
            "MenuButton State", "Button Base", "Button md", "Button lg", "Button All", "MenuButton Edit breakpoints",
            "Button Select", "Button Frame", "Button Pen", "MenuButton Drawing tool", "Button Text", "Button Comment",
            "Button Zoom Out", "MenuButton Zoom", "Button Zoom In",
            "RadioButton Design", "TextField Text", "Button Make string from Text", "PopUpButton Width sizing", "PopUpButton Height sizing",
            "Button Style", "PopUpButton Font", "PopUpButton Weight", "CheckBox Italic", "CheckBox Underline", "Button Color",
            "Button Style Some of the Text…", "TextField When used", "PopUpButton Opens screen", "PopUpButton Shows state", "TextField New rule", "TextField Notes",
            "RadioButton Layers", "Outline Screens", "Slider Height of Screens list", "Outline Layers",
            "Button Hide Sidebar", "Button Back to All Screens", "Button New Screen", "Button Changes", "Button Comments", "Button Hide Inspector",
        ])
        await tab(to: "Frame")
        await screenshot("main-focus-tool")
        await press(.space)
        await checkSoon("Space picks a tool", model.tool, is: .frame)
        await press(.escape)
    }

    private func newScreenKeyboard() async {
        group("New Screen: keyboard")
        for (key, made) in [(Key.escape, false), (.enter, true)] {
            model.creatingScreen = true
            await wait("the sheet") { sheet != nil }
            await pause(400)
            await type("Checkout")
            await press(key)
            await wait("the sheet to close") { sheet == nil }
            await pause(300)
            check(made ? "Return makes the screen" : "Escape makes nothing", model.project?.screens.contains { $0.id == "checkout" } == true, is: made)
        }
    }

    private func commentKeyboard() async {
        group("Comments: keyboard")
        model.commentRequest = "title"
        await wait("the box") { front?.role == "Popover" }
        await checkSoon("a new comment starts in its field", focused?.name ?? "", is: "Comment on “Hello again”")
        await press(.escape)
        await wait("the box to close") { front?.role != "Popover" }
        await pause(500)
        model.threadRequest = model.comments.first?.id
        await wait("the thread") { front?.first("Button", "Delete thread") != nil }
        await checkSoon("a thread starts in the reply field", focused?.name ?? "", is: "Reply to comment")
        await type("Yes")
        await press(.enter, .command)
        await checkSoon("the reply is added", model.comments.first?.replies.map(\.text) ?? [], is: ["Yes"])
        await press(.escape)
        await wait("the thread to close") { front?.role != "Popover" }
        await pause(500)
    }

    var canvas: CanvasNSView? {
        func find(_ view: NSView) -> CanvasNSView? { view as? CanvasNSView ?? view.subviews.lazy.compactMap(find).first }
        return mainWindow?.contentView.flatMap(find)
    }

    // MARK: Text size

    private func textSize() async {
        group("Main window: text size")
        TextSize.shared.step = .standard
        func height(_ name: String) -> CGFloat { window?.all.first { $0.role == "StaticText" && $0.state == name }?.frame.height ?? 0 }
        model.inspectorTab = .design
        model.selection = "title"
        await pause(400)
        let before = height("Width")
        // Largest, and the last step with values still beside their labels.
        for step in [TextSize.Step.larger, .largest] {
            TextSize.shared.step = step
            await pause(500)
            check("\(step): inspector text is \(step.scale) times as large", abs(height("Width") / max(before, 1) - step.scale) < 0.15, "\(before) to \(height("Width"))")
            for place in places where step == .largest || ["text layer", "frame", "library"].contains(place.name) {
                await place.show()
                await pause(500)
                if let front {
                    checkBasics(front, in: "\(place.name), \(step)")
                    checkFits(front, in: "\(place.name), \(step)")
                }
                await screenshot("text-\(step)-\(place.name)".replacingOccurrences(of: " ", with: "-"), of: place.name == "settings" ? NSApp.keyWindow : nil)
                await place.hide()
            }
        }
        TextSize.shared.step = .standard
        await pause(400)
        check("the default size is as it was", height("Width"), is: before)
    }

    /// The sheet that is open now, in large text: checks and a picture of each
    /// step, then back to the default size.
    func largeText(_ name: String) async {
        for step in [TextSize.Step.larger, .largest] {
            TextSize.shared.step = step
            await pause(700)
            guard let sheet = sheet ?? front.flatMap({ $0.role == "Popover" ? $0 : nil }) else { return check("\(name), \(step): the sheet", false) }
            checkBasics(sheet, in: "\(name), \(step)")
            checkFits(sheet, in: "\(name), \(step)")
            await screenshot("text-\(step)-\(name)")
        }
        TextSize.shared.step = .standard
        await pause(500)
    }

    /// Nothing runs into what is next to it, or goes past the side of the
    /// panel it scrolls in.
    private func checkFits(_ window: Element, in place: String) {
        // What floats over the canvas stays between the panels.
        if let left = window.first("RadioGroup", "Sidebar")?.frame.maxX, let right = window.first("RadioGroup", "Inspector")?.frame.minX {
            let out = window.all.filter { ["State", "Breakpoints", "Tools", "Zoom controls", "Changes made outside the app"].contains($0.name) && $0.role == "Group" }
                .filter { $0.frame.minX < left || $0.frame.maxX > right }
            check("\(place): the bars stay over the canvas", out.isEmpty, out.map { "\($0.line) at \($0.frame), outside \(left) to \(right)" }.joined(separator: "\n"))
        }
        let areas = window.all.filter { $0.role == "ScrollArea" }
        let wide = areas.flatMap { area in
            area.leaves.filter { $0.frame.minX < area.frame.minX - 1 || $0.frame.maxX > area.frame.maxX + 1 }.map { "\($0.line) at \($0.frame), outside \(area.frame)" }
        }
        check("\(place): nothing goes past the side of its panel", wide.isEmpty, wide.joined(separator: "\n"))
        var overlaps: [String] = []
        for area in areas {
            // Rows scrolled out of view are not where they say until they come back.
            let leaves = area.leaves.filter { area.frame.contains($0.frame) }
            for (i, a) in leaves.enumerated() {
                for b in leaves[(i + 1)...] where !a.frame.insetBy(dx: 2, dy: 2).intersection(b.frame.insetBy(dx: 2, dy: 2)).isEmpty {
                    overlaps.append("\(a.line) \(a.frame) and \(b.line) \(b.frame)")
                }
            }
        }
        check("\(place): nothing overlaps", overlaps.isEmpty, overlaps.joined(separator: "\n"))
    }

    // MARK: Places

    private struct Place {
        let name: String
        let show: () async -> Void
        var hide: () async -> Void = {}
    }

    private var places: [Place] {
        let closed = { (what: () -> Void) async in what(); await self.pause(500) }
        return [
            Place(name: "design") { self.model.inspectorTab = .design; self.model.selection = nil },
            Place(name: "text layer") { self.model.selection = "title" },
            Place(name: "frame") { self.model.selection = "card" },
            Place(name: "library", show: { self.press(tab: "Library") }, hide: { self.press(tab: "Layers") }),
            Place(name: "component", show: {
                self.press(tab: "Library")
                self.model.componentID = "button"
            }, hide: { self.press(tab: "Layers") }),
            Place(name: "token", show: {
                self.press(tab: "Library")
                self.model.libraryItem = .token("color.text.primary")
            }, hide: { self.press(tab: "Layers") }),
            Place(name: "design system", show: {
                self.press(tab: "Library")
                self.model.libraryItem = .designSystem
            }, hide: { self.press(tab: "Layers") }),
            Place(name: "accessibility") { self.model.inspectorTab = .accessibility },
            Place(name: "checks") { self.model.inspectorTab = .checks },
            Place(name: "token picker", show: {
                self.model.inspectorTab = .design
                await self.pause(400)
                self.window?.first("Button", "Fill")?.press()
            }, hide: { await self.press(.escape); await self.pause(500) }),
            Place(name: "changes", show: { self.model.showingGit = true }, hide: { await closed { self.model.showingGit = false } }),
            Place(name: "comments", show: { self.model.showingComments = true }, hide: { await closed { self.model.showingComments = false } }),
            Place(name: "comment thread", show: { self.model.threadRequest = self.model.comments.first?.id }, hide: { await self.press(.escape); await self.pause(500) }),
            Place(name: "new screen", show: { self.model.creatingScreen = true }, hide: { await closed { self.model.creatingScreen = false } }),
            Place(name: "rename", show: { self.model.renaming = "title" }, hide: { await closed { self.model.renaming = nil } }),
            Place(name: "create component", show: { self.model.componentizing = "card" }, hide: { await closed { self.model.componentizing = nil } }),
            Place(name: "compare", show: { await self.compare() }, hide: { await self.closeCompare() }),
            Place(name: "compare JSON", show: {
                await self.compare()
                self.press(tab: "JSON")
            }, hide: { await self.closeCompare() }),
            Place(name: "breakpoint", show: { self.model.breakpoint = "md" }, hide: { self.model.breakpoint = nil }),
            Place(name: "state", show: { self.model.showState("error") }, hide: { self.model.showState(nil) }),
            Place(name: "outside change", show: {
                let file = self.work.appendingPathComponent("main/mine/screens/home.json")
                let text = self.read("main/mine/screens/home.json")
                let old = text.contains("Shared libraries") ? "Shared libraries" : "Team libraries"
                try? text.replacingOccurrences(of: old, with: old == "Shared libraries" ? "Team libraries" : "Shared libraries").write(to: file, atomically: true, encoding: .utf8)
                await self.wait("the note") { self.model.outside.report != nil }
            }, hide: { self.model.outside.dismiss() }),
            Place(name: "settings", show: {
                await self.press(.text(","), .command)
                await self.wait("Settings") { self.settings?.isKeyWindow == true && self.window?.first("Button", "Appearance") != nil }
                self.window?.first("Button", "Appearance")?.press()
            }, hide: {
                // By name: the key window can be another one for a moment, and
                // Settings left open would get the keys meant for the canvas.
                self.settings?.close()
                await self.wait("Settings to close") { self.settings == nil }
                self.mainWindow?.makeKeyAndOrderFront(nil)
                await self.wait("the main window") { self.mainWindow?.isKeyWindow == true }
                await self.pause(300)
            }),
        ]
    }

    private var settings: NSWindow? { NSApp.windows.first { $0.isVisible && $0.styleMask.contains(.titled) && $0 !== mainWindow && $0.sheetParent == nil } }

    private func compare() async {
        model.comparing = CompareTarget(path: "screens/home.json")
        await wait("the comparison") { sheet?.first("Image", "Home, after") != nil }
    }

    /// The changes it opens from come back after it.
    private func closeCompare() async {
        model.comparing = nil
        await wait("the sheet to close") { sheet == nil }
        await pause(500)
        model.showingGit = false
        await pause(500)
    }

    func press(tab: String) { window?.first("RadioButton", tab)?.press() }
}
