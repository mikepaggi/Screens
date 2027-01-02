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
                    ToolbarItemGroup(placement: .primaryAction) {
                        Menu("Add", systemImage: "plus") { AddItems(model: model) }
                            .disabled(model.core == nil)
                        Button("Open Project", systemImage: "folder") { folder.picking = true }
                            .accessibilityHint("Chooses a project’s folder in Files")
                    }
                }
        } detail: {
            detail
        }
        .navigationSplitViewStyle(.balanced)
        // What is typed belongs to the project that is open now.
        .onChange(of: folder.picking) { if folder.picking { canvas.view?.finishTyping() } }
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
        .sheet(isPresented: $model.creatingScreen) { NewScreenSheet(model: model) }
        .sheet(item: $model.sectionSheet) { SectionSheet(model: model, target: $0) }
        .sheet(item: Binding(get: { model.componentizing.map(ComponentSource.init) }, set: { model.componentizing = $0?.id })) {
            CreateComponentSheet(model: model, id: $0.id)
        }
        .sheet(item: $model.stateSheet) { StateSheetView(model: model, sheet: $0) }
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
                .accessibilityHidden(model.showsLibraryItem)
                // The design is read before the buttons over it.
                .accessibilitySortPriority(1)
                // Keeps the title and status bar readable with the design under
                // them. The system adds this only to views that scroll.
                .overlay(alignment: .top) { Color.clear.frame(height: 0).background(.bar, ignoresSafeAreaEdges: .top) }
                .overlay { library }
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
                                    if !usesMoreMenu {
                                        HStack(spacing: 12) {
                                            if !model.showsLibraryItem { LayerMenuButton(model: model) }
                                            UndoBar(model: model)
                                        }
                                        .padding(16)
                                    }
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
                .navigationTitle(model.libraryTitle ?? (model.showAllScreens ? "All Screens" : model.currentScreen?.name ?? ""))
                .navigationSubtitle(model.viewSummary ?? "")
                .navigationBarTitleDisplayMode(.inline)
                .onChange(of: model.screenID) { comments.reset() }
                .onChange(of: model.tool) { if model.tool.addsLayer { model.announce(model.placeWords) } }
                .onChange(of: model.core?.root) { comments.reset() }
        } else if let name = model.openingName {
            VStack(spacing: 16) {
                ProgressView("Opening \(name)…")
                Button("Cancel") { model.cancelOpening() }
            }
        } else if model.core != nil {
            ContentUnavailableView {
                Label("No Screens", systemImage: "iphone")
            } description: {
                Text("This project has no screens yet.")
            } actions: {
                Button("New Screen") { model.creatingScreen = true }.buttonStyle(.borderedProminent)
            }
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

    /// What is picked in the library, in place of the canvas. A list that touches the
    /// sidebar or inspector goes on under it, where VoiceOver finds the list in place
    /// of what is over it, so a point is left between them.
    @ViewBuilder private var library: some View {
        if model.showsLibraryItem {
            libraryPage
                .padding(.horizontal, 1)
                .background(Color(.systemBackground), ignoresSafeAreaEdges: .all)
        }
    }

    @ViewBuilder private var libraryPage: some View {
        if let component = model.selectedComponent {
            ComponentView(model: model, component: component, canvas: canvas).id(component.id)
        } else if let token = model.selectedToken {
            TokenView(model: model, token: token, canvas: canvas).id(token.path)
        } else if model.libraryItem == .designSystem, let system = model.project?.designSystem {
            DesignSystemView(model: model, system: system)
        }
    }

    private var bars: some View {
        VStack(alignment: .trailing, spacing: 12) {
            if model.tool != .select { PlaceNote(model: model, canvas: canvas) }
            OutsideNote(outside: outside, model: model)
            if !model.showsLibraryItem { canvasBars }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(16)
    }

    private var canvasBars: some View {
        WhileTyping(canvas: canvas) { TypingBar(model: model, canvas: canvas, typing: $0) } otherwise: {
            // Large text leaves no room beside the zoom buttons.
            if textSize.isAccessibilitySize {
                VStack(alignment: .trailing, spacing: 12) {
                    MotionControl(canvas: canvas)
                    ZoomControl(canvas: canvas)
                    if !model.showAllScreens { ToolBar(model: model, canvas: canvas) }
                }
            } else if model.showAllScreens {
                corner
            } else {
                // As on the Mac: the tools in the middle, or under the rest where the canvas is narrow.
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 12) {
                        Spacer(minLength: 0)
                        ToolBar(model: model, canvas: canvas)
                        Spacer(minLength: 0)
                        corner
                    }
                    VStack(alignment: .trailing, spacing: 12) {
                        corner
                        ToolBar(model: model, canvas: canvas).frame(maxWidth: .infinity)
                    }
                }
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { canvas.barRoom = $0 + 40 }
    }

    private var corner: some View {
        HStack(spacing: 12) {
            if !usesMoreMenu, !showInspector {
                LayerMenuButton(model: model)
                UndoBar(model: model)
            }
            MotionControl(canvas: canvas)
            ZoomControl(canvas: canvas)
        }
    }
}

/// The layer a component is being made from.
private struct ComponentSource: Identifiable { let id: String }

/// One bar over the canvas while a text on it is typed in, and others when not.
private struct WhileTyping<Bar: View, Rest: View>: View {
    @ObservedObject var canvas: CanvasRef
    @ViewBuilder let bar: (Typing) -> Bar
    @ViewBuilder let otherwise: Rest

    var body: some View {
        if let typing = canvas.typing { bar(typing) } else { otherwise }
    }
}

/// What can be added to the project, in the sidebar's Add menu and the File menu.
struct AddItems: View {
    @ObservedObject var model: DocumentModel
    /// The Mac app's keys, which only one of the menus can have.
    var hasKeys = false

    var body: some View {
        Group {
            Button("New Screen…") { model.creatingScreen = true }
                .keyboardShortcut(hasKeys ? KeyboardShortcut("n") : nil)
            Button("New Section…") { model.sectionSheet = .new(screen: model.screenOutsideSections) }
                .keyboardShortcut(hasKeys ? KeyboardShortcut("n", modifiers: [.command, .control]) : nil)
        }
        .disabled(model.core == nil)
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
            InspectorCommands(model: model, showInspector: $showInspector)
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
