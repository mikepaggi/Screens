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
            TextRow(title: property.title, model: model, target: target, prompt: prompt, previews: previews)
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
            FontPicker(model: model, choice: choice, node: node)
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
