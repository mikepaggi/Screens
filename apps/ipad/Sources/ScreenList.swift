import SwiftUI

/// The sidebar, laid out like the Mac app's: two lists, so that many screens
/// scroll by themselves and leave the layers in view. The screens take the height
/// of their rows, up to half, until the person moves the divider.
struct Sidebar: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var outside: OutsideChanges
    let canvas: CanvasRef
    /// The height of the rows of screens, and of the space for both lists.
    @State private var screensHeight: CGFloat = 200
    @State private var height: CGFloat = 0
    /// The height the person gave the screens; 0 to fit their rows.
    @AppStorage("screensListHeight") private var chosenHeight = 0.0
    @ScaledMetric private var least: CGFloat = 100
    @Environment(\.dynamicTypeSize) private var textSize

    var body: some View {
        VStack(spacing: 0) {
            ScreenList(model: model, outside: outside, canvas: canvas)
                .accessibilityLabel("Screens")
                .onScrollGeometryChange(for: CGFloat.self) { $0.contentSize.height } action: { screensHeight = $1 }
                .frame(height: model.reply == nil ? nil : shownHeight)
            if model.reply != nil {
                ListDivider(height: shownHeight, range: heights, chosen: $chosenHeight)
                LayerList(model: model, outside: outside, canvas: canvas)
                    .accessibilityLabel("Layers")
            }
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
        // Words in the largest sizes need the room.
        .navigationSplitViewColumnWidth(textSize.isAccessibilitySize ? 480 : 320)
    }

    /// How tall the screens can be, with some of both lists in view.
    private var heights: ClosedRange<CGFloat> {
        let low = min(least, height / 3)
        return low...max(low, height - low - ListDivider.thickness)
    }

    private var shownHeight: CGFloat {
        let wanted = chosenHeight > 0 ? chosenHeight : min(screensHeight, height / 2)
        return min(max(wanted, heights.lowerBound), heights.upperBound)
    }
}

/// The line between the screens and the layers. Drag it to give either more room.
/// Its menu, the arrow keys and VoiceOver's actions do the same.
private struct ListDivider: View {
    static let thickness: CGFloat = 28

    let height: CGFloat
    let range: ClosedRange<CGFloat>
    /// 0 to fit the rows.
    @Binding var chosen: Double
    /// The height when the drag began.
    @State private var start: CGFloat?
    @FocusState private var focused: Bool

    var body: some View {
        ZStack {
            Divider()
            Capsule()
                .fill(focused ? Color.accentColor : Color(.secondaryLabel))
                .frame(width: 36, height: 5)
        }
        .frame(maxWidth: .infinity)
        .frame(height: Self.thickness)
        // A finger needs more than the line; this reaches over the lists' edges.
        .contentShape(Rectangle().inset(by: -8))
        .contextMenu { items }
        .highPriorityGesture(
            // The divider moves with the drag, so not its own coordinates.
            DragGesture(minimumDistance: 2, coordinateSpace: .global)
                .onChanged { drag in
                    let from = start ?? height
                    start = from
                    set(from + drag.translation.height)
                }
                .onEnded { _ in start = nil })
        .simultaneousGesture(TapGesture(count: 2).onEnded { chosen = 0 })
        .focusable()
        .focused($focused)
        .onKeyPress(.upArrow) { step(-1); return .handled }
        .onKeyPress(.downArrow) { step(1); return .handled }
        .onKeyPress(.return) { chosen = 0; return .handled }
        // Over the lists, which are beside it.
        .zIndex(1)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Height of Screens list")
        .accessibilityValue("\(Int(height)) points")
        .accessibilityAdjustableAction { step($0 == .increment ? 1 : -1) }
        .accessibilityActions { items }
    }

    @ViewBuilder private var items: some View {
        Button("More Room for Screens", systemImage: "arrow.down") { step(3) }
        Button("More Room for Layers", systemImage: "arrow.up") { step(-3) }
        Button("Fit the Screens", systemImage: "arrow.up.and.line.horizontal.and.arrow.down") { chosen = 0 }
    }

    private func set(_ height: CGFloat) { chosen = min(max(height, range.lowerBound), range.upperBound) }
    private func step(_ steps: CGFloat) { set(height + steps * 30) }
}

/// A heading in the sidebar. The system's gray has too little contrast in light appearance.
struct ListHeading: View {
    let title: String
    @Environment(\.colorSchemeContrast) private var contrast

    init(_ title: String) { self.title = title }

    var body: some View {
        Text(title).foregroundStyle(Color(.label).opacity(contrast == .increased ? 1 : 0.7))
    }
}

/// The project's screens, sections with their notes, and explorations, in the
/// order the Mac app's sidebar has them.
struct ScreenList: View {
    @ObservedObject var model: DocumentModel
    @ObservedObject var outside: OutsideChanges
    let canvas: CanvasRef
    @State private var closed: Set<String> = []

