import SwiftUI

struct ContentView: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        NavigationSplitView {
            Sidebar(model: model)
                .navigationSplitViewColumnWidth(min: 180, ideal: 220)
        } content: {
            CanvasView(model: model, canvasRef: canvas)
                .accessibilityLabel("Canvas")
                .navigationSplitViewColumnWidth(min: 400, ideal: 700)
                .overlay(alignment: .bottom) { StatusBar(model: model) }
        } detail: {
            Inspector(model: model)
                .navigationSplitViewColumnWidth(min: 260, ideal: 300)
        }
        .navigationTitle(model.project?.name ?? "Screens")
        .navigationSubtitle(model.reply?.screen.name ?? "")
        .toolbar {
            ToolbarItemGroup {
                Button { canvas.view?.zoom(by: 0.8) } label: { Label("Zoom Out", systemImage: "minus.magnifyingglass") }
                Button { canvas.view?.fit() } label: { Label("Zoom to Fit", systemImage: "arrow.up.left.and.down.right.magnifyingglass") }
                Button { canvas.view?.zoom(by: 1.25) } label: { Label("Zoom In", systemImage: "plus.magnifyingglass") }
            }
        }
        .alert("Screens", isPresented: Binding(get: { model.errorMessage != nil }, set: { if !$0 { model.errorMessage = nil } })) {
            Button("OK") { model.errorMessage = nil }
        } message: {
            Text(model.errorMessage ?? "")
        }
    }
}

/// What a sidebar row stands for. One selection type keeps SwiftUI from
/// mistaking a layer or component row for a screen.
enum SidebarItem: Hashable {
    case screen(String)
    case layer(String)
    case component(String)
}

struct Sidebar: View {
    @ObservedObject var model: DocumentModel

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
                case nil:
                    model.selection = nil
                    model.componentID = nil
                }
            })
    }

    var body: some View {
        List(selection: selection) {
            Section("Screens") {
                ForEach(model.project?.screens ?? []) { screen in
                    Label(screen.name, systemImage: "iphone")
                        .tag(SidebarItem.screen(screen.id))
                        .accessibilityHint("\(Int(screen.width)) by \(Int(screen.height)) points")
                }
            }
            if let reply = model.reply {
                Section("Layers") {
                    ForEach(reply.screen.flattened().filter { !$0.0.id.contains("/") }, id: \.0.id) { node, depth in
                        Label(node.displayName, systemImage: icon(for: node))
                            .padding(.leading, CGFloat(depth) * 12)
                            .tag(SidebarItem.layer(node.id))
                    }
                }
            }
            if let components = model.project?.components, !components.isEmpty {
                Section("Components") {
                    ForEach(components) { c in
                        Label(c.name, systemImage: "square.on.square")
                            .tag(SidebarItem.component(c.id))
                    }
                }
            }
        }
        .listStyle(.sidebar)
    }

    private func icon(for node: DocNode) -> String {
        if node.component != nil { return "square.on.square" }
        switch node.kind {
        case "frame": return "rectangle.dashed"
        case "text": return "textformat"
        case "image": return "photo"
        case "ellipse": return "circle"
        default: return "rectangle"
        }
    }
}

struct StatusBar: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        HStack(spacing: 12) {
            if model.errors > 0 {
                Label("\(model.errors) error\(model.errors == 1 ? "" : "s")", systemImage: "xmark.octagon.fill")
                    .foregroundStyle(.red)
            }
            if model.warnings > 0 {
                Label("\(model.warnings) warning\(model.warnings == 1 ? "" : "s")", systemImage: "exclamationmark.triangle.fill")
                    .foregroundStyle(.orange)
            }
            if model.errors == 0 && model.warnings == 0 && model.reply != nil {
                Label("Passes design system and accessibility checks", systemImage: "checkmark.seal.fill")
                    .foregroundStyle(.green)
            }
        }
        .font(.callout)
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(.regularMaterial, in: Capsule())
        .padding(.bottom, 12)
        .accessibilityElement(children: .combine)
    }
}
