import AppKit
import SwiftUI

/// Per-person app settings, kept in user defaults and never in project files.
enum AppSettings {
    static let canvasLightKey = "canvasBackgroundLight"
    static let canvasDarkKey = "canvasBackgroundDark"
    static let canvasLightDefault = "#e8e8ea"
    static let canvasDarkDefault = "#1e1e20"
    static let appearanceKey = "appAppearance"
    static let reopenLastProjectKey = "reopenLastProject"

    /// Light, dark or following the system, for the whole app.
    enum Appearance: String, CaseIterable, Identifiable {
        case system, light, dark
        var id: String { rawValue }

        var label: String {
            switch self {
            case .system: "Match System"
            case .light: "Light"
            case .dark: "Dark"
            }
        }

        var nsAppearance: NSAppearance? {
            switch self {
            case .system: nil
            case .light: NSAppearance(named: .aqua)
            case .dark: NSAppearance(named: .darkAqua)
            }
        }
    }

    static var appearance: Appearance {
        UserDefaults.standard.string(forKey: appearanceKey).flatMap(Appearance.init) ?? .system
    }

    /// Sets the app's appearance from Settings. Increase Contrast still
    /// applies on top, since AppKit picks the high contrast variant itself.
    static func applyAppearance() {
        NSApp.appearance = appearance.nsAppearance
    }

    /// Whether launching without a path opens the last project (the default)
    /// or asks for one.
    static var reopenLastProject: Bool {
        UserDefaults.standard.object(forKey: reopenLastProjectKey) as? Bool ?? true
    }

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
            Tab("General", systemImage: "gearshape") { GeneralSettings() }
            Tab("Appearance", systemImage: "circle.lefthalf.filled") { AppearanceSettings() }
            Tab("Canvas", systemImage: "square.dashed") { CanvasSettings() }
        }
        .frame(width: TextSize.panel(460, growth: 0.6))
    }
}

private struct GeneralSettings: View {
    @AppStorage(AppSettings.reopenLastProjectKey) private var reopenLast = true
    @AppStorage("colorFormat") private var colorFormat: ColorFormat = .authored

    var body: some View {
        Form {
            Section {
                SizedPicker("When Screens opens", selection: $reopenLast, value: reopenLast ? "Reopen the last project" : "Ask for a project") {
                    Text("Reopen the last project").tag(true)
                    Text("Ask for a project").tag(false)
                }
            } header: {
                Text("Startup")
            } footer: {
                Text("Opening Screens with a project path, such as from the command line, always opens that project.")
                    .foregroundStyle(.secondary)
            }
            Section {
                SizedPicker("Show colors as", selection: $colorFormat, value: colorFormat.label) {
                    ForEach(ColorFormat.allCases) { Text($0.label).tag($0) }
                }
            } header: {
                Text("Tokens")
            } footer: {
                Text("How color values read in token lists and pickers. Token files keep the format they were written in.")
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
    }
}

private struct AppearanceSettings: View {
    @AppStorage(AppSettings.appearanceKey) private var appearance: AppSettings.Appearance = .system
    @Bindable private var textSize = TextSize.shared

    var body: some View {
        Form {
            Section {
                Picker("Appearance", selection: $appearance) {
                    ForEach(AppSettings.Appearance.allCases) { Text($0.label).tag($0) }
                }
                .pickerStyle(.radioGroup)
                .accessibilityLabel("Appearance")
            } footer: {
                Text("Light or dark for the Screens window and its panels. Your designs keep their own colors. Increase Contrast and Reduce Transparency in System Settings › Accessibility still apply.")
                    .foregroundStyle(.secondary)
            }
            Section {
                SizedPicker("Text size", selection: $textSize.step, value: textSize.step.label) {
                    ForEach(TextSize.Step.allCases) { Text($0.label).tag($0) }
                }
            } footer: {
                Text("For the panels, popovers and tool bars in Screens, and the names on the canvas. Your designs keep their size. macOS doesn’t share its own Text Size setting with apps like this one.")
                    .foregroundStyle(.secondary)
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
        .onChange(of: appearance) { AppSettings.applyAppearance() }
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
        .followsTextSize()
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
                    .sizedButtons()
                    .disabled(value.wrappedValue == fallback)
                    .accessibilityLabel("Reset \(title.lowercased()) background")
            }
        }
    }
}
