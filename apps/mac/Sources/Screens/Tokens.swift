import SwiftUI

/// Tokens that share a path prefix, such as `color.surface`.
struct TokenGroup: Identifiable {
    let name: String
    let tokens: [TokenInfo]
    var id: String { name }

    /// Groups in path order, with groups matching `preferred` first.
    static func make(_ tokens: [TokenInfo], preferred: [String] = []) -> [TokenGroup] {
        let groups = Dictionary(grouping: tokens, by: \.group)
            .map { TokenGroup(name: $0.key, tokens: $0.value.sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        let first = groups.filter { g in preferred.contains { g.name.localizedCaseInsensitiveContains($0) } }
        return first + groups.filter { g in !first.contains { $0.id == g.id } }
    }
}

struct Swatch: View {
    let token: TokenInfo

    /// Display P3 when the core gives it, so wide-gamut colors show as authored.
    private var fill: Color {
        if let p3 = token.color?.displayP3, p3.count == 4 {
            return Color(.displayP3, red: p3[0], green: p3[1], blue: p3[2], opacity: p3[3])
        }
        return token.hex.flatMap(Color.init(hex:)) ?? .clear
    }

    var body: some View {
        RoundedRectangle(cornerRadius: 4)
            .fill(fill)
            .strokeBorder(.secondary.opacity(0.5), lineWidth: 1)
            .frame(width: 16, height: 16)
            .accessibilityHidden(true)
    }
}

extension Color {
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
            .font(.caption2)
            .foregroundStyle(.orange)
            .help("Outside sRGB: sRGB displays and exports show the closest sRGB color")
            .accessibilityLabel("Outside sRGB")
    }
}

struct TokenLabel: View {
    let token: TokenInfo
    @AppStorage("colorFormat") private var format: ColorFormat = .authored

    private var detail: String? { token.detail(in: format) }

    var body: some View {
        HStack(spacing: 8) {
            if token.hex != nil { Swatch(token: token) }
            Text(token.path.split(separator: ".").last.map(String.init) ?? token.path)
            Spacer(minLength: 8)
            if token.isWideGamut { GamutWarning() }
            if let detail {
                Text(detail).font(.caption).monospacedDigit().foregroundStyle(.secondary)
                    .lineLimit(1).truncationMode(.middle)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            [token.path, detail, token.isWideGamut ? "outside sRGB" : nil].compactMap { $0 }.joined(separator: ", "))
    }
}

struct SearchField: View {
    let prompt: String
    @Binding var text: String

    var body: some View {
        TextField(prompt, text: $text, prompt: Text(prompt))
            .labelsHidden()
            .multilineTextAlignment(.leading)
            .textFieldStyle(.roundedBorder)
    }
}

/// Picks a design token for a field. Raw values can be seen but not typed, so
/// staying on the design system is the easy path.
struct TokenPicker: View {
    let title: String
    let type: String
    /// Token groups to list first, such as `radius`.
    var preferred: [String] = []
    let current: JSONValue?
    let tokens: [TokenInfo]
    /// Shows a token on the canvas while the pointer is over it in the list;
    /// `nil` ends the preview. Choosing still saves, as one undo step.
    var preview: ((String?) -> Void)?
    let choose: (String?) -> Void

    @State private var open = false
    @State private var query = ""
    @AppStorage("colorFormat") private var format: ColorFormat = .authored
    @State private var previewing = false

    private var selected: TokenInfo? {
        current?.string.flatMap { ref in tokens.first { $0.reference == ref } }
    }

    private var valueText: String {
        if let selected { return selected.path }
        if let s = current?.string { return s }
        if let n = current?.number { return formatted(n) }
        return current == nil ? "None" : "Mixed"
    }

    private var isRaw: Bool { current != nil && current?.string?.hasPrefix("{") != true }

    var body: some View {
        LabeledContent(title) {
            Button { open = true } label: {
                HStack(spacing: 6) {
                    if let selected, selected.hex != nil { Swatch(token: selected) }
                    Text(valueText).lineLimit(1).truncationMode(.head)
                    if selected?.isWideGamut == true { GamutWarning() }
                    if isRaw {
                        Image(systemName: "exclamationmark.triangle").help("Not a design token")
                    }
                    Image(systemName: "chevron.up.chevron.down").font(.caption2).foregroundStyle(.secondary)
                }
            }
            .help(valueText)
            .accessibilityLabel(title)
            .accessibilityValue(isRaw ? "\(valueText), not a design token"
                : selected?.isWideGamut == true ? "\(valueText), outside sRGB" : valueText)
            .popover(isPresented: $open, arrowEdge: .leading) { list }
        }
    }

    private var list: some View {
        let matching = tokens.filter { $0.type == type && (query.isEmpty || $0.path.localizedCaseInsensitiveContains(query)) }
        return VStack(spacing: 0) {
            HStack(spacing: 8) {
                SearchField(prompt: "Filter tokens", text: $query)
                if type == "color" {
                    Picker("Color Format", selection: $format) {
                        ForEach(ColorFormat.allCases) { Text($0.label).tag($0) }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .help("Color format")
                    .accessibilityLabel("Color format")
                }
            }
            .padding(12)
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    if current != nil {
                        row(selected: false, reference: nil) { pick(nil) } label: { Text("None") }
                    }
                    ForEach(TokenGroup.make(matching, preferred: preferred)) { group in
                        Text(group.name).font(.caption).foregroundStyle(.secondary)
                            .padding(.horizontal, 8).padding(.top, 8)
                            .accessibilityAddTraits(.isHeader)
                        ForEach(group.tokens) { token in
                            row(selected: token == selected, reference: token.reference) { pick(token.reference) } label: {
                                TokenLabel(token: token)
                            }
                        }
                    }
                    if matching.isEmpty {
                        Text("No matching tokens").foregroundStyle(.secondary).padding(8)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 12)
            }
        }
        .frame(width: 320, height: 340)
        .onHover { inside in if !inside { endPreview() } }
        .onDisappear {
            query = ""
            endPreview()
        }
    }

    private func row(selected: Bool, reference: String?, action: @escaping () -> Void,
                     @ViewBuilder label: () -> some View) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: "checkmark").font(.caption).opacity(selected ? 1 : 0).accessibilityHidden(true)
                label()
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 4)
            .padding(.vertical, 5)
            .contentShape(.rect)
        }
        .buttonStyle(.borderless)
        .foregroundStyle(.primary)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .onHover { inside in
            guard inside, let preview else { return }
            previewing = true
            preview(reference)
        }
    }

    private func pick(_ reference: String?) {
        open = false
        // The write replaces the preview.
        previewing = false
        choose(reference)
    }

    private func endPreview() {
        guard previewing else { return }
        previewing = false
        preview?(nil)
    }
}
