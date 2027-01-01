import AppKit
import ApplicationServices
import ScreenCaptureKit
import SwiftUI

/// Tests the app from inside: sends key events to its own windows and reads
/// its own accessibility tree, the way VoiceOver would, so macOS asks for no
/// permission. Run it with `apps/mac/test-ui.sh`.
///
/// Off in the app people use. It starts only in the copy that script makes,
/// which has a bundle identifier (and so preferences) of its own.
@MainActor
final class UITests {
    private static var running: UITests?

    static func startIfAsked(_ model: DocumentModel) {
        guard Bundle.main.bundleIdentifier?.hasSuffix(".uitests") == true, running == nil,
              let work = ProcessInfo.processInfo.environment["SCREENS_UI_TESTS"] else { return }
        let tests = UITests(model, work: URL(fileURLWithPath: work))
        running = tests
        Task {
            await tests.runAll()
            exit(0)
        }
    }

    /// Keeps what the app has VoiceOver say. Does nothing in the app people use.
    static func heard(_ message: String) { running?.said.append(message) }

    /// What the app had VoiceOver say since `checkSaid` last started.
    private(set) var said: [String] = []

    let model: DocumentModel
    /// The scratch folder, with a project for each scenario.
    let work: URL
    private let report: FileHandle
    /// Kept, as AppKit has no main window while another app is in front.
    private(set) var mainWindow: NSWindow?
    private let app = AXUIElementCreateApplication(getpid())

    private init(_ model: DocumentModel, work: URL) {
        self.model = model
        self.work = work
        let file = work.appendingPathComponent("report.txt")
        FileManager.default.createFile(atPath: file.path, contents: nil)
        report = try! FileHandle(forWritingTo: file)
    }

    private func runAll() async {
        DisplaySettings.takeOver()
        await wait("the window") {
            // Another app may be in front.
            if !NSApp.isActive { NSApp.activate(ignoringOtherApps: true) }
            return NSApp.keyWindow != nil
        }
        // The smallest the window goes, where things are likeliest not to fit.
        mainWindow = NSApp.mainWindow ?? NSApp.windows.first { $0.canBecomeMain && $0.isVisible }
        if let main = mainWindow { main.setFrame(CGRect(origin: CGPoint(x: 60, y: 60), size: main.minSize), display: true) }
        await displaySettings()
        let only = ProcessInfo.processInfo.environment["SCREENS_UI_TESTS_ONLY"] ?? ""
        // Only when asked for: it needs VoiceOver.
        if only == "speech" { await speech() }
        if ["", "main"].contains(only) { await mainWindow() }
        if ["", "languages"].contains(only) { await languages() }
        if ["", "states"].contains(only) { await states() }
        if ["", "explorations"].contains(only) { await explorations() }
        if ["", "sections"].contains(only) { await sections() }
        if ["", "platforms"].contains(only) { await platforms() }
        if ["", "conflicts"].contains(only) { await conflictSheet() }
        if ["", "pulls"].contains(only) { await pullRequestsSheet() }
        if ["", "component"].contains(only) {
            await componentView()
            await designSystem()
            await sharedLibrary()
        }
        if ["", "slots"].contains(only) { await slots() }
        if ["", "images"].contains(only) { await images() }
        if ["", "repository"].contains(only) {
            await repositorySheet()
            await syncWarning()
        }
        if ["", "setup"].contains(only) { 
            await projectSetup()
            await addPlatform()
            await connectAgent()
        }
        if ["", "import"].contains(only) {
            await importScreens()
            await capturePages()
            await captureLatePages()
        }
        if ["", "slow"].contains(only) {
            await slowGit()
            await slowFiles()
            await slowActions()
        }
        // The script takes a report without this line as a crash.
        write("done")
    }

    // MARK: Reporting

    private func write(_ line: String) { report.write(Data((line + "\n").utf8)) }

    func group(_ title: String) { write("\n\(title)") }

    /// One line of the report. `detail` says what was found instead.
    func check(_ name: String, _ passed: Bool, _ detail: @autoclosure () -> String = "") {
        write((passed ? "pass  " : "FAIL  ") + name)
        if !passed, !detail().isEmpty { write(detail().split(separator: "\n").map { "        \($0)" }.joined(separator: "\n")) }
    }