    enum Item: Hashable {
        case all
        case row(ScreenListRow)
    }

    private var selection: Binding<Item?> {
        Binding {
            guard model.reply != nil else { return nil }
            switch model.sectionRow {
            case .section(let id)?: return .row(.section(id))
            case .note(let section, let id)?: return .row(.note(section: section, id: id))
            case nil:
                // Also while a layer is selected, unlike on the Mac. Without a picked
                // row, Tab into this list would pick the first, and so leave the screen.
                return model.showAllScreens ? .all : model.screenID.map { .row(.screen($0)) }
            }
        } set: { item in
            switch item {
            case .all?: model.backToAllScreens()
            case .row(.screen(let id))?:
                model.sectionRow = nil
                model.selection = nil
                model.openScreen(id)
            case .row(.section(let id))?: show(.section(id))
            case .row(.note(let section, let id))?: show(.note(section: section, id: id))
            case nil: break
            }
        }
    }

    /// Goes to a section or note on All Screens.
    private func show(_ row: SectionRow) {
        model.pick(row)
        model.showAllScreens = true
        canvas.wanted = row
    }

    var body: some View {
        List(selection: selection) {
            if model.reply != nil {
                Section {
                    Label("All", systemImage: "square.grid.2x2")
                        .tag(Item.all)
                        .accessibilityHint("Every screen on one canvas")
                    ForEach(model.project?.screenList(closed: closed) ?? []) { row($0) }
                } header: {
                    ListHeading("Screens")
                }
                let ideas = (model.project?.explorations ?? []).filter { $0.section == nil }
                if !ideas.isEmpty {
                    Section {
                        ForEach(ideas) { screen($0).tag(Item.row(.screen($0.id))) }
                    } header: {
                        ListHeading("Exploration")
                    }
                }
            }
            if let library = model.project?.designSystem.library, library.isMissing {
                Section {
                    Label("Can’t reach \(library.path). Open the folder that has both this project and its design system in it.", systemImage: "exclamationmark.triangle")
                        .font(.callout)
                } header: {
                    ListHeading("Design System")
                }
            }
        }
        .listStyle(.sidebar)
    }

    @ViewBuilder private func row(_ row: ScreenListRow) -> some View {
        switch row {
        case .screen(let id):
            if let info = model.project?.screen(id) {
                screen(info).padding(.leading, info.section == nil ? 0 : 20).tag(Item.row(row))
            }
        case .section(let id):
            if let info = model.project?.section(id) { section(info).tag(Item.row(row)) }
        case .note(let section, let id):
            if let note = model.project?.note(id, in: section) {
                let text = NoteText.of(note.text)
                Label { Text(text.spoken).lineLimit(3) } icon: { Image(systemName: "note.text") }
                    .padding(.leading, 20)
                    .tag(Item.row(row))
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel("\(text.spoken), note")
                    .accessibilityHint("In \(model.project?.section(section)?.name ?? section)")
            }
        }
    }

    private func screen(_ info: ProjectInfo.ScreenInfo) -> some View {
        let of = info.isExploration ? model.explorationTitle(info) : nil
        let changed = outside.state(ofScreen: info.id)
        let section = info.section.flatMap { model.project?.section($0)?.name }.map { ", in \($0)" } ?? ""
        return HStack {
            Label {
                VStack(alignment: .leading) {
                    Text(info.name)
                    if let of { Text(of).font(.caption).foregroundStyle(.secondary) }
                }
            } icon: {
                Image(systemName: info.isExploration ? "flask" : "iphone")
            }
            if let changed {
                Spacer(minLength: 4)
                Image(systemName: "\(changed.symbol).circle.fill")
            }
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel([info.name, of?.lowercasedFirst, changed.map { "\($0.rawValue) outside the app" }].compactMap { $0 }.joined(separator: ", "))
        .accessibilityHint("\(Int(info.width)) by \(Int(info.height)) points\(section)")
    }

    private func section(_ info: ProjectInfo.SectionInfo) -> some View {
        let open = !closed.contains(info.id)
        func toggle() { if closed.remove(info.id) == nil { closed.insert(info.id) } }
        return HStack {
            Label(info.name, systemImage: "rectangle.3.group")
            Spacer(minLength: 4)
            Button(open ? "Collapse" : "Expand", systemImage: open ? "chevron.down" : "chevron.right", action: toggle)
                .labelStyle(.iconOnly)
                .buttonStyle(.borderless)
                .frame(minWidth: 44)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(info.name), section, \(counted(info.screens.count, "screen")), \(open ? "expanded" : "collapsed")")
        .accessibilityHint("Shows it on All Screens")
        .accessibilityAction(named: open ? "Collapse" : "Expand", toggle)
    }
}
