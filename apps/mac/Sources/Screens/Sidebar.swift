import SwiftUI
import UniformTypeIdentifiers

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
        .onKeyPress(.leftArrow) { fold(true) }
        .onKeyPress(.rightArrow) { fold(false) }
        .onDeleteCommand { model.deleteSelection() }
        // The Edit menu's Cut, Copy and Paste act on the selected layer.
        .onCopyCommand { clipboardItems() }
        .onCutCommand {
            defer { if let id = model.selection { model.delete(id) } }
            return clipboardItems()
        }
        .onPasteCommand(of: [.plainText]) { _ in model.paste(near: model.selection) }
        .onChange(of: model.selection) { _, id in reveal(id) }
    }

    private func clipboardItems() -> [NSItemProvider] {
        guard let id = model.selection, let json = model.layerJSON(id) else { return [] }
        return [NSItemProvider(object: json as NSString)]
    }

    /// Opens the groups around a layer picked on the canvas.
    private func reveal(_ id: String?) {
        var next = id.flatMap { model.parents[$0] }
        while let parent = next {
            collapsed.remove(parent)
            next = model.parents[parent]
        }
    }

    /// Visible layers with their depth. The list is flat because SwiftUI's
    /// outline rows linger after a group loses its last child.
    private func rows(_ screen: DocScreen) -> [(node: DocNode, depth: Int)] {
        var out: [(node: DocNode, depth: Int)] = []
        func go(_ nodes: [DocNode], _ depth: Int) {
            for n in nodes {
                out.append((n, depth))
                if !collapsed.contains(n.id) { go(n.listedChildren, depth + 1) }
            }
        }
        go(screen.children, 0)
        return out
    }

    /// Left and right arrows close and open the selected group.
    private func fold(_ close: Bool) -> KeyPress.Result {
        guard let node = model.selectedNode, !node.listedChildren.isEmpty else { return .ignored }
        if close { collapsed.insert(node.id) } else { collapsed.remove(node.id) }
        return .handled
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
                ForEach(rows(reply.screen), id: \.node.id) { row in
                    LayerRow(node: row.node, depth: row.depth, collapsed: $collapsed)
                        .tag(SidebarItem.layer(row.node.id))
                        .contextMenu { LayerActionItems(model: model, id: row.node.id) }
                }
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
    let depth: Int
    @Binding var collapsed: Set<String>

    private var isGroup: Bool { !node.listedChildren.isEmpty }
    private var isOpen: Bool { !collapsed.contains(node.id) }

    var body: some View {
        HStack(spacing: 4) {
            Button(action: toggle) {
                Image(systemName: "chevron.right")
                    .font(.caption2.bold())
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: 14, height: 20)
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .foregroundStyle(.secondary)
            .opacity(isGroup ? 1 : 0)
            .disabled(!isGroup)
            Label(node.displayName, systemImage: node.symbol).lineLimit(1)
        }
        .padding(.leading, CGFloat(depth) * 14)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(node.displayName)
        .accessibilityValue(["Level \(depth + 1)", isGroup ? (isOpen ? "expanded" : "collapsed") : nil]
            .compactMap { $0 }.joined(separator: ", "))
        .accessibilityActions {
            if isGroup { Button(isOpen ? "Collapse" : "Expand", action: toggle) }
        }
    }

    private func toggle() {
        if isOpen { collapsed.insert(node.id) } else { collapsed.remove(node.id) }
    }
}

extension DocNode {
    /// Layers inside an instance belong to its component, so they are not listed.
    var listedChildren: [DocNode] { component == nil ? children : [] }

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