    func check<T: Equatable>(_ name: String, _ found: T, is wanted: T) {
        check(name, found == wanted, "wanted: \(wanted)\nfound:  \(found)")
    }

    /// Same as `check`, for lists, showing only where they part.
    func check(_ name: String, _ found: [String], are wanted: [String]) {
        let lines = found.difference(from: wanted).map { change in
            switch change {
            case .insert(let at, let text, _): "extra at \(at + 1): \(text)"
            case .remove(let at, let text, _): "missing at \(at + 1): \(text)"
            }
        }
        check(name, found == wanted, lines.joined(separator: "\n"))
    }

    // MARK: Checks that wait

    // For what a key or a click should change: a busy Mac can take longer than
    // the pause after it. Not for checks that nothing changes, which would
    // pass before anything had the time to.

    func checkSoon(_ name: String, _ passed: @autoclosure () -> Bool, _ detail: @autoclosure () -> String = "") async {
        await settle { passed() }
        check(name, passed(), detail())
    }

    func checkSoon<T: Equatable>(_ name: String, _ found: @autoclosure () -> T, is wanted: T) async {
        await settle { found() == wanted }
        check(name, found(), is: wanted)
    }

    func checkSoon(_ name: String, _ found: @autoclosure () -> [String], are wanted: [String]) async {
        await settle { found() == wanted }
        check(name, found(), are: wanted)
    }

    /// Does something, and checks what the app then has VoiceOver say: these
    /// messages, in this order, each once and no others. It can't tell whether
    /// VoiceOver said them in full.
    func checkSaid(_ name: String, _ wanted: @autoclosure () -> [String], after action: () async -> Void) async {
        // One from before isn't about this.
        await settle { !Announcer.isWaiting }
        said = []
        await action()
        // Only now, as it can have what the action made, such as a commit.
        let wanted = wanted()
        await settle { said.count >= wanted.count }
        // Time for one too many.
        await pause(400)
        check("says: \(name)", said, are: wanted)
    }

    /// Waits up to 5 seconds, and leaves it to a check to say if it was in vain.
    func settle(seconds: Double = 5, _ condition: () -> Bool) async {
        let end = Date().addingTimeInterval(seconds)
        while !condition() {
            // Also after the last look: one that took long kept the app from
            // showing what it had by then, and the check looks again.
            await pause(50)
            if Date() >= end { return }
        }
    }

    // MARK: Waiting

    /// Opens a project and waits until it is there.
    func open(_ project: URL) async {
        model.open(project)
        await model.opening?.value
    }

    func pause(_ milliseconds: Int) async { try? await Task.sleep(for: .milliseconds(milliseconds)) }

    /// Waits for something to be true, so a slow Mac doesn't fail a test.
    @discardableResult
    func wait(_ what: String, _ condition: () -> Bool) async -> Bool {
        let end = Date().addingTimeInterval(20)
        while Date() < end {
            if condition() { return true }
            await pause(40)
        }
        check("waiting for \(what)", false, "gave up after 20 seconds")
        return false
    }

    // MARK: Keys

    enum Key {
        case left, right, down, up, tab, space, enter, escape, delete, text(String)

        /// What a US keyboard sends: characters, key code, and the flags that
        /// come with the key itself.
        var event: (String, UInt16, NSEvent.ModifierFlags) {
            switch self {
            case .left: ("\u{F702}", 123, [.numericPad, .function])
            case .right: ("\u{F703}", 124, [.numericPad, .function])
            case .down: ("\u{F701}", 125, [.numericPad, .function])
            case .up: ("\u{F700}", 126, [.numericPad, .function])
            case .tab: ("\t", 48, [])
            case .space: (" ", 49, [])
            case .enter: ("\r", 36, [])
            case .escape: ("\u{1B}", 53, [])
            case .delete: ("\u{7F}", 51, [])
            case .text(let s): (s, ["r": 15, "t": 17, "n": 45, "]": 30, "[": 33, "p": 35][s] ?? 0, [])
            }
        }
    }

