import SwiftUI

/// A screen, component or template that uses a component, from
/// `component_usages`.
struct ComponentPlace: Decodable, Identifiable, Equatable {
    enum Kind: String, Decodable { case screen, component, template }

    /// A layer that places it.
    struct Use: Decodable, Hashable {
        let id: String
        let name: String?
        /// The component the layer is an instance of, when the use is inside
        /// that one.
        let through: String?
        /// The only layouts that use it, and those that don't show it. Nil is
        /// the base design, or a component's default props.
        let at: [String?]?
        let hiddenAt: [String?]?
        var title: String { name ?? id }
    }

    let kind: Kind
    let placeID: String
    let name: String
    let layers: [Use]
    var id: String { "\(kind.rawValue)/\(placeID)" }

    private enum CodingKeys: String, CodingKey { case kind = "in", placeID = "id", name, layers }

    /// "Home", or "Card component": screens are what people expect.
    var title: String { kind == .screen ? name : "\(name) \(kind.rawValue)" }

    /// "3 screens, 1 component", for what a component is used in.
    static func summary(_ places: [ComponentPlace]) -> String {
        let counts = [Kind.screen, .component, .template].compactMap { kind -> String? in
            let n = places.filter { $0.kind == kind }.count
            return n == 0 ? nil : "\(n) \(kind.rawValue)\(n == 1 ? "" : "s")"
        }
        return counts.isEmpty ? "Not used anywhere" : "Used in \(counts.joined(separator: ", "))"
    }
}

private struct ComponentUsagesReply: Decodable { let uses: [ComponentPlace] }

/// A picture of a component, or of one use of it, from `component_preview`.
private struct ComponentPreview: Decodable {
    struct Mark: Decodable {
        let label: String?
        /// The state it is in, when the picture is of one.
        let state: String?
        let rect: DocRect
        /// "Default", or "variant: small, Focus".
        var title: String { [lookTitle(label), state.map(componentStateTitle)].compactMap(\.self).joined(separator: ", ") }
    }
    let png: String
    let width: Double
    let height: Double
    let layout: String?
    let marks: [Mark]
}

extension DocumentModel {
    /// Leaves the library for a layer on a screen that uses what it showed, at
    /// a breakpoint that shows it, or for the screen itself without a layer.
    func show(layer: String?, named title: String, on screen: String, at breakpoint: String?) {
        libraryItem = nil
        screenID = screen
        // These say what they show by themselves.
        let said = layer == nil && (showAllScreens || self.breakpoint != breakpoint)
        // Selecting a layer closes All Screens, but there may be none.
        if layer == nil { showAllScreens = false }
        canvasBreakpoint = .one(breakpoint)
        // A state could hide it.
        state = nil
        guard let layer else {
            selection = nil
            if !said { announce("Showing \(title)") }
            return
        }
        if reply?.screen.node(layer) != nil {
            // Already selected layers would not be announced again.
            selection = layer
        } else {
            selection = nil
            announce("\(title) is hidden on this screen")
        }
    }

    /// Goes back from the library to the screen that was open.
    func closeLibraryItem() {
        guard libraryItem != nil else { return }
        libraryItem = nil
        if let name = reply?.screen.name { announce("Showing \(name)") }
    }
}

/// What the canvas shows while a component is selected in the library: the
/// places that use it as a list, and a picture of the one picked. Opening a
/// use goes to its screen with the layer selected.
struct ComponentView: View {
    @ObservedObject var model: DocumentModel
    let component: ProjectInfo.ComponentInfo
    let canvas: CanvasRef

    /// A row of the list.
    private enum Item: Hashable {
        case component
        case use(place: String, ComponentPlace.Use)
    }

    private struct Row: Hashable { let place: String, use: ComponentPlace.Use }

