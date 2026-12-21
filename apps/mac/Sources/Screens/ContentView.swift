import SwiftUI

struct ContentView: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    @AppStorage("showInspector") private var showInspector = true
    /// True while this is the key window, so agents read the window in use.
    @Environment(\.appearsActive) private var appearsActive

    private var subtitle: String {
        guard let name = model.reply?.screen.name else { return "" }
        return model.breakpoint.map { "\(name) at \($0)" } ?? name
    }

    /// The breakpoint bar floats over the top of the canvas rather than sitting
    /// in the window toolbar, where macOS squeezed it and cut off segments.
    private var showsBreakpoints: Bool { model.reply != nil && !model.systemBreakpoints.isEmpty }

    /// Keeps a fitted screen clear of the breakpoint bar.
    private func canvasInsets(_ safe: EdgeInsets) -> EdgeInsets {
        var insets = safe
        if showsBreakpoints { insets.top += 52 }
        return insets
    }

    /// Which breakpoint the canvas shows. Modes are on the Design tab.
    private func topBars(compact: Bool) -> some View {
        BreakpointBar(model: model)
            .padding(.horizontal, 8)
    }

    var body: some View {
        NavigationSplitView {
            Sidebar(model: model, outside: model.outside)
                .navigationSplitViewColumnWidth(min: 200, ideal: 240, max: 360)
        } detail: {
            // The canvas runs edge to edge, under the glass sidebar, toolbar and
            // inspector. The safe area tells it which part is unobstructed.
            GeometryReader { geo in
                CanvasView(model: model, canvasRef: canvas, insets: canvasInsets(geo.safeAreaInsets))
                    .ignoresSafeArea()
            }
            .overlay(alignment: .top) {
                if showsBreakpoints {
                    ViewThatFits(in: .horizontal) {
                        topBars(compact: false)
                        topBars(compact: true)
                    }
                    .padding(.top, 12)
                }
            }
            .overlay(alignment: .bottom) {
                VStack(alignment: .trailing, spacing: 12) {
                    OutsideNote(outside: model.outside, model: model, canvas: canvas)
                    CanvasBottomBars(model: model, canvas: canvas)
                }
                .padding([.horizontal, .bottom], 16)
            }
            .inspector(isPresented: $showInspector) {
                Inspector(model: model)
                    .inspectorColumnWidth(min: 320, ideal: 320, max: 440)
            }
        }
        .onChange(of: appearsActive, initial: true) { _, active in
            if active { model.publishState(active: true) }
            model.outside.present = active
        }
        // The check status lives on the Checks tab now, so say when it changes.
        .onChange(of: model.checksSummary) { old, new in
            if model.reply != nil, old != new { model.announce("Checks: \(new)") }
        }
        .navigationTitle(model.project?.name ?? "Screens")
        .navigationSubtitle(subtitle)
        .toolbar {
            // Leading, beside the sidebar button: the main way to start a screen.
            ToolbarItem(placement: .navigation) {
                Button { model.creatingScreen = true } label: {
                    Label("New Screen", systemImage: "plus")
                }
                .help("New Screen (⌘N)")
                .disabled(model.project == nil)
            }
            // The id keeps this item in place when the toolbar updates. Without it,
            // SwiftUI replaces the item, which closes the popover anchored to it.
            ToolbarItem(id: "git", placement: .primaryAction) { GitToolbarButton(model: model) }
            ToolbarItem(id: "comments", placement: .primaryAction) { CommentsToolbarButton(model: model) }
            ToolbarSpacer(.fixed, placement: .primaryAction)
            ToolbarItem(placement: .primaryAction) {
                Button { showInspector.toggle() } label: {
                    Label(showInspector ? "Hide Inspector" : "Show Inspector", systemImage: "sidebar.trailing")
                }
                .help(showInspector ? "Hide Inspector" : "Show Inspector")
            }
        }
        // Back to the popover after a look, to commit or look at the next one.
        .sheet(item: $model.comparing, onDismiss: { model.showingGit = true }) { target in
            CompareSheet(model: model, path: target.path)
        }
        .sheet(item: $model.conflicts, onDismiss: { model.showingGit = true }) { conflicts in
            ConflictSheet(model: model, conflicts: conflicts)
        }
        .sheet(isPresented: $model.showingPulls) { PullRequestsSheet(model: model) }
        .sheet(isPresented: $model.creatingScreen) { NewScreenSheet(model: model) }
        .sheet(item: Binding(get: { model.componentizing.map(RenameTarget.init) }, set: { model.componentizing = $0?.id })) { target in
            CreateComponentSheet(model: model, id: target.id)
        }
        .sheet(item: Binding(get: { model.renaming.map(RenameTarget.init) }, set: { model.renaming = $0?.id })) { target in
            RenameSheet(model: model, id: target.id)
        }
        .alert(model.errorTitle, isPresented: Binding(get: { model.errorMessage != nil }, set: { if !$0 { model.errorMessage = nil } })) {
            Button("OK") { model.errorMessage = nil }
        } message: {
            Text(model.errorMessage ?? "")
        }
    }
}