    /// Presses a key in the window that has the keyboard. The event goes
    /// through the app's queue, so shortcuts, menus and focus all see it.
    func press(_ key: Key, _ modifiers: NSEvent.ModifierFlags = [], times: Int = 1) async {
        for _ in 0..<times {
            if !NSApp.isActive {
                NSApp.activate(ignoringOtherApps: true)
                await wait("the keyboard (click nothing while this runs)") { NSApp.isActive && NSApp.keyWindow != nil }
            }
            var (characters, code, flags) = key.event
            if case .tab = key, modifiers.contains(.shift) { characters = "\u{19}" }
            flags.formUnion(modifiers)
            for type in [NSEvent.EventType.keyDown, .keyUp] {
                // Made by hand, Shift-Cmd-N is taken for Cmd-N, so macOS fills
                // in what the keyboard would say.
                if case .text = key, modifiers.isSuperset(of: [.command, .shift]),
                   let typed = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: type == .keyDown) {
                    typed.flags = CGEventFlags(rawValue: UInt64(modifiers.rawValue))
                    if let event = NSEvent(cgEvent: typed) { NSApp.postEvent(event, atStart: false) }
                    continue
                }
                let event = NSEvent.keyEvent(
                    with: type, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                    windowNumber: NSApp.keyWindow?.windowNumber ?? 0, context: nil, characters: characters,
                    charactersIgnoringModifiers: characters, isARepeat: false, keyCode: code)
                if let event { NSApp.postEvent(event, atStart: false) }
            }
            await pause(70)
        }
    }

    /// SwiftUI fills a menu in when it is about to open, and its shortcuts do
    /// nothing in this process before that.
    func fillMenu(_ title: String) {
        guard let menu = NSApp.mainMenu?.items.first(where: { $0.title == title })?.submenu else { return }
        menu.delegate?.menuNeedsUpdate?(menu)
        menu.update()
    }

    func type(_ text: String) async {
        for character in text { await press(.text(String(character))) }
    }

    // MARK: Accessibility tree

    /// The window that has the keyboard, as assistive technology sees it.
    var window: Element? { element("AXFocusedWindow") }
    /// SwiftUI gives the focused element its name once something has read the
    /// tree around it, as VoiceOver does when a window opens.
    var focused: Element? {
        _ = window?.all
        return element("AXFocusedUIElement")
    }

    private func element(_ attribute: String) -> Element? {
        var value: AnyObject?
        AXUIElementCopyAttributeValue(app, attribute as CFString, &value)
        return value.map { Element($0 as! AXUIElement) }
    }

    /// The popover open now, or else the window: what a person is using.
    var front: Element? { window.map { w in w.all.first { $0.role == "Popover" } ?? w } }

    /// The sheet or popover open now, if any.
    var sheet: Element? { window.flatMap { $0.role == "Sheet" ? $0 : nil } }

    /// Presses Tab until the focus is back where it was, and gives each stop.
    /// Stops early where Tab gets stuck.
    func tabStops(backwards: Bool = false) async -> [Element] {
        guard let start = focused else { return [] }
        var stops = [start]
        for _ in 0..<60 {
            await press(.tab, backwards ? .shift : [])
            // A busy Mac can take longer than the pause after a key.
            await settle { focused != nil && focused != stops.last }
            guard let now = focused, now != stops.last else { return stops + [stops.last!] }
            if now == start { return stops }
            stops.append(now)
        }
        return stops
    }

    /// Scrolls the panel an element is in until it can be seen, as VoiceOver
    /// does before it presses something.
    func scroll(to element: Element?) async {
        guard let frame = element?.frame, let content = mainWindow?.contentView else { return }
        func views(_ view: NSView) -> [NSScrollView] { ((view as? NSScrollView).map { [$0] } ?? []) + view.subviews.flatMap(views) }
        let top = NSScreen.screens.first?.frame.maxY ?? 0
        for view in views(content) {
            guard let window = view.window, let document = view.documentView else { continue }
            let area = window.convertToScreen(view.convert(view.bounds, to: nil))
            guard area.minX - 1 <= frame.minX, frame.maxX <= area.maxX + 1 else { continue }
            let most = max(0, document.frame.height - view.contentView.bounds.height)
            let y = view.contentView.bounds.minY + frame.midY - (top - area.midY)
            view.contentView.scroll(to: NSPoint(x: view.contentView.bounds.minX, y: min(max(0, y), most)))
            view.reflectScrolledClipView(view.contentView)
        }
        await pause(400)
    }

    /// Presses Tab until `name` has the focus.
    @discardableResult
    func tab(to name: String) async -> Bool {
        for _ in 0..<40 {
            if focused?.name == name { return true }
            await press(.tab)
        }
        check("Tab reaches \(name)", false)
        return false
    }

    /// Tab goes through these controls, in this order, and back to the first;
    /// Shift-Tab goes the other way around.
    func checkTab(_ what: String, _ wanted: [String]) async {
        check("Tab \(what)", await tabStops().map(\.title), are: wanted)
        check("Shift-Tab \(what)", await tabStops(backwards: true).map(\.title), are: wanted.prefix(1) + wanted.dropFirst().reversed())
    }

    /// Tab reaches every control of the open sheet each time around, not only
    /// the first, both ways, in standard and in the largest text. New Project's
    /// form passed over what was out of view on macOS 26, once around.
    func checkTabRounds(in place: String) async {
        for step in [TextSize.Step.standard, .largest] {
            TextSize.shared.step = step
            await pause(700)
            let controls = sheet?.reading.filter { $0.isControl && $0.enabled && !["Table", "Outline", "List"].contains($0.role) }.map(\.title) ?? []
            check("\(place), \(step): there are controls", !controls.isEmpty)
            for backwards in [false, true] {
                // Enough for two times around, with some to spare.
                var stops: [String] = []
                for _ in 0..<(controls.count * 2 + 4) {
                    let last = focused
                    await press(.tab, backwards ? .shift : [])
                    await settle { focused != nil && focused != last }
                    stops.append(focused?.title ?? "nothing")
                }
                let second = stops.suffix(controls.count + 2)
                let missed = controls.filter { !second.contains($0) }
                check("\(place), \(step): \(backwards ? "Shift-Tab" : "Tab") reaches every control the second time too", missed.isEmpty,
                      "missed \(missed.joined(separator: ", "))\nwent to \(stops.joined(separator: ", "))")
            }
        }
        TextSize.shared.step = .standard
        await pause(500)
    }

    /// What holds for any sheet: every control has a name, everything says what
    /// it is, and nothing is cut off at the edges.
    /// `place` tells the checks apart where there are several.
    func checkBasics(_ sheet: Element, in place: String? = nil) {
        let check = { (name: String, passed: Bool, detail: String) in self.check((place.map { "\($0): " } ?? "") + name, passed, detail) }
        let all = sheet.reading
        // The arrow of a button with a menu goes by the name of the pair.
        let unnamed = all.filter { $0.isControl && $0.name.isEmpty && !($0.role == "MenuButton" && $0.parent?.name.isEmpty == false) }
        check("every control has a name", unnamed.isEmpty, unnamed.map { "\($0.line) in \($0.parent?.line ?? "?")" }.joined(separator: "\n"))
        let unknown = all.filter { $0.role == "Unknown" }
        check("every element says what it is", unknown.isEmpty, unknown.map(\.line).joined(separator: "\n"))
        // VoiceOver reads only the value of a text that has both. That is fine
        // where the name is a text beside it, as in a form, or is in the value.
        let shown = Set(all.filter { $0.role == "StaticText" && $0.name.isEmpty }.map(\.state))
        let nameless = all.filter { $0.role == "StaticText" && !$0.name.isEmpty && !$0.state.isEmpty && !$0.state.contains($0.name) && !shown.contains($0.name) }
        check("VoiceOver reads the name of every text", nameless.isEmpty, nameless.map(\.line).joined(separator: "\n"))
        let edges = sheet.frame.insetBy(dx: -1, dy: -1)
        let cut = sheet.unscrolled.filter { !$0.frame.isEmpty && !edges.contains($0.frame) }
        check("nothing is cut off", cut.isEmpty, cut.map { "\($0.line) at \($0.frame), outside \(sheet.frame)" }.joined(separator: "\n"))
    }

    // MARK: Files

    func save(_ text: String, as name: String) {
        try? text.write(to: work.appendingPathComponent("results/\(name)"), atomically: true, encoding: .utf8)
    }

    /// Runs git in a scratch project.
    func git(_ project: String, _ arguments: String...) -> String {
        let git = Process(), pipe = Pipe()
        git.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        git.arguments = ["git", "-C", work.appendingPathComponent(project).path] + arguments
        git.standardOutput = pipe
        git.standardError = FileHandle.nullDevice
        guard (try? git.run()) != nil else { return "" }
        let out = pipe.fileHandleForReading.readDataToEndOfFile()
        git.waitUntilExit()
        return String(decoding: out, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    func read(_ path: String) -> String {
        (try? String(contentsOf: work.appendingPathComponent(path), encoding: .utf8)) ?? ""
    }

    // MARK: Screenshots

    /// Saves a window, the main one unless told otherwise, with the sheet or
    /// popover over it. An app may take pictures of its own windows without the Screen
    /// Recording permission.
    func screenshot(_ name: String, of window: NSWindow? = nil) async {
        do {
            let content = try await SCShareableContent.currentProcess
            guard let main = window ?? mainWindow, let window = content.windows.first(where: { Int($0.windowID) == main.windowNumber }) else {
                return check("screenshot \(name)", false, "no window")
            }
            let filter = SCContentFilter(desktopIndependentWindow: window), settings = SCStreamConfiguration()
            // Popovers over the window count too, and can go past its edges.
            settings.width = Int(filter.contentRect.width * CGFloat(filter.pointPixelScale))
            settings.height = Int(filter.contentRect.height * CGFloat(filter.pointPixelScale))
            settings.showsCursor = false
            let image = try await SCScreenshotManager.captureImage(contentFilter: filter, configuration: settings)
            let png = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:])
            try png?.write(to: work.appendingPathComponent("results/\(name).png"))
        } catch {
            check("screenshot \(name)", false, error.localizedDescription)
        }
    }
}