    @State private var places: [ComponentPlace] = []
    @State private var picked: Item? = .component
    @State private var preview: ComponentPreview?
    @State private var image: NSImage?
    /// What `preview` is of; the last one stays up while the next is drawn.
    @State private var shown: Item?
    @State private var problem: String?
    /// Where a picture larger than its pane is scrolled to.
    @State private var position = ScrollPosition()
    @State private var offset = CGPoint.zero
    @Environment(\.displayScale) private var displayScale

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            GeometryReader { geo in
                // Beside each other when both have room to be useful.
                let wide = geo.size.width >= TextSize.panel(640)
                let layout = wide ? AnyLayout(HStackLayout(spacing: 0)) : AnyLayout(VStackLayout(spacing: 0))
                layout {
                    list
                        .frame(width: wide ? TextSize.panel(260) : nil, height: wide ? nil : geo.size.height * 0.45)
                    Divider()
                    previewPane
                }
            }
        }
        .followsTextSize()
        .background(Color(nsColor: .windowBackgroundColor), ignoresSafeAreaEdges: .all)
        .onExitCommand { model.closeLibraryItem() }
        .onAppear {
            load()
            model.announce("Showing \(component.name) component, \(ComponentPlace.summary(places).lowercasedFirst)")
        }
        .onChange(of: model.revision) { load() }
        // A use has no picture of the look being edited.
        .onChange(of: look) { if look != nil { picked = .component } }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("\(component.name) component")
    }

    private var header: some View {
        LibraryHeader(model: model, title: component.name, detail: ComponentPlace.summary(places)) {
            Image(systemName: "square.on.square").foregroundStyle(Color.component)
        }
    }

    // MARK: List

    private var list: some View {
        List(selection: $picked) {
            row("Component", detail: component.file)
                .tag(Item.component)
            ForEach(places) { place in
                Section {
                    // By place too: layers in two places can have the same id,
                    // and the list would show one for the other.
                    ForEach(place.layers.map { Row(place: place.id, use: $0) }, id: \.self) { row in
                        let use = row.use, item = Item.use(place: place.id, use)
                        self.row(use.title, detail: detail(use, in: place), place: place)
                            .accessibilityActions {
                                if place.kind != .template { Button("Open") { open(item) } }
                            }
                            .tag(item)
                    }
                } header: {
                    Text(place.title).font(.control(.subheadline).map { $0.weight(.semibold) }).accessibilityAddTraits(.isHeader)
                }
            }
        }
        .listStyle(.inset)
        .contextMenu(forSelectionType: Item.self) { items in
            if let (place, _) = items.first.flatMap(find), place.kind != .template {
                Button("Open \(place.title)") { open(items.first) }
            }
        } primaryAction: { items in
            open(items.first)
        }
        .accessibilityLabel("Uses of \(component.name)")
    }

    private func row(_ title: String, detail: String, place: ComponentPlace? = nil) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            // Given here, as the list sets a font of its own around the row.
            ComponentIcon().font(.ui(upTo: 1.5))
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.ui())
                if !detail.isEmpty { Text(detail).font(.ui(.caption1)).foregroundStyle(.secondary) }
            }
        }
        // Each says its screen, as VoiceOver can land here without the heading.
        .spokenRow(place.map { "\(title), in \($0.title)" } ?? "\(component.name) itself", detail)
        .accessibilityHint(place.map { $0.kind == .template ? "" : "Press Return to open it" } ?? "")
    }

    /// "Through Card, hidden at md".
    private func detail(_ use: ComponentPlace.Use, in place: ComponentPlace) -> String {
        func names(_ layouts: [String?]) -> String {
            layouts.map { layoutTitle($0, in: place) }.joined(separator: ", ")
        }
        var parts: [String] = []
        if let through = use.through {
            parts.append("inside \(model.project?.components.first { $0.id == through }?.name ?? through)")
        }
        if let at = use.at { parts.append("only at \(names(at))") }
        if let hidden = use.hiddenAt { parts.append("hidden at \(names(hidden))") }
        let text = parts.joined(separator: "; ")
        return text.prefix(1).uppercased() + text.dropFirst()
    }

    private func layoutTitle(_ layout: String?, in place: ComponentPlace) -> String {
        layout.map(propTitle) ?? (place.kind == .component ? "default props" : "base design")
    }

    /// "size=small" as people read it: "size: small". Breakpoints stay as they are.
    private func propTitle(_ layout: String) -> String {
        layout.hasPrefix("state=") ? layout.replacingOccurrences(of: "=", with: ": ") : lookTitle(layout)
    }

    private func find(_ item: Item) -> (ComponentPlace, ComponentPlace.Use)? {
        guard case .use(let id, let use) = item, let place = places.first(where: { $0.id == id }) else { return nil }
        return (place, use)
    }

    // MARK: Preview

    /// What the picture depends on.
    private struct RenderKey: Equatable {
        let item: Item?, look: String?, modes: [String: String], locale: String?, scale: CGFloat, revision: Int
    }

    /// The state the inspector is editing, which the picture is then of.
    private var look: String? { model.componentLook?.name }

    private var previewPane: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 1) {
                    Text(previewTitle).font(.ui(.headline)).lineLimit(1)
                    if !previewCaption.isEmpty {
                        Text(previewCaption).font(.ui(.caption1)).foregroundStyle(.secondary)
                            .lineLimit(3).fixedSize(horizontal: false, vertical: true)
                    }
                }
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(.isHeader)
                Spacer(minLength: 0)
                if let picked, let (place, _) = find(picked), place.kind != .template {
                    Button("Open") { open(picked) }
                        .sizedButtons()
                        .accessibilityLabel("Open \(place.title)")
                        .help(place.kind == .screen ? "Show this layer on its screen (Return)" : "Show this component (Return)")
                }
            }
            .frame(minHeight: 32)
            .padding(.horizontal, 16)
            .padding(.vertical, 8)
            GeometryReader { geo in
                let scale = fit(in: geo.size)
                // Always there, as a task on an empty view never runs.
                Color.clear
                    .overlay { pane(scale: scale, area: geo.size) }
                    .task(id: RenderKey(item: picked, look: look, modes: model.viewModes, locale: model.viewLocale, scale: scale * displayScale, revision: model.revision)) {
                        // Waits out a resize or a run of arrow keys.
                        if preview != nil { try? await Task.sleep(for: .milliseconds(60)) }
                        if !Task.isCancelled { draw(scale: scale * displayScale) }
                    }
            }
        }
        .background(Color(nsColor: .underPageBackgroundColor), ignoresSafeAreaEdges: .all)
    }

    private var previewTitle: String {
        guard let picked, let (place, _) = find(picked) else { return component.name }
        return place.title
    }

    private var previewCaption: String {
        guard let picked, let (place, use) = find(picked) else {
            guard shown == .component, let marks = preview?.marks.dropFirst(), !marks.isEmpty else { return "" }
            if let look = marks.compactMap(\.state).first { return "\(componentStateTitle(look)), beside the normal look" }
            let states = marks.filter { $0.label?.hasPrefix("state:") == true }.count
            let counts = [(marks.count - states, "variant"), (states, "state")].filter { $0.0 > 0 }
            return (["Default"] + counts.map { "\($0.0) \($0.1)\($0.0 == 1 ? "" : "s")" }).formatted(.list(type: .and))
        }
        guard shown == picked, let preview else { return use.title }
        if preview.marks.isEmpty { return "\(use.title) is hidden here" }
        return "\(use.title), \(layoutTitle(preview.layout, in: place))"
    }

    private func fit(in area: CGSize) -> CGFloat {
        guard let preview else { return 1 }
        let scale = min((area.width - 48) / preview.width, (area.height - 48) / preview.height)
        // No smaller than leaves room for each variant's name above it.
        let least = shown == .component && preview.marks.count > 1 ? Marks.leastScale : 0.05
        return min(max(scale, least), 1)
    }

    /// The picture, which scrolls when it is larger than its pane.
    @ViewBuilder private func pane(scale: CGFloat, area: CGSize) -> some View {
        if problem == nil, let preview, preview.width * scale > area.width || preview.height * scale > area.height {
            ScrollView([.horizontal, .vertical]) {
                picture(scale: scale)
                    .focusable()
                    .onKeyPress(keys: [.upArrow, .downArrow, .leftArrow, .rightArrow], phases: [.down, .repeat]) { press in
                        let step: CGFloat = 40
                        let by: CGPoint = switch press.key {
                        case .upArrow: CGPoint(x: 0, y: -step)
                        case .downArrow: CGPoint(x: 0, y: step)
                        case .leftArrow: CGPoint(x: -step, y: 0)
                        default: CGPoint(x: step, y: 0)
                        }
                        let most = CGPoint(x: max(preview.width * scale + 48 - area.width, 0), y: max(preview.height * scale + 48 - area.height, 0))
                        position.scrollTo(point: CGPoint(x: min(max(offset.x + by.x, 0), most.x), y: min(max(offset.y + by.y, 0), most.y)))
                        return .handled
                    }
                    .padding(24)
                    .frame(minWidth: area.width, minHeight: area.height)
            }
            .scrollPosition($position)
            .onScrollGeometryChange(for: CGPoint.self) { $0.contentOffset } action: { offset = $1 }
        } else {
            picture(scale: scale)
        }
    }

    @ViewBuilder private func picture(scale: CGFloat) -> some View {
        if let problem {
            SizedUnavailableView("Can’t show this", systemImage: "exclamationmark.triangle", text: problem)
        } else if let preview, let image {
            Image(nsImage: image)
                .resizable()
                .interpolation(.high)
                .frame(width: preview.width * scale, height: preview.height * scale)
                .shadow(color: .black.opacity(0.18), radius: 6, y: 2)
                .overlay { Marks(marks: preview.marks, isUse: shown != .component, scale: scale) }
                .accessibilityElement(children: .ignore)
                .accessibilityAddTraits(.isImage)
                .accessibilityLabel("Picture of \(previewTitle)")
                .accessibilityValue(spokenMarks(preview))
        }
    }

    private func spokenMarks(_ preview: ComponentPreview) -> String {
        guard shown != .component else {
            return preview.marks.map(\.title).joined(separator: ", ")
        }
        return preview.marks.isEmpty ? "The use is hidden" : "\(picked.flatMap(find)?.1.title ?? "The use") is outlined"
    }

    // MARK: Actions

    private func load() {
        guard let core = model.core else { return }
        do {
            places = try core.call(["cmd": "component_usages", "component": component.id], as: ComponentUsagesReply.self).uses
        } catch {
            places = []
        }
        // The use may have gone in the edit that brought this about.
        if let picked, picked != .component, find(picked).map({ $0.0.layers.contains($0.1) }) != true { self.picked = .component }
    }

    private func request(_ item: Item, scale: CGFloat) -> [String: Any] {
        var request: [String: Any] = ["cmd": "component_preview", "component": component.id, "scale": scale, "modes": model.viewModes]
        if let locale = model.viewLocale { request["locale"] = locale }
        if item == .component, let look { request["look"] = look }
        if let (place, use) = find(item) {
            request["in"] = place.kind.rawValue
            request["id"] = place.placeID
            request["layer"] = use.id
            if let through = use.through { request["through"] = through }
        }
        return request
    }

    private func draw(scale: CGFloat) {
        guard let core = model.core else { return }
        let item = picked ?? .component
        do {
            let reply = try core.call(request(item, scale: scale), as: ComponentPreview.self)
            image = Data(base64Encoded: reply.png).flatMap(NSImage.init(data:))
            preview = reply
            problem = nil
        } catch {
            problem = error.localizedDescription
        }
        shown = item
    }

    private func open(_ item: Item?) {
        guard let item, let (place, use) = find(item) else { return }
        switch place.kind {
        case .screen:
            // Pressed before its picture was drawn, which says where it shows.
            if shown != item || preview == nil {
                picked = item
                draw(scale: 1)
            }
            model.show(layer: use.id, named: use.title, on: place.placeID, at: preview?.layout)
            // The canvas is hidden until SwiftUI has taken this view away.
            DispatchQueue.main.async { [canvas] in
                if let view = canvas.view { view.window?.makeFirstResponder(view) }
            }
        case .component:
            model.componentID = place.placeID
        case .template:
            NSSound.beep()
        }
    }
}

