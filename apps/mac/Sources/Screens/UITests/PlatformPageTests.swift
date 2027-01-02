import AppKit

/// One view on several platforms (`Platforms.swift`): the bar, the strip, all of
/// them side by side, and the row they share in the sidebar.
extension UITests {
    private var rows: [String] { window?.first("Outline", "Screens")?.all.filter { ["Heading", "StaticText"].contains($0.role) }.map(\.line) ?? [] }
    /// A scroll area where it is too wide to fit.
    private var strip: Element? { window?.first("Group", "Platform strip") ?? window?.first("ScrollArea", "Platform strip") }
    private var order: [String] { model.project?.screens.map(\.id) ?? [] }
    private func undo() async {
        model.undo()
        await pause(200)
    }

    func platforms() async {
        await open(work.appendingPathComponent("platforms/mine"))
        await wait("the project") { model.reply != nil && model.platforms.count == 3 }
        model.setPlatformStrip(false)
        model.setCombinesPlatforms(true)
        model.showAllScreens = false
        model.canvasPlatform = .one("home")
        model.selection = nil
        model.inspectorTab = .design
        await pause(600)
        await combinedRow()
        await platformBar()
        await platformStrip()
        await allPlatforms()
        await platformKeyboard()
        await movingViews()
        await lastPlatform()
        await separateRows()
    }

    private func combinedRow() async {
        group("Platforms: one row in the sidebar")
        guard let window else { return check("the main window", false) }
        save(window.outline(), as: "platforms.txt")
        checkBasics(window)
        await checkSoon("a view is one row, which says its platforms", rows.prefix(6).map { $0 }, are: [
            "Heading Screens", "StaticText All", "StaticText Main flow, section, 4 screens, expanded",
            "StaticText Home, iPhone, iPad, and Mac", "StaticText Only on a Mac, note", "StaticText What's new",
        ])
        check("with the strip off, only the open screen shows", strip == nil && !model.showsBoard)
        check("the canvas says which platform it is", model.canvasName, is: "Canvas, Home, iPhone")
    }

    private func platformBar() async {
        group("Platforms: the bar")
        let bar = window?.first("Group", "Platforms")
        check("it is there", bar != nil)
        save(bar?.outline() ?? "", as: "platforms-bar.txt")
        check("a mode named for a system is written as Apple does, and others as words", ["ios", "ipados", "macos", "windows", "color-mode"].map(modeTitle),
              is: ["iOS", "iPadOS", "macOS", "Windows", "Color mode"])
        await checkSaid("another platform says its name", ["Editing Home, iPad. Checks: \(model.checksSummary)"]) { model.canvasPlatform = .one("home-ipad") }
        check("it is the open screen", model.screenID, is: "home-ipad")
        check("the sidebar's row stays picked", model.row(of: "home-ipad").first, is: "home")
        model.showState("error")
        await pause(300)
        model.canvasPlatform = .one("home-mac")
        await pause(300)
        check("another platform keeps the state", [model.screenID, model.state], is: ["home-mac", "error"])
        model.showState(nil)
        model.canvasPlatform = .one("home")
        await pause(300)
        check("a view with no other platform has no bar", { model.openRow("settings"); return model.platforms.isEmpty }())
        await pause(300)
        check("nor any buttons for them", window?.first("Group", "Platforms") == nil)
        model.openRow("home")
        await pause(300)
    }

