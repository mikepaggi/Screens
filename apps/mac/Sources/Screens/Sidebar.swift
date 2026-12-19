import SwiftUI

/// What a sidebar row stands for. One selection type keeps SwiftUI from
/// mistaking a layer or component row for a screen.
enum SidebarItem: Hashable {
    case screen(String)
    case layer(String)
    case component(String)
}

struct Sidebar: View {
    enum Tab: String, CaseIterable, Identifiable {
        case layers = "Layers", library = "Library"
        var id: Self { self }
    }

    @ObservedObject var model: DocumentModel
    @State private var tab = Tab.layers
    @State private var collapsed: Set<String> = []
    @State private var query = ""

    private var selection: Binding<SidebarItem?> {
        Binding(
            get: {
                if let c = model.componentID { return .component(c) }
                if let l = model.selection { return .layer(l) }
                return model.screenID.map(SidebarItem.screen)
            },
            set: { item in
                switch item {
                case .screen(let id)?:
                    model.componentID = nil
                    model.selection = nil
                    model.screenID = id
                case .layer(let id)?:
                    model.componentID = nil
                    model.selection = id
                case .component(let id)?:
                    model.selection = nil
                    model.componentID = id
                    model.inspectorTab = .design
                case nil:
                    model.selection = nil
                    model.componentID = nil
                }
            })
    }

    var body: some View {
        List(selection: selection) {
            switch tab {
            case .layers: layers
            case .library: library
            }
        }
        .listStyle(.sidebar)
        .safeAreaBar(edge: .top) {
            VStack(spacing: 8) {
                Picker("Sidebar", selection: $tab) {
                    ForEach(Tab.allCases) { Text($0.rawValue).tag($0) }
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                if tab == .library { SearchField(prompt: "Filter library", text: $query) }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 8)
        }
        .onChange(of: model.selection) { _, id in reveal(id) }
    }

    /// Opens the groups around a layer picked on the canvas.
    private func reveal(_ id: String?) {
        var next = id.flatMap { model.parents[$0] }
        while let parent = next {
            collapsed.remove(parent)
            next = model.parents[parent]
        }
    }

    @ViewBuilder private var layers: some View {
        Section("Screens") {
            ForEach(model.project?.screens ?? []) { screen in
                Label(screen.name, systemImage: "iphone")
                    .tag(SidebarItem.screen(screen.id))
                    .accessibilityHint("\(Int(screen.width)) by \(Int(screen.height)) points")
            }
        }
        if let reply = model.reply {
            Section("Layers") {
                ForEach(reply.screen.children, id: \.id) { LayerRow(node: $0, collapsed: $collapsed) }
            }
        }
    }

    @ViewBuilder private var library: some View {
        let components = (model.project?.components ?? []).filter { matches($0.name) }
        if !components.isEmpty {
            Section("Components") {
                ForEach(components) { c in
                    Label(c.name, systemImage: "square.on.square").tag(SidebarItem.component(c.id))
                }
            }
        }
        ForEach(TokenGroup.make(model.tokens.filter { matches($0.path) })) { group in
            Section(group.name) {
                ForEach(group.tokens) { token in
                    TokenLabel(token: token)
                        .contextMenu {
                            Button("Copy Reference") {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(token.reference, forType: .string)
                            }
                        }
                }
            }
        }
    }

    private func matches(_ name: String) -> Bool {
        query.isEmpty || name.localizedCaseInsensitiveContains(query)
    }
}

private struct LayerRow: View {
    let node: DocNode
    @Binding var collapsed: Set<String>

    /// Layers inside an instance belong to its component, so they are not listed.
    private var children: [DocNode] { node.component == nil ? node.children : [] }

    var body: some View {
        if children.isEmpty {
            label.tag(SidebarItem.layer(node.id))
        } else {
            DisclosureGroup(isExpanded: Binding(
                get: { !collapsed.contains(node.id) },
                set: { if $0 { collapsed.remove(node.id) } else { collapsed.insert(node.id) } }
            )) {
                ForEach(children, id: \.id) { LayerRow(node: $0, collapsed: $collapsed) }
            } label: { label }
            .tag(SidebarItem.layer(node.id))
        }
    }

    private var label: some View {
        Label(node.displayName, systemImage: node.symbol)
            .lineLimit(1)
    }
}

extension DocNode {
    var symbol: String {
        if component != nil { return "square.on.square" }
        switch kind {
        case "frame": return "rectangle.dashed"
        case "text": return "textformat"
        case "image": return "photo"
        case "ellipse": return "circle"
        default: return "rectangle"
        }
    }
}
