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
                if model.reply != nil { ToolBar(model: model, canvas: canvas).padding(.bottom, 16) }
            }
            .inspector(isPresented: $showInspector) {
                Inspector(model: model)
                    .inspectorColumnWidth(min: 320, ideal: 320, max: 440)
            }
        }
        .navigationTitle(model.project?.name ?? "Screens")
        .navigationSubtitle(model.reply?.screen.name ?? "")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                if model.reply != nil {
                    ChecksButton(model: model) {
                        model.inspectorTab = .checks
                        showInspector = true
                    }
                }
            }
            ToolbarSpacer(.fixed, placement: .primaryAction)
            ToolbarItem(placement: .primaryAction) { ZoomControl(canvas: canvas) }
            ToolbarSpacer(.fixed, placement: .primaryAction)
            ToolbarItem(placement: .primaryAction) {
                Button { showInspector.toggle() } label: {
                    Label(showInspector ? "Hide Inspector" : "Show Inspector", systemImage: "sidebar.trailing")
                }
                .help(showInspector ? "Hide Inspector" : "Show Inspector")
            }
        }
        .alert(model.errorTitle, isPresented: Binding(get: { model.errorMessage != nil }, set: { if !$0 { model.errorMessage = nil } })) {
            Button("OK") { model.errorMessage = nil }
        } message: {
            Text(model.errorMessage ?? "")
        }
    }
}

/// Design system and accessibility results for the open screen.
struct ChecksButton: View {
    @ObservedObject var model: DocumentModel
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Label(summary, systemImage: symbol)
                .labelStyle(.titleAndIcon)
                .symbolRenderingMode(.multicolor)
        }
        .help("Show checks in the inspector")
        .accessibilityHint("Shows checks in the inspector")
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

/// Canvas tools, each with an icon and a label, on glass over the canvas.
/// System glass turns opaque by itself under Reduce Transparency.
struct ToolBar: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef

    var body: some View {
        HStack(spacing: 2) {
            tool(.select, "Select", "cursorarrow", key: "V")
            tool(.frame, "Frame", "rectangle.dashed", key: "F")
            tool(.text, "Text", "textformat", key: "T")
            Menu {
                ForEach(model.project?.components ?? []) { c in
                    Button(c.name, systemImage: "square.on.square") { choose(.component(c.id)) }
                }
            } label: {
                face(componentName ?? "Component", "square.on.square", active: componentName != nil)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(model.project?.components.isEmpty != false)
            .help("Place a component")
            .accessibilityLabel("Component")
            .accessibilityValue(componentName ?? "")
        }
        .buttonStyle(.plain)
        .padding(4)
        .glassEffect(.regular.interactive(), in: .capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Tools")
    }

    private var componentName: String? {
        guard case .component(let id) = model.tool else { return nil }
        return model.project?.components.first { $0.id == id }?.name
    }

    private func tool(_ tool: Tool, _ name: String, _ symbol: String, key: String) -> some View {
        let active = model.tool == tool
        return Button { choose(tool) } label: { face(name, symbol, active: active) }
            .help("\(name) (\(key))")
            .accessibilityLabel(name)
            .accessibilityAddTraits(active ? .isSelected : [])
    }

    private func face(_ name: String, _ symbol: String, active: Bool) -> some View {
        Label(name, systemImage: symbol)
            .labelStyle(.titleAndIcon)
            .lineLimit(1)
            .fixedSize()
            .padding(.horizontal, 10)
            .frame(height: 28)
            .foregroundStyle(active ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
            .background(active ? AnyShapeStyle(.tint) : AnyShapeStyle(.clear), in: .capsule)
            .contentShape(.capsule)
    }

    /// Hands the keyboard to the canvas so Return places the layer.
    private func choose(_ tool: Tool) {
        model.tool = tool
        if let view = canvas.view { view.window?.makeFirstResponder(view) }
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
        .padding(.horizontal, 4)
    }
}
