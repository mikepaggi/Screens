import SwiftUI
import UniformTypeIdentifiers

struct ContentView: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var outside: OutsideChanges
    @ObservedObject var folder: ProjectFolder
    let canvas: CanvasRef
    let comments: CommentPanel
    @ObservedObject var exporter: Exporter
    @Binding var showInspector: Bool
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(\.horizontalSizeClass) private var width

    var body: some View {
        NavigationSplitView {
            Sidebar(model: model, outside: outside, canvas: canvas)
                .navigationTitle(model.project?.name ?? "Screens")
                .toolbar {
                    ToolbarItem(placement: .primaryAction) {
                        Button("Open Project", systemImage: "folder") { folder.picking = true }
                            .accessibilityHint("Chooses a project’s folder in Files")
                    }
                }
        } detail: {
            detail
        }
        .navigationSplitViewStyle(.balanced)
        .fileImporter(isPresented: $folder.picking, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url): folder.pick(url, in: model)
            case .failure(let error): folder.problem = error.localizedDescription
            }
        }
        .sheet(isPresented: Binding(get: { !folder.choices.isEmpty }, set: { if !$0 { folder.cancelChoice() } })) {
            ProjectChoice(folder: folder, model: model)
        }
        .sheet(item: $exporter.file) { ShareSheet(file: $0.url).presentationDetents([.medium, .large]).ignoresSafeArea() }
        .alert("Couldn’t Open the Project", isPresented: Binding(get: { folder.problem != nil }, set: { if !$0 { folder.problem = nil } })) {
            Button("OK") {}
        } message: {
            Text(folder.problem ?? "")
        }
        .alert(model.errorTitle, isPresented: Binding(get: { model.errorMessage != nil }, set: { if !$0 { model.errorMessage = nil } })) {
            Button("OK") {}
        } message: {
            Text(model.errorMessage ?? "")
        }
        .onChange(of: colorScheme, initial: true) { Host.isDark = colorScheme == .dark }
        .onChange(of: phase, initial: true) { outside.present = phase == .active }
        .task {
            guard model.core == nil, model.opening == nil else { return }
            if TestProject.open(in: folder, model) { return }
            if !folder.reopen(in: model) { model.welcome() }
        }
    }

    @ViewBuilder private var detail: some View {
        if model.reply != nil {
            CanvasView(model: model, comments: comments, canvas: canvas)
                .ignoresSafeArea()
                // The design is read before the buttons over it.
                .accessibilitySortPriority(1)
                // Keeps the title and status bar readable with the design under
                // them. The system adds this only to views that scroll.
                .overlay(alignment: .top) { Color.clear.frame(height: 0).background(.bar, ignoresSafeAreaEdges: .top) }
                .overlay(alignment: .bottom) { bars }
                .accessibilityElement(children: .contain)
                .toolbar {
                    ToolbarItemGroup(placement: .primaryAction) {
                        ViewButton(model: model)
                        AddCommentMenu(model: model, panel: comments)
                        CommentsButton(model: model)
                        // The system's own menu for what doesn't fit has nothing to
                        // call buttons made only of images, and stays closed.
                        if usesMoreMenu {
                            MoreMenu(model: model, exporter: exporter, showInspector: $showInspector)
                        } else {
                            ExportMenu(model: model, exporter: exporter)
                            InspectorButton(model: model, open: $showInspector)
                        }
                    }
                }
                .inspector(isPresented: showPanel) {
                    Group {
                        if model.showingComments {
                            CommentsView(model: model, panel: comments)
                        } else {
                            InspectorView(model: model, canvas: canvas)
                                // Upright, the panel covers the canvas, and a tap beside it only closes it.
                                .safeAreaInset(edge: .bottom, alignment: .trailing) {
                                    if !usesMoreMenu { HStack(spacing: 12) { LayerMenuButton(model: model); UndoBar(model: model) }.padding(16) }
                                }
                        }
                    }
                    // Glass over a design would leave the smaller text hard to read.
                    .scrollContentBackground(.hidden)
                    .background(Color(.systemGroupedBackground), ignoresSafeAreaEdges: .all)
                    .inspectorColumnWidth(textSize.isAccessibilitySize ? 440 : 320)
                }
                // One of them at a time beside the canvas: the one asked for last.
                .onChange(of: model.showingComments) { if model.showingComments { showInspector = false } }
                .onChange(of: showInspector) { if showInspector { model.showingComments = false } }
                .navigationTitle(model.showAllScreens ? "All Screens" : model.currentScreen?.name ?? "")
                .navigationSubtitle(model.viewSummary ?? "")
                .navigationBarTitleDisplayMode(.inline)
                .onChange(of: model.screenID) { comments.reset() }
                .onChange(of: model.core?.root) { comments.reset() }
        } else if let name = model.openingName {
            VStack(spacing: 16) {
                ProgressView("Opening \(name)…")
                Button("Cancel") { model.cancelOpening() }
            }
        } else if model.core != nil {
            ContentUnavailableView("No Screens", systemImage: "iphone", description: Text("This project has no screens yet. Ones added on a computer show up here."))
        } else if model.welcoming {
            ContentUnavailableView {
                Label("Open a Project", systemImage: "folder")
            } description: {
                Text("Choose a Screens project’s folder in Files. If its design system is in another folder, choose the folder around both.")
            } actions: {
                Button("Open Project") { folder.picking = true }.buttonStyle(.borderedProminent)
            }
        }
    }

    private var usesMoreMenu: Bool { textSize.isAccessibilitySize || width == .compact }

    private var showPanel: Binding<Bool> {
        Binding { model.showingComments || showInspector } set: { shown in
            guard !shown else { return }
            model.showingComments = false
            showInspector = false
        }
    }

    private var bars: some View {
        VStack(alignment: .trailing, spacing: 12) {
            if model.tool == .comment { PlaceNote(model: model) }
            OutsideNote(outside: outside, model: model)
            // Large text leaves no room beside the zoom buttons.
            let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .trailing, spacing: 12)) : AnyLayout(HStackLayout(spacing: 12))
            layout {
                if !usesMoreMenu, !showInspector {
                    LayerMenuButton(model: model)
                    UndoBar(model: model)
                }
                MotionControl(canvas: canvas)
                ZoomBar(canvas: canvas)
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(16)
    }
}

