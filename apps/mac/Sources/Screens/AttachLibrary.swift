import SwiftUI

/// What attaching or detaching a design system changes, before it does.
struct AttachLibrarySheet: View {
    let attaching: AttachLibrary
    @Environment(\.dismiss) private var dismiss

    /// The most errors to list. Without its design system, a project can have
    /// one for each use of a token.
    private static let listed = 20

    private var plan: LibraryPlan { attaching.plan }

    var body: some View {
        Form {
            Section {
                row("Folder", attaching.path)
                if !attaching.detaches, let old = plan.replaces { row("Replaces", old) }
                row("Tokens", "\(plan.tokens)")
                row("Components", plan.components.isEmpty ? "None" : plan.components.formatted())
                if !plan.collections.isEmpty { row("Modes", plan.collections.map(modeTitle).formatted()) }
                if !attaching.detaches, !plan.overrides.isEmpty {
                    row("Your project’s value is used for", plan.overrides.formatted())
                }
            } header: {
                Text(attaching.title)
            } footer: {
                note(attaching.detaches
                    ? "The project stops using these. The folder stays as it is."
                    : "The project uses the tokens, components, images and fonts in this folder. It never changes them.")
            }
            if !plan.problems.isEmpty {
                Section {
                    ForEach(Array(plan.problems.prefix(Self.listed).enumerated()), id: \.offset) { _, problem in
                        VStack(alignment: .leading, spacing: 2) {
                            Text(place(problem)).font(.ui(.body).weight(.semibold))
                            note(inModes(problem.message, problem.modes))
                        }
                        .accessibilityElement(children: .combine)
                    }
                    if plan.problems.count > Self.listed { note("And \(plan.problems.count - Self.listed) more") }
                } header: {
                    Text(counted(plan.problems.count, "New Error"))
                } footer: {
                    note("You can still \(attaching.detaches ? "detach" : "attach") it, and fix these afterwards.")
                }
            }
        }
        .formStyle(.grouped)
        .focusSection()
        .followsTextSize()
        .frame(width: TextSize.panel(480, growth: 0.6), height: plan.problems.isEmpty ? nil : 460)
        .sheetName(attaching.title)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) {
                Button(attaching.action) { if attaching.apply() { dismiss() } }.sizedButtons(prominent: true)
            }
        }
    }

    private func row(_ title: String, _ value: String) -> some View {
        LabeledContent(title) { Text(value).fixedSize(horizontal: false, vertical: true) }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.callout)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }

    /// The file, and the layer in it.
    private func place(_ d: Diagnostic) -> String {
        [d.file, d.node].compactMap { $0 }.joined(separator: ", ")
    }
}

/// The part of the design system's page about the folder it comes from.
struct LibrarySection: View {
    @ObservedObject var model: DocumentModel
    let library: DesignSystemInfo.Library?

    var body: some View {
        Section {
            if let library {
                LibraryRow(title: library.path, detail: library.about) {
                    Image(systemName: library.isMissing ? "exclamationmark.triangle" : "folder").foregroundStyle(.secondary).font(.ui(upTo: 1.5))
                }
            } else {
                Text("Use the tokens and components in another folder, so that several projects can share them.")
                    .font(.ui()).fixedSize(horizontal: false, vertical: true)
            }
            // One below another in large text, where they would not fit.
            let layout = TextSize.stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 8))
            layout {
                if let library {
                    Button(library.isMissing ? "Locate…" : "Replace…") { model.chooseLibrary() }.sizedButtons()
                    Button("Detach…") { model.detachLibrary() }.sizedButtons()
                } else {
                    Button("Attach Design System…") { model.chooseLibrary() }.sizedButtons()
                }
            }
        } header: {
            Text("Shared folder").font(.control(.subheadline).map { $0.weight(.semibold) }).accessibilityAddTraits(.isHeader)
        }
    }
}
