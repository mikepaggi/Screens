import SwiftUI
import UniformTypeIdentifiers

/// What a sidebar row stands for. One selection type keeps SwiftUI from
/// mistaking a layer or component row for a screen.
enum SidebarItem: Hashable {
    case allScreens
    case screen(String)
    case layer(String)
    /// The design system, or a component or token of it.
    case library(LibraryItem)
    /// A section or one of its notes.
    case section(SectionRow)
}

struct Sidebar: View {
    enum Tab: String, CaseIterable, Identifiable {
        case layers = "Layers", library = "Library"
        var id: Self { self }
    }

    @ObservedObject var model: DocumentModel
    @ObservedObject var outside: OutsideChanges
    @State private var tab = Tab.layers
    @State private var collapsed: Set<String> = []
    @State private var closedSections: Set<String> = []
    @State private var query = ""
    /// The height of all the rows above the layers, and of the space for both.
    @State private var screensHeight: CGFloat = 200
    @State private var height: CGFloat = 0
    /// The height the person gave the Screens list; 0 to fit its rows.
    @AppStorage("screensListHeight") private var chosenHeight = 0.0
    /// Sidebar icon size in System Settings > Appearance.
    @Environment(\.sidebarRowSize) private var rowSize

    /// Rows start from the size macOS gives sidebars and grow from there. Nil
    /// at the default text size, where the list does it.
    private var rowFont: Font? {
        switch rowSize {
        case .small: .control(.subheadline)
        case .large: .control(.title3)
        default: .control()
        }
    }

    private var selection: Binding<SidebarItem?> {
        Binding(
            get: {
                if let row = model.sectionRow { return .section(row) }
                if let item = model.libraryItem { return .library(item) }
                if let l = model.selection { return .layer(l) }
                // Stays picked while a screen is picked on the canvas, so that
                // each screen's own row opens it.
                if model.showAllScreens { return .allScreens }
                return model.screenID.map(SidebarItem.screen)
            },
            set: { item in
                if case .section(let row)? = item { return model.pick(row) }
                model.sectionRow = nil
                switch item {
                case .section?: break
                case .allScreens?:
                    model.backToAllScreens()
                case .screen(let id)?:
                    model.libraryItem = nil
                    model.selection = nil
                    model.openScreen(id)
                case .layer(let id)?:
                    model.libraryItem = nil
                    model.selection = id
                case .library(let item)?:
                    model.selection = nil
                    model.libraryItem = item
                    model.inspectorTab = .design
                case nil:
                    model.selection = nil
                    model.libraryItem = nil
                }
            })
    }

    var body: some View {
        Group {
            switch tab {
            case .layers: screensAndLayers
            case .library: list { library }
            }
        }
        .safeAreaBar(edge: .top) {
            VStack(spacing: 8) {
                NeutralTabs(label: "Sidebar", tabs: Tab.allCases, title: \.rawValue, selection: $tab)
                if tab == .library { SearchField(prompt: "Filter library", text: $query).followsTextSize() }
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 8)
        }
        .onKeyPress(.leftArrow) { fold(true) }
        .onKeyPress(.rightArrow) { fold(false) }
        .onDeleteCommand { model.sectionRow == nil ? model.deleteSelection() : model.deleteSectionRow() }
        // The Edit menu's Cut, Copy and Paste act on the selected layer.
        .onCopyCommand { clipboardItems() }
        .onCutCommand {
            defer { if let id = model.selection { model.delete(id) } }
            return clipboardItems()
        }
        .onPasteCommand(of: [.plainText]) { _ in model.paste(near: model.selection) }
        .onExitCommand { model.closeLibraryItem() }
        .onChange(of: model.selection) { _, id in reveal(id) }
        // A new section, note or screen shows even in a section that was closed.
        .onChange(of: model.sectionRow) { _, row in
            if case .note(let section, _)? = row { closedSections.remove(section) }
        }
        .onChange(of: model.currentScreen?.section) { _, section in section.map { _ = closedSections.remove($0) } }
        // Back to Layers is back to the screen, and a use of a component or token
        // opened on its screen is a layer.
        .onChange(of: tab) { if tab == .layers { model.closeLibraryItem() } }
        .onChange(of: model.libraryItem) { if model.libraryItem == nil, model.selection != nil { tab = .layers } }
    }

