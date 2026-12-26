import AppKit
import SwiftUI
import UniformTypeIdentifiers

// Vector paths: drawing them with the pen and pencil, editing their points,
// combining shapes, and SVG files in and out. The core does the geometry
// (`edit_path`, `add_path`, `combine`); this keeps which path and points are
// being worked on. `PathCanvas.swift` has the canvas's half.

// MARK: A path as the core reports it, in screen points

struct PathPoint: Decodable, Equatable {
    var x: Double, y: Double
    var cgPoint: CGPoint { CGPoint(x: x, y: y) }
    var json: [String: Any] { ["x": x, "y": y] }

    init(_ p: CGPoint) { x = p.x; y = p.y }
}

enum HandleSide: String { case `in`, out }

struct PathAnchor: Decodable, Equatable {
    var x: Double, y: Double
    /// The bezier handles of the curves that end and begin here.
    var `in`: PathPoint?, out: PathPoint?

    init(_ p: CGPoint) { x = p.x; y = p.y }

    var point: CGPoint { CGPoint(x: x, y: y) }
    var json: [String: Any] {
        var json: [String: Any] = ["x": x, "y": y]
        json["in"] = `in`?.json
        json["out"] = out?.json
        return json
    }

    func handle(_ side: HandleSide) -> CGPoint? { (side == .in ? `in` : out)?.cgPoint }
}

struct PathSubpath: Decodable, Equatable {
    var anchors: [PathAnchor]
    var closed: Bool

    var json: [String: Any] { ["anchors": anchors.map(\.json), "closed": closed] }

    /// The curve from one anchor to the next, as its four control points.
    func segment(after i: Int) -> [CGPoint]? {
        guard i + 1 < anchors.count || (closed && anchors.count > 1) else { return nil }
        let a = anchors[i], b = anchors[(i + 1) % anchors.count]
        return [a.point, a.out?.cgPoint ?? a.point, b.in?.cgPoint ?? b.point, b.point]
    }
}

struct PathShape: Decodable, Equatable {
    var subpaths: [PathSubpath]

    /// Every point, in the order Tab goes through them.
    var points: [PointID] {
        subpaths.enumerated().flatMap { s, sub in sub.anchors.indices.map { PointID(subpath: s, index: $0) } }
    }

    func anchor(_ id: PointID) -> PathAnchor? {
        guard subpaths.indices.contains(id.subpath), subpaths[id.subpath].anchors.indices.contains(id.index)
        else { return nil }
        return subpaths[id.subpath].anchors[id.index]
    }

    /// The outline, with every position put through `place`.
    func cgPath(_ place: (CGPoint) -> CGPoint) -> CGPath {
        let path = CGMutablePath()
        for sub in subpaths {
            guard let first = sub.anchors.first else { continue }
            path.move(to: place(first.point))
            for i in sub.anchors.indices {
                guard let c = sub.segment(after: i) else { continue }
                path.addCurve(to: place(c[3]), control1: place(c[1]), control2: place(c[2]))
            }
            if sub.closed { path.closeSubpath() }
        }
        return path
    }
}

struct PointID: Hashable {
    let subpath: Int, index: Int
    var json: [Int] { [subpath, index] }
}

/// The points chosen in the path being edited, or one handle of one point.
struct PathSelection: Equatable {
    var points: [PointID] = []
    var handle: HandleSide?

    var isEmpty: Bool { points.isEmpty }
}

/// A path being drawn with the pen, on the screen and layout it began on.
struct PenDraft {
    let screen: String?
    let breakpoint: String?
    let state: String?
    var anchors: [PathAnchor]
}

private struct PathReply: Decodable { let path: PathShape? }

enum BooleanOperation: String, CaseIterable {
    case union, subtract, intersect, exclude
}

// MARK: The edits

extension DocumentModel {
    func isPath(_ id: String?) -> Bool { id.flatMap { sources[$0]?["type"]?.string } == "path" }

    /// A layer that can be turned into a path.
    func isShape(_ id: String) -> Bool { ["rect", "ellipse"].contains(sources[id]?["type"]?.string) }

    /// The path being edited as the canvas shows it, previews included.
    func editedPath() -> PathShape? {
        guard let id = editingPath else { return nil }
        if let cached = pathCache, cached.node == id, cached.revision == revision { return cached.path }
        let path = command("path", ["node": id]).flatMap { try? core?.call($0, as: PathReply.self) }?.path
        pathCache = (id, revision, path)
        return path
    }

