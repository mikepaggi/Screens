import SwiftUI

struct ContentView: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    @AppStorage("showInspector") private var showInspector = true

    var body: some View {
        NavigationSplitView {
            Sidebar(model: model)
                .navigationSplitViewColumnWidth(min: 200, ideal: 240, max: 360)
        } detail: {
            // The canvas runs edge to edge, under the glass sidebar, toolbar and
            // inspector. The safe area tells it which part is unobstructed.
            GeometryReader { geo in
                CanvasView(model: model, canvasRef: canvas, insets: geo.safeAreaInsets)
                    .ignoresSafeArea()
            }
            .overlay(alignment: .bottom) {
                CanvasBar(model: model, canvas: canvas) { showInspector = true }
            }
            .inspector(isPresented: $showInspector) {
                Inspector(model: model)
                    .inspectorColumnWidth(min: 260, ideal: 300, max: 420)
            }
        }
        .navigationTitle(model.project?.name ?? "Screens")
        .navigationSubtitle(model.reply?.screen.name ?? "")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button { showInspector.toggle() } label: {
                    Label(showInspector ? "Hide Inspector" : "Show Inspector", systemImage: "sidebar.trailing")
                }
                .help(showInspector ? "Hide Inspector" : "Show Inspector")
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

/// Floating glass controls over the canvas: design system checks and zoom.
/// System glass turns opaque by itself under Reduce Transparency.
struct CanvasBar: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    let showChecks: () -> Void

    var body: some View {
        GlassEffectContainer(spacing: 8) {
            HStack(spacing: 8) {
                if model.reply != nil {
                    Button(action: showChecks) {
                        Label(summary, systemImage: symbol).symbolRenderingMode(.multicolor)
                    }
                    .buttonStyle(.glass)
                    .help("Show checks in the inspector")
                    .accessibilityHint("Shows checks in the inspector")
                }
                ZoomControl(canvas: canvas)
            }
            .controlSize(.large)
        }
        .padding(.bottom, 16)
    }

    private var symbol: String {
        if model.errors > 0 { return "xmark.octagon.fill" }
        return model.warnings > 0 ? "exclamationmark.triangle.fill" : "checkmark.seal.fill"
    }

    private var summary: String {
        var parts: [String] = []
        if model.errors > 0 { parts.append("\(model.errors) error\(model.errors == 1 ? "" : "s")") }
        if model.warnings > 0 { parts.append("\(model.warnings) warning\(model.warnings == 1 ? "" : "s")") }
        return parts.isEmpty ? "All checks pass" : parts.joined(separator: ", ")
    }
}

struct ZoomControl: View {
    @ObservedObject var canvas: CanvasRef

    private var percent: String { "\(Int((canvas.zoom * 100).rounded()))%" }

    var body: some View {
        HStack(spacing: 2) {
            Button { canvas.view?.zoom(by: 0.8) } label: {
                Label("Zoom Out", systemImage: "minus").frame(width: 28, height: 28).contentShape(.rect)
            }
            .help("Zoom Out")
            Menu {
                Button("Zoom to Fit") { canvas.view?.fit() }
                Divider()
                ForEach([50, 100, 200, 400], id: \.self) { p in
                    Button("\(p)%") { canvas.view?.setZoom(CGFloat(p) / 100) }
                }
            } label: {
                Text(percent).monospacedDigit().frame(minWidth: 44)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .accessibilityLabel("Zoom")
            .accessibilityValue(percent)
            Button { canvas.view?.zoom(by: 1.25) } label: {
                Label("Zoom In", systemImage: "plus").frame(width: 28, height: 28).contentShape(.rect)
            }
            .help("Zoom In")
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.plain)
        .padding(.horizontal, 6)
        .padding(.vertical, 2)
        .glassEffect(.regular.interactive(), in: .capsule)
    }
}
