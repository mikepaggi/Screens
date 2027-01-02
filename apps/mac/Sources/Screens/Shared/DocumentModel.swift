import Combine
import Foundation

/// What a click on the canvas does.
enum Tool: Hashable {
    case select, frame, text, pen, pencil, component(String), comment

    var baseID: String {
        switch self {
        case .select: ""
        case .frame: "frame"
        case .text: "text"
        case .pen, .pencil: "path"
        case .component(let id): id
        case .comment: "comment"
        }
    }

    /// Whether it adds a layer where the canvas is clicked, or one as large as what is dragged over.
    var addsLayer: Bool {
        switch self {
        case .frame, .text, .component: true
        case .select, .pen, .pencil, .comment: false
        }
    }
}

enum InspectorTab: String, CaseIterable, Identifiable {
    case design = "Design", accessibility = "Accessibility", checks = "Checks"
    var id: Self { self }
}

/// State for one open project window.
@MainActor
final class DocumentModel: ObservableObject {
    @Published private(set) var core: Core?
    @Published private(set) var project: ProjectInfo? {
        didSet {
            leaveMissingSectionRow()
            loadAllScreens()
            showViewModes(reloading: reply != nil)
            showViewLocale(reloading: reply != nil)
        }
    }
    @Published var screenID: String? {
        didSet {
            // Only real screens can be opened on the canvas.
            if let id = screenID, let project, project.screen(id) == nil {
                screenID = oldValue
                return
            }
            if oldValue != screenID {
                sectionRow = nil
                libraryItem = nil
                selection = nil
                // Each screen opens on its base design. Another platform of the
                // same view keeps its state, and its place beside the others.
                switchingScreens = true
                if !switchingPlatforms { state = nil }
                if let oldValue, !platforms.contains(where: { $0.id == oldValue }) { showAllPlatforms = false }
                switchingScreens = false
                rememberPlatform()
                if breakpoint != nil { breakpoint = nil } else { reload(fit: !showAllScreens && !showAllPlatforms) }
            }
        }
    }
    /// The breakpoint shown and edited on the canvas, or nil for the base design.
    @Published var breakpoint: String? {
        didSet {
            if let bp = breakpoint, !screenBreakpoints.contains(where: { $0.name == bp }) {
                breakpoint = oldValue
                return
            }
            if oldValue != breakpoint {
                libraryItem = nil
                if breakpoint != nil {
                    showAllScreens = false
                    quietly { showAllPlatforms = false }
                }
                // With every breakpoint shown, the view stays put and the
                // highlighted frame changes.
                reload(fit: !showsBoard && !showAllScreens)
                if !switchingQuietly { announce(breakpointTitle) }
            }
        }
    }
    /// The state shown and edited on the canvas, such as `error`, or nil for the
    /// normal design. It goes on top of the breakpoint, but edits to it apply
    /// at every width. It can be one with no look yet. See `States.swift`.
    @Published var state: String? {
        didSet {
            guard oldValue != state, !switchingScreens else { return }
            libraryItem = nil
            if state != nil { showAllScreens = false }
            reload()
            if !switchingQuietly { announce(stateSummary) }
        }
    }
    /// Set while another screen opens, which reloads once for everything.
    private var switchingScreens = false
    /// Set while that is another platform of the same view.
    var switchingPlatforms = false
    /// The sheet that names a state or says why it isn't needed.
    @Published var stateSheet: StateSheet?
    /// The text whose string is shown or named in a sheet, on iPad.
    @Published var stringSheet: EditableText?

    /// Set while one bar choice changes both `breakpoint` and `showAll`, so
    /// VoiceOver hears the change once.
    var switchingQuietly = false

    /// The breakpoint bar's single choice: every breakpoint side by side, or
    /// exactly one (nil for the base design). In All, `breakpoint` still picks
    /// which frame takes edits, marked on the board, not in the bar.
    enum CanvasBreakpoint: Hashable {
        case all
        case one(String?)
    }

    var canvasBreakpoint: CanvasBreakpoint {
        get { showAll ? .all : .one(breakpoint) }
        set {
            switch newValue {
            case .all:
                showAll = true
            case .one(let name):
                guard showAll else { breakpoint = name; return }
                switchingQuietly = true
                breakpoint = name
                switchingQuietly = false
                showAll = false
            }
        }
    }
    /// Shows the base design and every breakpoint side by side. Edits go to
    /// the highlighted one, which a click on any frame picks.
    @Published var showAll = false {
        didSet {
            if oldValue != showAll {
                libraryItem = nil
                if showAll {
                    showAllScreens = false
                    quietly { showAllPlatforms = false }
                }
                reload(fit: true)
                if !switchingQuietly { announce(showAll ? "Showing all breakpoints" : "Showing \(breakpointTitle)") }
            }
        }
    }
    /// Shows the base design of the open view on every platform, at one zoom.
    /// Edits go to the open screen, which a click on any frame changes. Never
    /// on along with `showAll`.
    @Published var showAllPlatforms = false {
        didSet {
            guard oldValue != showAllPlatforms, !switchingScreens else { return }
            if showAllPlatforms, platforms.isEmpty {
                showAllPlatforms = false
                return Host.beep()
            }
            libraryItem = nil
            if showAllPlatforms {
                quietly {
                    showAllScreens = false
                    showAll = false
                    breakpoint = nil
                }
            }
            reload(fit: true)
            if !switchingQuietly, let title = currentScreen.map(platformScreenTitle) {
                announce(showAllPlatforms ? "Showing all platforms, editing \(title)" : "Showing \(title)")
            }
        }
    }
    /// Whether every platform shows small under the canvas, and whether a
    /// view's platforms share a row in the sidebar. See `PlatformsModel.swift`.
    @Published var showsPlatformStrip = UserDefaults.standard.bool(forKey: DocumentModel.platformStripKey)
    @Published var combinesPlatforms = UserDefaults.standard.object(forKey: DocumentModel.combinesPlatformsKey) as? Bool ?? true
    /// Shows the base design of every screen; see `AllScreens.swift`.
    @Published var showAllScreens = false {
        didSet {
            guard oldValue != showAllScreens else { return }
            libraryItem = nil
            if showAllScreens {
                switchingQuietly = true
                showAll = false
                showAllPlatforms = false
                breakpoint = nil
                state = nil
                switchingQuietly = false
                selection = nil
                tool = .select
                loadAllScreens()
                announce("Showing all screens")
            } else {
                allScreens = nil
                announce("Showing \(currentScreen?.name ?? "one screen")")
            }
            fitRequest += 1
        }
    }
    @Published var allScreens: AllScreensReply?
    /// Token modes the canvas shows in place of the screen's, by collection,
    /// worked out from `viewChoices`. Only a way of looking at the design: no
    /// file has them, and agents don't see them. `setMode` is the edit that
    /// changes the design.
    @Published var viewModes: [String: String] = [:]
    /// What the Design tab picks for each collection: a mode, or "system"
    /// for the Mac's appearance. Kept in the app for this project.
    @Published var viewChoices: [String: String] = [:]
    /// The language the canvas shows, or nil for the source. Like `viewModes`,
    /// only a way of looking: no file has it, and agents don't see it.
    @Published var viewLocale: String?
    /// The language picked for this project, which may since be gone from it.
    @Published var localeChoice: String?
    /// Whether the canvas outlines every text's box; see `TextBoxOutlines.swift`.
    @Published var showTextBoxes = UserDefaults.standard.bool(forKey: DocumentModel.textBoxesKey)
    /// The project folder, which the app keeps view choices under.
    var viewModesKey: String?
    private var appearanceWatch: AnyObject?
    /// The modes `tokens` has the values of.
    private(set) var tokenModes: [String: String] = [:]
    /// The spacing last read for the canvas's handles, and what it was read for.
    var spacingCache: (node: String, revision: Int, spacing: Spacing?)?
    /// The frames shown when `showAll` or `showAllPlatforms` is on, in document points.
    @Published private(set) var board: [BoardFrame] = []