    private func platformStrip() async {
        group("Platforms: the strip")
        await checkSaid("showing it", ["Showing the platform strip"]) { model.setPlatformStrip(true) }
        await wait("the strip") { strip != nil }
        // A scroll bar has buttons too, with no name.
        let items = { self.strip?.all.filter { $0.role == "Button" && !$0.name.isEmpty } ?? [] }
        check("it has every platform, the open one too", items().map(\.name), are: ["Home, iPhone", "Home, iPad", "Home, Mac"])
        check("and says which is being edited", items().map(\.state), are: ["editing", "", ""])
        await screenshots("platforms-strip")
        // Too little room for all of them, so it scrolls.
        if let main = mainWindow {
            let whole = main.frame
            main.setFrame(CGRect(x: 60, y: 60, width: 1000, height: 650), display: true)
            TextSize.shared.step = .largest
            await pause(700)
            check("a strip that scrolls has a name and every platform", items().map(\.name), are: ["Home, iPhone", "Home, iPad", "Home, Mac"])
            model.canvasPlatform = .one("home-mac")
            await pause(500)
            if let strip, let mac = items().last { check("and shows the one being edited", mac.frame.midX < strip.frame.maxX, "\(mac.frame) in \(strip.frame)") }
            await screenshot("platforms-strip-scrolled")
            model.canvasPlatform = .one("home")
            TextSize.shared.step = .standard
            main.setFrame(whole, display: true)
            await pause(700)
        }
        let before = items().map(\.frame)
        items().dropFirst().first?.press()
        await checkSoon("pressing one makes it the large one", model.screenID, is: "home-ipad")
        await pause(600)
        check("nothing in the strip moves", items().map(\.frame), is: before)
        check("the edited one follows", items().map(\.state), are: ["", "editing", ""])
        await screenshot("platforms-strip-ipad")
        // The canvas is drawn apart from its names, so look at the picture.
        if let canvas, let screen = model.currentScreen, let main = mainWindow,
           let shot = NSImage(contentsOf: work.appendingPathComponent("results/platforms-strip-ipad.png"))?.representations.first as? NSBitmapImageRep {
            let design = canvas.viewRect(CGRect(x: 0, y: 0, width: screen.width, height: screen.height))
            let scale = CGFloat(shot.pixelsWide) / main.frame.width
            func isWhite(_ x: CGFloat) -> Bool {
                let at = canvas.convert(CGPoint(x: x, y: design.midY), to: nil)
                let color = shot.colorAt(x: Int(at.x * scale), y: Int((main.frame.height - at.y) * scale))?.usingColorSpace(.sRGB)
                return (color?.brightnessComponent ?? 0) > 0.97
            }
            check("the design is drawn where its name is", [isWhite(design.minX - 6), isWhite(design.minX + 3), isWhite(design.maxX - 3), isWhite(design.maxX + 6)], is: [false, true, true, false])
        }
        if let main = mainWindow {
            let small = main.frame
            main.setFrame(CGRect(x: 60, y: 60, width: 1500, height: 900), display: true)
            await pause(600)
            check("there is a button for each platform where there is room", window?.first("RadioButton", "iPad")?.state != nil)
            await screenshot("platforms-strip-wide")
            main.setFrame(small, display: true)
            await pause(600)
        }
        for step in [TextSize.Step.larger, .largest] {
            TextSize.shared.step = step
            await pause(700)
            if let window { checkBasics(window, in: "\(step)") }
            if let state = window?.first("MenuButton", "State"), let bar = window?.first("Group", "Platforms"), let canvas {
                let across = state.frame.union(bar.frame).width
                check("\(step): the bars fit over the canvas", across <= canvas.clearRect.width, "\(across) in \(canvas.clearRect.width)")
            }
            await screenshot("text-\(step)-platforms")
        }
        TextSize.shared.step = .standard
        await pause(500)
    }

