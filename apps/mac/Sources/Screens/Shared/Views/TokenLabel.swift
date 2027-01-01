import SwiftUI

/// A small square of a color.
struct Swatch: View {
    let color: Color
    /// As tall as a line of text.
    #if os(macOS)
    private let side: CGFloat = 16
    #else
    @ScaledMetric private var side: CGFloat = 20
    #endif
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        RoundedRectangle(cornerRadius: 4)
            .fill(color)
            .strokeBorder(contrast == .increased ? AnyShapeStyle(.primary) : AnyShapeStyle(.secondary.opacity(0.5)), lineWidth: 1)
            .frame(width: TextSize.scaled(side), height: TextSize.scaled(side))
            .accessibilityHidden(true)
    }
}

extension TokenInfo {
    /// Display P3 when the core gives it, so wide-gamut colors show as authored.
    /// Nil for a token that isn't a color.
    var swatch: Color? { (color?.displayP3).flatMap(Color.init(displayP3:)) ?? hex.flatMap(Color.init(hex:)) }
}

/// The shape of an easing: how far along the change is, upward, as time passes.
/// It keeps still.
struct CurveSwatch: View {
    /// x1, y1, x2 and y2.
    let curve: [Double]

    var body: some View {
        EasingCurve(curve: curve)
            .stroke(.secondary, style: StrokeStyle(lineWidth: 1.5, lineCap: .round))
            .padding(1)
            .frame(width: TextSize.scaled(16), height: TextSize.scaled(16))
            .accessibilityHidden(true)
    }
}

private struct EasingCurve: Shape {
    let curve: [Double]

    func path(in rect: CGRect) -> Path {
        guard curve.count == 4 else { return Path() }
        // The curve stays between its points, so an overshoot fits too.
        let low = min(0, curve[1], curve[3]), high = max(1, curve[1], curve[3])
        func point(_ x: Double, _ y: Double) -> CGPoint {
            CGPoint(x: rect.minX + x * rect.width, y: rect.maxY - (y - low) / (high - low) * rect.height)
        }
        var path = Path()
        path.move(to: point(0, 0))
        path.addCurve(to: point(1, 1), control1: point(curve[0], curve[1]), control2: point(curve[2], curve[3]))
        return path
    }
}

/// What a token looks like, for those with a look: a color, or an easing's curve.
struct TokenPicture: View {
    let token: TokenInfo

    var body: some View {
        if let color = token.swatch { Swatch(color: color) } else if let curve = token.curve { CurveSwatch(curve: curve) }
    }
}

extension Color {
    /// Red, green, blue and alpha, as the core gives them.
    init?(displayP3 c: [Double]) {
        guard c.count == 4 else { return nil }
        self.init(.displayP3, red: c[0], green: c[1], blue: c[2], opacity: c[3])
    }

    /// `#rrggbb` or `#rrggbbaa`, as the core writes them.
    init?(hex: String) {
        let digits = hex.dropFirst(hex.hasPrefix("#") ? 1 : 0)
        guard [6, 8].contains(digits.count), var v = UInt32(digits, radix: 16) else { return nil }
        if digits.count == 6 { v = v << 8 | 0xFF }
        func part(_ shift: UInt32) -> Double { Double(v >> shift & 0xFF) / 255 }
        self.init(.sRGB, red: part(24), green: part(16), blue: part(8), opacity: part(0))
    }
}

/// Marks a color that is wider than sRGB, so it looks different (gamut-mapped)
/// on sRGB displays and in sRGB exports.
struct GamutWarning: View {
    var body: some View {
        Image(systemName: "exclamationmark.triangle.fill")
            .font(.ui(.caption2))
            .foregroundStyle(.orange)
            .help("Outside sRGB: sRGB displays and exports show the closest sRGB color")
            .accessibilityLabel("Outside sRGB")
    }
}

/// A token in a list: what it looks like, its name, and its value.
struct TokenLabel: View {
    let token: TokenInfo
    @AppStorage("colorFormat") private var format: ColorFormat = .authored

    var body: some View {
        HStack(spacing: 8) {
            TokenPicture(token: token)
            #if os(macOS)
            name
            Spacer(minLength: 8)
            notes
            value.lineLimit(1).truncationMode(.middle)
            #else
            // Beside the name, a color's value would be cut short.
            VStack(alignment: .leading, spacing: 2) {
                name
                HStack(spacing: 8) {
                    value
                    notes
                }
            }
            Spacer(minLength: 0)
            #endif
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(([token.name] + token.spokenDetails(in: format)).joined(separator: ", "))
    }

    private var name: some View { Text(token.name.split(separator: ".").last.map(String.init) ?? token.name) }

    @ViewBuilder private var value: some View {
        if let detail = token.detail(in: format) {
            Text(detail).font(.ui(.caption1)).monospacedDigit().foregroundStyle(.secondary)
        }
    }

    @ViewBuilder private var notes: some View {
        if token.isWideGamut { GamutWarning() }
        if token.inferred != nil { Text("Inferred").font(.ui(.caption1)).foregroundStyle(.secondary) }
    }
}
