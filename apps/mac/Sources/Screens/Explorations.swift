import SwiftUI

/// In the inspector with nothing selected: which screen is final, and Promote.
struct ExplorationSection: View {
    @ObservedObject var model: DocumentModel
    let screen: ProjectInfo.ScreenInfo

    var body: some View {
        Section("Exploration") {
            if let final = model.finalScreen(of: screen) {
                LabeledContent("Final screen") {
                    Button(final.name) { model.screenID = final.id }
                        .sizedButtons()
                        .accessibilityLabel("Open the final screen, \(final.name)")
                }
            } else {
                LabeledContent("Final screen", value: "None yet")
            }
            Button("Promote to Production…") { model.startPromoting(screen.id) }
                .sizedButtons()
        }
    }
}

/// Makes an exploration the production version, once nothing is left to fix.
struct PromoteSheet: View {
    @ObservedObject var model: DocumentModel
    let id: String
    @Environment(\.dismiss) private var dismiss
    @State private var asNew = false
    @State private var check: PromotionCheck?
    @State private var problem: String?

    private var screen: ProjectInfo.ScreenInfo? { model.project?.screen(id) }
    private var final: ProjectInfo.ScreenInfo? { screen.flatMap(model.finalScreen) }
    private var errors: [Diagnostic] { check?.diagnostics.filter(\.isError) ?? [] }

    var body: some View {
        Form {
            Section("Promote \(screen?.name ?? id)") {
                if let final {
                    Picker("Promote as", selection: $asNew) {
                        choice("Replace \(final.name)", "It keeps its name, code link and comments, and gets this design.").tag(false)
                        choice("Add as a new screen", "\(final.name) stays as it is.").tag(true)
                    }
                    .pickerStyle(.radioGroup)
                    .labelsHidden()
                    .accessibilityLabel("Promote as")
                } else {
                    Text("It becomes a production screen of its own.")
                }
                if check?.replacedChanged == true, let final {
                    Label {
                        Text("\(final.name) was changed after this copy was made. Replacing it drops those changes.")
                    } icon: {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange).accessibilityLabel("Warning")
                    }
                }
            }
            Section("Production checks") {
                if let problem {
                    Text(problem).foregroundStyle(.red)
                } else if errors.isEmpty {
                    Label("Ready for production", systemImage: "checkmark.seal").foregroundStyle(.secondary)
                } else {
                    Text("Fix \(errors.count == 1 ? "this" : "these \(errors.count) problems") first. Choose one to go to its layer.")
                        .foregroundStyle(.secondary)
                    ForEach(errors) { error in
                        Button { show(error) } label: { DiagnosticLabel(diagnostic: error) }
                            .buttonStyle(.plain)
                    }
                }
            }
        }
        .formStyle(.grouped)
        .followsTextSize()
        .frame(width: TextSize.panel(440, growth: 0.6))
        .frame(maxHeight: 560)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button(final != nil && !asNew ? "Replace" : "Add Screen") {
                    if model.promote(id, asNew: asNew || final == nil) { dismiss() }
                }
                .sizedButtons(prominent: true)
                .disabled(check?.ready != true)
            }
        }
        // Checked again when an agent fixes something meanwhile.
        .onChange(of: model.revision, initial: true) { look() }
        .onChange(of: asNew) { look() }
    }

    private func choice(_ title: String, _ caption: String) -> some View {
        VStack(alignment: .leading) {
            Text(title)
            Text(caption).font(.ui(.caption1)).foregroundStyle(.secondary)
        }
    }

    private func look() {
        // Gone, as when an agent promoted it.
        guard screen != nil else { return dismiss() }
        do {
            check = try model.checkPromotion(id, asNew: asNew || final == nil)
            problem = nil
        } catch {
            check = nil
            problem = error.localizedDescription
        }
    }

    private func show(_ error: Diagnostic) {
        dismiss()
        if model.breakpoint != error.breakpoint { model.breakpoint = error.breakpoint }
        if model.state != error.state { model.showState(error.state) }
        model.selection = error.node?.components(separatedBy: "/").first
        model.inspectorTab = .design
    }
}