    private func allPlatforms() async {
        group("Platforms: all of them")
        await checkSaid("showing them", ["Showing all platforms, editing Home, iPad"]) { model.canvasPlatform = .all }
        check("each has a frame, in order", model.board.map(\.screen), is: ["home", "home-ipad", "home-mac"])
        check("the canvas says which is edited", model.canvasName, is: "Canvas, all platforms, editing Home, iPad")
        await pause(300)
        await screenshot("platforms-all")
        let frames = { self.canvas == nil ? [] : (self.window?.all.filter { $0.role == "Button" && $0.name.hasPrefix("Home, ") && self.strip?.all.contains($0) != true } ?? []) }
        await checkSoon("VoiceOver finds a frame for each", frames().map { "\($0.name) \($0.state)" }, are: ["Home, iPhone ", "Home, iPad editing", "Home, Mac "])
        let fit = model.fitRequest
        frames().last?.press()
        await checkSoon("pressing one edits it", model.screenID, is: "home-mac")
        check("with all still shown, in the same place", model.showAllPlatforms && model.fitRequest == fit)
        model.selection = "title"
        await pause(200)
        model.set("opacity", 0.9, on: "title")
        await pause(300)
        check("an edit stays on its platform", [read("platforms/mine/screens/home-mac.json"), read("platforms/mine/screens/home-ipad.json")].map { $0.contains("0.9") }, is: [true, false])
        await undo()
        model.selection = nil
        model.canvasPlatform = .one("home")
        await pause(300)
        model.showAllPlatforms = true
        if let bp = model.screenBreakpoints.first?.name {
            model.breakpoint = bp
            check("a breakpoint takes the place of all platforms", !model.showAllPlatforms)
            model.showAll = true
            model.showAllPlatforms = true
            check("and they of all breakpoints", [model.showAll, model.showAllPlatforms], is: [false, true])
        }
        model.openRow("settings")
        check("another screen opens alone", !model.showsBoard)
        model.openRow("home")
        await pause(300)
    }

    private func platformKeyboard() async {
        group("Platforms: keyboard")
        model.canvasPlatform = .one("home")
        fillMenu("View")
        if let canvas { mainWindow?.makeFirstResponder(canvas) }
        await press(.text("]"), [.command, .control, .option])
        await checkSoon("⌥⌃⌘] edits the next platform", model.screenID, is: "home-ipad")
        await press(.text("["), [.command, .control, .option])
        await checkSoon("⌥⌃⌘[ the one before", model.screenID, is: "home")
        await press(.text("p"), [.command, .control])
        await checkSoon("⌃⌘P shows them all", model.showAllPlatforms, is: true)
        await press(.text("p"), [.command, .control])
        await checkSoon("and one again", model.showAllPlatforms, is: false)
        check("Tab reaches the strip", await tab(to: "Home, Mac"))
        await press(.text(" "))
        await checkSoon("and Space makes that one large", model.screenID, is: "home-mac")
        model.canvasPlatform = .one("home")
        await pause(300)
    }

    private func movingViews() async {
        group("Platforms: moving their row")
        let before = order
        model.moves(ofScreen: "home").down?()
        check("they move together, past the next row", model.project?.section("flow")?.screens, is: ["whats-new", "home", "home-ipad", "home-mac"])
        await undo()
        check("in one step", order, is: before)
        model.moveOutOfSection("home")
        check("and leave a section together", model.project?.section("flow")?.screens, is: ["whats-new"])
        await undo()
        model.placeScreen("home-mac", in: nil, at: 0, alone: true)
        await checkSoon("one in another place has a row of its own", rows.contains("StaticText Home, Mac"), is: true)
        check("and is still in the bar", model.platforms.count, is: 3)
        await undo()
        check("nothing went wrong on the way", model.errorMessage, is: nil)
    }

    private func lastPlatform() async {
        group("Platforms: the one last worked on")
        model.showPlatform("home-ipad")
        model.openRow("settings")
        model.openRow("home")
        check("the row opens it", model.screenID, is: "home-ipad")
        await open(work.appendingPathComponent("sections/mine"))
        await open(work.appendingPathComponent("platforms/mine"))
        await wait("the project") { model.platforms.count == 3 }
        check("also after the project was closed", model.screenID, is: "home-ipad")
    }

    private func separateRows() async {
        group("Platforms: a row for each")
        await checkSaid("turning it on", ["One row for each platform in the sidebar"]) { model.setCombinesPlatforms(false) }
        await checkSoon("each platform has its own", rows.filter { $0.contains("Home") }, are: ["StaticText Home, iPhone", "StaticText Home, iPad", "StaticText Home, Mac"])
        model.openRow("home")
        check("which opens it", model.screenID, is: "home")
        await screenshot("platforms-separate")
        model.setCombinesPlatforms(true)
        model.setPlatformStrip(false)
    }
}
