import SwiftUI

/// A token's path as people read it. DTCG names a group's own token `$root`, so
/// `color.text.$root` is "color.text", which no other token can be.
func tokenName(_ path: String) -> String {
    path.hasSuffix(".$root") ? String(path.dropLast(6)) : path
}

/// Tokens that share a path prefix, such as `color.surface`.
struct TokenGroup: Identifiable {
    let name: String
    let tokens: [TokenInfo]
    /// The library lists a group of the project's own apart from the shared one
    /// of the same name, and a list needs to tell them apart.
    var id: String { tokens.allSatisfy(\.isShared) ? "\(name) (shared)" : name }

    /// Groups in path order. With `scopedFirst`, groups holding tokens their
    /// file scopes (to the field a picker is for) come before unscoped ones;
    /// group names never decide it.
    static func make(_ tokens: [TokenInfo], scopedFirst: Bool = false) -> [TokenGroup] {
        let groups = Dictionary(grouping: tokens, by: \.group)
            .map { TokenGroup(name: $0.key, tokens: $0.value.sorted { $0.path.localizedStandardCompare($1.path) == .orderedAscending }) }
            .sorted { $0.name.localizedStandardCompare($1.name) == .orderedAscending }
        guard scopedFirst else { return groups }
        let first = groups.filter { g in g.tokens.contains { $0.scopes != nil } }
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
            .frame(width: TextSize.scaled(16), height: TextSize.scaled(16))
            .accessibilityHidden(true)
    }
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
        if token.hex != nil { Swatch(token: token) } else if let curve = token.curve { CurveSwatch(curve: curve) }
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
            .font(.ui(.caption2))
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
            TokenPicture(token: token)
            Text(token.name.split(separator: ".").last.map(String.init) ?? token.name)
            Spacer(minLength: 8)
            if token.isWideGamut { GamutWarning() }
            if token.inferred != nil { Text("Inferred").font(.ui(.caption1)).foregroundStyle(.secondary) }
            if let detail {
                Text(detail).font(.ui(.caption1)).monospacedDigit().foregroundStyle(.secondary)
                    .lineLimit(1).truncationMode(.middle)
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(
            [token.name, detail, token.isWideGamut ? "outside sRGB" : nil, token.inferred == nil ? nil : "inferred"].compactMap { $0 }.joined(separator: ", "))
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
            .accessibilityLabel(prompt)
    }
}

extension DocumentModel {
    /// The project's tokens, for a field of a kind of layer. Those for text
    /// suit a path's paint too, as icons are often the color of the text beside
    /// them, and an outline can be any size away.
    func tokens(for field: String, on kind: String) -> [TokenInfo] {
        // Part of a text takes what the whole does.
        if field.hasPrefix("spans."), let part = field.components(separatedBy: ".style.").last {
            return tokens.map { token in
                guard token.fields.contains("style.\(part)") else { return token }
                var token = token
                token.fields.append(field)
                return token
            }
        }
        let paint = kind == "path" && ["fill", "stroke"].contains(field)
        guard paint || field == "outline.offset" else { return tokens }
        return tokens.map { token in
            let suits = paint ? token.fields.contains("style.color") : token.type == "dimension"
            guard suits, !token.fields.contains(field) else { return token }
            var token = token
            token.fields.append(field)
            return token
        }
    }
}

/// Picks a design token for a field, or a raw value. With a design system,
/// tokens come first and raw values sit below them (and the checks flag them
/// under strict tokens); without one, the raw value editor leads.
struct TokenPicker: View {
    let title: String
    /// The field being set, such as `radius`: the core says which tokens are
    /// meant for it (their scopes).
    let field: String
    let type: String
    let current: JSONValue?
    let tokens: [TokenInfo]
    /// Saves a raw value: a CSS color string or a number of points.
    var chooseRaw: ((Any) -> Void)?
    /// Shows a raw value on the canvas; `nil` ends the preview.
    var previewRaw: ((Any?) -> Void)?
    /// Reads any CSS color, not just hex, for the swatch and color well.
    var cssColor: ((String) -> Color?)?
    /// The project refuses raw values (`strictTokens`).
    var strict = false
    /// Turns `strictTokens` off so raw values can be saved.
    var allowRaw: (() -> Void)?
    /// Saves the raw value as a new token at a path and uses it here;
    /// returns why it failed, or nil once saved.
    var promote: ((String) -> String?)?
    /// Why the value typed or picked here can't be saved. Shown in the popover
    /// while it is open (`DocumentModel.inspectorRefusal` says why).
    var refusal: Refusal?
    /// Called when the popover opens and closes.
    var picking: ((Bool) -> Void)?
    /// Saves a token, or none. Only choosing one changes the canvas: pointing
    /// at it doesn't, as rows also pass under the pointer while scrolling.
    let choose: (String?) -> Void