    /// Undo, git and agents can take away what is being edited or drawn on.
    func pathsDocumentChanged() {
        if let id = editingPath, !isPath(id) || editedPath() == nil { stopEditingPath() }
        if let path = editedPath(), !pathSelection.points.allSatisfy({ path.anchor($0) != nil }) {
            pathSelection = PathSelection()
        }
        if let draft = penDraft, draft.screen != screenID || draft.breakpoint != breakpoint || draft.state != state { penDraft = nil }
    }

    /// Shows a path's points to edit them. A rect or an ellipse becomes a path
    /// first.
    func editPoints(of id: String) {
        if isShape(id) {
            guard let core, let screenID else { return }
            do {
                // A layer's type is the same in every layout.
                try core.call(["cmd": "convert_to_path", "screen": screenID, "node": id])
                reload()
            } catch {
                report(error, "Couldn’t convert the layer to a path")
                return
            }
        }
        guard isPath(id) else { NSSound.beep(); return }
        tool = .select
        selection = id
        pathSelection = PathSelection()
        editingPath = id
        let count = editedPath()?.points.count ?? 0
        announce("Editing \(count) points. Tab to move through them, Escape when done.")
    }

    func stopEditingPath() {
        guard editingPath != nil else { return }
        editingPath = nil
        pathSelection = PathSelection()
        announce("Done editing points")
    }

    func selectPoints(_ points: [PointID], handle: HandleSide? = nil) {
        pathSelection = PathSelection(points: points, handle: handle)
        if let said = pathSelectionDescription { announce(said) }
    }

    /// "Point 2 of 5, smooth, x 120, y 40", for VoiceOver.
    var pathSelectionDescription: String? {
        guard let path = editedPath(), let first = pathSelection.points.first else { return nil }
        if pathSelection.points.count > 1 { return "\(pathSelection.points.count) points" }
        return describe(first, handle: pathSelection.handle, in: path)
    }

    func describe(_ id: PointID, handle: HandleSide? = nil, in path: PathShape) -> String? {
        guard let anchor = path.anchor(id), let i = path.points.firstIndex(of: id) else { return nil }
        let name = "Point \(i + 1) of \(path.points.count)"
        if let handle, let p = anchor.handle(handle) {
            return "\(name), \(handle == .in ? "incoming" : "outgoing") handle, \(place(p))"
        }
        return "\(name), \(anchor.in != nil || anchor.out != nil ? "curved" : "corner"), \(place(anchor.point))"
    }

    func place(_ p: CGPoint) -> String {
        "x \(formatted((p.x * 100).rounded() / 100)), y \(formatted((p.y * 100).rounded() / 100))"
    }

    /// Selects the next point, or its next handle: every stop can be moved
    /// with the arrow keys.
    func selectNextPoint(backwards: Bool = false) {
        guard let path = editedPath() else { NSSound.beep(); return }
        let stops: [PathSelection] = path.points.flatMap { id in
            let handles = [HandleSide.in, .out].filter { path.anchor(id)?.handle($0) != nil }
            return [PathSelection(points: [id])] + handles.map { PathSelection(points: [id], handle: $0) }
        }
        guard !stops.isEmpty else { return }
        let at = stops.firstIndex(of: pathSelection)
        let next = at.map { ($0 + (backwards ? stops.count - 1 : 1)) % stops.count } ?? (backwards ? stops.count - 1 : 0)
        selectPoints(stops[next].points, handle: stops[next].handle)
    }

    /// Saves edits to the path's points as one undo step.
    @discardableResult
    func editPath(_ edits: [[String: Any]], _ done: String? = nil) -> Bool {
        guard let core, let id = editingPath, let request = command("edit_path", ["node": id, "edits": edits])
        else { return false }
        do {
            let reply = try core.call(request)
            let handle = pathSelection.handle
            pathSelection.points = (reply["points"] as? [[Int]] ?? []).map { PointID(subpath: $0[0], index: $0[1]) }
            clearRefusal()
            reload()
            if handle.map({ side in pathSelection.points.contains { editedPath()?.anchor($0)?.handle(side) == nil } }) == true {
                pathSelection.handle = nil
            }
            if let done { announce(done) }
            return true
        } catch CoreError.rejected(let reasons) {
            refuse("d", on: id, reasons, pending: false)
        } catch {
            report(error, "Change not applied")
        }
        reload()
        return false
    }