    /// Where the frame being edited sits on the canvas.
    var activeOrigin: CGPoint {
        guard showsBoard, let f = board.first(where: isActive) else { return .zero }
        return CGPoint(x: f.x, y: f.y)
    }

    /// The frame under a canvas point when every breakpoint or platform is shown.
    func boardFrame(at p: CGPoint) -> BoardFrame? {
        board.first { $0.rect.contains(p) }
    }

    /// The frame with a path that shows beyond its edges at a canvas point,
    /// the one being edited first.
    func boardFrame(withPathAt p: CGPoint, slack: Double) -> BoardFrame? {
        (board.filter(isActive) + board.filter { !isActive($0) }).first {
            layer(at: CGPoint(x: p.x - $0.x, y: p.y - $0.y), slack: slack, in: $0).map(isPath) == true
        }
    }
    /// What is picked in the library, shown in place of the screen
    /// (`ComponentView`, `TokenView`, `DesignSystemView`) and in the
    /// inspector. Anything done to the screen brings the screen back.
    @Published var libraryItem: LibraryItem? {
        didSet {
            if libraryItem != oldValue {
                componentLook = nil
                refusal = nil
            }
            if libraryItem != nil {
                sectionRow = nil
                if tool != .select { tool = .select }
            }
        }
    }
    /// The look of that component the inspector is editing.
    @Published var componentLook: ComponentLook?
    /// The component picked in the library. Nil also puts away anything else
    /// from the library.
    var componentID: String? {
        get { if case .component(let id)? = libraryItem { id } else { nil } }
        set { libraryItem = newValue.map(LibraryItem.component) }
    }
    @Published private(set) var reply: ScreenReply?
    @Published var selection: String? {
        didSet {
            if oldValue != selection {
                refusal = nil
                picking = nil
                if editingPath != selection { stopEditingPath() }
                if selection != nil {
                    libraryItem = nil
                    showAllScreens = false
                    sectionRow = nil
                }
                updateTokens()
                announceSelection()
            }
        }
    }
    /// The section or note picked in the sidebar, which the Screen menu acts
    /// on. The canvas keeps showing the open screen.
    @Published var sectionRow: SectionRow? {
        didSet { if let edge = sectionEdge, sectionRow != .section(edge.section) { sectionEdge = nil } }
    }

    /// The edge handle of the picked section, when the keyboard is on that.
    @Published var sectionEdge: SectionEdge?

    /// Goes up when an edit here may have moved what is picked on All Screens.
    var movedPicked = 0
    /// What the section or note sheet is open for.
    @Published var sectionSheet: SectionSheetTarget?
    /// The exploration the Promote sheet is open for.
    @Published var promoting: String?
    @Published var errorMessage: String?
    /// Why the last change to a field was refused, or would be when the
    /// draft being previewed is saved. The inspector shows it beside the
    /// fields, since an alert can't show while a picker is closing.
    @Published private(set) var refusal: Refusal?
    /// The field whose token picker is open, and the refusal the inspector
    /// showed when it opened.
    @Published private(set) var picking: (field: String, shown: Refusal?)?
    /// What the inspector shows. An open picker shows its own refusals: one
    /// that came or went in the inspector would move the picker's row, and
    /// macOS closes a popover whose anchor moves.
    var inspectorRefusal: Refusal? { picking.map(\.shown) ?? refusal }

    func picker(_ field: String, open: Bool) {
        if open { picking = (field, refusal) } else if picking?.field == field { picking = nil }
    }
    var errorTitle = ""
    /// Whether there is something to undo and redo.
    @Published private(set) var history = HistoryReply()
    @Published private(set) var tokens: [TokenInfo] = []
    /// The project's strings by id, with their words in the language shown.
    @Published var strings: [String: StringInfo] = [:]
    @Published private(set) var fonts = FontsReply(fonts: [], installed: [])
    /// What each family asked about so far comes in.
    private var fontStyles: [String: FontStylesReply.Styles?] = [:]
    @Published var inspectorTab = InspectorTab.design
    @Published var tool = Tool.select {
        didSet {
            // Another tool keeps what the pen has drawn so far.
            if tool != .pen, penDraft != nil { finishPen(thenSelect: false) }
            if tool != .select {
                stopEditingPath()
                libraryItem = nil
                showAllScreens = false
            }
        }
    }
    /// The path whose points are being edited, and which of them are selected.
    @Published var editingPath: String?
    @Published var pathSelection = PathSelection()
    /// What the pen has drawn so far.
    @Published var penDraft: PenDraft?
    var pathCache: (node: String, revision: Int, path: PathShape?)?
    /// Whether the toolbar's comments popover is open.
    @Published var showingComments = false
    /// A comment whose thread should open over its pin on the canvas.
    @Published var threadRequest: String? {
        didSet { if threadRequest != nil { showAllScreens = false } }
    }
    /// A layer to start a new comment on, from Add Comment in a menu. The
    /// canvas opens the comment box beside it.
    @Published var commentRequest: String?
    /// The text layer a menu asked to type in, on the canvas.
    @Published var typingRequest: String?
    /// The layer whose name is being edited, from Rename in a menu.
    @Published var renaming: String?
    /// The project being set up in the New Project sheet.
    @Published var newProject: NewProject?
    /// Whether there is no project to show, nor one on its way.
    @Published var welcoming = false
    /// The platform being added in the Add Platform sheet.
    @Published var addingPlatform: AddPlatform?
    /// The design system being attached or detached in its sheet.
    @Published var attachingLibrary: AttachLibrary?
    /// Shows the Connect an Agent sheet.
    @Published var connectingAgent = false
    /// Shows the Import Screens from App sheet.
    @Published var importingScreens = false
    /// Shows the New Screen sheet.
    @Published var creatingScreen = false
    /// The layer the Create Component sheet is for.
    @Published var componentizing: String?
    /// Layers as stored, by id, and the parent of each nested layer.
    private(set) var sources: [String: JSONValue] = [:]
    var parents: [String: String] = [:]
    /// The slots shown in the screen's instances, by the id of their frame.
    /// Slots.swift reads them after each reload.
    var slots: [String: ShownSlot] = [:]
    /// Bumped whenever the canvas must redraw.
    @Published private(set) var revision = 0
    /// Set by the canvas when it should fit the screen in view.
    @Published var fitRequest = 0

