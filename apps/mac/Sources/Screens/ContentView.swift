import SwiftUI

struct ContentView: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    @AppStorage("showInspector") private var showInspector = true
    /// True while this is the key window, so agents read the window in use.
    @Environment(\.appearsActive) private var appearsActive

    /// How tall the bars over the bottom of the canvas are. They are larger
    /// with large text, and in two rows when the canvas is narrow.
    @State private var bottomBars: CGFloat = 36
    /// How tall the bars over the top of the canvas are, in one row or two.
    @State private var topBarsHeight: CGFloat = 0
    /// How tall the platform strip above them is.
    @State private var strip: CGFloat = 0

    private var subtitle: String {
        if model.showsAllScreensOnly { return model.viewLocale.map { "All screens, \(languageName($0))" } ?? "All screens" }
        guard var name = model.libraryTitle ?? model.currentScreen.map(model.platformScreenTitle) ?? model.reply?.screen.name else { return "" }
        if !model.showsLibraryItem, let of = model.openExploration { name += ", \(of.lowercasedFirst)" }
        let breakpoint = !model.showsLibraryItem ? model.breakpoint : nil
        if !model.showsLibraryItem, let state = model.state { name += ", \(stateTitle(state)) state" }
        let place = breakpoint.map { "\(name) at \($0)" } ?? name
        return model.viewLocale.map { "\(place), \(languageName($0))" } ?? place
    }

    /// The state and breakpoint bars float over the top of the canvas rather than
    /// sitting in the window toolbar, where macOS squeezed them and cut off segments.
    private var showsTopBars: Bool { model.reply != nil && !model.showsLibraryItem && !model.showAllScreens }

    /// Keeps a fitted screen clear of the bars.
    private func canvasInsets(_ safe: EdgeInsets) -> EdgeInsets {
        var insets = safe
        // One row of bars fits below a fitted screen as it is.
        insets.bottom += max(0, bottomBars - 36)
        if showsStrip { insets.bottom += strip + 12 }
        if showsTopBars { insets.top += max(topBarsHeight, TextSize.scaled(28, upTo: barScale) + 8) + 16 }
        return insets
    }

    private var showsStrip: Bool { showsTopBars && model.showsStrip }

    /// Which state, breakpoint and platform the canvas shows. Modes are on the
    /// Design tab. Breakpoints are a menu beside platforms, as one bar of
    /// choices is enough to look through.
    private func topBars(compact: Bool) -> some View {
        HStack(spacing: 8) {
            StateBar(model: model)
            if !model.systemBreakpoints.isEmpty { BreakpointBar(model: model, compact: compact || !model.platforms.isEmpty) }
            if !model.platforms.isEmpty { PlatformBar(model: model, compact: compact) }
        }
        .padding(.horizontal, 8)
    }

    /// Platforms go below the rest where even menus don't fit beside each other,
    /// with large text in a small window.
    private var topBarsInRows: some View {
        VStack(spacing: 8) {
            HStack(spacing: 8) {
                StateBar(model: model)
                if !model.systemBreakpoints.isEmpty { BreakpointBar(model: model, compact: true) }
            }
            PlatformBar(model: model, compact: true)
        }
        .padding(.horizontal, 8)
    }

    @ViewBuilder private var openingNote: some View {
        if let name = model.openingName {
            HStack(spacing: 12) {
                ProgressView().controlSize(TextSize.control(.small)).accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    Text("Opening “\(name)”…").font(.ui(.headline))
                    Text("Its files may have to be downloaded first.").font(.ui(.callout)).foregroundStyle(.secondary)
                }
                .accessibilityElement(children: .combine)
                Button("Cancel") { model.cancelOpening() }.sizedButtons()
            }
            .fixedSize(horizontal: false, vertical: true)
            .padding(14)
            .followsTextSize()
            .background(Color(nsColor: .windowBackgroundColor).opacity(0.92), in: .rect(cornerRadius: 20))
            .glassEffect(.regular, in: .rect(cornerRadius: 20))
            .frame(maxWidth: .infinity)
            .padding(.horizontal, 16)
        }
    }

    private var project: some View {
        NavigationSplitView {
            Sidebar(model: model, outside: model.outside)
                .navigationSplitViewColumnWidth(min: TextSize.panel(200, growth: 0.4), ideal: TextSize.panel(240), max: TextSize.panel(360, growth: 1))
        } detail: {
            // The canvas runs edge to edge, under the glass sidebar, toolbar and
            // inspector. The safe area tells it which part is unobstructed.
            GeometryReader { geo in
                CanvasView(model: model, canvasRef: canvas, insets: canvasInsets(geo.safeAreaInsets))
                    .ignoresSafeArea()
            }
            .overlay { CanvasFocusRing(canvas: canvas) }
            .overlay {
                if let component = model.selectedComponent {
                    ComponentView(model: model, component: component, canvas: canvas).id(component.id)
                } else if let token = model.selectedToken {
                    TokenView(model: model, token: token, canvas: canvas).id(token.path)
                } else if model.libraryItem == .designSystem, let system = model.project?.designSystem {
                    DesignSystemView(model: model, system: system)
                }
            }
            .overlay(alignment: .top) {
                if showsTopBars {
                    ViewThatFits(in: .horizontal) {
                        topBars(compact: false)
                        topBars(compact: true)
                        if !model.platforms.isEmpty { topBarsInRows }
                    }
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { topBarsHeight = $0 }
                    .padding(.top, 12)
                }
            }
            .overlay(alignment: .bottom) {
                VStack(alignment: .trailing, spacing: 12) {
                    if model.core != nil { openingNote }
                    OutsideNote(outside: model.outside, model: model, canvas: canvas)
                    if showsStrip {
                        PlatformStrip(model: model)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { strip = $0 }
                            .frame(maxWidth: .infinity)
                    }
                    if !model.showsLibraryItem {
                        CanvasBottomBars(model: model, canvas: canvas)
                            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { bottomBars = $0 }
                    }
                }
                .padding([.horizontal, .bottom], 16)
            }
            .overlay { if model.core == nil { openingNote } }
            .inspector(isPresented: $showInspector) {
                Inspector(model: model)
                    // In the largest text, the panels and the tools just fit the
                    // smallest window. macOS 26 needs 8 points more than 27.
                    .inspectorColumnWidth(min: TextSize.panel(320, growth: 0.32), ideal: TextSize.panel(320, growth: 0.32), max: TextSize.panel(440, growth: 1))
            }
        }
        .onChange(of: appearsActive, initial: true) { _, active in
            if active { model.publishState(active: true) }
            model.outside.present = active
        }
        // The check status lives on the Checks tab now, so say when it changes.
        .onChange(of: model.checksSummary) { old, new in
            if model.reply != nil, old != new { model.announce("Checks: \(new)", follows: true) }
        }
        .navigationTitle(model.project?.name ?? "Screens")
        .navigationSubtitle(subtitle)
        .toolbar {
            if model.reply != nil, !model.showsAllScreensOnly {
                ToolbarItem(id: "back", placement: .navigation) {
                    Button {
                        model.backToAllScreens()
                        // The button goes away, so the keyboard moves on to the screens.
                        if let view = canvas.view { view.window?.makeFirstResponder(view) }
                    } label: {
                        Label("Back to All Screens", systemImage: "chevron.backward")
                    }
                    .help("Back to All Screens (⌃⌘A)")
                }
            }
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
    }

    var body: some View {
        Group {
            if model.welcoming { WelcomeView(model: model) } else { project }
        }
        .sheet(item: $model.newProject) { NewProjectSheet(model: model, setup: $0) }
        // Back to the popover after a look, to commit or look at the next one.
        .sheet(item: $model.comparing, onDismiss: { model.showingGit = true }) { target in
            CompareSheet(model: model, path: target.path)
        }
        .sheet(item: $model.conflicts, onDismiss: { model.showingGit = true }) { conflicts in
            ConflictSheet(model: model, conflicts: conflicts)
        }
        .sheet(item: $model.choosingRepository, onDismiss: { model.repositorySheetClosed() }) { around in
            RepositorySheet(model: model, around: around)
        }
        .sheet(isPresented: $model.showingPulls) { PullRequestsSheet(model: model) }
        .sheet(item: $model.addingPlatform) { AddPlatformSheet(adding: $0) }
        .sheet(item: $model.attachingLibrary) { AttachLibrarySheet(attaching: $0) }
        .sheet(isPresented: $model.connectingAgent) { ConnectAgentSheet(model: model) }
        .sheet(isPresented: $model.importingScreens) { ImportScreensSheet(model: model) }
        .sheet(isPresented: $model.creatingScreen) { NewScreenSheet(model: model) }
        .sheet(item: $model.stateSheet) { StateSheetView(model: model, sheet: $0) }
        .sheet(item: $model.sectionSheet) { target in SectionSheet(model: model, target: target) }
        .sheet(item: Binding(get: { model.promoting.map(RenameTarget.init) }, set: { model.promoting = $0?.id })) { target in
            PromoteSheet(model: model, id: target.id)
        }
        .sheet(item: Binding(get: { model.componentizing.map(RenameTarget.init) }, set: { model.componentizing = $0?.id })) { target in
            CreateComponentSheet(model: model, id: target.id)
        }
        .sheet(item: Binding(get: { model.renaming.map(RenameTarget.init) }, set: { model.renaming = $0?.id })) { target in
            RenameSheet(model: model, id: target.id)
        }
        .alert(model.syncWarning?.title ?? "", isPresented: Binding(get: { model.syncWarning != nil }, set: { if !$0 { model.syncWarningClosed() } }),
               presenting: model.syncWarning) { _ in
            Button("OK") {}
            Button("Show in Finder") {
                if let root = model.core?.root { NSWorkspace.shared.activateFileViewerSelecting([root]) }
            }
        } message: { synced in
            Text("\(synced.advice) You can read this again in Changes.")
        }
        .alert(model.errorTitle, isPresented: Binding(get: { model.errorMessage != nil }, set: { if !$0 { model.errorMessage = nil } })) {
            Button("OK") { model.errorMessage = nil }
        } message: {
            Text(model.errorMessage ?? "")
        }
    }
}

