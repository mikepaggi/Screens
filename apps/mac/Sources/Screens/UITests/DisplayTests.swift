import AppKit
import SwiftUI

extension UITests {
    /// Each display setting reaches SwiftUI and AppKit in this process, or the
    /// screenshots would show nothing.
    func displaySettings() async {
        group("Display settings, for this app only")
        struct Seen: View {
            @Environment(\.colorSchemeContrast) private var contrast
            @Environment(\.accessibilityReduceTransparency) private var transparency
            @Environment(\.accessibilityReduceMotion) private var motion
            @Environment(\.accessibilityDifferentiateWithoutColor) private var color
            var body: some View {
                Text([contrast == .increased ? "IncreaseContrast" : nil, transparency ? "ReduceTransparency" : nil,
                      motion ? "ReduceMotion" : nil, color ? "DifferentiateWithoutColor" : nil].compactMap { $0 }.joined(separator: " ") + ".")
            }
        }
        let panel = NSWindow(contentRect: CGRect(x: 80, y: 80, width: 300, height: 40), styleMask: [.titled], backing: .buffered, defer: false)
        panel.isReleasedWhenClosed = false
        panel.contentView = NSHostingView(rootView: Seen())
        panel.makeKeyAndOrderFront(nil)
        for setting in DisplaySettings.allCases {
            DisplaySettings.use(setting)
            await pause(200)
            check("\(setting.rawValue) reaches the app", window?.all.map(\.state).filter { !$0.isEmpty } ?? [], is: [setting.rawValue + "."])
        }
        DisplaySettings.use(nil)
        panel.close()
        await wait("the main window") { NSApp.keyWindow == NSApp.mainWindow }
    }

    /// A color's contrast against white and against black.
    private func contrast(_ c: CGColor) -> (white: CGFloat, black: CGFloat) {
        let c = NSColor(cgColor: c)?.usingColorSpace(.sRGB) ?? .white
        let linear = [c.redComponent, c.greenComponent, c.blueComponent].map { $0 <= 0.04045 ? $0 / 12.92 : pow(($0 + 0.055) / 1.055, 2.4) }
        let luminance = 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
        return (1.05 / (luminance + 0.05), (luminance + 0.05) / 0.05)
    }

    /// The handles for a frame's padding and gap are on the design too, and what a drag of
    /// one does. iPad has the same code.
    func spacingHandles() async {
        group("Spacing handles")
        let before = model.selection
        model.selection = "card"
        await pause(300)
        guard let canvas, let window = mainWindow, let card = model.selectedNode?.rect.cgRect, let spacing = model.selectedSpacing() else {
            return check("the card", false)
        }
        for (look, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: appearance)
            for setting in [nil, DisplaySettings.increaseContrast] {
                DisplaySettings.use(setting)
                await pause(350)
                let overlay = canvas.layer?.sublayers?.lazy.compactMap { $0 as? SpacingOverlay }.first
                let name = "in \(look) appearance\(setting == nil ? "" : " with Increase Contrast")"
                let colors = overlay?.colors ?? [], around = overlay?.keylineColors ?? []
                check("edges and grips have 4.5:1 on white \(name)",
                      overlay?.isHidden == false && colors.count == 2 && colors.allSatisfy { contrast($0).white >= 4.49 })
                check("and white around them for dark designs \(name)", around.count == 2 && around.allSatisfy { contrast($0).black >= 20 })
                await screenshot("spacing-\(look)\(setting == nil ? "" : "-contrast")")
            }
        }
        DisplaySettings.use(nil)
        AppSettings.applyAppearance()
        await pause(200)

