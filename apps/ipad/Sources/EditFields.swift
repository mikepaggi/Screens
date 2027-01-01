import SwiftUI

/// A property that can be changed, with why the last change to it was refused.
struct EditRow: View {
    @ObservedObject var model: DocumentModel
    let property: LayerProperty
    let edit: LayerProperty.Edit
    let node: String
    /// Shows the tokens for a field that takes one.
    var pickToken: (TokenChoice) -> Void = { _ in }
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            control
            if let note = property.note { Text(note).font(.caption).foregroundStyle(.secondary) }
            if let refusal = model.inspectorRefusal, refusal.node == node, refusal.field == refusedField { RefusalLabel(refusal: refusal) }
        }
    }

    /// Taking an outline's color away takes the outline away.
    private var refusedField: String? { model.refusal?.field == "outline" && property.field == "outline.color" ? "outline" : property.field }

    @ViewBuilder private var control: some View {
        switch edit {
        case .words(let target, let prompt, let previews):
            WordsField(model: model, title: property.title, target: target, prompt: prompt, previews: previews)
        case .number(let field, let value):
            beside { number(property.title, field, value) }
        case .size(let field, let shown, let mode, let modes, let isTyped):
            beside {
                if isTyped { number("\(property.title) in points", field, shown) } else { sizeShown }
                Picker("\(property.title) sizing", selection: Binding(get: { mode }, set: { new in
                    guard new != mode else { return }
                    model.set(field, new == "fixed" ? shown.rounded() as Any : new, on: node)
                })) {
                    ForEach(modes, id: \.self) { Text($0.capitalizedFirst).tag($0) }
                }
                .labelsHidden()
                .fixedSize()
            }
        case .toggle(let on, let hint, let save):
            Toggle(property.title, isOn: Binding(get: { on }, set: save)).accessibilityHint(hint ?? "")
        case .choice(let chosen, let options, let save):
            Picker(property.title, selection: Binding(get: { chosen }, set: { if $0 != chosen { save($0) } })) {
                // One that isn't a choice anymore is still shown.
                if !options.contains(where: { $0.value == chosen }) { Text(chosen.isEmpty ? "None" : chosen).tag(chosen) }
                ForEach(options, id: \.value) { Text($0.name).tag($0.value) }
            }
        case .font(let choice):
            Picker(choice.title, selection: Binding(get: { choice.chosen }, set: { new in
                if new != choice.chosen { model.set(choice.field, choice.saves(new), on: node) }
            })) {
                ForEach(Array(choice.groups.enumerated()), id: \.offset) { _, group in
                    Section(group.title ?? "") { ForEach(group.options, id: \.value) { Text($0.name).tag($0.value) } }
                }
            }
        case .token(let type):
            Button {
                pickToken(TokenChoice(title: property.title, field: property.field ?? "", type: type, node: node, place: model.editPlace))
            } label: {
                PropertyRow(property: property, icon: "chevron.right")
            }
            .tint(.primary)
            .accessibilityHint("Shows the tokens to choose from")
        }
    }

    /// The name, then the controls, below it when the text is large.
    private func beside(@ViewBuilder _ controls: () -> some View) -> some View {
        let isLarge = textSize.isAccessibilitySize
        let layout = isLarge ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 12))
        return layout {
            // Each control says it.
            Text(property.title).accessibilityHidden(true)
            if !isLarge { Spacer(minLength: 0) }
            HStack(spacing: 8) { controls() }
        }
    }

    private var sizeShown: some View {
        VStack(alignment: .trailing, spacing: 0) {
            Text(property.value).foregroundStyle(.secondary)
            if let detail = property.detail { Text(detail).font(.caption).foregroundStyle(.secondary) }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(property.title)
        .accessibilityValue([property.value, property.detail].compactMap { $0 }.joined(separator: ", "))
    }

    private func number(_ title: String, _ field: String, _ value: Double) -> some View {
        let place = model.editPlace
        return CommitField(title: title, value: formatted(value), preview: { [model, node] text in
            guard let text else { return model.endPreview() }
            // Half-typed text such as `-` leaves the last number shown.
            if let v = parseNumber(text) { model.preview(field, v, on: node) }
        }) { [model, node] text in
            guard let v = parseNumber(text) else {
                model.announce("\(text) is not a number")
                return false
            }
            return model.set(field, v, on: node, at: place)
        }
        .keyboardType(.numbersAndPunctuation)
        .multilineTextAlignment(textSize.isAccessibilitySize ? .leading : .trailing)
        .frame(minWidth: 64, maxWidth: textSize.isAccessibilitySize ? .infinity : 96, minHeight: 32)
        .id(FieldID(place: place, node: node, field: field))
    }

    private struct FieldID: Hashable {
        let place: DocumentModel.EditPlace?
        let node: String, field: String
    }
}

/// A layer's words, with what needs knowing about their translation.
private struct WordsField: View {
    @ObservedObject var model: DocumentModel
    let title: String
    let target: EditableText
    let prompt: String?
    let previews: Bool