/// Export and the inspector, where their own buttons don't fit.
private struct MoreMenu: View {
    @ObservedObject var model: DocumentModel
    let exporter: Exporter
    @Binding var showInspector: Bool

    var body: some View {
        Menu {
            UndoButtons(model: model)
            Menu("Layer Actions", systemImage: "square.on.square") { LayerActionItems(model: model, id: model.selection) }
            Divider()
            InspectorItems(model: model, showInspector: $showInspector)
            Divider()
            ExportItems(model: model, exporter: exporter)
        } label: {
            HStack { Image(systemName: "ellipsis") }
        }
        .accessibilityLabel("More")
        .accessibilityValue(model.checksSummary)
        .disabled(model.reply == nil)
    }
}

/// Which of the projects in a folder to open.
private struct ProjectChoice: View {
    let folder: ProjectFolder
    let model: DocumentModel

    var body: some View {
        NavigationStack {
            List(folder.choices, id: \.self) { project in
                Button(project.deletingPathExtension().lastPathComponent) { folder.choose(project, in: model) }
            }
            .navigationTitle("Choose a Project")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Cancel") { folder.cancelChoice() } } }
        }
    }
}

/// Pauses and plays the images that move, while the canvas has any.
private struct MotionControl: View {
    @ObservedObject var canvas: CanvasRef
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        if canvas.motion != .none {
            let playing = canvas.motion.isPlaying
            Button { canvas.view?.player.toggle() } label: {
                Label(playing ? "Pause Motion" : "Play Motion", systemImage: playing ? "pause.fill" : "play.fill")
                    .labelStyle(.iconOnly).frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            }
            .foregroundStyle(.primary)
            .padding(.horizontal, textSize.isAccessibilitySize ? 14 : 0)
            .glassEffect(.regular, in: .capsule)
        }
    }
}

/// The same in the View menu.
struct MotionCommand: View {
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        Button(canvas.motion.isPlaying ? "Pause Motion" : "Play Motion") { canvas.view?.player.toggle() }
            .keyboardShortcut("p", modifiers: [.command, .option])
            .disabled(canvas.motion == .none)
    }
}

/// Buttons for what pinching and dragging do.
private struct ZoomBar: View {
    @ObservedObject var canvas: CanvasRef

    private var percent: String { "\(Int((canvas.zoom * 100).rounded()))%" }

    var body: some View {
        HStack(spacing: 0) {
            Menu {
                // Stays open, to move more than once.
                Group {
                    Button("Move Up", systemImage: "arrow.up") { canvas.view?.page(dx: 0, dy: -1) }
                    Button("Move Down", systemImage: "arrow.down") { canvas.view?.page(dx: 0, dy: 1) }
                    Button("Move Left", systemImage: "arrow.left") { canvas.view?.page(dx: -1, dy: 0) }
                    Button("Move Right", systemImage: "arrow.right") { canvas.view?.page(dx: 1, dy: 0) }
                }
                .menuActionDismissBehavior(.disabled)
            } label: {
                label("Move Around", "arrow.up.and.down.and.arrow.left.and.right")
            }
            Button { canvas.view?.zoom(by: 0.8) } label: { label("Zoom Out", "minus") }
            Menu {
                Button("Zoom to Fit") { canvas.view?.fit() }
                ForEach([50, 100, 200, 400], id: \.self) { p in
                    Button("\(p)%") { canvas.view?.setZoom(CGFloat(p) / 100) }
                }
            } label: {
                Text(percent).monospacedDigit().frame(minWidth: 64, minHeight: 44).contentShape(.rect)
            }
            .accessibilityLabel("Zoom")
            .accessibilityValue(percent)
            Button { canvas.view?.zoom(by: 1.25) } label: { label("Zoom In", "plus") }
        }
        .foregroundStyle(.primary)
        .padding(.horizontal, 6)
        .glassEffect(.regular, in: .capsule)
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Zoom controls")
    }

    private func label(_ title: String, _ symbol: String) -> some View {
        Label(title, systemImage: symbol).labelStyle(.iconOnly).frame(minWidth: 44, minHeight: 44).contentShape(.rect)
    }
}