        func mouse(_ type: NSEvent.EventType, _ p: CGPoint) -> NSEvent? {
            NSEvent.mouseEvent(with: type, location: canvas.convert(p, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                               windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1, pressure: 1)
        }
        /// Down on the top padding's handle, then 60 points down.
        func pull() {
            let r = canvas.viewRect(card), h = SpacingHandle.all(for: spacing, frame: r, zoom: canvas.zoom, viewRect: canvas.viewRect).first { $0.field == .top }
            guard let grip = h?.grip else { return check("the top padding has a handle", false) }
            let from = CGPoint(x: grip.midX, y: grip.midY)
            if let e = mouse(.leftMouseDown, from) { canvas.mouseDown(with: e) }
            if let e = mouse(.leftMouseDragged, CGPoint(x: from.x, y: from.y + 60)) { canvas.mouseDragged(with: e) }
        }
        let path = "main/mine/screens/home.json", saved = read(path), top = spacing.value(.top) ?? 0
        pull()
        check("a drag shows more padding", (model.selectedSpacing()?.value(.top) ?? 0) > top)
        check("and saves nothing yet", read(path) == saved)
        if let e = NSEvent.keyEvent(with: .keyDown, location: .zero, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime, windowNumber: window.windowNumber,
                                    context: nil, characters: "\u{1b}", charactersIgnoringModifiers: "\u{1b}", isARepeat: false, keyCode: 53) { canvas.keyDown(with: e) }
        check("Escape puts it back", model.selectedSpacing()?.value(.top) == top)
        if let e = mouse(.leftMouseUp, .zero) { canvas.mouseUp(with: e) }
        pull()
        if let e = mouse(.leftMouseUp, .zero) { canvas.mouseUp(with: e) }
        await pause(200)
        check("letting go saves it", read(path) != saved && (model.selectedSpacing()?.value(.top) ?? 0) > top)
        _ = model.undo()
        await pause(200)
        check("as one undo step", read(path) == saved)
        model.selection = before
        await pause(200)
    }

    /// The selection's outline is on the design, which can be white while the app
    /// is dark, so it can't be as light as the app's other blue.
    func selectionOutline() async {
        group("The selection's outline")
        let accents: [(String, NSColor)] = [
            ("blue", .systemBlue), ("purple", .systemPurple), ("pink", .systemPink), ("red", .systemRed), ("orange", .systemOrange),
            ("yellow", .systemYellow), ("green", .systemGreen), ("graphite", .systemGray), ("component", Palette.component),
        ]
        let before = model.selection
        model.selection = model.reply?.readingOrder.first?.id
        for (look, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: appearance)
            NSAppearance(named: appearance)?.performAsCurrentDrawingAppearance {
                let faint = accents.filter { let (white, black) = contrast($0.1.cgColor.onDesign); return white < 4.49 || black < 3 }
                check("every accent color shows on a white and a black design in \(look) appearance", faint.isEmpty, faint.map(\.0).joined(separator: ", "))
            }
            for setting in [nil, DisplaySettings.increaseContrast] {
                DisplaySettings.use(setting)
                await pause(350)
                let outline = canvas?.layer?.sublayers?.lazy.compactMap { $0 as? SelectionOutline }.first
                let white = outline?.color.map { contrast($0).0 } ?? 0
                check("the canvas's has 4.5:1 on white in \(look) appearance\(setting == nil ? "" : " with Increase Contrast")",
                      outline?.isHidden == false && white >= 4.49, "\(white)")
                await screenshot("selection-\(look)\(setting == nil ? "" : "-contrast")")
            }
        }
        DisplaySettings.use(nil)
        AppSettings.applyAppearance()
        model.selection = before
        await pause(200)
    }

    /// Pictures of what is open now, for a person to look over: light and
    /// dark, each plain and with the settings that change how it looks.
    func screenshots(_ name: String) async {
        for (look, appearance) in [("light", NSAppearance.Name.aqua), ("dark", .darkAqua)] {
            NSApp.appearance = NSAppearance(named: appearance)
            for (suffix, setting) in [("", nil), ("-contrast", DisplaySettings.increaseContrast), ("-opaque", .reduceTransparency)] {
                DisplaySettings.use(setting)
                await pause(350)
                await screenshot("\(name)-\(look)\(suffix)")
            }
        }
        DisplaySettings.use(nil)
        AppSettings.applyAppearance()
        await pause(200)
    }
}
