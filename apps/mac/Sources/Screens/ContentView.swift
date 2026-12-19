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
                CanvasBar(model: model, canvas: canvas) {
                    model.inspectorTab = .checks
                    showInspector = true
                }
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