    /// What was changed outside the app, until the person has seen it.
    private(set) lazy var outside = OutsideChanges(self)

    /// The project being read, to open it.
    private(set) var opening: Task<Void, Never>?
    private var openingSlowly: Task<Void, Error>?
    /// Its name, once that takes a while.
    @Published private(set) var openingName: String?
    /// Whether files that changed on disk are being read.
    var readingFiles: Bool { reading != nil }
    private var reading: Task<Void, Never>?
    /// Waits for files that changed outside the app, as none of those can be written until then.
    func waitForFiles() async { await reading?.value }
    /// Whether git is working on the project's files, so they can't be edited.
    private(set) var filesHeld = false

    private var timer: Timer?
    private var ticks = 0
    /// Reads `git` in the background.
    private(set) lazy var gitChecks = GitChecks(self)
    /// Compares the open project with its history.
    var gitReader: GitReader?
    /// The canvas revision when git was last asked, to skip asking again
    /// when nothing has changed.
    private var gitRevision = -1

    /// The project folder's git state; nil until read.
    @Published var git: GitStatus?
    /// Whether `git` is missing or out of date, and reading it takes a while.
    @Published var gitChecking = false
    /// Branches to switch to, read while the changes popover is open.
    @Published var gitBranches: [GitBranch] = []
    @Published var showingGit = false {
        // Cleared on closing, not opening: a push or pull can fail after the
        // popover closes, and opening it again should say so. Not when its
        // view goes away, which can be after the next note was written.
        didSet {
            guard oldValue, !showingGit else { return }
            gitError = nil
            gitNote = nil
            historyNote = nil
        }
    }
    /// Screens that changed or look different since the last commit, read
    /// while the changes popover or the comparison is open.
    @Published var gitScreens: [ScreenChange] = []
    /// What the comparison with the last commit is open on.
    @Published var comparing: CompareTarget?
    /// Whether the pull requests sheet is open.
    @Published var showingPulls = false
    /// What to choose between before a pull can finish, while its sheet is open.
    @Published var conflicts: GitConflicts?
    /// The commit message being written. Kept here, as the popover closes
    /// while a change is being compared.
    @Published var gitMessage = ""
    /// Why the last git action failed, shown in the changes popover.
    @Published var gitError: String?
    /// The push or pull under way, which can take a while.
    @Published var gitSync: GitSync?
    /// Whether that is taking long enough to say so.
    @Published var gitSyncSlow = false
    /// How the last push or pull went, shown in the changes popover.
    @Published var gitNote: String?
    /// What last happened to which repository the project uses, and why there
    /// is none; both shown in the changes popover.
    @Published var historyNote: String?
    @Published var historyError: String?
    /// The repository around the project, while the sheet asks about it.
    @Published var choosingRepository: GitHistory.Surrounding?
    /// Whether the sheet's question was answered. `git` can still have the
    /// state from before the answer.
    var repositoryChosen = false
    /// The sync service the project is in, while the alert says so.
    @Published var syncWarning: GitHistory.Synced?

    var selectedNode: DocNode? { selection.flatMap { reply?.screen.node($0) } }

    // MARK: Breakpoints

    /// The design system's breakpoints.
    var systemBreakpoints: [BreakpointInfo] { project?.breakpoints ?? [] }
    var currentScreen: ProjectInfo.ScreenInfo? { screenID.flatMap { project?.screen($0) } }
    /// The breakpoints the open screen uses, narrowest first.
    var screenBreakpoints: [ProjectInfo.ScreenInfo.Breakpoint] { currentScreen?.breakpoints ?? [] }
    /// System breakpoints the open screen does not use yet.
    var addableBreakpoints: [BreakpointInfo] {
        systemBreakpoints.filter { bp in !screenBreakpoints.contains { $0.name == bp.name } }
    }
    /// A breakpoint in the list to choose from: "md, 768 points and wider".
    func breakpointChoiceTitle(_ name: String) -> String {
        systemBreakpoints.first { $0.name == name }.map { "\(name), \(formatted($0.minWidth)) points and wider" } ?? name
    }
    var breakpointTitle: String {
        guard let bp = breakpoint, let info = systemBreakpoints.first(where: { $0.name == bp }) else {
            return "Base design"
        }
        return "\(bp), \(formatted(info.minWidth)) points and wider"
    }

    /// Adds one of the system's breakpoints to the open screen and shows it.
    func addBreakpoint(_ name: String) {
        guard let core, let screenID else { return }
        do {
            try core.save(["cmd": "add_breakpoint", "screen": screenID, "name": name])
            refreshProject()
            breakpoint = name
        } catch {
            report(error, "Couldn’t add the breakpoint")
        }
    }

    /// Removes a breakpoint and its overrides from the open screen.
    func removeBreakpoint(_ name: String) {
        guard let core, let screenID else { return }
        do {
            try core.save(["cmd": "remove_breakpoint", "screen": screenID, "name": name])
            refreshProject()
            if screenBreakpoints.isEmpty { showAll = false }
            if breakpoint == name { breakpoint = nil } else { reload() }
            announce("Removed breakpoint \(name)")
        } catch {
            report(error, "Couldn’t remove the breakpoint")
        }
    }