/// Switches the canvas between a screen's base design and its breakpoints,
/// which come from the design system's tokens. A glass bar over the top of the
/// canvas, styled like the tool bar at the bottom, so every breakpoint the
/// screen uses always has room to show.
struct BreakpointBar: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        HStack(spacing: 2) {
            choices
            Divider().frame(height: 18).padding(.horizontal, 4)
            editMenu
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Breakpoints")
    }

    /// Base, each breakpoint, and All: one single-select group. VoiceOver
    /// reads it as a radio group; the edit menu is outside it.
    private var choices: some View {
        HStack(spacing: 2) {
            segment(.one(nil), "Base",
                    help: "Base design, \(formatted(model.currentScreen?.width ?? 0)) points wide. Every breakpoint starts from it.")
            ForEach(model.screenBreakpoints, id: \.name) { bp in
                segment(.one(bp.name), bp.name, help: help(for: bp))
            }
            Button { model.canvasBreakpoint = .all } label: {
                toolFace("All", "rectangle.split.3x1", active: model.showAll)
            }
            .disabled(model.screenBreakpoints.isEmpty)
            .help("Show the base design and every breakpoint side by side (Option-Cmd-B). Click a frame to edit it.")
        }
        .accessibilityRepresentation {
            Picker("Breakpoints", selection: $model.canvasBreakpoint) {
                Text("Base design").tag(DocumentModel.CanvasBreakpoint.one(nil))
                ForEach(model.screenBreakpoints, id: \.name) { bp in
                    Text(label(for: bp.name)).tag(DocumentModel.CanvasBreakpoint.one(bp.name))
                }
                if !model.screenBreakpoints.isEmpty {
                    Text("All breakpoints").tag(DocumentModel.CanvasBreakpoint.all)
                }
            }
            .pickerStyle(.radioGroup)
        }
    }

    private var editMenu: some View {
        Menu {
            if model.systemBreakpoints.contains(where: \.isDefault) {
                Text("Default breakpoints: the design system defines none")
            }
            if model.addableBreakpoints.isEmpty {
                Text("This screen uses every breakpoint in the design system")
            }
            ForEach(model.addableBreakpoints) { bp in
                Button("Add \(bp.name) (\(formatted(bp.minWidth)) pt and wider)") { model.addBreakpoint(bp.name) }
            }
            if let current = model.breakpoint {
                Divider()
                Button("Remove \(current) and Its Changes", role: .destructive) { model.removeBreakpoint(current) }
            }
        } label: {
            toolFace("Edit", "slider.horizontal.3", active: false, iconOnly: true)
        }
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Add or remove breakpoints from the design system")
        .accessibilityLabel("Edit breakpoints")
    }

    private func segment(_ choice: DocumentModel.CanvasBreakpoint, _ title: String, help: String) -> some View {
        Button { model.canvasBreakpoint = choice } label: {
            toolFace(title, nil, active: model.canvasBreakpoint == choice)
        }
        .help(help)
    }

    private func label(for name: String) -> String {
        model.systemBreakpoints.first { $0.name == name }.map { "\(name), \(formatted($0.minWidth)) points and wider" } ?? name
    }

    private func help(for bp: ProjectInfo.ScreenInfo.Breakpoint) -> String {
        let system = model.systemBreakpoints.first { $0.name == bp.name }
        var parts = ["\(bp.name): \(formatted(system?.minWidth ?? bp.width)) points and wider, shown at \(formatted(bp.width)) × \(formatted(bp.height))"]
        if let d = system?.description { parts.append(d) }
        return parts.joined(separator: ". ")
    }
}