    /// Says which language is being typed, when there is a choice.
    private var label: String {
        guard target.string != nil, model.viewLocale != nil else { return title }
        return "\(title) (\(target.locale.map(languageName) ?? model.sourceLanguage))"
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(.caption).foregroundStyle(.secondary).accessibilityHidden(true)
            CommitField(title: label, value: target.value, prompt: target.value.isEmpty ? target.string?.text ?? prompt : prompt,
                        preview: previews ? { [model, target] in model.preview($0, in: target) } : nil, wraps: true) { [model, target] in
                model.save($0, to: target)
            }
            .frame(minHeight: 32)
            .id(target.id)
            if let string = target.string { notes(string) }
        }
    }

    @ViewBuilder private func notes(_ string: StringInfo) -> some View {
        if string.todo == "untranslated" {
            note("Not translated yet, so it shows the \(model.sourceLanguage).")
        } else if string.todo == "stale" {
            note("The \(model.sourceLanguage) changed since this was translated. It is now “\(string.text)”.")
            Button("Translation Is Still Right") { model.save(target.value, to: target) }
                .buttonStyle(.bordered)
                .accessibilityHint("Keeps the translation for the new text")
        } else if let from = string.from {
            note("From \(languageName(from)). Typing makes one for \(languageName(target.locale ?? from)).")
        }
        if string.uses > 1 { note("Used in \(string.uses) places. Changing it changes them all.") }
    }

    private func note(_ text: String) -> some View { Text(text).font(.caption).foregroundStyle(.secondary) }
}

/// A text field that saves on Return and when it loses the keyboard, and
/// follows changes made elsewhere while it is not being edited. With `preview`,
/// the canvas shows what is typed right away (nil ends the preview), and it is
/// saved once, as one undo step. Escape puts the value back, and so does a save
/// that is refused. The Mac app has one that works the same.
struct CommitField: View {
    let title: String
    let value: String
    var prompt: String?
    var preview: ((String?) -> Void)?
    /// For sentences: the text goes on over more lines.
    var wraps = false
    /// Saves the text; false when it was not saved.
    let commit: (String) -> Bool

    @State private var draft = ""
    @State private var saved = ""
    @State private var previewing = false
    @FocusState private var focused: Bool
    @Environment(\.scenePhase) private var phase

    var body: some View {
        TextField(title, text: $draft, prompt: prompt.map { Text($0) }, axis: wraps ? .vertical : .horizontal)
            // Its title is only the placeholder here, so VoiceOver would read no name.
            .accessibilityLabel(title)
            .focused($focused)
            .submitLabel(.done)
            .onAppear { draft = value; saved = value }
            .onChange(of: value) { _, new in
                // While a change is being typed, keep it and what it replaces.
                guard !focused || draft == saved else { return }
                draft = new
                saved = new
            }
            .onChange(of: draft) { old, new in
                guard focused else { return }
                // Return only adds a line to a field that has several.
                if wraps, new.count == old.count + 1, new.filter(\.isNewline).count == old.filter(\.isNewline).count + 1 {
                    draft = old
                    focused = false
                    return
                }
                guard let preview else { return }
                if new == saved {
                    endPreview()
                } else {
                    previewing = true
                    preview(new)
                }
            }
            .onSubmit(save)
            .onKeyPress(.escape) {
                draft = saved
                endPreview()
                focused = false
                return .handled
            }
            .onChange(of: focused) { _, now in if !now { save() } }
            // iPadOS can end the app without another word once it is away.
            .onChange(of: phase) { _, now in if now != .active { save() } }
            .onDisappear(perform: save)
    }

    private func save() {
        guard draft != saved else {
            endPreview()
            return
        }
        saved = draft
        // The write replaces the preview.
        previewing = false
        if !commit(draft) {
            draft = value
            saved = value
        }
    }

    private func endPreview() {
        guard previewing else { return }
        previewing = false
        preview?(nil)
    }
}

/// Why a change was refused, or would be if saved.
struct RefusalLabel: View {
    let refusal: Refusal

    var body: some View {
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(refusal.title).font(.subheadline.bold())
                ForEach(refusal.reasons, id: \.self) { Text($0).font(.subheadline) }
            }
            .fixedSize(horizontal: false, vertical: true)
        } icon: {
            Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(refusal.title). \(refusal.reasons.joined(separator: " "))")
    }
}

/// Where changes go, when that isn't the whole design.
struct PlaceSection: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        if let state = model.state {
            Section("\(stateTitle(state)) State") {
                Text(model.stateIsDesigned
                    ? "Changes here show only in this state, at every width."
                    : "This looks like the normal design until you change something. Changes here show only in this state.")
                reset
            }
        } else if let breakpoint = model.breakpoint {
            let from = model.systemBreakpoints.first { $0.name == breakpoint }?.minWidth ?? 0
            Section("Breakpoint \(breakpoint)") {
                Text("Changes here apply from \(formatted(from)) points wide and up, and leave narrower layouts alone.")
                reset
            }
        }
    }

    @ViewBuilder private var reset: some View {
        if let node = model.selection, model.reply?.overrides[node]?.object?.isEmpty == false {
            Button(model.state == nil ? "Reset Layer to Narrower Layout" : "Reset Layer to Normal Design") { model.resetOverrides(on: node) }
        }
    }
}