    /// Steps to the next wider (or narrower) breakpoint.
    func stepBreakpoint(wider: Bool) {
        let names: [String?] = [nil] + screenBreakpoints.map(\.name)
        guard let i = names.firstIndex(of: breakpoint) else { return }
        let j = i + (wider ? 1 : -1)
        if names.indices.contains(j) { breakpoint = names[j] } else { Host.beep() }
    }

    /// Clears what the state or breakpoint shown changes on a layer, so it
    /// follows the normal design or narrower layouts again.
    func resetOverrides(on node: String) {
        guard let core, overriding, let fields = reply?.overrides[node]?.object else { return }
        do {
            for field in fields.keys.sorted() {
                guard let request = command("set", ["node": node, "field": field, "value": NSNull()]) else { return }
                try core.save(request)
            }
            reload()
            announce(state == nil ? "Reset at \(breakpoint ?? "")" : placed("Reset"))
        } catch {
            report(error, "Couldn’t reset the layer")
            reload()
        }
    }

    /// Whether the breakpoint shown puts the top-level layers in an order of
    /// its own. A frame's is one of its overrides, and a state can't.
    var reordersScreen: Bool {
        guard state == nil, let breakpoint else { return false }
        return reply?.document["breakpoints.\(breakpoint).childOrder"]?.array?.isEmpty == false
    }

    /// Puts the top-level layers back in the order narrower layouts have.
    func resetScreenOrder() {
        guard let breakpoint, let id = reply?.document["children"]?.array?.first?["id"]?.string,
              let core, let request = command("reorder_node", ["node": id, "index": NSNull()]) else { return }
        do {
            try core.call(request)
            reload()
            announce("Reset layer order at \(breakpoint)")
        } catch {
            report(error, "Couldn’t reset the layer order")
        }
    }

    /// Layers hidden by the state or breakpoint shown, which the canvas cannot show.
    var hiddenHere: [String] {
        (reply?.overrides ?? [:]).filter { $0.value["visible"]?.bool == false }.keys.sorted()
    }

    /// The design that edits change: a screen, from a breakpoint up or in a state.
    struct EditPlace: Hashable {
        let screen: String
        let breakpoint: String?
        let state: String?
    }
    var editPlace: EditPlace? { screenID.map { EditPlace(screen: $0, breakpoint: breakpoint, state: state) } }

    /// A command for the open screen, at the breakpoint and in the state shown.
    func command(_ cmd: String, _ fields: [String: Any] = [:]) -> [String: Any]? {
        guard let screenID else { return nil }
        var request = fields
        request["cmd"] = cmd
        request["screen"] = screenID
        if let breakpoint { request["breakpoint"] = breakpoint }
        if let state {
            request["state"] = state
            // It may have no look yet, and edits to it are for every width.
            request["asShown"] = true
        }
        if !viewModes.isEmpty { request["modes"] = viewModes }
        if let viewLocale { request["locale"] = viewLocale }
        return request
    }

    func refreshProject() {
        project = try? core?.call(["cmd": "project"], as: ProjectInfo.self)
        refreshHistory()
    }

    /// Also after a change to the project alone, such as a section, which doesn't draw the screen again.
    private func refreshHistory() {
        let steps = (try? core?.call(["cmd": "history"], as: HistoryReply.self)) ?? HistoryReply()
        if steps != history { history = steps }
    }
    var selectedComponent: ProjectInfo.ComponentInfo? {
        componentID.flatMap { id in project?.components.first { $0.id == id } }
    }
    var errors: Int { reply?.diagnostics.filter(\.isError).count ?? 0 }
    var warnings: Int { (reply?.diagnostics.count ?? 0) - errors + languageProblems.count }

    /// "All checks pass", or e.g. "2 errors, 1 warning".
    var checksSummary: String {
        var parts: [String] = []
        if errors > 0 { parts.append("\(errors) error\(errors == 1 ? "" : "s")") }
        if warnings > 0 { parts.append("\(warnings) warning\(warnings == 1 ? "" : "s")") }
        return parts.isEmpty ? "All checks pass" : parts.joined(separator: ", ")
    }

    /// The Checks tab's label: its count when anything needs a look.
    var checksTabTitle: String {
        let count = errors + warnings
        return count == 0 ? InspectorTab.checks.rawValue : "\(InspectorTab.checks.rawValue) · \(count)"
    }

    /// Opens a project in place of the one that is open, once its files have
    /// been read. That can take long, and the window stays usable meanwhile.
    func open(_ url: URL) {
        stopOpening()
        welcoming = false
        openingSlowly = Task {
            try await Task.sleep(for: .milliseconds(500))
            // It may have been opened between the end of the wait and now.
            try Task.checkCancellation()
            let name = url.deletingPathExtension().lastPathComponent
            openingName = name
            announce("Opening \(name)")
        }
        opening = Task {
            let result: Result<Core, Error>
            do { result = .success(try await Core.open(url)) } catch { result = .failure(error) }
            // Another project was chosen since, or none.
            guard !Task.isCancelled else { return }
            let waited = openingName != nil
            stopOpening()
            switch result {
            case .success(let core):
                show(core, at: url)
                if waited { announce("Opened \(project?.name ?? "the project")") }
            case .failure(let error):
                report(error, "Couldn’t open the project")
                welcome()
            }
        }
    }

    /// Offers to make or open a project when there is none.
    func welcome() { welcoming = core == nil }

    func cancelOpening() {
        stopOpening()
        welcome()
        announce("Canceled")
    }

    private func stopOpening() {
        opening?.cancel()
        opening = nil
        openingSlowly?.cancel()
        openingSlowly = nil
        openingName = nil
    }

