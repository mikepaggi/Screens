import AppKit
import SwiftUI

/// Per-person app settings, kept in user defaults and never in project files.
enum AppSettings {
    static let canvasLightKey = "canvasBackgroundLight"
    static let canvasDarkKey = "canvasBackgroundDark"
    static let canvasLightDefault = "#e8e8ea"
    static let canvasDarkDefault = "#1e1e20"

    /// The canvas color from Settings for an appearance, as `0xRRGGBBAA`.
    static func canvasBackground(dark: Bool) -> UInt32 {
        let key = dark ? canvasDarkKey : canvasLightKey
        let fallback = dark ? canvasDarkDefault : canvasLightDefault
        return rgba(hex: UserDefaults.standard.string(forKey: key) ?? fallback)
            ?? rgba(hex: fallback)!
    }

    /// `#rrggbb` or `#rrggbbaa` as `0xRRGGBBAA`.
    static func rgba(hex: String) -> UInt32? {
        let digits = hex.dropFirst(hex.hasPrefix("#") ? 1 : 0)
        guard [6, 8].contains(digits.count), let v = UInt32(digits, radix: 16) else { return nil }
        return digits.count == 6 ? v << 8 | 0xFF : v
    }
}

extension Color {
    /// `#rrggbb` (or `#rrggbbaa` when not opaque), in sRGB, for storing a
    /// picked color.
    var hexString: String? {
        guard let c = NSColor(self).usingColorSpace(.sRGB) else { return nil }
        let part = { (v: CGFloat) in Int((min(max(v, 0), 1) * 255).rounded()) }
        let rgb = String(format: "#%02x%02x%02x", part(c.redComponent), part(c.greenComponent), part(c.blueComponent))
        return c.alphaComponent < 1 ? rgb + String(format: "%02x", part(c.alphaComponent)) : rgb
    }
}

/// The Settings window (Screens › Settings…, ⌘,).
struct SettingsView: View {
    var body: some View {
        TabView {
            Tab("Canvas", systemImage: "square.dashed") { CanvasSettings() }
        }
        .frame(width: 460)
    }
}

private struct CanvasSettings: View {
    @AppStorage(AppSettings.canvasLightKey) private var light = AppSettings.canvasLightDefault
    @AppStorage(AppSettings.canvasDarkKey) private var dark = AppSettings.canvasDarkDefault

    var body: some View {
        Form {
            Section {
                picker("Light appearance", $light, AppSettings.canvasLightDefault)
                picker("Dark appearance", $dark, AppSettings.canvasDarkDefault)
            } header: {
                Text("Background")
            } footer: {
                Text("The color behind your screens. A project can set its own canvas color for everyone in the inspector, which takes the place of these.")
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
    }

    private func picker(_ title: String, _ value: Binding<String>, _ fallback: String) -> some View {
        LabeledContent(title) {
            HStack {
                ColorPicker(title, selection: Binding(
                    get: { Color(hex: value.wrappedValue) ?? Color(hex: fallback)! },
                    set: { value.wrappedValue = $0.hexString ?? fallback }),
                    supportsOpacity: false)
                .labelsHidden()
                Button("Reset") { value.wrappedValue = fallback }
                    .disabled(value.wrappedValue == fallback)
                    .accessibilityLabel("Reset \(title.lowercased()) background")
            }
        }
    }
}
