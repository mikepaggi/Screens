import SwiftUI

// What the pages of a component, a token and the design system have in common, in
// both apps. They are shown in place of the canvas while one is picked in the library.

/// The name of what is shown from the library, a line about it, and the way
/// back to the screen.
struct LibraryHeader<Icon: View>: View {
    @ObservedObject var model: DocumentModel
    let title: String
    let detail: String
    @ViewBuilder let icon: Icon
    @TextStacks private var stacks

    var body: some View {
        // The button goes below in large text, where it would squeeze the name.
        let layout = stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            VStack(alignment: .leading, spacing: 2) {
                Label { Text(title) } icon: { icon }
                    .font(.ui(.headline))
                Text(detail).font(.ui(.subheadline)).foregroundStyle(.secondary)
            }
            .lineLimit(stacks ? 3 : 1)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(title), \(detail.lowercasedFirst)")
            .accessibilityAddTraits(.isHeader)
            if !stacks { Spacer(minLength: 0) }
            if let screen = model.reply?.screen.name {
                Button("Back to \(screen)") { model.closeLibraryItem() }
                    .sizedButtons()
                    .lineLimit(1)
                    .help("Show the screen that was open (Escape)")
                    #if !os(macOS)
                    .keyboardShortcut(.cancelAction)
                    #endif
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
    }
}

/// A row of the lists below: its words, and what is beside them.
struct LibraryRow<Icon: View>: View {
    let title: String
    var detail: String?
    var trailing: String?
    /// What VoiceOver says for the title, when that needs the heading.
    var spoken: String?
    /// Whether it leads somewhere, which iPad shows with an arrow.
    var opens = false
    @ViewBuilder let icon: Icon
    @TextStacks private var stacks

    var body: some View {
        // Large text puts the value below, where it has room.
        let layout = stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 1)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            icon
            layout {
                VStack(alignment: .leading, spacing: 1) {
                    Text(title).font(.ui())
                    if let detail { Text(detail).font(.ui(.caption1)).foregroundStyle(.secondary) }
                }
                if !stacks { Spacer(minLength: 0) }
                if let trailing {
                    Text(trailing).font(.ui()).monospacedDigit().foregroundStyle(.secondary)
                        .multilineTextAlignment(stacks ? .leading : .trailing)
                }
            }
            #if !os(macOS)
            if opens {
                if stacks { Spacer(minLength: 0) }
                Image(systemName: "chevron.right").imageScale(.small).foregroundStyle(.secondary)
            }
            #endif
        }
        .spokenRow(spoken ?? title, trailing, detail)
    }
}

/// A heading in the lists of those pages.
@MainActor func listHeading(_ title: String) -> some View {
    Text(title).font(.control(.subheadline).map { $0.weight(.semibold) }).accessibilityAddTraits(.isHeader)
}

extension View {
    /// A page that the library shows in place of the canvas. Escape goes back to
    /// the screen; on iPad that is the key of the header's button.
    func libraryPage(_ model: DocumentModel, name: String) -> some View {
        #if os(macOS)
        followsTextSize()
            .background(Color(nsColor: .windowBackgroundColor), ignoresSafeAreaEdges: .all)
            .onExitCommand { model.closeLibraryItem() }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(name)
        #else
        background(Color(.systemBackground), ignoresSafeAreaEdges: .all)
            .accessibilityElement(children: .contain)
            .accessibilityLabel(name)
        #endif
    }
}

extension View {
    /// The lists of those pages. Other styles on iPad fill the picked row with the accent
    /// color, where the smaller text and the symbols are hard to see.
    func libraryList() -> some View {
        #if os(macOS)
        listStyle(.inset)
        #else
        listStyle(.sidebar).scrollContentBackground(.hidden)
        #endif
    }
}

/// How VoiceOver's hint says to open a row.
#if os(macOS)
let opensHint = "Press Return to open it"
#else
let opensHint = "Opens it"
#endif