    private func show(_ core: Core, at url: URL) {
        do {
            self.core = core
            reading = nil
            filesHeld = false
            gitSync = nil
            gitSyncSlow = false
            gitReader = Host.hasGit ? GitReader(core.root) : nil
            git = nil
            gitBranches = []
            historyError = nil
            viewModesKey = url.standardizedFileURL.path
            viewChoices = [:]
            libraryItem = nil
            sectionRow = nil
            showAllScreens = false
            switchingScreens = true
            showAllPlatforms = false
            switchingScreens = false
            localeChoice = nil
            project = try core.call(["cmd": "project"], as: ProjectInfo.self)
            // "System" follows the Mac into and out of dark mode.
            appearanceWatch = Host.watchAppearance { [weak self] in self?.showViewModes() }
            loadTokens()
            loadFonts()
            outside.reset()
            gitScreens = []
            comparing = nil
            conflicts = nil
            showingPulls = false
            gitMessage = ""
            historyNote = nil
            choosingRepository = nil
            syncWarning = nil
            // Opened in the last project while this one was being read.
            creatingScreen = false
            sectionSheet = nil
            promoting = nil
            componentizing = nil
            renaming = nil
            UserDefaults.standard.set(url.path, forKey: "lastProject")
            Host.noteOpened(url)
            screenID = (project?.allScreens.first?.id).map { screen(openedBy: $0, opening: true) }
            loadViewModes()
            loadViewLocale()
            reload(fit: true)
            if Host.hasGit { gitChecks.open() }
            startWatching()
            shareStateWithAgents()
        } catch {
            report(error, "Couldn’t open the project")
        }
    }

    func reload(fit: Bool = false) {
        if showAllPlatforms, platforms.isEmpty {
            // The others are gone, or no longer the same view. This reloads.
            quietly { showAllPlatforms = false }
            return
        }
        refreshHistory()
        guard let core, let request = command("screen") else { reply = nil; board = []; return }
        do {
            reply = try core.call(request, as: ScreenReply.self)
            if let state, reply?.states[state] == nil {
                // Undone, or taken out of the file by someone else.
                self.state = nil
                return
            }
            board = showsBoard ? (try core.call(boardRequest(request), as: BoardReply.self)).frames : []
            loadAllScreens()
            indexSources()
            loadStrings()
            updateTokens()
            if let sel = selection, reply?.screen.node(sel) == nil { selection = nil }
            revision += 1
            pathsDocumentChanged()
            outside.documentChanged()
            if fit { fitRequest += 1 }
        } catch {
            report(error, "Couldn’t open the project")
        }
    }

    private func boardRequest(_ request: [String: Any]) -> [String: Any] {
        ["cmd": "board", "screen": request["screen"] as Any, "platforms": showAllPlatforms, "modes": viewModes, "locale": viewLocale ?? NSNull()]
    }

    func loadTokens() {
        tokenModes = modesShown(on: selection)
        tokens = (try? core?.call(["cmd": "tokens", "modes": tokenModes], as: TokensReply.self))?.tokens ?? []
    }

    /// Token pickers show values in the modes the selection is drawn in.
    private func updateTokens() {
        if tokenModes != modesShown(on: selection) { loadTokens() }
    }

    private func indexSources() {
        sources = [:]
        parents = [:]
        func go(_ node: JSONValue, parent: String?) {
            guard let id = node["id"]?.string else { return }
            sources[id] = node
            parents[id] = parent
            node["children"]?.array?.forEach { go($0, parent: id) }
        }
        reply?.document["children"]?.array?.forEach { go($0, parent: nil) }
        indexSlots()
    }

    /// Whether auto layout decides where this layer goes.
    func isPlacedByLayout(_ id: String) -> Bool {
        guard let parent = parents[id] else { return false }
        return hasLayout(parent) && sources[id]?["absolute"]?.bool != true
    }

    /// Agents, the CLI and git edit the same files; pick their changes up.
    private var stateSink: AnyCancellable?

    /// Shares the screen, breakpoint, state and selection with agents (MCP
    /// `screens_selection`, `screens selection`) whenever they change, so "make
    /// this bigger" needs no extra context. The core writes a small file
    /// outside the project, removed when the window closes.
    private func shareStateWithAgents() {
        stateSink = Publishers.CombineLatest4($screenID, $breakpoint, $showAll, $selection)
            .combineLatest($state)
            .debounce(for: .milliseconds(50), scheduler: RunLoop.main)
            .sink { [weak self] _ in self?.publishState() }
    }

    /// `active` marks this as the window the designer is using, when it
    /// becomes key, so agents read the front window when several are open.
    func publishState(active: Bool = false) {
        guard let core else { return }
        var request: [String: Any] = [
            "cmd": "publish_state",
            "showAll": showAll,
            "selection": selection.map { [$0] } ?? [],
            "active": active,
        ]
        if let screenID { request["screen"] = screenID }
        if let breakpoint { request["breakpoint"] = breakpoint }
        if let state { request["state"] = state }
        // The modes in view stay the designer's own: agents work in the design's.
        // Sharing is best effort: a full disk must not interrupt editing.
        _ = try? core.call(request)
    }

