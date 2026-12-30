import Foundation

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
    }

    static var appearance: Appearance {
        UserDefaults.standard.string(forKey: appearanceKey).flatMap(Appearance.init) ?? .system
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
