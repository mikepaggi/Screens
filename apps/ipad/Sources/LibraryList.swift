import SwiftUI

/// The sidebar's library: the design system, and its components and tokens. What is
/// picked shows in place of the canvas.
struct LibraryList: View {
    @ObservedObject var model: DocumentModel
    @State private var query = ""

    private var selection: Binding<LibraryItem?> {
        Binding { model.libraryItem } set: { item in
            guard let item else { return }
            model.selection = nil
            model.libraryItem = item
            model.inspectorTab = .design
        }
    }

    var body: some View {
        FilterField(prompt: "Filter library", text: $query)
            .padding(.horizontal, 16).padding(.bottom, 8)
        List(selection: selection) {
            LibraryRows(model: model, query: query, tag: { $0 }, header: ListHeading.init)
        }
        .listStyle(.sidebar)
        .accessibilityLabel("Library")
    }
}
