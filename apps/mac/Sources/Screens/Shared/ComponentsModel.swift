import Foundation
import ImageIO

/// How the core labels the look of a component in one variant or state.
func lookTitle(_ label: String?) -> String {
    guard let label else { return "Default" }
    if label.hasPrefix("state:") { return componentStateTitle(String(label.dropFirst(6))) }
    return label.replacingOccurrences(of: "=", with: ": ")
}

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

struct ComponentUsagesReply: Decodable { let uses: [ComponentPlace] }

/// A picture of a component, or of one use of it, from `component_preview`.
struct ComponentPreview: Decodable {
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

    var picture: CGImage? {
        Data(base64Encoded: png).flatMap { CGImageSourceCreateWithData($0 as CFData, nil) }.flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) }
    }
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
