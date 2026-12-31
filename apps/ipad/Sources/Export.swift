import SwiftUI

/// Writes what is shown to a file, for the share sheet to pass on. The project
/// doesn't change.
@MainActor
final class Exporter: ObservableObject {
    struct File: Identifiable {
        let url: URL
        var id: URL { url }
    }

    /// The file being shared.
    @Published var file: File?

    func sharePNG(_ model: DocumentModel) {
        share(model.pictureName) { model.exportPNG(to: $0) }
    }

    /// The screen, or one layer with everything in it.
    func shareSVG(_ model: DocumentModel, layer: String? = nil) {
        share("\(layer ?? model.screenID ?? "screen").svg") { model.exportSVG(layer, to: $0) }
    }

    private func share(_ name: String, _ write: (URL) -> Bool) {
        // Kept until the next one, as an app that was given it can still be reading.
        let folder = FileManager.default.temporaryDirectory.appending(path: "Export")
        try? FileManager.default.removeItem(at: folder)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        // A slot's id has a slash in it.
        let url = folder.appending(path: name.replacingOccurrences(of: "/", with: "-"))
        if write(url) { file = File(url: url) }
    }
}

struct ExportMenu: View {
    @ObservedObject var model: DocumentModel
    let exporter: Exporter

    var body: some View {
        Menu { ExportItems(model: model, exporter: exporter) } label: {
            // Made like the buttons beside it, or VoiceOver gets it before them.
            HStack { Image(systemName: "square.and.arrow.up") }
        }
        .accessibilityLabel("Export")
        .disabled(model.reply == nil)
    }
}

/// In the toolbar's menu and the File menu, with the Mac app's words and key.
struct ExportItems: View {
    @ObservedObject var model: DocumentModel
    let exporter: Exporter

    var body: some View {
        Button("Export Screen as PNG…") { exporter.sharePNG(model) }
            .keyboardShortcut("e", modifiers: [.command, .shift])
            .disabled(model.reply == nil)
        Button("Export Screen as SVG…") { exporter.shareSVG(model) }
            .disabled(model.reply == nil)
        Button("Export Layer as SVG…") { exporter.shareSVG(model, layer: model.selection) }
            .disabled(model.selection == nil)
    }
}

/// The system's share sheet. SwiftUI's `ShareLink` can't be opened from a
/// shortcut, or say that a file couldn't be written.
struct ShareSheet: UIViewControllerRepresentable {
    let file: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [file], applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}