/// Canvas tools, each with an icon and a label, on glass over the canvas.
/// System glass turns opaque by itself under Reduce Transparency.
struct ToolBar: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    /// Leaves out the names, for a narrow canvas. They stay as tooltips and
    /// for VoiceOver.
    var iconOnly = false
    /// The drawing tool on the bar: the last one used, the Pen to begin with.
    @AppStorage("drawingToolIsPencil") private var showsPencil = false

    var body: some View {
        HStack(spacing: 2) {
            tool(.select, "Select", "cursorarrow", key: "V")
            tool(.frame, "Frame", "rectangle.dashed", key: "F")
            tool(.text, "Text", "textformat", key: "T")
            drawingTools
            Menu {
                ForEach(model.project?.components ?? []) { c in
                    Button(c.name, systemImage: "square.on.square") { choose(.component(c.id)) }
                }
            } label: {
                toolFace(componentName ?? "Component", "square.on.square", active: componentName != nil, iconOnly: iconOnly)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .disabled(model.project?.components.isEmpty != false)
            .help(componentName.map { "Place a component: \($0)" } ?? "Place a component")
            .accessibilityLabel("Component")
            .accessibilityValue(componentName ?? "")
            Divider().frame(height: 18).padding(.horizontal, 2)
            tool(.comment, "Comment", "text.bubble", key: "C")
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Tools")
    }

    private var componentName: String? {
        guard case .component(let id) = model.tool else { return nil }
        return model.project?.components.first { $0.id == id }?.name
    }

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
                    .font(.caption2.weight(.semibold))
                    .frame(width: 20, height: 28)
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

    private func tool(_ tool: Tool, _ name: String, _ symbol: String, key: String) -> some View {
        let active = model.tool == tool
        return Button { choose(tool) } label: { toolFace(name, symbol, active: active, iconOnly: iconOnly) }
            .help("\(name) (\(key))")
            .accessibilityLabel(name)
            .accessibilityAddTraits(active ? .isSelected : [])
    }

    /// Hands the keyboard to the canvas so Return places the layer.
    private func choose(_ tool: Tool) {
        model.tool = tool
        if let view = canvas.view { view.window?.makeFirstResponder(view) }
    }
}

/// The bars along the bottom of the canvas: tools in the center, zoom in the
/// bottom-right corner. On a narrower canvas the tools slide left to make room,
/// and where the two can't fit side by side, zoom sits above the tools. When the
/// tools still don't fit, they lose their names.
private struct CanvasBottomBars: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef

    var body: some View {
        if model.reply == nil {
            ZoomControl(canvas: canvas).frame(maxWidth: .infinity, alignment: .trailing)
        } else {
            ViewThatFits(in: .horizontal) {
                beside(iconOnly: false)
                above(iconOnly: false)
                beside(iconOnly: true)
                above(iconOnly: true)
            }
        }
    }

    private func beside(iconOnly: Bool) -> some View {
        HStack(spacing: 12) {
            // Balances the zoom control, so the tools stay centered.
            // It gives way first when space runs short.
            ZoomControl(canvas: canvas).hidden()
                .frame(minWidth: 0, idealWidth: 0)
                .layoutPriority(1)
            Spacer(minLength: 0)
            ToolBar(model: model, canvas: canvas, iconOnly: iconOnly)
            Spacer(minLength: 0)
            ZoomControl(canvas: canvas)
        }
    }

    private func above(iconOnly: Bool) -> some View {
        VStack(spacing: 8) {
            ZoomControl(canvas: canvas).frame(maxWidth: .infinity, alignment: .trailing)
            ToolBar(model: model, canvas: canvas, iconOnly: iconOnly)
                // Tools wider than the canvas must not push zoom
                // under the inspector.
                .frame(minWidth: 0, maxWidth: .infinity)
        }
    }
}

/// Zoom buttons and the current level, on glass over the canvas. Its width is
/// the same at every zoom level, so the buttons stay put under the pointer.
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
                // Sized by the widest level (zoom stops at 3200%), so it also
                // follows the system text size.
                Text("3200%").hidden()
                    .overlay { Text(percent) }
                    .monospacedDigit()
                    .lineLimit(1)
                    .padding(.horizontal, 4)
                    .frame(height: 28)
                    .contentShape(.rect)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .help("Zoom level")
            .accessibilityLabel("Zoom")
            .accessibilityValue(percent)
            Button { canvas.view?.zoom(by: 1.25) } label: {
                Label("Zoom In", systemImage: "plus").frame(width: 28, height: 28).contentShape(.rect)
            }
            .help("Zoom In")
        }
        .labelStyle(.iconOnly)
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Zoom controls")
    }
}

private struct RenameTarget: Identifiable { let id: String }

/// Renames a layer from a menu. Return saves, Escape cancels.
private struct RenameSheet: View {
    @ObservedObject var model: DocumentModel
    let id: String
    @State private var name = ""
    @FocusState private var focused: Bool
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Form {
            Section("Rename Layer") {
                TextField("Name", text: $name, prompt: Text(model.reply?.screen.node(id)?.displayName ?? id))
                    .focused($focused)
                    .onSubmit(save)
                    .accessibilityHint("Leave empty to use the layer’s content as its name")
            }
        }
        .formStyle(.grouped)
        .frame(width: 320)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) { Button("Rename", action: save) }
        }
        .onAppear {
            name = model.sources[id]?["name"]?.string ?? ""
            focused = true
        }
    }

    private func save() {
        model.rename(id, to: name)
        dismiss()
    }
}

extension View {
    /// The glass behind the floating bars. Plain glass takes on the canvas
    /// color, which leaves white labels on light gray in dark mode over a white
    /// screen. The tint keeps labels readable over any canvas color.
    func canvasBarGlass() -> some View {
        glassEffect(.regular.tint(Color(nsColor: .windowBackgroundColor).opacity(0.8)).interactive(), in: .capsule)
    }
}

/// One button face in the floating glass bars over the canvas: a capsule
/// filled with the accent color when active.
func toolFace(_ name: String, _ symbol: String?, active: Bool, iconOnly: Bool = false) -> some View {
    Group {
        if let symbol, iconOnly {
            Image(systemName: symbol).accessibilityLabel(name)
        } else if let symbol {
            Label(name, systemImage: symbol).labelStyle(.titleAndIcon)
        } else {
            Text(name)
        }
    }
    .lineLimit(1)
    .fixedSize()
    .padding(.horizontal, 10)
    .frame(minWidth: 28)
    .frame(height: 28)
    .foregroundStyle(active ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
    .background(active ? AnyShapeStyle(.tint) : AnyShapeStyle(.clear), in: .capsule)
    .contentShape(.capsule)
}