/// Keeps the longest time the main thread was away, when the window can't draw
/// or take input.
@MainActor
final class MainThreadWatch {
    private(set) var longest = 0.0
    private var last = Date()
    private var timer: Timer?

    init() {
        timer = Timer.scheduledTimer(withTimeInterval: 0.02, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.longest = max(self.longest, Date().timeIntervalSince(self.last))
                self.last = Date()
            }
        }
    }

    func stop() { timer?.invalidate() }
}

// MARK: - Elements

/// An element of the app's accessibility tree, read through the same interface
/// VoiceOver uses.
struct Element: Equatable {
    private let ax: AXUIElement
    init(_ ax: AXUIElement) { self.ax = ax }

    static func == (a: Element, b: Element) -> Bool { CFEqual(a.ax, b.ax) }

    private func value(_ attribute: String) -> AnyObject? {
        var value: AnyObject?
        AXUIElementCopyAttributeValue(ax, attribute as CFString, &value)
        return value
    }

    /// Without the "AX" in front.
    var role: String { (value("AXRole") as? String).map { String($0.dropFirst(2)) } ?? "" }
    /// What it is called: its label, its title, or the text that titles it.
    var name: String {
        for attribute in ["AXDescription", "AXTitle"] {
            if let text = value(attribute) as? String, !text.isEmpty { return text }
        }
        guard let title = value("AXTitleUIElement") else { return "" }
        return Element(title as! AXUIElement).state
    }
    /// Its value in words: text, "1" for a chosen radio button, "41%".
    var state: String {
        for attribute in ["AXValueDescription", "AXValue"] {
            if let text = value(attribute) as? String, !text.isEmpty { return text }
        }
        return (value("AXValue") as? NSNumber)?.stringValue ?? ""
    }
    /// What is said about it after its name.
    var help: String { value("AXHelp") as? String ?? "" }
    /// The language it is to be read in, when it says one.
    var language: String? { value("AXLanguage") as? String }
    /// Where it is on the screen, in points from the top left.
    var frame: CGRect {
        var frame = CGRect.zero
        if let position = value("AXPosition") { AXValueGetValue(position as! AXValue, .cgPoint, &frame.origin) }
        if let size = value("AXSize") { AXValueGetValue(size as! AXValue, .cgSize, &frame.size) }
        return frame
    }
    /// What VO-Space does.
    func press() { AXUIElementPerformAction(ax, kAXPressAction as CFString) }
    /// What moving VoiceOver's cursor to it does.
    func focus() { AXUIElementSetAttributeValue(ax, kAXFocusedAttribute as CFString, kCFBooleanTrue) }
    var enabled: Bool { value("AXEnabled") as? Bool ?? true }
    var parent: Element? { value("AXParent").map { Element($0 as! AXUIElement) } }
    /// An element that is going away can give the whole app as its child, which
    /// would go around forever.
    var children: [Element] { (value("AXChildren") as? [AXUIElement] ?? []).map(Element.init).filter { $0.role != "Application" } }
    /// Itself and everything in it, in reading order.
    var all: [Element] { [self] + children.flatMap(\.all) }
    /// What there is to read or use: no scroll bars, no containers that have
    /// nothing to say, and not the buttons macOS puts in a window's corner.
    var reading: [Element] {
        if role == "ScrollBar" || (value("AXSubrole") as? String).map(Self.windowButtons.contains) == true { return [] }
        let silent = !isControl && role != "Unknown" && name.isEmpty && state.isEmpty
        return (silent ? [] : [self]) + children.flatMap(\.reading)
    }

