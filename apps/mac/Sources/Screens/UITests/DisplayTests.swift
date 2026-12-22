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
