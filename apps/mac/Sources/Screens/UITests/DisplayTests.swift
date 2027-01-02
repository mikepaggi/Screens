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

    /// The selection's outline is on the design, which can be white while the app
    /// is dark, so it can't be as light as the app's other blue.
    func selectionOutline() async {
        group("The selection's outline")
        func luminance(_ c: CGColor) -> CGFloat {
            let c = NSColor(cgColor: c)?.usingColorSpace(.sRGB) ?? .white
            let linear = [c.redComponent, c.greenComponent, c.blueComponent].map { $0 <= 0.04045 ? $0 / 12.92 : pow(($0 + 0.055) / 1.055, 2.4) }
            return 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
        }
        /// Against white and against black.
        func contrast(_ c: CGColor) -> (CGFloat, CGFloat) { (1.05 / (luminance(c) + 0.05), (luminance(c) + 0.05) / 0.05) }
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