    private func list(@ViewBuilder _ rows: () -> some View) -> some View {
        // The list sets a font of its own, so this goes inside it.
        List(selection: selection) { Group(content: rows).font(rowFont) }
            .listStyle(.sidebar)
    }

    /// Two lists, so that many screens scroll by themselves and leave the
    /// layers in view. The screens take the height of their rows, up to half,
    /// until the person moves the divider.
    private var screensAndLayers: some View {
        VStack(spacing: 0) {
            ScrollViewReader { reader in
                list {
                    screens
                    explorations
                }
                // A new screen, or one picked on the canvas, can be out of sight.
                .onChange(of: model.screenID) { _, id in
                    guard let id else { return }
                    reader.scrollTo(ScreenListRow.screen(id))
                    reader.scrollTo(id)
                }
            }
            .accessibilityLabel("Screens")
            .onScrollGeometryChange(for: CGFloat.self) { $0.contentSize.height } action: { screensHeight = $1 }
            .frame(height: model.reply == nil ? nil : shownHeight)
            if model.reply != nil {
                ListDivider(height: shownHeight, range: heights, chosen: $chosenHeight)
                    // Its handle reaches over both lists.
                    .zIndex(1)
                list { layers }
                    // A list ignores content margins here.
                    .padding(.top, 8)
                    .accessibilityLabel("Layers")
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
    }

    /// How tall the Screens list can be, with some of both lists in view.
    private var heights: ClosedRange<CGFloat> {
        let least = TextSize.panel(80, growth: 1)
        return least...max(least, height - least)
    }

    private var shownHeight: CGFloat {
        guard chosenHeight > 0 else { return min(screensHeight, height / 2) }
        return min(max(chosenHeight, heights.lowerBound), heights.upperBound)
    }

    private func clipboardItems() -> [NSItemProvider] {
        guard let id = model.selection, let json = model.layerJSON(id) else { return [] }
        return [NSItemProvider(object: json as NSString)]
    }

    /// Opens the groups around a layer picked on the canvas.
    private func reveal(_ id: String?) {
        if let id { collapsed.subtract(model.ancestors(of: id)) }
    }

    /// A layer in the list, and the frames it is inside, outermost first.
    private struct Row {
        let node: DocNode
        let path: [String]
        var depth: Int { path.count }
    }

    /// Visible layers with the frames around them. The list is flat because
    /// SwiftUI's outline rows linger after a group loses its last child.
    private func rows(_ screen: DocScreen) -> [Row] {
        var out: [Row] = []
        func go(_ nodes: [DocNode], _ path: [String]) {
            for n in nodes {
                out.append(Row(node: n, path: path))
                if !collapsed.contains(n.id) { go(n.listedChildren, path + [n.id]) }
            }
        }
        go(screen.children, [])
        return out
    }

    /// Drag reordering in the layers list. Dropped among its siblings, a
    /// layer moves in their order, which is also its auto layout and reading
    /// order; at a breakpoint, that order changes from there up. Dropped
    /// anywhere else, it moves into the frame of the row it lands above, in
    /// every layout. Right under an empty slot is in that slot. From the keyboard, Bring Forward and Send Backward
    /// (Cmd-] and Cmd-[) reorder, and Move Into Frame Above and Move Out of
    /// Frame (Option-Cmd-Right and Left Arrow) nest.
    private func move(_ from: IndexSet, _ to: Int, in visible: [Row]) {
        guard from.count == 1, let i = from.first else { return }
        let id = visible[i].node.id
        let depths = visible.map(\.depth), parents = visible.map { model.parents[$0.node.id] }
        let name = visible[i].node.displayName
        // Where it already is.
        guard to != i, to != i + 1 else { return }
        if let slot = Sidebar.slotTarget(to: to, depths: depths, parents: parents,
                                         slots: visible.map { $0.node.isSlotFrame ? $0.node.id : nil }) {
            guard model.canMove(id, into: slot.frame) else { return }
            model.moveInto(id, frame: slot.frame, place: slot.place, "Moved \(name) into \(model.layerName(slot.frame))")
            return
        }
        if let index = Sidebar.siblingIndex(moving: i, to: to, depths: depths, parents: parents) {
            guard model.shownPosition(of: id)?.index != index else { return }
            model.reorder(id, to: index, "Moved \(name)")
            return
        }
        let target = Sidebar.dropTarget(moving: i, to: to, depths: depths, parents: parents)
        guard model.canMove(id, into: target.frame) else { return }
        let into = target.frame.flatMap { f in visible.first { $0.node.id == f }?.node.displayName } ?? "the screen"
        model.moveInto(id, frame: target.frame, place: target.place, "Moved \(name) into \(into)")
    }

    /// The slot a row dropped before flat row `to` goes in, when that is right
    /// under a slot that lists no layers, or right above a slot, where only
    /// slots can be: the slot before that one, or else that one. `place` is
    /// nil for the end. `slots` has the id of each row that is a slot.
    static func slotTarget(to: Int, depths: [Int], parents: [String?], slots: [String?]) -> (frame: String, place: Int?)? {
        if to > 0, let slot = slots[to - 1], to == depths.count || depths[to] <= depths[to - 1] { return (slot, nil) }
        guard to < slots.count, let next = slots[to] else { return nil }
        if let before = (0..<to).last(where: { slots[$0] != nil && parents[$0] == parents[to] }) { return (slots[before]!, nil) }
        return (next, 0)
    }

    /// The frame (nil: the top level) of the row a row dropped before flat
    /// row `to` lands above, and its place among the rows shown there.
    static func dropTarget(moving i: Int, to: Int, depths: [Int], parents: [String?]) -> (frame: String?, place: Int) {
        let frame = to < depths.count ? parents[to] : nil
        let depth = to < depths.count ? depths[to] : 0
        let place = (0..<to).filter { $0 != i && depths[$0] == depth && parents[$0] == frame }.count
        return (frame, place)
    }

    /// Where a row dropped before flat row `to` lands among its siblings, or
    /// nil when that spot is outside its parent or inside a sibling's
    /// children. `depths` and `parents` describe the visible rows in order.
    static func siblingIndex(moving i: Int, to: Int, depths: [Int], parents: [String?]) -> Int? {
        let depth = depths[i], parent = parents[i]
        // The parent's rows span start..<end; the drop must fall in that span.
        var start = 0, end = depths.count
        if depth > 0 {
            guard let p = (0..<i).last(where: { depths[$0] == depth - 1 }) else { return nil }
            start = p + 1
            end = ((p + 1)..<depths.count).first { depths[$0] < depth } ?? depths.count
        }
        guard (start...end).contains(to) else { return nil }
        // Dropping right before a row deeper than this one would put it
        // between a sibling and that sibling's own layers.
        if to < end, depths[to] != depth { return nil }
        return (start..<to).filter { $0 != i && depths[$0] == depth && parents[$0] == parent }.count
    }

    /// Left and right arrows close and open the selected group or section.
    private func fold(_ close: Bool) -> KeyPress.Result {
        if case .section(let id)? = model.sectionRow {
            if close { closedSections.insert(id) } else { closedSections.remove(id) }
            return .handled
        }
        guard let node = model.selectedNode, !node.listedChildren.isEmpty else { return .ignored }
        if close { collapsed.insert(node.id) } else { collapsed.remove(node.id) }
        return .handled
    }

    private var screens: some View {
        Section {
            if model.reply != nil {
                NeutralLabel(title: "All", symbol: "square.grid.2x2")
                    .tag(SidebarItem.allScreens)
                    .spokenRow("All")
                    .accessibilityHint("Every screen on one canvas")
            }
            let list = model.project?.screenList(closed: closedSections) ?? []
            ForEach(list) { listRow($0) }
                // Dragging a screen reorders it; the order is saved in screens.json.
                .onMove { from, to in
                    if let i = from.first, from.count == 1 { model.dropRow(i, at: to, in: list) }
                }
        } header: {
            header("Screens")
        }
    }

    @ViewBuilder private var layers: some View {
        if let reply = model.reply {
            Section {
                let visible = rows(reply.screen)
                let around = Set(model.selection.map(model.ancestors) ?? [])
                ForEach(visible, id: \.node.id) { row in
                    LayerRow(node: row.node, path: row.path, around: around, inside: model.parents[row.node.id].map(model.layerName),
                             changed: outside.state(ofLayer: row.node.id), collapsed: $collapsed)
                        .tag(SidebarItem.layer(row.node.id))
                        .contextMenu { LayerActionItems(model: model, id: row.node.id) }
                        // Its component says where a slot is.
                        .moveDisabled(row.node.isSlotFrame)
                }
                .onMove { from, to in move(from, to, in: visible) }
            } header: {
                header("Layers")
            }
        }
    }

    /// A screen, a section, or a note in one.
    @ViewBuilder private func listRow(_ row: ScreenListRow) -> some View {
        switch row {
        case .screen(let id):
            if let screen = model.project?.screen(id) {
                screenRow(screen).padding(.leading, screen.section == nil ? 0 : Self.sectionIndent)
            }
        case .section(let id):
            if let section = model.project?.section(id) {
                SectionLabel(section: section, isOpen: !closedSections.contains(id)) {
                    if closedSections.remove(id) == nil { closedSections.insert(id) }
                }
                .tag(SidebarItem.section(.section(id)))
                .contextMenu { sectionMenu(.section(id)) }
                .moveActions(model.moves(of: .section(id)))
                .accessibilityActions { SectionItems(model: model, row: .section(id), asActions: true) }
            }
        case .note(let section, let id):
            if let note = model.project?.note(id, in: section) {
                let row = SectionRow.note(section: section, id: id)
                NoteLabel(note: note, section: model.project?.section(section)?.name ?? section)
                    .padding(.leading, Self.sectionIndent)
                    .tag(SidebarItem.section(row))
                    .contextMenu { sectionMenu(row) }
                    .moveActions(model.moves(of: row))
                    .accessibilityActions { SectionItems(model: model, row: row, asActions: true) }
            }
        }
    }

    /// Lines a section's rows up with its name.
    private static var sectionIndent: CGFloat { TextSize.panel(14, growth: 0.5) + 4 }

    @ViewBuilder private func sectionMenu(_ row: SectionRow) -> some View {
        SectionItems(model: model, row: row)
        Divider()
        MoveItems(moves: model.moves(of: row))
    }

    /// A screen, which says so when it is an exploration, and of what.
    private func screenRow(_ screen: ProjectInfo.ScreenInfo) -> some View {
        let of = screen.isExploration ? model.explorationTitle(screen) : nil
        let changed = OutsideBadge.spoken(outside.state(ofScreen: screen.id))
        let moves = model.moves(ofScreen: screen.id)
        let section = screen.section.flatMap { model.project?.section($0)?.name }.map { ", in \($0)" } ?? ""
        return HStack(spacing: 4) {
            NeutralLabel(title: screen.name, symbol: screen.isExploration ? "flask" : "iphone", caption: of)
            OutsideBadge(state: outside.state(ofScreen: screen.id))
        }
        .tag(SidebarItem.screen(screen.id))
        .spokenRow(screen.name, of?.lowercasedFirst, changed)
        .accessibilityHint("\(Int(screen.width)) by \(Int(screen.height)) points\(section)")
        .contextMenu {
            Button("Explore a Copy") { model.exploreCopy(of: screen.id) }
            if screen.isExploration { Button("Promote to Production…") { model.startPromoting(screen.id) } }
            Divider()
            ScreenSectionItems(model: model, screen: screen)
            if !screen.isExploration {
                Divider()
                MoveItems(moves: moves)
            }
        }
        .moveActions(moves)
        .sectionActions(model, screen)
        .accessibilityActions {
            Button("Explore a copy") { model.exploreCopy(of: screen.id) }
            if screen.isExploration { Button("Promote to production") { model.startPromoting(screen.id) } }
        }
    }

    /// Screens that try an idea and are in no section. They have no order to
    /// change, and each says which screen is the final one.
    @ViewBuilder private var explorations: some View {
        let screens = (model.project?.explorations ?? []).filter { $0.section == nil }
        if !screens.isEmpty {
            Section {
                ForEach(screens) { screenRow($0) }
            } header: {
                header("Exploration")
            }
        }
    }

    @ViewBuilder private var library: some View {
        if query.isEmpty, let system = model.project?.designSystem {
            Section {
                NeutralLabel(title: system.title, symbol: system.library?.isMissing == true ? "exclamationmark.triangle" : "swatchpalette", caption: system.source)
                    .tag(SidebarItem.library(.designSystem))
                    .spokenRow(system.title, system.source)
            } header: {
                header("Design System")
            }
        }
        // The project's own first, then what it shares with others.
        let components = (model.project?.components ?? []).filter { matches($0.name) }
        let tokens = model.tokens.filter { matches($0.path) }
        rows(components.filter { !$0.isShared }, tokens.filter { !$0.isShared }, suffix: "")
        rows(components.filter(\.isShared), tokens.filter(\.isShared), suffix: " (shared)")
    }

    @ViewBuilder private func rows(_ components: [ProjectInfo.ComponentInfo], _ tokens: [TokenInfo], suffix: String) -> some View {
        if !components.isEmpty {
            Section {
                ForEach(components) { c in
                    NeutralLabel(title: c.name, symbol: "square.on.square", isComponent: true).tag(SidebarItem.library(.component(c.id)))
                }
            } header: {
                header("Components" + suffix)
            }
        }
        ForEach(TokenGroup.make(tokens)) { group in
            Section {
                ForEach(group.tokens) { token in
                    TokenLabel(token: token)
                        .accessibilityAddTraits(.isStaticText)
                        .tag(SidebarItem.library(.token(token.path)))
                        .contextMenu { Button("Copy Reference") { token.copyReference() } }
                }
            } header: {
                header(group.name + suffix)
            }
        }
    }

    private func header(_ title: String) -> some View {
        Text(title).font(.control(.subheadline).map { $0.weight(.semibold) })
    }

    private func matches(_ name: String) -> Bool {
        query.isEmpty || name.localizedCaseInsensitiveContains(query)
    }
}

/// The line between the screens and the layers. Drag it, or press Up and Down
/// Arrow on it, to give either more room. Double-click it or press Return to
/// fit the screens again.
private struct ListDivider: View {
    let height: CGFloat
    let range: ClosedRange<CGFloat>
    /// 0 to fit the rows.
    @Binding var chosen: Double
    /// The height when the drag began.
    @State private var start: CGFloat?

    var body: some View {
        Divider()
            .overlay {
                Color.clear
                    .frame(height: 10)
                    .contentShape(.rect)
                    .pointerStyle(.rowResize)
                    .gesture(
                        // The divider moves with the drag, so not its own coordinates.
                        DragGesture(minimumDistance: 1, coordinateSpace: .global)
                            .onChanged { drag in
                                let from = start ?? height
                                start = from
                                set(from + drag.translation.height)
                            }
                            .onEnded { _ in start = nil })
                    .simultaneousGesture(TapGesture(count: 2).onEnded { chosen = 0 })
                    .help("Drag to resize. Double-click to fit the screens.")
                    // Only from the keyboard, so a drag leaves the focus where it was.
                    .focusable(interactions: .activate)
                    .onKeyPress(.upArrow) { step(-1) }
                    .onKeyPress(.downArrow) { step(1) }
                    .onKeyPress(.return) { chosen = 0; return .handled }
                    .accessibilityRepresentation {
                        Slider(value: Binding(get: { min(max(height, range.lowerBound), range.upperBound) }, set: { set($0) }), in: sliderRange, step: 20) {
                            Text("Height of Screens list")
                        }
                        .accessibilityValue("\(Int(height)) points")
                        .accessibilityAction(named: "Fit the screens") { chosen = 0 }
                    }
            }
    }

    /// A slider can't have an empty range, as before the first layout.
    private var sliderRange: ClosedRange<CGFloat> { range.lowerBound...max(range.upperBound, range.lowerBound + 20) }

    private func set(_ height: CGFloat) { chosen = min(max(height, range.lowerBound), range.upperBound) }

    private func step(_ direction: CGFloat) -> KeyPress.Result {
        set(height + direction * 20)
        return .handled
    }
}

/// Marks a row for something changed outside the app, at its trailing edge.
private struct OutsideBadge: View {
    let state: LayerState?

    var body: some View {
        if let state {
            Spacer(minLength: 4)
            Image(systemName: "\(state.symbol).circle.fill")
                .foregroundStyle(state.color)
                .help(Self.spoken(state)?.capitalized ?? "")
        }
    }

    static func spoken(_ state: LayerState?) -> String? { state.map { "\($0.rawValue) outside the app" } }
}

private struct LayerRow: View {
    let node: DocNode
    /// The frames it is inside, outermost first.
    let path: [String]
    /// The frames the selected layer is inside.
    let around: Set<String>
    /// The name of the frame it is in.
    let inside: String?
    /// What was done to it outside the app, until the person has seen it.
    let changed: LayerState?
    @Binding var collapsed: Set<String>

    private var isGroup: Bool { !node.listedChildren.isEmpty }
    private var isOpen: Bool { !collapsed.contains(node.id) }

    var body: some View {
        HStack(alignment: TextSize.scale > 1 ? .firstTextBaseline : .center, spacing: 4) {
            Button(action: toggle) {
                Image(systemName: "chevron.right")
                    .font(.ui(.caption2).bold())
                    .rotationEffect(.degrees(isOpen ? 90 : 0))
                    .frame(width: TextSize.panel(14, growth: 0.5), height: TextSize.scaled(20))
                    .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .foregroundStyle(around.contains(node.id) ? .primary : .secondary)
            .opacity(isGroup ? 1 : 0)
            .disabled(!isGroup)
            NeutralLabel(title: node.displayName, symbol: node.symbol, caption: node.unfilled, isComponent: node.component != nil || node.isSlotFrame, isStrong: around.contains(node.id))
                .lineLimit(TextSize.scale >= 1.3 ? 2 : 1)
            OutsideBadge(state: changed)
        }
        .padding(.leading, CGFloat(path.count) * IndentGuides.step)
        // Reaches past the row's own margins, so the lines of rows join up.
        .background(alignment: .leading) { IndentGuides(path: path, selected: around).padding(.vertical, -6) }
        .spokenRow(node.displayName, "level \(path.count + 1)", isGroup ? (isOpen ? "expanded" : "collapsed") : nil, node.unfilled?.lowercased(), OutsideBadge.spoken(changed))
        // A hint, so it comes last and people can turn it off.
        .accessibilityHint(inside.map { "In \($0)" } ?? "")
        .accessibilityActions {
            if isGroup { Button(isOpen ? "Collapse" : "Expand", action: toggle) }
        }
    }

    private func toggle() {
        if isOpen { collapsed.insert(node.id) } else { collapsed.remove(node.id) }
    }
}

extension DocNode {
    var symbol: String {
        if isSlotFrame { return "square.dashed" }
        if component != nil { return "square.on.square" }
        switch kind {
        case "frame": return "rectangle.dashed"
        case "text": return "textformat"
        case "image": return "photo"
        case "ellipse": return "circle"
        case "path": return "scribble"
        default: return "rectangle"
        }
    }
}
