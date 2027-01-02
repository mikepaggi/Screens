import SwiftUI

/// The rows of the sidebar's library, in both apps: the design system, then the
/// project's components and tokens, then those it shares with other projects.
struct LibraryRows<Tag: Hashable, Header: View>: View {
    @ObservedObject var model: DocumentModel
    let query: String
    /// What the list the rows are in calls one that is picked.
    let tag: (LibraryItem) -> Tag
    let header: (String) -> Header

    var body: some View {
        if query.isEmpty, let system = model.project?.designSystem {
            Section {
                RowLabel(title: system.title, symbol: system.library?.isMissing == true ? "exclamationmark.triangle" : "swatchpalette", caption: system.source)
                    .tag(tag(.designSystem))
                    .spokenRow(system.title, system.source)
            } header: {
                header("Design System")
            }
        }
        let components = (model.project?.components ?? []).filter { matches($0.name) }
        let tokens = model.tokens.filter { matches($0.name) }
        rows(components.filter { !$0.isShared }, tokens.filter { !$0.isShared }, suffix: "")
        rows(components.filter(\.isShared), tokens.filter(\.isShared), suffix: " (shared)")
        #if !os(macOS)
        if !query.isEmpty, components.isEmpty, tokens.isEmpty { Text("No matches").foregroundStyle(.secondary) }
        #endif
    }

    @ViewBuilder private func rows(_ components: [ProjectInfo.ComponentInfo], _ tokens: [TokenInfo], suffix: String) -> some View {
        if !components.isEmpty {
            Section {
                ForEach(components) { c in
                    RowLabel(title: c.name, symbol: "square.on.square", isComponent: true).tag(tag(.component(c.id)))
                }
            } header: {
                header("Components" + suffix)
            }
        }
        ForEach(TokenGroup.make(tokens)) { group in
            Section {
                ForEach(group.tokens) { token in
                    TokenLabel(token: token)
                        #if os(macOS)
                        .accessibilityAddTraits(.isStaticText)
                        #endif
                        .tag(tag(.token(token.path)))
                        .contextMenu { Button("Copy Reference") { token.copyReference() } }
                }
            } header: {
                header(group.name + suffix)
            }
        }
    }

    private func matches(_ name: String) -> Bool {
        query.isEmpty || name.localizedCaseInsensitiveContains(query)
    }
}