/// White on a row filled with the accent color, where purple would be lost.
private struct ComponentIcon: View {
    @Environment(\.backgroundProminence) private var prominence

    var body: some View {
        Image(systemName: "square.on.square")
            .foregroundStyle(prominence == .increased ? AnyShapeStyle(.white) : AnyShapeStyle(Color.component))
    }
}

/// Outlines the use in a picture, or names each variant above it. Purple, as
/// instances are on the canvas, on a white keyline so it shows on any design.
private struct Marks: View {
    let marks: [ComponentPreview.Mark]
    let isUse: Bool
    let scale: CGFloat
    @Environment(\.colorSchemeContrast) private var contrast

    /// Fixed, as it sits on the design's colors and not the app's: 5:1 on white.
    private static let ink = Color(nsColor: NSColor(srgbRed: 0x6A / 255, green: 0x1F / 255, blue: 0xD0 / 255, alpha: 1))

    /// The core leaves 40 points above each variant. This keeps a line of text
    /// and its padding within that.
    @MainActor static var leastScale: CGFloat { min((TextSize.scaled(13, upTo: 1.5) + 12) / 40, 1) }

    var body: some View {
        Canvas { context, size in
            for mark in marks {
                let r = mark.rect.cgRect
                let rect = CGRect(x: r.minX * scale, y: r.minY * scale, width: r.width * scale, height: r.height * scale)
                if isUse {
                    let width: CGFloat = contrast == .increased ? 2.5 : 1.5
                    let path = Path(rect.insetBy(dx: -3, dy: -3))
                    context.stroke(path, with: .color(.white), style: StrokeStyle(lineWidth: width + 2))
                    context.stroke(path, with: .color(Self.ink), style: StrokeStyle(lineWidth: width))
                } else if marks.count > 1 {
                    // Under the normal look of its variant, so the state is enough.
                    let name = mark.state.map(componentStateTitle) ?? lookTitle(mark.label)
                    let text = context.resolve(Text(name).font(.ui(.caption1, upTo: 1.5).weight(.medium)).foregroundStyle(.white))
                    let fits = text.measure(in: CGSize(width: size.width - 12, height: 40))
                    // Kept inside the picture, as right to left a component is at its edge.
                    let tag = CGRect(x: max(min(rect.minX, size.width - fits.width - 12), 0), y: max(rect.minY - fits.height - 8, 0), width: fits.width + 10, height: fits.height + 4)
                    context.fill(Path(roundedRect: tag, cornerRadius: 4), with: .color(Self.ink))
                    context.draw(text, in: tag.insetBy(dx: 5, dy: 2))
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

extension String {
    var lowercasedFirst: String { prefix(1).lowercased() + dropFirst() }
}
