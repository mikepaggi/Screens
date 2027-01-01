import SwiftUI

/// A raw value that is being typed or picked and isn't saved yet: it shows on
/// the canvas and in the color well. Kept by the token picker, so that choosing
/// a token drops it.
@MainActor
final class RawDraft: ObservableObject {
    @Published fileprivate(set) var color: Color?
    /// Shows the saved design again, while something else is shown.
    private var endPreview: (() -> Void)?
    private var pending: Task<Void, Never>?

    fileprivate func show(_ value: Any, color: Color?, in preview: ((Any?) -> Void)?) {
        self.color = color
        endPreview = { preview?(nil) }
        preview?(value)
    }

    /// Saves once nothing else has been shown for a moment.
    fileprivate func rest(then save: @escaping () -> Void) {
        pending?.cancel()
        pending = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            self?.pending = nil
            self?.saving()
            save()
        }
    }

    /// The write replaces the preview.
    fileprivate func saving() {
        pending?.cancel()
        pending = nil
        endPreview = nil
        color = nil
    }

    fileprivate func clear() {
        color = nil
        endPreview?()
        endPreview = nil
    }

    /// Something else was chosen.
    func drop() {
        pending?.cancel()
        pending = nil
        clear()
    }

    /// The picker closed. A color that was just picked is still saved.
    func close() {
        if pending == nil { clear() }
    }
}

/// A raw value in the token picker: a color well and CSS text for colors, points
/// for sizes. On iPad, each part is a row of its own in a list.
struct RawValueEditor: View {
    let title: String
    /// The type of token the field takes.
    let type: String
    let current: JSONValue?
    /// The color the field has now, from a token or not.
    let savedColor: Color?
    /// The project refuses raw values (`strictTokens`).
    let isStrict: Bool
    /// Turns `strictTokens` off so raw values can be saved.
    let allowRaw: (() -> Void)?
    /// Why the value typed or picked here can't be saved. The iPad app says so itself, below.
    var refusal: Refusal?
    /// Reads any CSS color, not just hex.
    let cssColor: (String) -> Color?
    /// Shows a raw value on the canvas; `nil` ends the preview.
    let preview: ((Any?) -> Void)?
    /// Saves a color that was picked.
    let pick: (String) -> Void
    /// Saves what was typed: a CSS color or a number of points.
    let save: (Any) -> Void
    @ObservedObject var draft: RawDraft

    @State private var text = ""
    @State private var problem: String?
    @Environment(\.self) private var environment

    private var isRaw: Bool { current?.number != nil || current?.string?.hasPrefix("{") == false }
    private var savedText: String { isRaw ? current?.string ?? current?.number.map(formatted) ?? "" : "" }

    var body: some View {
        #if os(macOS)
        VStack(alignment: .leading, spacing: 6) {
            Text("Raw value").font(.ui(.caption1)).foregroundStyle(.secondary).accessibilityAddTraits(.isHeader)
            content
            if let refusal { RefusalLabel(refusal: refusal).font(.ui(.caption1)) }
        }
        #else
        content
        #endif
    }

    @ViewBuilder private var content: some View {
        if isStrict && (type == "color" || type == "dimension") {
            // Say why up front instead of refusing after the person types.
            Text("This project only allows design tokens.")
                .foregroundStyle(.secondary)
                #if os(macOS)
                .font(.ui(.caption1))
                .fixedSize(horizontal: false, vertical: true)
                #endif
            if let allowRaw {
                Button("Allow Raw Values in This Project", action: allowRaw)
                    #if os(macOS)
                    .sizedButtons()
                    .help("Turns off strictTokens in screens.json. You can turn it back on in the inspector with nothing selected.")
                    #else
                    .accessibilityHint("Turns off strictTokens in screens.json")
                    #endif
            }
        } else if type == "color" {
            HStack(spacing: wellSpacing) {
                ColorPicker(title == "Color" ? title : "\(title) color", selection: Binding(get: { draft.color ?? savedColor ?? .gray }, set: picked))
                    .labelsHidden()
                field("\(title) CSS color", prompt: "#3366ff or oklch(…)")
            }
        } else if type == "dimension" {
            field("\(title) in points", prompt: "Points")
        } else {
            Text("Pick a \(type) token; raw \(type) values aren't supported yet.")
                .font(.ui(.caption1)).foregroundStyle(.secondary)
        }
        if let problem { Text(problem).font(.ui(.subheadline)).foregroundStyle(.secondary) }
    }

    private var wellSpacing: CGFloat? {
        #if os(macOS)
        nil
        #else
        12
        #endif
    }

    private func field(_ label: String, prompt: String) -> some View {
        TextField(label, text: $text, prompt: Text(prompt))
            .font(.ui(.body).monospaced())
            #if os(macOS)
            .labelsHidden()
            .textFieldStyle(.roundedBorder)
            #else
            .autocorrectionDisabled()
            .textInputAutocapitalization(.never)
            .keyboardType(type == "color" ? .asciiCapable : .numbersAndPunctuation)
            .submitLabel(.done)
            .frame(minHeight: 32)
            #endif
            .accessibilityLabel(label)
            .onAppear { text = savedText }
            .onChange(of: savedText) { text = savedText }
            .onChange(of: text) { typed() }
            .onSubmit(submit)
    }

    private var trimmed: String { text.trimmingCharacters(in: .whitespaces) }

    /// Shows what is typed on the canvas. An empty or unfinished value shows
    /// the saved design again.
    private func typed() {
        problem = nil
        guard text != savedText else { return }
        if type == "color", isWholeColor(trimmed) {
            draft.show(trimmed, color: cssColor(trimmed), in: preview)
        } else if type == "dimension", let number = parseNumber(trimmed) {
            draft.show(number, color: nil, in: preview)
        } else {
            draft.clear()
        }
    }

    private func submit() {
        #if os(macOS)
        // Return closes the popover, even on the value it has.
        if type == "color", trimmed.isEmpty { return }
        #else
        if trimmed.isEmpty || text == savedText { return }
        #endif
        let value: Any? = type == "color" ? trimmed : parseNumber(trimmed)
        guard let value else {
            Host.beep()
            #if !os(macOS)
            problem = "\(trimmed) is not a number"
            Host.announce("\(trimmed) is not a number", priority: .high, follows: false, afterSheet: false, movesFocus: false)
            #endif
            return
        }
        draft.saving()
        save(value)
    }

    /// The color well changes continuously: show each color, and save once it
    /// has rested, so a drag is one undo step.
    private func picked(_ color: Color) {
        let c = color.resolve(in: environment)
        let parts = [c.red, c.green, c.blue] + (c.opacity < 1 ? [c.opacity] : [])
        let hex = "#" + parts.map { String(format: "%02x", Int((min(max($0, 0), 1) * 255).rounded())) }.joined()
        draft.show(hex, color: color, in: preview)
        draft.rest { pick(hex) }
    }
}