    private static let windowButtons: Set = ["AXCloseButton", "AXMinimizeButton", "AXZoomButton", "AXFullScreenButton"]

    /// Everything in it but what is inside a scroll view, which may go on past
    /// the edge.
    var unscrolled: [Element] { [self] + (role == "ScrollArea" ? [] : children.flatMap(\.unscrolled)) }

    /// The texts and controls in it, without what holds them.
    var leaves: [Element] {
        let all = reading.filter { $0.frame.width > 0 && $0.frame.height > 0 }
        return all.filter { a in (a.isControl || a.role == "StaticText") && !a.children.contains { !$0.leaves.isEmpty } }
    }

    var isControl: Bool {
        ["Button", "PopUpButton", "MenuButton", "CheckBox", "RadioButton", "RadioGroup", "TextField", "TextArea",
         "Link", "Outline", "Table", "List", "Slider", "ComboBox"].contains(role)
    }

    /// "Button Merge".
    var title: String { [role, name].filter { !$0.isEmpty }.joined(separator: " ") }
    /// "Button Merge", "RadioButton Yours = 1".
    var line: String { title + (state.isEmpty ? "" : " = \(state)") + (enabled ? "" : " (dimmed)") }

    func first(_ role: String, _ name: String) -> Element? { all.first { $0.role == role && $0.name == name } }