    @State private var open = false
    @State private var query = ""
    /// Also list tokens of this type that are scoped to other fields.
    @State private var showOther = false
    @AppStorage("colorFormat") private var format: ColorFormat = .authored
    /// A raw value being typed is showing on the canvas; it ends if the
    /// picker closes unsaved.
    @State private var typing = false
    /// The color being typed, shown in the color well before it is saved.
    @State private var liveColor: Color?

    private var selected: TokenInfo? {
        current?.string.flatMap { ref in tokens.first { $0.reference == ref } }
    }

    private var valueText: String {
        if let selected { return selected.name }
        if let s = current?.string { return s }
        if let n = current?.number { return formatted(n) }
        return current == nil ? "None" : "Mixed"
    }

    private var isRaw: Bool { current != nil && current?.string?.hasPrefix("{") != true }
    /// Whether the design system has tokens for this field at all.
    private var hasTokens: Bool { tokens.contains { $0.type == type } }
    /// Tokens of this type that are scoped to other fields.
    private var other: [TokenInfo] { tokens.filter { $0.type == type && !$0.fields.contains(field) } }
    private var outOfScope: Bool { selected.map { !$0.fields.contains(field) } ?? false }
    private var rawColor: Color? {
        guard isRaw, type == "color", let s = current?.string else { return nil }
        return Color(hex: s) ?? cssColor?(s)
    }

    var body: some View {
        LabeledContent(title) {
            Button { open = true } label: {
                HStack(spacing: 6) {
                    if let selected, selected.hex != nil { Swatch(token: selected) }
                    if let rawColor { RawSwatch(color: rawColor) }
                    Text(isRaw && current?.number != nil ? "\(valueText) pt" : valueText)
                        .lineLimit(1).truncationMode(.head)
                        // Raw values read as code; token names as names.
                        .font(isRaw ? .ui().monospaced() : .ui())
                    if selected?.isWideGamut == true { GamutWarning() }
                    if isRaw && hasTokens && type != "file" {
                        Image(systemName: "exclamationmark.triangle").help("Not a design token")
                    }
                    if outOfScope {
                        Image(systemName: "exclamationmark.triangle").help("This token is meant for other fields")
                    }
                    Image(systemName: "chevron.up.chevron.down").font(.ui(.caption2)).foregroundStyle(.secondary)
                }
            }
            .help(valueText)
            .accessibilityLabel(title)
            .accessibilityValue(isRaw && type != "file" ? "\(valueText), raw value"
                : outOfScope ? "\(valueText), meant for other fields"
                : selected?.isWideGamut == true ? "\(valueText), outside sRGB" : valueText)
            .popover(isPresented: $open, arrowEdge: .leading) { list }
            // Not when the list appears and disappears: it disappears late,
            // which can be after the picker has opened again.
            .onChange(of: open) { picking?(open) }
            .onDisappear { if open { picking?(false) } }
        }
    }

