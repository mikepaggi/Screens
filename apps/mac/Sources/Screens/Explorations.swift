import SwiftUI

/// What stands in the way of making an exploration final, from the core's
/// `promote` with `check`.
struct PromotionCheck: Decodable {
    /// The production screen it would be.
    let screen: String
    let replaces: Bool
    /// The screen it replaces was changed since this copy of it was made.
    let replacedChanged: Bool
    let ready: Bool
    let diagnostics: [Diagnostic]
}

extension DocumentModel {
    /// "Exploration of Home", or "Exploration" for an idea with no final screen.
    func explorationTitle(_ screen: ProjectInfo.ScreenInfo) -> String {
        guard let of = finalScreen(of: screen) else { return "Exploration" }
        return "Exploration of \(of.name)"
    }

    /// The same for the open screen; nil when that is a production screen.
    var openExploration: String? { currentScreen.flatMap { $0.isExploration ? explorationTitle($0) : nil } }

    /// The production screen an exploration is about.
    func finalScreen(of screen: ProjectInfo.ScreenInfo) -> ProjectInfo.ScreenInfo? {
        screen.explores.flatMap { id in project?.screens.first { $0.id == id } }
    }

    /// Copies a screen to try an idea in, and opens the copy. The core names it.
    func exploreCopy(of id: String) {
        guard let core else { return }
        do {
            let made = try core.call(["cmd": "new_screen", "area": "exploration", "from": id])
            refreshProject()
            guard let new = made["id"] as? String, let screen = project?.screen(new) else { return }
            componentID = nil
            screenID = new
            announce("Created \(screen.name), \(explorationTitle(screen).lowercasedFirst)")
        } catch {
            report(error, "Couldn’t copy the screen")
        }
    }

    /// Opens an exploration and the sheet to promote it with.
    func startPromoting(_ id: String) {
        guard project?.screen(id)?.isExploration == true else { return }
        componentID = nil
        if screenID != id { screenID = id }
        promoting = id
    }

    func checkPromotion(_ id: String, asNew: Bool) throws -> PromotionCheck? {
        try core?.call(["cmd": "promote", "screen": id, "asNew": asNew, "check": true], as: PromotionCheck.self)
    }

    /// Makes an exploration final and opens the screen it is now. Returns
    /// whether it was done.
    func promote(_ id: String, asNew: Bool) -> Bool {
        guard let core else { return false }
        do {
            let name = project?.screen(id)?.name ?? id
            let reply = try core.call(["cmd": "promote", "screen": id, "asNew": asNew])
            let target = reply["screen"] as? String ?? id
            refreshProject()
            if screenID == target { reload() } else { screenID = target }
            let replaced = reply["replaced"] as? Bool == true
            announce(replaced ? "\(project?.screen(target)?.name ?? target) now has the design of \(name)" : "\(name) is now a production screen")
            return true
        } catch {
            report(error, "Couldn’t promote the exploration")
            return false
        }
    }

    /// When the open screen is gone, such as an exploration that was promoted
    /// or undone, opens the screen it was about, or else the first one.
    func leaveMissingScreen(_ before: ProjectInfo?) {
        guard let id = screenID, let project, project.screen(id) == nil else { return }
        let explored = before?.screen(id)?.explores.flatMap(project.screen)
        screenID = (explored ?? project.allScreens.first)?.id
    }
}

extension String {
    var lowercasedFirst: String { prefix(1).lowercased() + dropFirst() }
}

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
        model.selection = error.node?.components(separatedBy: "/").first
        model.inspectorTab = .design
    }
}