    private func startWatching() {
        timer?.invalidate()
        timer = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in
            Task { @MainActor in
                self?.lookForChanges()
                self?.outside.tick()
            }
        }
    }

    /// Picks up what changed on disk, a moment later: the files are read in the
    /// background, as that can take long. An outside change is one undo step,
    /// and `outside` says what it did; the app's own, such as a discard, is not
    /// reported, as whoever did it knows.
    func lookForChanges() {
        guard let core else { return }
        ticks += 1
        // Git: after edits, and every 10 seconds for commits made elsewhere.
        // While a slow check runs, the next one waits for a later tick.
        if Host.hasGit, (revision != gitRevision && ticks % 4 == 0) || ticks % 20 == 0, !gitChecks.running {
            gitRevision = revision
            gitChecks.start()
        }
        guard !readingFiles,
              let r = try? core.call(["cmd": "reload_if_changed", "track": true, "later": true], as: ChangedReply.self) else { return }
        if r.changed { showOutsideChanges() }
        guard r.pending == true else { return }
        reading = Task {
            // Read again on a later tick when files changed meanwhile, or when
            // one can't be read, such as while an agent is writing it.
            let taken = try? await core.readAgain(fonts: r.fonts == true) { self.core === core }
            guard self.core === core else { return }
            reading = nil
            if taken?.changed == true { showOutsideChanges() }
        }
    }

    /// Runs a git command that uses the project's files in the background. No
    /// edit can be made meanwhile, so none is lost, overwritten or committed by
    /// surprise. An agent's last edit is picked up first, so it is its own undo
    /// step. `landed` says what the reply did to the files: put changes back
    /// ("edit"), went to another commit ("commit"), or nothing.
    func changeFiles<T: Decodable & Sendable>(_ core: Core, _ command: String, _ arguments: [String: Any] = [:],
                                              as type: T.Type, landed: (T) -> String?) async throws -> T {
        while true {
            await reading?.value
            guard self.core === core else { throw CancellationError() }
            let r = try core.call(["cmd": "hold_files"], as: ChangedReply.self)
            if r.changed { showOutsideChanges() }
            if r.pending != true { break }
            if try await take(core, fonts: r.fonts == true)?.changed == true { showOutsideChanges() }
        }
        filesHeld = true
        // Another project has files of its own to hold.
        defer { if self.core === core { filesHeld = false } }
        let reply: T
        do {
            reply = try await Core.remoteCall(command, arguments, at: core.root, as: type)
        } catch {
            _ = try? core.call(["cmd": "release_files"])
            throw error
        }
        guard self.core === core else { throw CancellationError() }
        guard let landed = landed(reply) else {
            try core.call(["cmd": "release_files"])
            return reply
        }
        var r = try core.call(["cmd": "release_files", "landed": landed], as: ChangedReply.self)
        while r.pending == true {
            guard let taken = try await take(core, fonts: r.fonts == true) else { throw CancellationError() }
            r = taken
        }
        showOutsideChanges()
        return reply
    }

    private func take(_ core: Core, fonts: Bool) async throws -> ChangedReply? {
        let result = Task { try await core.readAgain(fonts: fonts) { self.core === core } }
        // The timer leaves the files alone meanwhile.
        reading = Task { _ = try? await result.value }
        defer { if self.core === core { reading = nil } }
        return try await result.value
    }

    private func showOutsideChanges() {
        showProjectFromDisk()
        outside.refresh()
    }

    /// Shows the project again after its files changed as a whole, keeping
    /// the screen and breakpoint when they are still there.
    func showProjectFromDisk() {
        guard let core else { return }
        let before = project
        project = try? core.call(["cmd": "project"], as: ProjectInfo.self)
        loadTokens()
        loadFonts()
        leaveMissingScreen(before)
        // The breakpoint may have been removed, or taken out of the design system.
        if let bp = breakpoint, !screenBreakpoints.contains(where: { $0.name == bp }) {
            breakpoint = nil
            return
        }
        reload()
    }

    /// Reads which fonts there are, when a project opens or its files change.
    private func loadFonts() {
        fontStyles = [:]
        fonts = (try? core?.call(["cmd": "fonts"], as: FontsReply.self)) ?? FontsReply(fonts: [], installed: [])
    }

    /// The weights and styles a font family comes in; nil when it is missing.
    func fontStyles(of family: String) -> FontStylesReply.Styles? {
        if let known = fontStyles[family] { return known }
        let reply = try? core?.call(["cmd": "font_styles", "family": family], as: FontStylesReply.self)
        fontStyles[family] = .some(reply?.styles)
        return reply?.styles
    }

    /// The project's own files for a font family; empty when it has none.
    func fontFiles(for family: String?) -> [URL] {
        guard let family else { return [] }
        let own = fonts.fonts.first { $0.family.caseInsensitiveCompare(family) == .orderedSame }
        return (own?.files ?? []).map { URL(fileURLWithPath: $0) }
    }

    // MARK: Editing

    func select(at point: CGPoint, slack: Double) {
        selection = layer(at: point, slack: slack)
    }

    /// The topmost layer at a point in screen points, without selecting it.
    /// Clicks up to `slack` points from a path's line pick it. `frame` looks in
    /// another breakpoint or platform than the one edited.
    func layer(at point: CGPoint, slack: Double, in frame: BoardFrame? = nil) -> String? {
        guard let core, var request = command("hit", ["x": point.x, "y": point.y, "slack": slack]) else { return nil }
        if let frame {
            request["breakpoint"] = frame.breakpoint
            request["screen"] = frame.screen
        }
        return (try? core.call(request, as: HitReply.self))?.node
    }

    /// Moves the selection by whole points. Nodes placed by auto layout refuse.
    /// Returns whether it moved.
    @discardableResult
    func moveSelection(dx: Double, dy: Double) -> Bool {
        guard let core, let selection, sources[selection] != nil, dx != 0 || dy != 0,
              let request = command("move", ["node": selection, "dx": dx, "dy": dy]) else { return false }
        if isPlacedByLayout(selection) {
            Host.beep()
            announce("Placed by auto layout")
            return false
        }
        do {
            try core.save(request)
            reload()
            return true
        } catch {
            report(error, "Change not applied")
            Host.beep()
            return false
        }
    }

    /// Sets a field on a layer (`nil` removes it). The core refuses changes that
    /// break the design system or accessibility rules; the inspector then
    /// says why, and VoiceOver reads it. Returns whether the change was saved.
    /// `place` is where the change was started, if something else may be shown
    /// by now. A layer there can have the same id.
    @discardableResult
    func set(_ field: String, _ value: Any?, on node: String, at place: EditPlace? = nil) -> Bool {
        if let place, place != editPlace { return setElsewhere(field, value, on: node, at: place) }
        // The layer can be gone when a field commits late.
        guard sources[node] != nil,
              let request = command("set", ["node": node, "field": field, "value": value ?? NSNull()]) else { return false }
        return apply(request, field, on: node)
    }

    /// Saves a change to what isn't shown anymore, so a refusal can't go beside its field.
    private func setElsewhere(_ field: String, _ value: Any?, on node: String, at place: EditPlace) -> Bool {
        guard let core else { return false }
        var request: [String: Any] = ["cmd": "set", "screen": place.screen, "node": node, "field": field, "value": value ?? NSNull()]
        request["breakpoint"] = place.breakpoint
        if let state = place.state {
            request["state"] = state
            request["asShown"] = true
        }
        defer { reload() }
        do {
            try core.save(request)
            return true
        } catch CoreError.rejected(let reasons) {
            report(CoreError.message(reasons.joined(separator: "\n")), "Change not applied")
        } catch {
            report(error, "Change not applied")
        }
        return false
    }

    /// Runs an edit to what a layer's field shows. False when it was refused,
    /// which the inspector then says.
    func apply(_ request: [String: Any], _ field: String, on node: String) -> Bool {
        guard let core else { return false }
        do {
            try core.save(request)
            refusal = nil
            reload()
            return true
        } catch CoreError.rejected(let reasons) {
            refuse(field, on: node, reasons, pending: false)
            // The canvas may still show a preview of the refused value.
            reload()
            return false
        } catch {
            report(error, "Change not applied")
            reload()
            return false
        }
    }

    /// Shows a change on the canvas before it is saved, while a field is
    /// still being typed in. Each call replaces the last; `set` saves the
    /// final value as one undo step. Values the core cannot show yet (a half
    /// typed number) leave the last preview up. Layers keep their saved
    /// values in `sources`, so the inspector does not follow its own drafts.
    func preview(_ field: String, _ value: Any?, on node: String) {
        preview(["field": field, "value": value ?? NSNull()], field, on: node)
    }

    /// The same for edits to a path's points, which `editPath` saves.
    func previewPath(_ edits: [[String: Any]], on node: String) {
        preview(["edits": edits], "d", on: node)
    }

    func preview(_ change: [String: Any], _ field: String, on node: String) {
        guard let core, sources[node] != nil,
              let request = command("preview", change.merging(["node": node]) { $1 }),
              let shown = try? core.call(request, as: ScreenReply.self) else { return }
        reply = shown
        if showAll {
            board = (try? core.call(boardRequest(request), as: BoardReply.self))?.frames ?? board
        }
        loadAllScreens()
        revision += 1
        let reasons = (shown.rejected ?? []).map { inModes($0.message, $0.modes) }
        if !reasons.isEmpty {
            refuse(field, on: node, reasons, pending: true)
        } else if refusal?.pending == true {
            refusal = nil
        }
    }

    /// Drops a preview without saving it, and shows the saved design again.
    func endPreview() {
        guard let core else { return }
        _ = try? core.call(["cmd": "end_preview"])
        if refusal?.pending == true { refusal = nil }
        reload()
    }

    func clearRefusal() { refusal = nil }

    func refuse(_ field: String, on node: String, _ reasons: [String], pending: Bool) {
        let new = Refusal(node: node, field: field, reasons: reasons, pending: pending)
        guard new != refusal else { return }
        refusal = new
        if !pending { Host.beep() }
        announce("\(new.title). \(reasons.joined(separator: " "))")
    }

    // MARK: Adding, deleting, undo

    /// Places a new layer with the current tool. `rect` is in screen points; a
    /// click has no size. Without a rect (from the keyboard) the layer goes
    /// into the selected frame, or beside the selected layer.
    func place(_ rect: CGRect? = nil) {
        if tool == .pen || tool == .pencil { return placePath() }
        guard let core, let reply, tool != .select, var request = command("add_node") else { return }
        let anchor = rect?.origin ?? CGPoint(x: reply.screen.width / 2, y: reply.screen.height / 2)
        let parent = rect == nil ? selectedFrame : reply.screen.frame(at: anchor)
        let inLayout = parent.map { hasLayout($0.id) } ?? false

        var node: [String: Any] = ["id": newID(tool.baseID)]
        if !inLayout {
            // Positions are relative to the frame the layer lands in.
            let origin = parent?.rect.cgRect.origin ?? .zero
            var x = anchor.x - origin.x
            if parent?.mirrored == true, reply.screen.rightToLeft == true, let parent, let rect {
                // In a frame that is turned around, from its right edge.
                x = parent.rect.cgRect.maxX - rect.maxX
            }
            node["x"] = max(0, (rect == nil ? 24 : x).rounded())
            node["y"] = max(0, (rect == nil ? 24 : anchor.y - origin.y).rounded())
        }
        let drawn = rect.map { $0.width >= 4 && $0.height >= 4 } ?? false
        var variants: [[String: Any]] = []
        switch tool {
        case .select, .comment, .pen, .pencil: return
        case .frame:
            node["type"] = "frame"
            node["name"] = "Frame"
            node["width"] = drawn ? rect!.width.rounded() : 160
            node["height"] = drawn ? rect!.height.rounded() : 120
            // A frame needs a fill to be seen; use a surface that differs from the page.
            let page = tokens.first { $0.reference == reply.document["fill"]?.string }?.hex
            node["fill"] = tokens.first { $0.type == "color" && $0.path.contains("surface") && $0.hex != page }?.reference
            variants = [node]
        case .text:
            node["type"] = "text"
            node["text"] = "Text"
            if drawn { node["width"] = rect!.width.rounded() }
            let typography = tokens.filter { $0.type == "typography" }
            var style: [String: Any] = [:]
            style["typography"] = (typography.first { $0.path.contains("body") } ?? typography.first)?.reference
            // The core refuses unreadable text, so try each text color until one
            // has enough contrast with what is behind it.
            let colors = tokens.filter { $0.type == "color" && $0.path.contains("text") }
                .sorted { $0.path.contains("primary") && !$1.path.contains("primary") }
            variants = colors.map { color in
                style["color"] = color.reference
                return node.merging(["style": style]) { $1 }
            }
            if variants.isEmpty { variants = [node.merging(["style": style]) { $1 }] }
        case .component(let id):
            node["type"] = "instance"
            node["component"] = id
            variants = [node]
        }

        request.merge(container(parent?.id)) { $1 }
        if inLayout, rect != nil, let parent, let slot = flowSlot(among: parent.listedChildren, in: parent.id, at: anchor) {
            request["index"] = storedIndex(in: parent.id, place: slot.index)
        }
        var failure: Error?
        for variant in variants {
            request["node"] = variant
            do {
                try core.save(request)
                tool = .select
                reload()
                selection = variant["id"] as? String
                inspectorTab = .design
                if overriding { announce(placed("Added")) }
                return
            } catch { failure = failure ?? error }
        }
        if let failure { report(failure, "Couldn’t add the layer") }
    }

    /// The selected frame or slot, or else the one around the selected layer.
    var selectedFrame: DocNode? {
        guard let selection else { return nil }
        let id = ([selection] + ancestors(of: selection)).first(where: takesLayers)
        return id.flatMap { reply?.screen.node($0) }
    }

    /// Where a point falls among some layers of an auto layout frame: a place
    /// in `layers`, and a line in the gap. Nil when none of them is in the flow.
    func flowSlot(among layers: [DocNode], in frame: String, at p: CGPoint) -> (index: Int, line: CGRect)? {
        let placed = layers.enumerated().filter { isPlacedByLayout($0.element.id) }
        guard let slot = FlowSlot(at: p, among: placed.map(\.element.rect.cgRect),
                                  row: isRow(frame),
                                  wraps: slots[frame]?.wrap ?? sources[frame]?["layout"]?["wrap"]?.bool ?? false,
                                  rightToLeft: reply?.screen.rightToLeft == true) else { return nil }
        // Layers outside the flow can sit between the ones in it.
        let index = slot.index < placed.count ? placed[slot.index].offset : placed[slot.index - 1].offset + 1
        return (index, slot.line)
    }

    func newID(_ base: String) -> String {
        var id = base
        var n = 2
        while sources[id] != nil { id = "\(base)-\(n)"; n += 1 }
        return id
    }

    func deleteSelection() {
        guard let selection else {
            Host.beep()
            return
        }
        delete(selection)
    }

    func delete(_ id: String) {
        guard let core, sources[id] != nil, let request = command("remove_node", ["node": id]) else {
            Host.beep()
            return
        }
        let name = reply?.screen.node(id)?.displayName ?? id
        do {
            try core.save(request)
            reload()
            // In a state or at a breakpoint the layer is hidden there, not deleted.
            announce(overriding ? placed("Hid \(name)") : "Deleted \(name)")
        } catch {
            report(error, "Couldn’t delete the layer")
        }
    }

    /// While the pen is drawing, undo takes back its last point.
    /// Returns why it failed, or nil once it is done.
    @discardableResult
    func undo() -> String? {
        if penDraft != nil {
            removePenPoint()
            return nil
        }
        return step("undo", "Undone", "Undid")
    }
    @discardableResult
    func redo() -> String? { step("redo", "Redone", "Redid") }

    private func step(_ command: String, _ done: String, _ verb: String) -> String? {
        guard let core else { return nil }
        do {
            let reply = try core.save(["cmd": command])
            // Undo can change the project too, such as the screen order or a
            // language, which the canvas has to know before it asks for it.
            let before = project
            refreshProject()
            leaveMissingScreen(before)
            reload()
            // Name an agent's or git's change, so it is clear whose edit went.
            if reply["outside"] as? Bool == true {
                let files = reply["files"] as? [String] ?? []
                let summary = OutsideChange(outside: true, files: files).summary
                announce("\(verb) outside change to \(summary)")
            } else {
                announce(done)
            }
            return nil
        } catch {
            Host.beep()
            announce(error.localizedDescription)
            return error.localizedDescription
        }
    }

    /// The screen's layers in the order VoiceOver reads them.
    private var layersInOrder: [String] {
        (reply?.readingOrder ?? []).map { $0.node.components(separatedBy: "/").first ?? $0.node }.reduce(into: []) { acc, id in
            if acc.last != id { acc.append(id) }
        }
    }

    /// Whether there is a layer to select before starting over.
    func hasNext(backwards: Bool) -> Bool {
        let ids = layersInOrder
        return !ids.isEmpty && (selection == nil || selection != (backwards ? ids.first : ids.last))
    }

    /// Tab order: the reading order VoiceOver uses.
    func selectNext(backwards: Bool = false) {
        let ids = layersInOrder
        guard !ids.isEmpty else { return }
        guard let current = selection, let i = ids.firstIndex(of: current) else {
            selection = backwards ? ids.last : ids.first
            return
        }
        let next = (i + (backwards ? ids.count - 1 : 1)) % ids.count
        selection = ids[next]
    }

    /// The name for a picture of the screen. It shows the language and modes in
    /// view, so its name says so.
    var pictureName: String {
        let language = viewLocale.map { ".\($0)" } ?? ""
        let modes = viewModes.sorted { $0.key < $1.key }.map { ".\($0.value)" }.joined()
        let suffix = (stateIsDesigned ? "-\(state ?? "")" : "") + (breakpoint.map { "@\($0)" } ?? "") + language + modes
        return "\(screenID ?? "screen")\(suffix).png"
    }

    /// False when it could not be written, which an alert says.
    @discardableResult
    func exportPNG(to url: URL) -> Bool {
        guard let core, let request = command("export_png", ["path": url.path, "scale": 2.0]) else { return false }
        do {
            try core.call(request)
            return true
        } catch {
            report(error, "Couldn’t export the screen")
            return false
        }
    }

    /// Sets the project's canvas color for everyone in one appearance, or
    /// clears it (`nil`): dark then uses the light color, and light uses each
    /// person's Settings.
    func setCanvasBackground(_ hex: String?, dark: Bool) {
        guard let core else { return }
        do {
            try core.call(["cmd": "set_canvas_background", "appearance": dark ? "dark" : "light",
                           "color": hex.map { $0 as Any } ?? NSNull()])
            refreshProject()
        } catch {
            report(error, "Couldn’t change the canvas color")
        }
    }

    /// A CSS color (hex, oklch(), color(display-p3 …)…) as the sRGB hex the
    /// canvas draws, or nil when it isn't a color.
    func cssHex(_ css: String) -> String? {
        (try? core?.call(["cmd": "parse_color", "css": css]))?["hex"] as? String
    }

    /// Whether the project only allows design tokens (`strictTokens`).
    var strictTokens: Bool { project?.strictTokens ?? false }

    /// Turns the `strictTokens` rule on or off in screens.json.
    func setStrictTokens(_ on: Bool) {
        guard let core else { return }
        do {
            try core.save(["cmd": "set_strict_tokens", "on": on])
            refreshProject()
            announce(on ? "Only design tokens allowed" : "Raw values allowed")
        } catch {
            report(error, "Couldn’t change the token rule")
        }
    }

    /// The canvas color to draw for an appearance, as `0xRRGGBBAA`.
    func canvasBackground(dark: Bool) -> UInt32 {
        project?.canvas.color(dark: dark).flatMap { AppSettings.rgba(hex: $0.hex) }
            ?? AppSettings.canvasBackground(dark: dark)
    }

    func report(_ error: Error, _ title: String) {
        errorTitle = title
        errorMessage = error.localizedDescription
    }

    private func announceSelection() {
        guard let node = selectedNode else { return }
        let entry = reply?.readingOrder.first { $0.node == node.id }
        let role = entry?.role ?? node.unfilled?.lowercased() ?? node.kind
        let name = entry?.name ?? node.displayName
        let frame = parents[node.id].map { ", in \(layerName($0))" } ?? ""
        announce("Selected \(name), \(role)\(frame)")
    }

    func announce(_ message: String, priority: AnnouncementPriority = .high, follows: Bool = false, afterSheet: Bool = false, movesFocus: Bool = false) {
        Host.announce(message, priority: priority, follows: follows, afterSheet: afterSheet, movesFocus: movesFocus)
    }
}

/// A change to a field that the design system or accessibility rules refuse.
struct Refusal: Equatable {
    let node: String
    let field: String
    let reasons: [String]
    /// True while the change is only previewed, before it is saved.
    let pending: Bool

    var title: String { pending ? "This change can’t be saved" : "Change not applied" }
}
