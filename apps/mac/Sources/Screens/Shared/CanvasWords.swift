import CoreGraphics
import Foundation

// What the canvas's elements say to a screen reader. Each app makes elements of
// its own from these, so that both read a design in the same order and words.

/// A layer, or a link in a text, as it is read.
struct CanvasLayerWords {
    /// Which node of the design it is, unlike any other on the screen.
    let node: String
    /// The layer to select for it: the instance, for a layer inside one.
    let layer: String?
    /// The design's word for what it is, such as `button`.
    let role: String
    /// A heading's level.
    let level: Int?
    let language: String?
    let label: String
    /// More about it, said after a pause.
    let help: String?
    /// In the coordinates of the frame being shown.
    let rect: CGRect
}

/// A screen, section or note on All Screens.
struct CanvasItemWords {
    let id: String
    let label: String
    let isPicked: Bool
}

extension DocumentModel {
    /// "Canvas, Home, error state".
    var canvasName: String { canvasName(editing: true) }

    /// Without what is being edited, for an app that only shows designs.
    func canvasName(editing: Bool) -> String {
        guard let reply else { return "Canvas" }
        if showAllScreens, allScreens != nil { return "Canvas, all screens" }
        let name = [currentScreen.map(platformScreenTitle) ?? reply.screen.name, openExploration?.lowercasedFirst, state.map { "\(stateTitle($0)) state" }].compactMap { $0 }.joined(separator: ", ")
        if showAllPlatforms { return "Canvas, all platforms, \(editing ? "editing " : "")\(name)" }
        return showAll ? "Canvas, \(name), all breakpoints\(editing ? ", editing \(breakpointTitle)" : "")" : "Canvas, \(name)"
    }

    /// The open screen's layers, in reading order.
    func canvasLayers() -> [CanvasLayerWords] {
        guard let reply else { return [] }
        let unfit = textProblems(among: reply.readingOrder.map(\.node))
        return reply.readingOrder.compactMap { entry -> CanvasLayerWords? in
            // A link in a text is no layer; its text is.
            let places = entry.rects ?? []
            let layer = places.isEmpty ? entry.node : entry.node.components(separatedBy: "/").dropLast().joined(separator: "/")
            guard let node = reply.screen.node(layer) else { return nil }
            let id = entry.node.components(separatedBy: "/").first
            let outside = id.flatMap { self.outside.state(ofLayer: $0) }.map { "\($0.rawValue.capitalized) outside the app" }
            let help = [entry.hint, unfit[entry.node]?.joined(separator: ". "), id.flatMap(nesting), outside].compactMap { $0 }
            return CanvasLayerWords(
                node: entry.node, layer: id, role: entry.role, level: entry.level, language: entry.lang,
                label: entry.name.isEmpty ? "Unlabeled \(entry.role)" : entry.name,
                help: help.isEmpty ? nil : help.joined(separator: ". "),
                rect: places.dropFirst().reduce(places.first?.cgRect ?? node.rect.cgRect) { $0.union($1.cgRect) })
        }
    }

    /// Nil for the handle on a section's edge, which is no part of the design.
    func words(for item: AllScreensReply.Item, in all: AllScreensReply) -> CanvasItemWords? {
        switch item {
        case .screen(let s):
            return CanvasItemWords(id: s.id, label: screenTitle(s.id), isPicked: isPicked(item))
        case .note(let n):
            return CanvasItemWords(id: "\(n.section)/\(n.id)", label: "\(NoteText.of(noteMarkdown(n)).spoken), note", isPicked: isPicked(item))
        case .section(let s):
            let count = all.screens.filter { $0.section == s.id }.count
            let name = project?.section(s.id)?.name ?? s.id
            return CanvasItemWords(id: "section/\(s.id)", label: "\(name), section, \(count) screen\(count == 1 ? "" : "s")", isPicked: isPicked(item))
        case .edge:
            return nil
        }
    }
}