    /// The edit that moves what is selected: a handle, or whole points.
    func moveEdit(dx: Double, dy: Double, in path: PathShape, split: Bool = false) -> [String: Any]? {
        guard let first = pathSelection.points.first else { return nil }
        guard let side = pathSelection.handle else {
            return ["op": "move", "points": pathSelection.points.map(\.json), "dx": dx, "dy": dy]
        }
        guard let p = path.anchor(first)?.handle(side) else { return nil }
        return ["op": "handle", "point": first.json, "handle": side.rawValue, "x": p.x + dx, "y": p.y + dy, "split": split]
    }

    func nudgePoints(dx: Double, dy: Double) {
        guard let path = editedPath(), let edit = moveEdit(dx: dx, dy: dy, in: path) else {
            NSSound.beep()
            announce("Select a point first, with Tab")
            return
        }
        if editPath([edit]), let said = pathSelectionDescription { announce(said) }
    }

    /// Deletes the selected points, or only the handle when one is selected.
    /// A path left with nothing to draw is deleted as a layer.
    func deletePoints() {
        guard let id = editingPath, let path = editedPath(), let first = pathSelection.points.first else {
            NSSound.beep()
            announce("Select a point first, with Tab")
            return
        }
        if let side = pathSelection.handle {
            editPath([["op": "removeHandle", "point": first.json, "handle": side.rawValue]], "Deleted the handle")
            return
        }
        let gone = Set(pathSelection.points)
        let left = path.subpaths.enumerated().contains { s, sub in
            sub.anchors.indices.filter { !gone.contains(PointID(subpath: s, index: $0)) }.count > 1
        }
        guard left else {
            delete(id)
            return
        }
        editPath([["op": "delete", "points": gone.map(\.json)]],
                 gone.count == 1 ? "Deleted the point" : "Deleted \(gone.count) points")
    }

    /// Curves the path through the selected points, or makes them corners.
    func setPoints(smooth: Bool) {
        guard !pathSelection.isEmpty else { NSSound.beep(); return }
        pathSelection.handle = nil
        editPath([["op": smooth ? "smooth" : "corner", "points": pathSelection.points.map(\.json)]],
                 smooth ? "Smooth" : "Corner")
    }

    /// Whether every selected point has handles.
    var selectedPointsAreSmooth: Bool {
        guard let path = editedPath(), !pathSelection.isEmpty else { return false }
        return pathSelection.points.allSatisfy { path.anchor($0).map { $0.in != nil || $0.out != nil } ?? false }
    }

    func insertPoint(at p: CGPoint) {
        if editPath([["op": "insert", "x": p.x, "y": p.y]]), let said = pathSelectionDescription {
            announce("Added. \(said)")
        }
    }

    /// Adds a point halfway to the next one, from the keyboard.
    func insertPointAfterSelection() {
        guard let path = editedPath(), let id = pathSelection.points.last ?? path.points.first else { return NSSound.beep() }
        let sub = path.subpaths[id.subpath]
        // The last point of an open path has none after it.
        guard let c = sub.segment(after: id.index) ?? sub.segment(after: max(id.index - 1, 0)) else { return NSSound.beep() }
        insertPoint(at: CGPoint(x: (c[0].x + 3 * c[1].x + 3 * c[2].x + c[3].x) / 8,
                                y: (c[0].y + 3 * c[1].y + 3 * c[2].y + c[3].y) / 8))
    }

    /// The part of the path the selection is in, or its first.
    private var selectedSubpath: Int { pathSelection.points.first?.subpath ?? 0 }

    var editedPathIsClosed: Bool {
        guard let subpaths = editedPath()?.subpaths, subpaths.indices.contains(selectedSubpath) else { return false }
        return subpaths[selectedSubpath].closed
    }

    func toggleClosed() {
        let closed = !editedPathIsClosed
        editPath([["op": "close", "subpath": selectedSubpath, "closed": closed]], closed ? "Closed the path" : "Opened the path")
    }

    // MARK: Drawing

    /// Adds a pen point where the pointer or keyboard is.
    func addPenPoint(_ p: CGPoint) {
        if penDraft == nil { penDraft = PenDraft(screen: screenID, breakpoint: breakpoint, state: state, anchors: []) }
        penDraft?.anchors.append(PathAnchor(p))
        announce("Point \(penDraft?.anchors.count ?? 1), \(place(p))")
    }

