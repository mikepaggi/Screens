import Foundation

/// A screen that changed or looks different since the last commit, from the
/// core's `git_screens`.
struct ScreenChange: Decodable, Identifiable, Equatable {
    enum State: String, Decodable { case added, deleted, renamed, modified, affected }
    struct Counts: Decodable, Equatable { let added: Int, changed: Int, removed: Int }
    let path: String
    let oldPath: String?
    let name: String
    let state: State
    let layers: Counts
    /// False when the file changed but nothing in the design did.
    let different: Bool
    /// Changed files other than its own that can change how it looks.
    let causes: [String]
    /// Token modes with changes that don't show in the modes the screen is
    /// set to, by collection.
    let modes: [String: [String]]?
    var id: String { path }

    var stateTitle: String {
        switch state {
        case .added: "New screen"
        case .deleted: "Deleted screen"
        case .renamed: "Renamed"
        case .modified: "Modified"
        case .affected: "Looks different"
        }
    }
}

struct ScreensReply: Decodable { let screens: [ScreenChange] }

/// Which look of a screen: at a breakpoint, in a state, or both.
struct LayoutPlace: Hashable {
    var breakpoint: String?
    var state: String?

    /// For a `git_compare` or `git_render`.
    var request: [String: Any] {
        var out: [String: Any] = [:]
        if let breakpoint { out["breakpoint"] = breakpoint }
        if let state { out["state"] = state }
        return out
    }

    /// In the middle of a sentence: "the base design", "md", "Error at md".
    var name: String {
        guard let state else { return breakpoint ?? "the base design" }
        return breakpoint.map { "\(stateTitle(state)) at \($0)" } ?? stateTitle(state)
    }
}

struct FieldChange: Decodable, Hashable {
    let field: String
    let before: String?
    let after: String?

    var name: String {
        // `spans.terms.style.color` as "Text color of terms".
        let parts = field.split(separator: ".", maxSplits: 2).map(String.init)
        if parts.count > 1, parts[0] == "spans" {
            guard parts.count > 2 else { return "Styled words, \(parts[1])" }
            return "\(FieldChange(field: parts[2], before: nil, after: nil).name) of \(parts[1])"
        }
        return switch field {
        case "style.fontFamily": "Font"
        case "style.fontSize": "Font size"
        case "style.fontWeight": "Font weight"
        case "style.fontStyle": "Font style"
        case "style.lineHeight": "Line height"
        case "style.color": "Text color"
        case "style.align": "Text alignment"
        case "style.underline": "Underline"
        case "strokeWidth": "Stroke width"
        case "outline.color": "Outline"
        case "outline.width": "Outline width"
        case "outline.offset": "Outline offset"
        case "states": "States shown"
        case "radius": "Corner radius"
        case "clip": "Clips content"
        case "mirror": "Mirror right to left"
        case "src": "Image file"
        case "image": "Image"
        case "d": "Shape"
        case "fillRule": "Fill rule"
        case "strokeCap": "Line ends"
        case "strokeJoin": "Line corners"
        case "parent": "Inside"
        case "order", "childOrder": "Layer order"
        case _ where field.hasPrefix("breakpoints."): "Breakpoint \(field.dropFirst(12))"
        case "layout.wrap": "Wrap"
        case _ where field.hasPrefix("modes."): modeTitle(String(field.dropFirst(6)))
        case "a11y.role": "Role"
        case "a11y.label": "Accessibility label"
        case "a11y.hint": "Accessibility hint"
        case "a11y.hidden": "Hidden from VoiceOver"
        case "a11y.level": "Heading level"
        case "a11y.order": "Reading order"
        default: field.prefix(1).uppercased() + field.dropFirst()
        }
    }

    /// "Fill: #ffffff → #000000".
    var summary: String {
        if field == "d" { return "The path’s shape changed" }
        return field == "image" ? "The image file changed" : "\(name): \(before ?? "none") → \(after ?? "none")"
    }

    var spoken: String {
        if field == "d" { return "the path’s shape changed" }
        return field == "image" ? "the image file changed" : "\(name) from \(before ?? "none") to \(after ?? "none")"
    }
}

// MARK: - Model

/// What the comparison sheet opens on: a changed file or an affected screen.
struct CompareTarget: Identifiable {
    let path: String
    var id: String { path }
}

extension DocumentModel {
    /// Opens the comparison with the last commit, in place of the popover.
    func compare(_ path: String) {
        showingGit = false
        comparing = CompareTarget(path: path)
    }

    /// The screen to compare for a changed file. A rename git only sees once
    /// it is staged is listed as two files, and both open the one screen.
    func screenChange(for path: String) -> ScreenChange? {
        gitScreens.first { $0.path == path } ?? gitScreens.first { $0.oldPath == path }
    }

    /// Screens whose own file did not change but that look different.
    var affectedScreens: [ScreenChange] { gitScreens.filter { $0.state == .affected } }

    /// "Button component, Tokens base".
    func causesTitle(_ screen: ScreenChange) -> String {
        screen.causes.map { path in
            git?.changes.first { $0.path == path }.map(gitSpokenTitle) ?? path
        }.joined(separator: ", ")
    }
}

/// What happened to a layer, always shown with a symbol and a line style as
/// well as a color.
enum LayerState: String, Decodable, CaseIterable {
    case added, changed, removed

    var symbol: String {
        switch self {
        case .added: "plus"
        case .changed: "pencil"
        case .removed: "minus"
        }
    }

    var dash: [CGFloat] {
        switch self {
        case .added: []
        case .changed: [2, 2]
        case .removed: [7, 4]
        }
    }
}
