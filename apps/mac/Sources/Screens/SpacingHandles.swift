import AppKit
import SwiftUI

// Changing an auto layout frame's gap and padding on the canvas: handles to
// drag, the Layer menu's Spacing items, and sliders for VoiceOver. All of them
// step through the design system's tokens, which the core picks (`snap`), and
// a drag can also stop between them when raw values are allowed. They save with
// the same `set` command as the inspector.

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

    /// Saves a step as one edit and says it.
    func setSpacing(_ field: SpacingField, to step: SpacingStep, on id: String) {
        guard set(field.path, stored(step), on: id) else { return }
        announceSpacing(field, step.token, step.value)
    }

    private func announceSpacing(_ field: SpacingField, _ token: String?, _ value: Double) {
        let place = breakpoint.map { ", at \($0) and wider" } ?? ""
        announce("\(field.title) \(spacingDescription(token, value))\(place)")
    }

    /// Moves the selected frame's gap or padding to the next token up or down,
    /// from the keyboard or VoiceOver. Sides that differ each take a step.
    func stepSpacing(_ field: SpacingField, up: Bool) {
        guard let id = selection, let spacing = selectedSpacing() else { NSSound.beep(); return }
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
        NSSound.beep()
        announce("\(field.title) is already at the \(up ? "largest" : "smallest") size")
    }
}

/// "space.md, 16 points", for VoiceOver.
func spacingDescription(_ token: String?, _ value: Double) -> String {
    let points = "\(formatted(value)) point\(value == 1 ? "" : "s")"
    return token.map { "\(tokenName($0)), \(points)" } ?? (value == 0 ? "none" : points)
}

/// Layer > Spacing. Everything the handles do, from the keyboard.
struct SpacingMenu: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        Menu("Spacing") {
            item("Increase Gap", .gap, up: true).keyboardShortcut(.upArrow, modifiers: [.command, .option])
            item("Decrease Gap", .gap, up: false).keyboardShortcut(.downArrow, modifiers: [.command, .option])
            Divider()
            item("Increase Padding", .padding, up: true)
                .keyboardShortcut(.upArrow, modifiers: [.command, .option, .shift])
            item("Decrease Padding", .padding, up: false)
                .keyboardShortcut(.downArrow, modifiers: [.command, .option, .shift])
            Divider()
            ForEach(SpacingField.sides, id: \.self) { side in
                item("Increase \(side.key.capitalized) Padding", side, up: true)
                item("Decrease \(side.key.capitalized) Padding", side, up: false)
            }
        }
        .disabled(!model.hasLayout(model.selection))
    }

    private func item(_ title: String, _ field: SpacingField, up: Bool) -> some View {
        Button(title) { model.stepSpacing(field, up: up) }
    }
}

// MARK: The handles

/// A handle for one padding side or one gap, in view points.
struct SpacingHandle {
    let field: SpacingField
    /// Which of the gaps; they all change together.
    let index: Int
    /// The space it changes.
    let area: CGRect
    /// The handle drawn in the middle of it.
    let grip: CGRect
    /// Dragged sideways rather than up and down.
    let horizontal: Bool
    /// 1 when dragging right or down makes the space bigger.
    let sign: CGFloat

    /// Where a drag can begin: more than the grip, which is thin.
    var target: CGRect { grip.insetBy(dx: horizontal ? -6 : -3, dy: horizontal ? -3 : -6) }
    var cursor: NSCursor { horizontal ? .resizeLeftRight : .resizeUpDown }

    private init?(_ field: SpacingField, index: Int = 0, area: CGRect, horizontal: Bool, sign: CGFloat, inset: CGFloat = 0) {
        // On a zoomed-out or tiny frame, handles would cover what is in it.
        let across = horizontal ? area.height : area.width
        guard across >= 24 else { return nil }
        self.field = field
        self.index = index
        self.area = area
        self.horizontal = horizontal
        self.sign = sign
        let length = min(24, across / 2), thickness: CGFloat = 4
        let size = horizontal ? CGSize(width: thickness, height: length) : CGSize(width: length, height: thickness)
        var center = CGPoint(x: area.midX, y: area.midY)
        // With little or no padding, the grip stays just inside the frame's edge.
        if inset > 0 {
            if horizontal { center.x = sign > 0 ? max(center.x, area.minX + inset) : min(center.x, area.maxX - inset) }
            else { center.y = sign > 0 ? max(center.y, area.minY + inset) : min(center.y, area.maxY - inset) }
        }
        grip = CGRect(x: center.x - size.width / 2, y: center.y - size.height / 2, width: size.width, height: size.height)
    }

