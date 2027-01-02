import Foundation

/// Where an auto layout frame leaves space, as the core works it out.
struct Spacing: Decodable {
    struct Insets: Decodable { let top: Double, right: Double, bottom: Double, left: Double }
    struct Gap: Decodable {
        let rect: DocRect
        /// Between layers side by side, so its width is the gap.
        let horizontal: Bool
    }
    let gap: Double
    /// As the design names the sides: right to left, `left` is on the right.
    let padding: Insets
    let rightToLeft: Bool
    let gaps: [Gap]

    /// Points, or nil for a padding whose sides differ.
    func value(_ field: SpacingField) -> Double? {
        switch field {
        case .gap: gap
        case .top: padding.top
        case .right: padding.right
        case .bottom: padding.bottom
        case .left: padding.left
        case .padding:
            // Compared one by one: calling this function in a loop over the sides
            // hangs the optimizer in Swift 6.3 (Xcode 26.6, which CI uses).
            padding.top == padding.right && padding.top == padding.bottom && padding.top == padding.left
                ? padding.top : nil
        }
    }
}

private struct SpacingReply: Decodable { let spacing: Spacing? }

/// A size on the design system's scale.
struct SpacingStep: Decodable {
    let token: String?
    let reference: String?
    let value: Double
}

private struct SnapReply: Decodable {
    let snap: SpacingStep?
    /// False when the design system has no size for the field.
    let tokens: Bool
}

enum SpacingField: Hashable {
    case gap, padding, top, right, bottom, left

    static let sides: [SpacingField] = [.top, .right, .bottom, .left]

    /// As the format names it.
    var path: String {
        switch self {
        case .gap: "layout.gap"
        case .padding: "layout.padding"
        default: "layout.padding.\(key)"
        }
    }

    /// The side's key in a padding with four.
    var key: String {
        switch self {
        case .gap: "gap"
        case .padding: "padding"
        case .top: "top"
        case .right: "right"
        case .bottom: "bottom"
        case .left: "left"
        }
    }

    var title: String {
        switch self {
        case .gap: "Gap"
        case .padding: "Padding"
        default: "\(key.capitalized) padding"
        }
    }

    var isPadding: Bool { self != .gap }
}

// MARK: The edits

extension DocumentModel {
    /// The selected auto layout frame's spacing as the canvas shows it,
    /// previews included. Nil when anything else is selected.
    func selectedSpacing() -> Spacing? {
        guard let id = selection, hasLayout(id), selectedNode != nil else { return nil }
        if let cached = spacingCache, cached.node == id, cached.revision == revision { return cached.spacing }
        let spacing = command("spacing", ["node": id])
            .flatMap { try? core?.call($0, as: SpacingReply.self) }?.spacing
        spacingCache = (id, revision, spacing)
        return spacing
    }

    /// Whether a layer is a frame with auto layout, at the breakpoint shown.
    func hasLayout(_ id: String?) -> Bool {
        id.map { isFrame($0) && sources[$0]?["layout"] != nil } ?? false
    }

    /// In a state or at a breakpoint, leaving a field out means what the design
    /// has without it,
    /// so zero has to be written there, which strict tokens refuse.
    private var allowsZero: Bool { !overriding || !strictTokens }

    /// The step nearest to `value`, or the next one up or down. Whole points
    /// when the design system has no sizes for spacing. Nil past the end.
    func spacingStep(_ field: SpacingField, from value: Double, up: Bool? = nil) -> SpacingStep? {
        var request: [String: Any] = ["cmd": "snap", "field": field.path, "value": value,
                                      "none": allowsZero, "modes": tokenModes]
        if let up { request["step"] = up ? "next" : "previous" }
        guard let reply = try? core?.call(request, as: SnapReply.self) else { return nil }
        if reply.tokens { return reply.snap }
        let raw = value.rounded() + (up.map { $0 ? 1 : -1 } ?? 0)
        return raw < 0 ? nil : SpacingStep(token: nil, reference: nil, value: raw)
    }

    /// Where a drag to `value` lands. Under strict tokens, always on one.
    /// Otherwise tokens only hold the drag while it is within `reach` points,
    /// and it moves in whole points between them.
    func dragStep(_ field: SpacingField, to value: Double, reach: Double) -> SpacingStep? {
        guard !strictTokens else { return spacingStep(field, from: value) }
        let request: [String: Any] = ["cmd": "snap", "field": field.path, "value": value,
                                      "none": true, "reach": reach, "modes": tokenModes]
        return (try? core?.call(request, as: SnapReply.self))?.snap
    }

    /// What a step is stored as: a token, or nothing for zero.
    func stored(_ step: SpacingStep) -> Any? {
        step.reference ?? (step.value == 0 && !overriding ? nil : step.value)
    }

    /// What the file has for a field now; a side can come from one padding
    /// for all of them.
    private func storedSpacing(_ field: SpacingField, on id: String) -> JSONValue? {
        let layout = sources[id]?["layout"]
        if !SpacingField.sides.contains(field) { return layout?[field.key] }
        let padding = layout?["padding"]
        return padding?.object == nil ? padding : padding?[field.key]
    }

    /// The token a field uses now, without its braces.
    func spacingToken(_ field: SpacingField, on id: String) -> String? {
        storedSpacing(field, on: id)?.string?.trimmingCharacters(in: CharacterSet(charactersIn: "{}"))
    }

    /// Saves a step as one edit and says it. False when it was refused.
    @discardableResult
    func setSpacing(_ field: SpacingField, to step: SpacingStep, on id: String) -> Bool {
        guard set(field.path, stored(step), on: id) else { return false }
        announceSpacing(field, step.token, step.value)
        return true
    }

    private func announceSpacing(_ field: SpacingField, _ token: String?, _ value: Double) {
        let place = breakpoint.map { ", at \($0) and wider" } ?? ""
        announce("\(field.title) \(spacingDescription(token, value))\(place)")
    }

    /// Moves the selected frame's gap or padding to the next token up or down,
    /// from the keyboard or VoiceOver. Sides that differ each take a step.
    func stepSpacing(_ field: SpacingField, up: Bool) {
        guard let id = selection, let spacing = selectedSpacing() else { Host.beep(); return }
        if let value = spacing.value(field) {
            guard let step = spacingStep(field, from: value, up: up) else { return endOfScale(field, up: up) }
            setSpacing(field, to: step, on: id)
            return
        }
        var sides: [String: Any] = [:]
        var said: [String] = []
        for side in SpacingField.sides {
            guard let value = spacing.value(side) else { continue }
            if let step = spacingStep(side, from: value, up: up) {
                sides[side.key] = stored(step)
                said.append("\(side.key) \(spacingDescription(step.token, step.value))")
            } else {
                sides[side.key] = storedSpacing(side, on: id)?.any
            }
        }
        guard !said.isEmpty else { return endOfScale(field, up: up) }
        if set(field.path, sides, on: id) {
            announce((["Padding"] + said).joined(separator: ", ") + (breakpoint.map { ", at \($0) and wider" } ?? ""))
        }
    }

    private func endOfScale(_ field: SpacingField, up: Bool) {
        Host.beep()
        announce("\(field.title) is already at the \(up ? "largest" : "smallest") size")
    }
}

/// "space.md, 16 points", for VoiceOver.
func spacingDescription(_ token: String?, _ value: Double) -> String {
    let points = "\(formatted(value)) point\(value == 1 ? "" : "s")"
    return token.map { "\(tokenName($0)), \(points)" } ?? (value == 0 ? "none" : points)
}