/// Shows that the canvas has the keyboard after Tab reaches it. Drawn here, as
/// the canvas itself goes on under the panels.
private struct CanvasFocusRing: View {
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        if canvas.keyboardFocus {
            RoundedRectangle(cornerRadius: 10)
                .strokeBorder(Color(nsColor: .keyboardFocusIndicatorColor), lineWidth: 4)
                .padding(3)
                .allowsHitTesting(false)
                .accessibilityHidden(true)
        }
    }
}

/// Switches the canvas between a screen's base design and its breakpoints,
/// which come from the design system's tokens. A glass bar over the top of the
/// canvas, styled like the tool bar at the bottom, so every breakpoint the
/// screen uses always has room to show.
struct BreakpointBar: View {
    @ObservedObject var model: DocumentModel
    /// One menu in place of a button for each, where those don't fit.
    var compact = false

    var body: some View {
        HStack(spacing: 2) {
            if compact { menu } else { choices }
            Divider().frame(height: TextSize.scaled(18, upTo: barScale)).padding(.horizontal, 4)
            editMenu
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Breakpoints")
    }

    private var menu: some View {
        Menu {
            Picker("Breakpoints", selection: $model.canvasBreakpoint) { options }
                .pickerStyle(.inline)
                .labelsHidden()
        } label: {
            HStack(spacing: 6) {
                Text(model.showAll ? "All" : model.breakpoint ?? "Base")
                Image(systemName: "chevron.down").font(.ui(.caption2, upTo: barScale).weight(.semibold))
            }
            .font(.ui(upTo: barScale))
            .padding(.horizontal, 10)
            .frame(height: TextSize.scaled(28, upTo: barScale))
            .contentShape(.capsule)
        }
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Choose the base design, a breakpoint, or all of them side by side")
        .accessibilityLabel("Breakpoint")
        .accessibilityValue(model.showAll ? "All breakpoints" : model.breakpoint.map(model.breakpointChoiceTitle) ?? "Base design")
    }

    @ViewBuilder private var options: some View {
        Text("Base design").tag(DocumentModel.CanvasBreakpoint.one(nil))
        ForEach(model.screenBreakpoints, id: \.name) { bp in
            Text(model.breakpointChoiceTitle(bp.name)).tag(DocumentModel.CanvasBreakpoint.one(bp.name))
        }
        if !model.screenBreakpoints.isEmpty {
            Text("All breakpoints").tag(DocumentModel.CanvasBreakpoint.all)
        }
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
            Picker("Breakpoints", selection: $model.canvasBreakpoint) { options }
                .pickerStyle(.radioGroup)
                .labelsHidden()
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

    private func help(for bp: ProjectInfo.ScreenInfo.Breakpoint) -> String {
        let system = model.systemBreakpoints.first { $0.name == bp.name }
        var parts = ["\(bp.name): \(formatted(system?.minWidth ?? bp.width)) points and wider, shown at \(formatted(bp.width)) × \(formatted(bp.height))"]
        if let d = system?.description { parts.append(d) }
        return parts.joined(separator: ". ")
    }
}

/// Canvas tools as icons on glass over the canvas. Names and shortcuts are
/// tooltips, and VoiceOver reads the names. Components are placed from the
/// Layer menu.
/// System glass turns opaque by itself under Reduce Transparency.
struct ToolBar: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    /// The drawing tool on the bar: the last one used, the Pen to begin with.
    @AppStorage("drawingToolIsPencil") private var showsPencil = false

    var body: some View {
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

    private func tool(_ tool: Tool, _ name: String, _ symbol: String, key: String) -> some View {
        let active = model.tool == tool
        return Button { choose(tool) } label: { toolFace(name, symbol, active: active, iconOnly: true) }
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
/// and where the two can't fit side by side, zoom sits above the tools.
private struct CanvasBottomBars: View {
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef

    var body: some View {
        if model.reply == nil || model.showAllScreens {
            CornerControls(canvas: canvas).frame(maxWidth: .infinity, alignment: .trailing)
        } else {
            ViewThatFits(in: .horizontal) {
                beside
                above
            }
        }
    }

    private var beside: some View {
        HStack(spacing: 12) {
            // Balances the zoom control, so the tools stay centered.
            // It gives way first when space runs short.
            CornerControls(canvas: canvas).hidden()
                .frame(minWidth: 0, idealWidth: 0)
                .layoutPriority(1)
            Spacer(minLength: 0)
            ToolBar(model: model, canvas: canvas)
            Spacer(minLength: 0)
            CornerControls(canvas: canvas)
        }
    }

    private var above: some View {
        VStack(spacing: 8) {
            CornerControls(canvas: canvas).frame(maxWidth: .infinity, alignment: .trailing)
            ToolBar(model: model, canvas: canvas)
                // Tools wider than the canvas must not push zoom
                // under the inspector.
                .frame(minWidth: 0, maxWidth: .infinity)
        }
    }
}

/// What is in the corner of the canvas: zoom, and pausing what moves.
private struct CornerControls: View {
    let canvas: CanvasRef

    var body: some View {
        HStack(spacing: 8) {
            MotionControl(canvas: canvas)
            ZoomControl(canvas: canvas)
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
                Label("Zoom Out", systemImage: "minus").frame(width: TextSize.scaled(28, upTo: barScale), height: TextSize.scaled(28, upTo: barScale)).contentShape(.rect)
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
                    .font(.ui(upTo: barScale))
                    .monospacedDigit()
                    .lineLimit(1)
                    .padding(.horizontal, 4)
                    .frame(height: TextSize.scaled(28, upTo: barScale))
                    .contentShape(.rect)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .help("Zoom level")
            .accessibilityLabel("Zoom")
            .accessibilityValue(percent)
            Button { canvas.view?.zoom(by: 1.25) } label: {
                Label("Zoom In", systemImage: "plus").frame(width: TextSize.scaled(28, upTo: barScale), height: TextSize.scaled(28, upTo: barScale)).contentShape(.rect)
            }
            .help("Zoom In")
        }
        .labelStyle(.iconOnly)
        .font(.ui(upTo: barScale))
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
        .followsTextSize()
        .frame(width: TextSize.panel(320, growth: 0.6))
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() }.sizedButtons() }
            ToolbarItem(placement: .confirmationAction) { Button("Rename", action: save).sizedButtons(prominent: true) }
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

/// The most the bars over the canvas grow with the text: any larger and they
/// would cover the design, or not fit beside the panels in a small window.
let barScale: CGFloat = 1.5

/// One button face in the floating glass bars over the canvas: a capsule
/// filled with the accent color when active.
@MainActor func toolFace(_ name: String, _ symbol: String?, active: Bool, iconOnly: Bool = false) -> some View {
    Group {
        if let symbol, iconOnly {
            Image(systemName: symbol).accessibilityLabel(name)
        } else if let symbol {
            Label(name, systemImage: symbol).labelStyle(.titleAndIcon)
        } else {
            Text(name)
        }
    }
    .font(.ui(upTo: barScale))
    .lineLimit(1)
    .fixedSize()
    .padding(.horizontal, iconOnly ? 0 : 10)
    // Icons differ in width; their buttons shouldn't.
    .frame(minWidth: max(iconOnly ? 36 : 28, TextSize.scaled(28, upTo: barScale)))
    .frame(height: TextSize.scaled(28, upTo: barScale))
    .foregroundStyle(active ? AnyShapeStyle(.white) : AnyShapeStyle(.primary))
    .background(active ? AnyShapeStyle(.tint) : AnyShapeStyle(.clear), in: .capsule)
    .contentShape(.capsule)
}