    /// Every handle of a frame. Padding grows as its handle is dragged toward
    /// the frame's content.
    static func all(for spacing: Spacing, frame: CGRect, zoom: CGFloat, viewRect: (CGRect) -> CGRect) -> [SpacingHandle] {
        let p = spacing.padding
        let (top, bottom) = (p.top * zoom, p.bottom * zoom)
        // Where they are on the screen.
        let left = (spacing.rightToLeft ? p.right : p.left) * zoom
        let right = (spacing.rightToLeft ? p.left : p.right) * zoom
        let sideHeight = max(frame.height - top - bottom, 0)
        var handles: [SpacingHandle?] = []
        if frame.height >= 40 {
            handles += [
                SpacingHandle(.top, area: CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: top),
                              horizontal: false, sign: 1, inset: 6),
                SpacingHandle(.bottom, area: CGRect(x: frame.minX, y: frame.maxY - bottom, width: frame.width, height: bottom),
                              horizontal: false, sign: -1, inset: 6),
            ]
        }
        if frame.width >= 40 {
            handles += [
                SpacingHandle(spacing.rightToLeft ? .right : .left, area: CGRect(x: frame.minX, y: frame.minY + top, width: left, height: sideHeight),
                              horizontal: true, sign: 1, inset: 6),
                SpacingHandle(spacing.rightToLeft ? .left : .right, area: CGRect(x: frame.maxX - right, y: frame.minY + top, width: right, height: sideHeight),
                              horizontal: true, sign: -1, inset: 6),
            ]
        }
        handles += spacing.gaps.enumerated().map { i, gap in
            SpacingHandle(.gap, index: i, area: viewRect(gap.rect.cgRect), horizontal: gap.horizontal,
                          sign: gap.horizontal && spacing.rightToLeft ? -1 : 1)
        }
        return handles.compactMap { $0 }
    }
}

/// A handle being dragged.
struct SpacingDrag {
    let node: String
    let handle: SpacingHandle
    let start: CGPoint
    /// The frame's spacing before the drag.
    let before: Spacing
    /// Where the drag is now; nil until the pointer has really moved.
    var field: SpacingField?
    var step: SpacingStep?

    /// Whether letting go here would change anything.
    var changes: Bool {
        guard let field, let step else { return false }
        return before.value(field) != step.value
    }
}

/// Draws the spacing of the selected frame: a tint over each space, a grip in
/// it, and the token's name beside the one in use.
final class SpacingOverlay: CALayer {
    private let areas = CAShapeLayer()
    private let activeAreas = CAShapeLayer()
    private let grips = CAShapeLayer()
    private let badge = CALayer()
    private let label = CATextLayer()

    override init() {
        super.init()
        [areas, activeAreas, grips, badge].forEach(addSublayer)
        badge.addSublayer(label)
        badge.cornerRadius = 5
        // Dark in both appearances, so the text always has the contrast it needs.
        badge.backgroundColor = NSColor.black.withAlphaComponent(0.85).cgColor
        label.foregroundColor = NSColor.white.cgColor
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `active` is the handle under the pointer; `fields` are those it changes.
    /// Call with Core Animation actions off: nothing here animates.
    @MainActor
    func update(_ handles: [SpacingHandle], active: SpacingHandle?, fields: Set<SpacingField>, text: String?,
                within visible: CGRect, scale: CGFloat) {
        isHidden = handles.isEmpty
        guard !handles.isEmpty else { return }
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let accent = (contrast ? NSColor.systemBlue : .controlAccentColor).cgColor
        let all = CGMutablePath(), chosen = CGMutablePath(), pills = CGMutablePath()
        for h in handles {
            (fields.contains(h.field) ? chosen : all).addRect(h.area)
            let grip = contrast ? h.grip.insetBy(dx: -1, dy: -1) : h.grip
            let radius = min(grip.width, grip.height) / 2
            pills.addRoundedRect(in: grip, cornerWidth: radius, cornerHeight: radius)
        }
        areas.path = all
        activeAreas.path = chosen
        grips.path = pills
        areas.fillColor = accent.copy(alpha: contrast ? 0.2 : 0.1)
        activeAreas.fillColor = accent.copy(alpha: contrast ? 0.45 : 0.3)
        // An edge as well as a tint, so the areas don't rely on a faint color.
        for l in [areas, activeAreas] {
            l.strokeColor = contrast ? accent : nil
            l.lineWidth = 1
        }
        grips.fillColor = accent
        grips.strokeColor = NSColor.white.cgColor
        grips.lineWidth = contrast ? 2 : 1

        badge.isHidden = text == nil || active == nil
        guard let text, let active else { return }
        let font = NSFont.systemFont(ofSize: TextSize.canvas(11), weight: .medium)
        let size = (text as NSString).size(withAttributes: [.font: font])
        label.font = font
        label.fontSize = font.pointSize
        label.string = text
        label.contentsScale = scale
        var box = CGRect(x: 0, y: 0, width: ceil(size.width) + 14, height: ceil(size.height) + 6)
        // Beside the grip, clear of the pointer, and never outside the canvas.
        box.origin = active.horizontal
            ? CGPoint(x: active.grip.midX - box.width / 2, y: active.grip.maxY + 8)
            : CGPoint(x: active.grip.maxX + 12, y: active.grip.midY - box.height / 2)
        box.origin.x = min(max(box.minX, visible.minX + 4), visible.maxX - box.width - 4)
        box.origin.y = min(max(box.minY, visible.minY + 4), visible.maxY - box.height - 4)
        badge.frame = box
        label.frame = badge.bounds.insetBy(dx: 7, dy: 3)
    }
}

/// A padding side or the gap as a slider for assistive technology, stepping
/// through the tokens. Kept while its frame is selected, so VoiceOver stays on
/// it as the value changes.
final class SpacingElement: NSAccessibilityElement {
    var step: ((_ up: Bool) -> Void)?

    override func accessibilityPerformIncrement() -> Bool {
        step?(true)
        return step != nil
    }

    override func accessibilityPerformDecrement() -> Bool {
        step?(false)
        return step != nil
    }
}
