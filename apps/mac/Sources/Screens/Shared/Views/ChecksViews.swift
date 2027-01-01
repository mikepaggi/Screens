import SwiftUI

/// What the checks found on the open screen, with a row for each problem.
struct ProblemSections<Row: View>: View {
    @ObservedObject var model: DocumentModel
    @ViewBuilder let row: (Diagnostic) -> Row

    var body: some View {
        // Text can fit in one language and not in another.
        if let locale = model.viewLocale, !model.languageProblems.isEmpty {
            Section("In \(languageName(locale))") { ForEach(model.languageProblems) { row($0) } }
        }
        Section(model.reply?.screen.name ?? "Checks") {
            if let found = model.reply?.diagnostics, !found.isEmpty {
                ForEach(found) { row($0) }
            } else {
                Label("No problems", systemImage: "checkmark.seal").foregroundStyle(.secondary)
            }
        }
    }
}

/// A problem in words, with where it is.
struct DiagnosticLabel: View {
    let diagnostic: Diagnostic

    private var place: String {
        let d = diagnostic
        let places = [d.node, d.state.map { "in \(stateTitle($0))" }, d.breakpoint.map { "at \($0)" },
                      d.modes.flatMap { $0.isEmpty ? nil : "in \(modesSummary($0))" }]
        #if os(macOS)
        let all = [d.code] + places
        #else
        let all = places + [d.code]
        #endif
        return all.compactMap { $0 }.joined(separator: " · ")
    }

    var body: some View {
        #if os(macOS)
        HStack(alignment: .firstTextBaseline) {
            icon.accessibilityLabel(severity)
            words
        }
        #else
        Label { words } icon: { icon }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(severity), \(diagnostic.message)")
            .accessibilityValue(place)
        #endif
    }

    private var severity: String { diagnostic.isError ? "Error" : "Warning" }

    private var icon: some View {
        Image(systemName: diagnostic.isError ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
            .foregroundStyle(diagnostic.isError ? .red : .orange)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(diagnostic.message)
            Text(place).font(.ui(.caption1)).foregroundStyle(.secondary)
        }
    }
}