    private var list: some View {
        let found = { (t: TokenInfo) in query.isEmpty || t.name.localizedCaseInsensitiveContains(query) }
        let matching = tokens.filter { $0.fields.contains(field) && found($0) } + (showOther ? other.filter(found) : [])
        let hiddenMatches = showOther ? 0 : other.filter(found).count
        return VStack(spacing: 0) {
            HStack(spacing: 8) {
                SearchField(prompt: "Filter tokens", text: $query)
                if type == "color" {
                    SizedPicker("Color Format", selection: $format, value: format.label) {
                        ForEach(ColorFormat.allCases) { Text($0.label).tag($0) }
                    }
                    .labelsHidden()
                    .fixedSize()
                    .help("Color format")
                    .accessibilityLabel("Color format")
                }
            }
            .padding(12)
            if !hasTokens, chooseRaw != nil, type != "file" {
                rawEditor.padding(.horizontal, 12).padding(.bottom, 8)
                Divider()
            }
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 2) {
                    // An image has to have a file.
                    if current != nil, type != "file" {
                        row(selected: false) { pick(nil) } label: { Text("None") }
                    }
                    ForEach(TokenGroup.make(matching, scopedFirst: true)) { group in
                        Text(group.name).font(.ui(.caption1)).foregroundStyle(.secondary)
                            .padding(.horizontal, 8).padding(.top, 8)
                            .accessibilityAddTraits(.isHeader)
                        ForEach(group.tokens) { token in
                            row(selected: token == selected) { pick(token.reference) } label: {
                                TokenLabel(token: token)
                            }
                        }
                    }
                    if matching.isEmpty {
                        Text(!hasTokens ? "No \(type) tokens in this project"
                             : query.isEmpty ? "No tokens are meant for \(title.lowercased())" : "No matching tokens")
                            .foregroundStyle(.secondary).padding(8)
                    }
                    if hiddenMatches > 0 {
                        Button(hiddenMatches == 1 ? "Show 1 Token Meant for Other Fields"
                                                  : "Show \(hiddenMatches) Tokens Meant for Other Fields") {
                            showOther = true
                        }
                        .buttonStyle(.link)
                        .help("Their scopes in the token file leave out \(title.lowercased())")
                        .padding(8)
                    }
                }
                .padding(.horizontal, 8)
                .padding(.bottom, 12)
            }
            if hasTokens, chooseRaw != nil, type != "file" {
                Divider()
                rawEditor.padding(12)
            }
            if isRaw, let promote, type == "color" || type == "dimension" {
                Divider()
                NewNameField(title: title, kind: "token", prompt: "color.brand.primary",
                             hint: "Dot-separated, such as color.brand.primary",
                             help: "Add this value to the design system and use the token here",
                             suggested: suggestedToken, create: promote) {
                    open = false
                }
                .padding(12)
            }
        }
        .followsTextSize()
        .frame(width: TextSize.panel(320, growth: 0.6), height: TextSize.panel(isRaw && promote != nil ? 420 : 340, growth: 0.6))
        .onDisappear {
            query = ""
            showOther = false
            liveColor = nil
            if typing {
                typing = false
                previewRaw?(nil)
            }
        }
    }

    private func row(selected: Bool, action: @escaping () -> Void,
                     @ViewBuilder label: () -> some View) -> some View {
        Button(action: action) {
            HStack(spacing: 6) {
                Image(systemName: "checkmark").font(.ui(.caption1)).opacity(selected ? 1 : 0).accessibilityHidden(true)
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
    }

    /// A name for a new token: in the first group the list shows for this
    /// field (such as `color.surface`), else under the type.
    private var suggestedToken: String {
        let groups = TokenGroup.make(tokens.filter { $0.fields.contains(field) }, scopedFirst: true)
        let group = groups.first?.name ?? (type == "color" ? "color" : "size")
        let base = group.isEmpty ? type : group
        var name = "\(base).new"
        var n = 2
        while tokens.contains(where: { $0.path == name }) {
            name = "\(base).new-\(n)"
            n += 1
        }
        return name
    }

    /// A raw value: a color well and CSS text for colors, points for sizes.
    @ViewBuilder private var rawEditor: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Raw value").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
            if strict && (type == "color" || type == "dimension") {
                // Say why up front instead of refusing after the user types.
                Text("This project only allows design tokens.")
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                if let allowRaw {
                    Button("Allow Raw Values in This Project") { allowRaw() }
                        .sizedButtons()
                        .help("Turns off strictTokens in screens.json. You can turn it back on in the inspector with nothing selected.")
                }
            } else if type == "color" {
                HStack {
                    ColorPicker("\(title) color", selection: Binding(
                        get: { liveColor ?? rawColor ?? selected?.hex.flatMap(Color.init(hex:)) ?? .gray },
                        set: { pickedColor($0) }))
                    .labelsHidden()
                    RawField(title: "\(title) CSS color", prompt: "#3366ff or oklch(…)",
                             initial: isRaw ? current?.string ?? "" : "",
                             edited: { typed(Self.looksComplete($0) ? $0 : nil) }) { text in
                        guard !text.isEmpty else { return false }
                        commitRaw(text)
                        return true
                    }
                }
            } else if type == "dimension" {
                RawField(title: "\(title) in points", prompt: "Points",
                         initial: isRaw ? current?.number.map(formatted) ?? "" : "",
                         edited: { typed(parseNumber($0)) }) { text in
                    guard let v = parseNumber(text) else { NSSound.beep(); return false }
                    commitRaw(v)
                    return true
                }
            } else {
                Text("Pick a \(type) token; raw \(type) values aren't supported yet.")
                    .font(.ui(.caption1)).foregroundStyle(.secondary)
            }
            if let refusal { RefusalLabel(refusal: refusal).font(.ui(.caption1)) }
        }
    }

    /// The color well changes continuously: show each color, and save once
    /// it has rested, so a drag is one undo step.
    @State private var pendingColor: Task<Void, Never>?
    private func pickedColor(_ color: Color) {
        guard let hex = color.hexString else { return }
        liveColor = color
        previewRaw?(hex)
        pendingColor?.cancel()
        pendingColor = Task { @MainActor in
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            chooseRaw?(hex)
        }
    }

    private func commitRaw(_ value: Any) {
        pendingColor?.cancel()
        open = false
        typing = false
        liveColor = nil
        chooseRaw?(value)
    }

    /// Shows a raw value on the selected layer while it is typed; nil (an
    /// empty or unfinished value) shows the saved design again.
    private func typed(_ value: Any?) {
        if let value {
            typing = true
            if type == "color", let css = value as? String {
                liveColor = Color(hex: css) ?? cssColor?(css)
            }
            previewRaw?(value)
        } else if typing {
            typing = false
            liveColor = nil
            previewRaw?(nil)
        }
    }

    /// A CSS color worth previewing: a full hex, or a function or name that
    /// has been closed off. Half-typed values would flash as errors.
    static func looksComplete(_ text: String) -> Bool {
        let t = text.trimmingCharacters(in: .whitespaces)
        if t.hasPrefix("#") {
            return [4, 5, 7, 9].contains(t.count) && t.dropFirst().allSatisfy(\.isHexDigit)
        }
        return t.hasSuffix(")") && t.contains("(")
    }

    private func pick(_ reference: String?) {
        open = false
        choose(reference)
    }
}

/// A raw color in a field's value, drawn like a token swatch but square-cornered.
struct RawSwatch: View {
    let color: Color

    var body: some View {
        Rectangle()
            .fill(color)
            .strokeBorder(.secondary.opacity(0.5), lineWidth: 1)
            .frame(width: TextSize.scaled(16), height: TextSize.scaled(16))
            .accessibilityHidden(true)
    }
}

/// A text field that saves on Return.
private struct RawField: View {
    let title: String
    let prompt: String
    let initial: String
    /// Called with the text as it changes, for a live preview.
    var edited: ((String) -> Void)?
    /// Saves the text; false when it was not saved.
    let commit: (String) -> Bool
    @State private var text = ""

    var body: some View {
        TextField(title, text: $text, prompt: Text(prompt))
            .labelsHidden()
            .textFieldStyle(.roundedBorder)
            .font(.ui(.body).monospaced())
            .accessibilityLabel(title)
            .onAppear { text = initial }
            .onChange(of: text) { _, new in
                guard new != initial else { return }
                edited?(new.trimmingCharacters(in: .whitespaces))
            }
            .onSubmit { _ = commit(text.trimmingCharacters(in: .whitespaces)) }
    }
}
