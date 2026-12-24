// Starts a copy of the app, puts it in a state, and captures its window.
// capture.sh compiles and calls this; see README.md beside it.
//
//   capture APP PROJECT light|dark OUT.png [STEP...]
//
// PROJECT is `-` to start without one, on the welcome screen.
//
// Steps run in order, after the window is in place:
//   menu=TITLE[*N]   choose a menu command, N times
//   press=TITLE      press a button, in the window, a sheet or a panel
//   run=COMMAND      run a shell command, such as an edit from outside the app
//   wait=SECONDS
import AppKit
import ApplicationServices

/// The window's size in points. Images are twice this in pixels.
let size = CGSize(width: 1280, height: 800)

func fail(_ message: String) -> Never {
    app?.terminate()
    FileHandle.standardError.write(Data("capture: \(message)\n".utf8))
    exit(1)
}

/// Lets the app work for a while, and this process hear about it.
func pause(_ seconds: Double) { RunLoop.main.run(until: Date(timeIntervalSinceNow: seconds)) }

func wait<T>(_ what: String, _ seconds: Double = 15, for value: () -> T?) -> T {
    let end = Date(timeIntervalSinceNow: seconds)
    while Date() < end {
        if let value = value() { return value }
        pause(0.1)
    }
    fail("timed out waiting for \(what)")
}

func attribute<T>(_ element: AXUIElement, _ name: String) -> T? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value as? T
}

func menuItem(_ title: String, in element: AXUIElement) -> AXUIElement? {
    for child in attribute(element, kAXChildrenAttribute) as [AXUIElement]? ?? [] {
        if attribute(child, kAXRoleAttribute) as String? == kAXMenuItemRole,
           attribute(child, kAXTitleAttribute) as String? == title { return child }
        if let found = menuItem(title, in: child) { return found }
    }
    return nil
}

func choose(_ title: String) {
    let item: AXUIElement = wait("the menu command “\(title)”") {
        guard let bar: AXUIElement = attribute(ax, kAXMenuBarAttribute),
              let item = menuItem(title, in: bar),
              attribute(item, kAXEnabledAttribute) as Bool? == true else { return nil }
        return item
    }
    let result = AXUIElementPerformAction(item, kAXPressAction as CFString)
    if result != .success { fail("could not choose “\(title)” (\(result.rawValue))") }
    pause(0.2)
}

func button(_ title: String, in element: AXUIElement) -> AXUIElement? {
    if attribute(element, kAXRoleAttribute) as String? == kAXButtonRole,
       [kAXTitleAttribute, kAXDescriptionAttribute].contains(where: { attribute(element, $0) as String? == title }) {
        return element
    }
    for child in attribute(element, kAXChildrenAttribute) as [AXUIElement]? ?? [] {
        if let found = button(title, in: child) { return found }
    }
    return nil
}

func press(_ title: String) {
    let button: AXUIElement = wait("the button “\(title)”") {
        for window in attribute(ax, kAXWindowsAttribute) as [AXUIElement]? ?? [] {
            if let found = button(title, in: window), attribute(found, kAXEnabledAttribute) as Bool? == true { return found }
        }
        return nil
    }
    // One that opens a panel answers only when the panel closes.
    AXUIElementSetMessagingTimeout(button, 1)
    let result = AXUIElementPerformAction(button, kAXPressAction as CFString)
    if result != .success, result != .cannotComplete { fail("could not press “\(title)” (\(result.rawValue))") }
    pause(0.5)
}

@discardableResult
func run(_ command: String, _ arguments: [String]) -> Int32 {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: command)
    process.arguments = arguments
    do { try process.run() } catch { fail("\(command): \(error.localizedDescription)") }
    process.waitUntilExit()
    return process.terminationStatus
}

var app: NSRunningApplication?

let arguments = Array(CommandLine.arguments.dropFirst())
guard arguments.count >= 4 else { fail("usage: capture APP PROJECT light|dark OUT.png [STEP...]") }
let (bundle, project, look, out) = (arguments[0], arguments[1], arguments[2], arguments[3])
let steps = arguments.dropFirst(4)

guard AXIsProcessTrusted() else {
    fail("allow your terminal under System Settings > Privacy & Security > Accessibility, then run this again")
}
guard CGPreflightScreenCaptureAccess() else {
    fail("allow your terminal under System Settings > Privacy & Security > Screen & System Audio Recording, then run this again")
}
guard let screen = NSScreen.screens.first(where: { $0.backingScaleFactor == 2 }) else {
    fail("connect or open a Retina display, so the images are 2x")
}
guard screen.visibleFrame.width >= size.width, screen.visibleFrame.height >= size.height else {
    fail("the Retina display has no room for a \(Int(size.width)) × \(Int(size.height)) window")
}

