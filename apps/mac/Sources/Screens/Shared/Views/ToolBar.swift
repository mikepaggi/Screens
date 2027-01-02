import SwiftUI

// Choosing what a click, tap or drag on the canvas does: the bar over it and the
// items of the Layer menu. The same in both apps, but larger on iPad, for fingers.

/// Canvas tools as icons on glass over the canvas. On the Mac, names and shortcuts
/// are tooltips, and components are placed from the Layer menu. The iPad app has a
/// menu for those here, and its Comment button in the toolbar. VoiceOver reads the names.
/// System glass turns opaque by itself under Reduce Transparency.
struct ToolBar<Holder: CanvasHolder>: View {
    @ObservedObject var model: DocumentModel
    let canvas: Holder
    #if os(macOS)
    /// The drawing tool on the bar: the last one used, the Pen to begin with.
    @AppStorage("drawingToolIsPencil") private var showsPencil = false
    #endif

    var body: some View {
        #if os(macOS)
        HStack(spacing: 2) {
            tool(.select, "Select", "cursorarrow", key: "V")
            tool(.frame, "Frame", "rectangle.dashed", key: "F")
            drawingTools
            tool(.text, "Text", "textformat", key: "T")
            tool(.comment, "Comment", "text.bubble", key: "C")
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Tools")
        #else
        HStack(spacing: 0) {
            tool(.select, "Select", "cursorarrow", key: "V")
            tool(.frame, "Frame", "rectangle.dashed", key: "F")
            tool(.text, "Text", "textformat", key: "T")
            components
        }
        .foregroundStyle(.primary)
        .padding(.horizontal, 6)
        .glassEffect(.regular, in: .capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Tools")
        #endif
    }

    #if os(macOS)
    /// The Pen and Pencil share a place on the bar: the button uses the one
    /// shown, and the arrow beside it switches to the other.
    private var drawingTools: some View {
        HStack(spacing: 0) {
            if showsPencil {
                tool(.pencil, "Pencil", "scribble.variable", key: "Shift-P")
            } else {
                tool(.pen, "Pen", "pencil.tip", key: "P")
            }
            Menu {
                drawingItem(.pen, "Pen (P)", "pencil.tip")
                drawingItem(.pencil, "Pencil (Shift-P)", "scribble.variable")
            } label: {
                Image(systemName: "chevron.down")
                    .font(.ui(.caption2, upTo: barScale).weight(.semibold))
                    .frame(width: TextSize.scaled(20, upTo: barScale), height: TextSize.scaled(28, upTo: barScale))
                    .contentShape(.rect)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .help("Choose a drawing tool")
            .accessibilityLabel("Drawing tool")
            .accessibilityValue(showsPencil ? "Pencil" : "Pen")
        }
        // Shortcuts and the Layer menu change what the bar shows too.
        .onChange(of: model.tool) { _, tool in
            if tool == .pen || tool == .pencil { showsPencil = tool == .pencil }
        }
    }

    /// A toggle for its checkmark. Choosing the one shown uses it as well.
    private func drawingItem(_ tool: Tool, _ title: String, _ symbol: String) -> some View {
        Toggle(title, systemImage: symbol, isOn: Binding(
            get: { showsPencil == (tool == .pencil) },
            set: { _ in choose(tool) }
        ))
    }
    #else
    private var components: some View {
        let chosen: String? = if case .component(let id) = model.tool { id } else { nil }
        return Menu {
            ForEach(model.project?.components ?? []) { c in Button(c.name) { choose(.component(c.id)) } }
        } label: {
            face("Component", "puzzlepiece", active: chosen != nil)
        }
        .accessibilityValue(model.project?.components.first { $0.id == chosen }?.name ?? "")
        .disabled(model.project?.components.isEmpty != false)
    }

    private func face(_ name: String, _ symbol: String, active: Bool) -> some View {
        barLabel(name, symbol)
            .foregroundStyle(active ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
            .background(active ? AnyShapeStyle(.tint) : AnyShapeStyle(.clear), in: .capsule)
    }
    #endif

    private func tool(_ tool: Tool, _ name: String, _ symbol: String, key: String) -> some View {
        let active = model.tool == tool
        return Button { choose(tool) } label: {
            #if os(macOS)
            toolFace(name, symbol, active: active, iconOnly: true)
            #else
            face(name, symbol, active: active)
            #endif
        }
        #if os(macOS)
        .help("\(name) (\(key))")
        #endif
        .accessibilityLabel(name)
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    /// Hands the keyboard to the canvas so Return places the layer.
    private func choose(_ tool: Tool) {
        model.tool = tool
        canvas.view?.takeKeyboard()
    }
}

/// The same in the Layer menu.
struct ToolCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Button("Select Tool") { model.tool = .select }
        Button("Frame Tool") { model.tool = .frame }
        Button("Text Tool") { model.tool = .text }
        #if os(macOS)
        Button("Pen Tool") { model.tool = .pen }
        Button("Pencil Tool") { model.tool = .pencil }
        #endif
        Menu("Component Tool") {
            ForEach(model.project?.components ?? []) { c in
                Button(c.name) { model.tool = .component(c.id) }
            }
        }
        Button("Place Layer") { model.place() }
            #if os(macOS)
            .keyboardShortcut(.return)
            .disabled(model.tool == .select)
            #else
            .disabled(!model.tool.addsLayer)
            #endif
    }
}