    func removePenPoint() {
        guard var draft = penDraft else { return }
        draft.anchors.removeLast()
        penDraft = draft.anchors.isEmpty ? nil : draft
        announce("Removed the last point")
    }

    /// Adds what the pen has drawn, and shows its points to adjust. One point
    /// is not a path, so it is dropped.
    func finishPen(closed: Bool = false, thenSelect: Bool = true) {
        guard let draft = penDraft else { return }
        penDraft = nil
        guard draft.anchors.count > 1 else { return }
        let sub = PathSubpath(anchors: draft.anchors, closed: closed)
        addPath(["subpaths": [sub.json]], at: draft.anchors[0].point,
                bounds: PathShape(subpaths: [sub]).cgPath { $0 }.boundingBoxOfPath, thenSelect: thenSelect)
    }

    /// Adds a freehand stroke. The core fits curves to it.
    func finishPencil(_ points: [CGPoint], tolerance: Double, closed: Bool) {
        guard let first = points.first, points.count > 1 else { return }
        addPath(["points": points.map { PathPoint($0).json }, "tolerance": tolerance, "closed": closed], at: first,
                bounds: points.reduce(CGRect(origin: first, size: .zero)) { $0.union(CGRect(origin: $1, size: .zero)) })
    }

    /// Places a triangle to shape by its points, for when nothing is drawn.
    func placePath() {
        if penDraft != nil { finishPen(); return }
        guard let screen = reply?.screen else { return }
        let frame = selectedFrame
        let o = frame?.rect.cgRect.origin ?? CGPoint(x: screen.width / 2 - 64, y: screen.height / 2 - 64)
        let corners = [CGPoint(x: o.x + 64, y: o.y + 24), CGPoint(x: o.x + 104, y: o.y + 104), CGPoint(x: o.x + 24, y: o.y + 104)]
        let sub = PathSubpath(anchors: corners.map(PathAnchor.init), closed: true)
        addPath(["subpaths": [sub.json]], at: nil, into: frame)
    }

    /// `at` picks the frame the path goes into; without it, `into` does. A path
    /// whose `bounds` go past the screen's edges goes on the screen itself, as
    /// a frame would cut it off.
    private func addPath(_ shape: [String: Any], at start: CGPoint?, bounds: CGRect = .null, into frame: DocNode? = nil, thenSelect: Bool = true) {
        guard let core, let reply, var request = command("add_path", shape) else { return }
        let screen = CGRect(x: 0, y: 0, width: reply.screen.width, height: reply.screen.height)
        let parent = screen.contains(bounds) || bounds.isNull ? start.map { reply.screen.frame(at: $0) } ?? frame : nil
        request.merge(container(parent?.id)) { $1 }
        if let start, let parent, hasLayout(parent.id),
           let slot = flowSlot(among: parent.listedChildren, in: parent.id, at: start) {
            request["index"] = storedIndex(in: parent.id, place: slot.index)
        }
        let id = newID("path")
        var failure: Error?
        // A line is only seen with a stroke. Unless the project has none, its
        // color is a token.
        for color in inkTokens(for: "stroke") + ["#000000"] {
            request["node"] = ["id": id, "name": "Path", "stroke": color, "strokeWidth": 2,
                               "strokeCap": "round", "strokeJoin": "round"]
            do {
                try core.call(request)
                if thenSelect { tool = .select }
                reload()
                selection = id
                inspectorTab = .design
                if thenSelect { editPoints(of: id) }
                return
            } catch { failure = failure ?? error }
        }
        if let failure { report(failure, "Couldn’t add the path") }
    }

    /// Color tokens that show up on most surfaces, the likeliest first: the
    /// main text color, then others for text, then what the field is for.
    private func inkTokens(for field: String) -> [String] {
        let colors = tokens.filter { $0.type == "color" }
        let text = colors.filter { $0.fields.contains("style.color") }
            .sorted { $0.path.contains("primary") && !$1.path.contains("primary") }
        return (text + colors.filter { $0.fields.contains(field) }).map(\.reference)
    }

    // MARK: Combining shapes

    /// The nearest shape shown beneath a layer in the same frame.
    func shapeBelow(_ id: String) -> String? {
        guard isPath(id) || isShape(id) else { return nil }
        let siblings = (parents[id].map { reply?.screen.node($0)?.listedChildren } ?? reply?.screen.children) ?? []
        guard let at = siblings.firstIndex(where: { $0.id == id }) else { return nil }
        return siblings[..<at].last { isPath($0.id) || isShape($0.id) }?.id
    }