    /// The tree as indented lines.
    func outline(_ depth: Int = 0) -> String {
        ([String(repeating: "  ", count: depth) + line] + children.map { $0.outline(depth + 1) }).joined(separator: "\n")
    }
}

// MARK: - Display settings

/// The display settings in System Settings > Accessibility, set for this
/// process only: AppKit and SwiftUI read them through these four properties.
@MainActor
enum DisplaySettings: String, CaseIterable {
    case increaseContrast = "IncreaseContrast"
    case reduceTransparency = "ReduceTransparency"
    case reduceMotion = "ReduceMotion"
    case differentiateWithoutColor = "DifferentiateWithoutColor"

    nonisolated(unsafe) private static var on: DisplaySettings?

    /// Starts from everything off, whatever the Mac is set to.
    static func takeOver() {
        for setting in allCases {
            guard let method = class_getInstanceMethod(NSWorkspace.self, Selector(("accessibilityDisplayShould" + setting.rawValue))) else { continue }
            let get: @convention(block) (AnyObject) -> Bool = { _ in on == setting }
            method_setImplementation(method, imp_implementationWithBlock(get))
        }
        use(nil)
    }

    static func use(_ setting: DisplaySettings?) {
        on = setting
        NSWorkspace.shared.notificationCenter.post(name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: NSWorkspace.shared)
    }
}
