import SwiftUI

/// An agent that Screens knows how to connect to; `HarnessInfo` in the core.
struct AgentInfo: Decodable, Identifiable, Sendable {
    let id: String
    let name: String
    /// Whether there is a setup a team can commit.
    let team: Bool
}

/// How to connect one agent to the project; `AgentSetup` in the core, which
/// writes all of its text.
struct AgentSetup: Decodable, Sendable {
    struct Step: Decodable, Sendable {
        enum Kind: String, Decodable { case command, file }
        let kind: Kind
        let intro: String
        /// What to paste.
        let text: String

        /// What the Copy button calls it.
        var noun: String { kind == .command ? "Command" : "JSON" }
    }

    let steps: [Step]
    let notes: [String]
    let docs: String
}

/// File > Connect an Agent: what to run, or to put in which file, so that an
/// agent can work on the open project. It only shows and copies.
struct ConnectAgentSheet: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.dismiss) private var dismiss
    @State private var agents: [AgentInfo] = []
    @AppStorage("connectAgent") private var chosen = "claude-code"
    @State private var forTeam = false
    @State private var setup: Result<AgentSetup, any Error>?
    /// The step that was copied last.
    @State private var copied: Int?

    private struct Wanted: Equatable {
        let agent: String
        let team: Bool
    }

    /// The agent shown: the first one, if the one from last time is gone.
    private var agent: AgentInfo? { agents.first { $0.id == chosen } ?? agents.first }
    private var wanted: Wanted? { agent.map { Wanted(agent: $0.id, team: forTeam && $0.team) } }

    var body: some View {
        Form {
            Section {
                SizedPicker("Agent", selection: Binding(get: { agent?.id ?? "" }, set: { chosen = $0 }), value: agent?.name ?? "") {
                    ForEach(agents) { Text($0.name).tag($0.id) }
                }
                if agent?.team == true {
                    Toggle("Setup for a team to commit", isOn: $forTeam)
                }
            } header: {
                Text("Connect an Agent")
            }
            switch setup {
            case .success(let setup):
                ForEach(Array(setup.steps.enumerated()), id: \.offset) { i, step in section(step, i) }
                Section {
                    ForEach(setup.notes, id: \.self) { line($0) }
                    if let url = URL(string: setup.docs) {
                        Link("What to Expect", destination: url)
                            .help("Opens this agent’s part of the documentation in your browser")
                    }
                }
            case .failure(let error):
                Section { line(error.localizedDescription) }
            case nil:
                EmptyView()
            }
        }
        .formStyle(.grouped)
        .focusSection()
        .followsTextSize()
        .frame(width: TextSize.panel(560, growth: 0.6), height: 480)
        .sheetName("Connect an Agent")
        .toolbar {
            ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() }.sizedButtons(prominent: true) }
        }
        .onExitCommand { dismiss() }
        .task { await list() }
        .task(id: wanted) { await load() }
    }

    private func section(_ step: AgentSetup.Step, _ index: Int) -> some View {
        Section {
            line(step.intro)
            Text(step.text)
                .font(.ui(.body).monospaced())
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: 8) {
                Button("Copy \(step.noun)") { copy(step, index) }.sizedButtons()
                if copied == index {
                    Label("Copied", systemImage: "checkmark").font(.ui(.callout)).foregroundStyle(.secondary)
                }
            }
        }
    }

    private func line(_ text: String) -> some View {
        Text(text).font(.ui()).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
    }

    private func copy(_ step: AgentSetup.Step, _ index: Int) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(step.text, forType: .string)
        copied = index
        model.announce("Copied the \(step.noun == "JSON" ? "JSON" : "command")")
    }

    private struct Agents: Decodable, Sendable { let agents: [AgentInfo] }

    private func list() async {
        guard let root = model.core?.root else { return }
        do {
            agents = try await Core.remoteCall("agents", at: root, as: Agents.self).agents
        } catch {
            setup = .failure(error)
        }
    }

    /// In the background, as finding the repository for a team's file waits for git.
    private func load() async {
        guard let wanted, let root = model.core?.root else { return }
        let found: Result<AgentSetup, any Error>
        do {
            found = .success(try await Core.remoteCall("agent_setup", ["agent": wanted.agent, "team": wanted.team], at: root, as: AgentSetup.self))
        } catch {
            found = .failure(error)
        }
        // Another one was picked in the meantime.
        if Task.isCancelled { return }
        copied = nil
        setup = found
    }
}