    /// Combines a shape with the one below it, which keeps its name and
    /// colors. Every layout shares its layers, so this changes all of them.
    func combine(_ id: String, _ op: BooleanOperation) {
        guard let core, let screenID, let below = shapeBelow(id) else { NSSound.beep(); return }
        let names = (layerName(id), layerName(below))
        do {
            try core.call(["cmd": "combine", "screen": screenID, "nodes": [below, id], "op": op.rawValue])
            reload()
            selection = below
            let done = switch op {
            case .union: "United \(names.0) with \(names.1)"
            case .subtract: "Subtracted \(names.0) from \(names.1)"
            case .intersect: "Kept where \(names.0) and \(names.1) overlap"
            case .exclude: "Cut out where \(names.0) and \(names.1) overlap"
            }
            announce(done)
        } catch {
            report(error, "Couldn’t combine the shapes")
        }
    }

    // MARK: SVG files

    /// Adds an SVG file as a frame of paths, in the selected frame.
    func importSVG(from url: URL) {
        guard let core, let text = try? String(contentsOf: url, encoding: .utf8) else {
            errorTitle = "Couldn’t import the SVG"
            errorMessage = "\(url.lastPathComponent) can’t be read as text."
            return
        }
        let name = url.deletingPathExtension().lastPathComponent
        let base = name.lowercased().replacingOccurrences(of: "[^a-z0-9_-]+", with: "-", options: .regularExpression)
        let id = newID(base.isEmpty ? "svg" : base)
        let parent = selectedFrame
        var fields: [String: Any] = ["svg": text, "id": id, "name": name]
        fields.merge(container(parent?.id)) { $1 }
        // Black and `currentColor` follow the design system's text color.
        fields["ink"] = inkTokens(for: "fill").first
        if !(parent.map { hasLayout($0.id) } ?? false) {
            fields["x"] = 24
            fields["y"] = 24
        }
        guard let request = command("import_svg", fields) else { return }
        do {
            let reply = try core.call(request)
            reload()
            selection = id
            inspectorTab = .design
            let warnings = reply["warnings"] as? [String] ?? []
            announce("Imported \(name)")
            if !warnings.isEmpty {
                errorTitle = "Imported, with differences"
                errorMessage = "Layers can’t show everything in \(url.lastPathComponent): \(warnings.joined(separator: ", "))."
            }
        } catch {
            report(error, "Couldn’t import the SVG")
        }
    }

    /// Writes the screen, or one layer with everything in it.
    func exportSVG(_ node: String? = nil, to url: URL) {
        guard let core, var request = command("export_svg", ["path": url.path]) else { return }
        request["node"] = node
        do {
            try core.call(request)
            announce("Exported \(url.lastPathComponent)")
        } catch {
            report(error, "Couldn’t export the SVG")
        }
    }

    func importSVGPanel() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.svg]
        panel.message = "Choose an SVG file to add as layers"
        panel.prompt = "Import"
        if panel.runModal() == .OK, let url = panel.url { importSVG(from: url) }
    }

    func exportSVGPanel(_ node: String? = nil) {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.svg]
        panel.nameFieldStringValue = "\(node ?? screenID ?? "screen").svg"
        if panel.runModal() == .OK, let url = panel.url { exportSVG(node, to: url) }
    }
}

/// Layer > Points. Everything point editing does, from the menu bar.
struct PointsMenu: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        let selected = !model.pathSelection.isEmpty
        Menu("Points") {
            Button("Select Next Point") { model.selectNextPoint() }
            Button("Select Previous Point") { model.selectNextPoint(backwards: true) }
            Divider()
            Button("Add Point After") { model.insertPointAfterSelection() }
            Button("Delete Points") { model.deletePoints() }.disabled(!selected)
            Button("Make Smooth") { model.setPoints(smooth: true) }.disabled(!selected)
            Button("Make Corner") { model.setPoints(smooth: false) }.disabled(!selected)
            Divider()
            Button(model.editedPathIsClosed ? "Open Path" : "Close Path") { model.toggleClosed() }
            Button("Done Editing Points") { model.stopEditingPath() }
        }
        .disabled(model.editingPath == nil)
    }
}