// The app reads its settings from arguments before its own preferences, so
// these last only as long as it runs.
let settings = NSWorkspace.OpenConfiguration()
settings.createsNewApplicationInstance = true
settings.addsToRecentItems = false
// Without a project, it would take a value among the arguments for one, so
// capture.sh puts the settings in the preferences of the copy.
if project != "-" {
    settings.arguments = [
        project, "-appAppearance", look, "-ApplePersistenceIgnoreState", "YES",
        "-AppleLanguages", "(en)", "-AppleShowScrollBars", "WhenScrolling",
    ]
}
let work = (out as NSString).deletingLastPathComponent
settings.environment = ["SCREENS_STATE_DIR": work + "/state"]
// So a folder it shows is `~/Shop`, and not where this person keeps the repository.
if project == "-" { settings.environment["CFFIXED_USER_HOME"] = work }
var problem: String?
NSWorkspace.shared.openApplication(at: URL(fileURLWithPath: bundle), configuration: settings) { opened, error in
    DispatchQueue.main.async {
        app = opened
        problem = error?.localizedDescription
    }
}
let running: NSRunningApplication = wait("the app to start") {
    if let problem { fail("the app did not start: \(problem)") }
    return app
}

let ax = AXUIElementCreateApplication(running.processIdentifier)
let window: AXUIElement = wait("the app's window") { (attribute(ax, kAXWindowsAttribute) as [AXUIElement]?)?.first }

// Accessibility measures from the top left of the first screen.
let top = NSScreen.screens[0].frame.maxY
var corner = CGPoint(x: screen.visibleFrame.midX - size.width / 2, y: top - screen.visibleFrame.maxY)
AXUIElementSetAttributeValue(window, kAXPositionAttribute as CFString, AXValueCreate(.cgPoint, &corner)!)
pause(0.3)
var extent = size
AXUIElementSetAttributeValue(window, kAXSizeAttribute as CFString, AXValueCreate(.cgSize, &extent)!)
pause(0.3)
running.activate()
_ = wait("the app to come to the front") { () -> Bool? in
    if running.isActive { return true }
    running.activate()
    return nil
}
if project != "-" { choose("Zoom to Fit") }

for step in steps {
    let parts = step.split(separator: "=", maxSplits: 1).map(String.init)
    guard parts.count == 2 else { fail("unknown step “\(step)”") }
    switch parts[0] {
    case "menu":
        let command = parts[1].split(separator: "*").map(String.init)
        for _ in 0..<(command.count > 1 ? Int(command[1]) ?? 1 : 1) { choose(command[0]) }
    case "press":
        press(parts[1])
    case "run":
        if run("/bin/sh", ["-c", parts[1]]) != 0 { fail("a command failed: \(parts[1])") }
    case "wait":
        pause(Double(parts[1]) ?? 1)
    default:
        fail("unknown step “\(step)”")
    }
}
pause(1)
guard running.isActive else { fail("another app came to the front; leave the Mac alone while this runs") }

let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
// With a sheet open, that is the one in front, and its picture has the window too.
guard let number = windows.first(where: {
    $0[kCGWindowOwnerPID as String] as? pid_t == running.processIdentifier && $0[kCGWindowLayer as String] as? Int == 0
})?[kCGWindowNumber as String] as? Int else { fail("the app has no window on screen") }
// A window still opening is drawn a little smaller, so take it until it's right.
let expected = CGSize(width: size.width * 2, height: size.height * 2)
_ = wait("a \(Int(expected.width)) × \(Int(expected.height)) pixel image of the window", 5) { () -> Bool? in
    guard run("/usr/sbin/screencapture", ["-x", "-o", "-l\(number)", out]) == 0 else { fail("could not capture the window") }
    let image = NSImageRep(contentsOf: URL(fileURLWithPath: out))
    return image?.pixelsWide == Int(expected.width) && image?.pixelsHigh == Int(expected.height) ? true : nil
}

// The app doesn't quit while a sheet is open. Without a project it has nothing to save.
if project == "-" { running.forceTerminate() } else { running.terminate() }
_ = wait("the app to quit") { running.isTerminated ? true : nil }
