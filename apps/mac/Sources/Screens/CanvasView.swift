import AppKit
import os
import CScreens
import Metal
import QuartzCore
import SwiftUI

/// The design canvas: Skia draws the screen into a CAMetalLayer on the GPU;
/// selection is a Core Animation overlay so it moves without a redraw.
final class CanvasNSView: NSView {
    var model: DocumentModel?

    private let device = MTLCreateSystemDefaultDevice()!
    private lazy var queue = device.makeCommandQueue()!
    private let metalLayer = CAMetalLayer()
    private let selectionLayer = CAShapeLayer()
    private let hoverLayer = CAShapeLayer()
    /// The frames the selected layer is inside.
    /// Every text's box, when they are shown.
    private let textBoxesLayer = TextBoxOutlines()
    private let nestingLayer = NestingOutlines()
    private let slotsLayer = SlotOutlines()
    /// Names above each frame when every breakpoint is shown.
    private let labelsLayer = CALayer()
    /// Names and outlines when every screen is shown.
    private let allScreensLayer = AllScreensOverlay()
    private let sectionLayer = SectionCanvasOverlay()
    /// A screen, section, note or section edge being dragged on All Screens.
    var canvasDrag: CanvasDrag?
    var edgeElements: [String: SpacingElement] = [:]
    /// A dashed outline around an exploration, which sets it apart from a final screen.
    private let explorationLayer = CAShapeLayer()
    /// A pin for each open comment, at its layer's top-right corner or its point.
    private let commentsLayer = CAShapeLayer()
    /// Dashed outlines: areas that open comments are about, and the area or
    /// layer a new comment is being written for.
    private let commentAreasLayer = CAShapeLayer()
    private let commentDraftLayer = CAShapeLayer()
    /// The box for writing a new comment, and what it is for.
    private var commentPopover: NSPopover?
    private var commentDraft: CommentTarget?
    /// Where each open comment's pin is, in view points, for clicks.
    private var pins: [(id: String, center: CGPoint)] = []
    private var threadPopover: NSPopover?

    // View point = document point * zoom + offset.
    private(set) var zoom: CGFloat = 1
    private(set) var offset = CGPoint(x: 40, y: 40)
    var onZoomChange: ((CGFloat) -> Void)?
    var onKeyboardFocus: ((Bool) -> Void)?
    var onMotionChange: ((CanvasMotion) -> Void)?
    /// Plays the images that move.
    let player = MotionPlayer()

    /// Space covered by the glass sidebar, toolbar and inspector.
    var obstructed = NSEdgeInsetsZero {
        didSet { if !NSEdgeInsetsEqual(oldValue, obstructed), fitted { fit() } }
    }
    /// True until the person pans or zooms, so the screen stays fitted while
    /// the window or its panels change size.
    private var fitted = false
    /// The text size the canvas was last fitted for.
    private var textScale = TextSize.scale

    var clearRect: CGRect {
        CGRect(x: obstructed.left, y: obstructed.top,
               width: max(bounds.width - obstructed.left - obstructed.right, 1),
               height: max(bounds.height - obstructed.top - obstructed.bottom, 1))
    }

    private var dragStart: CGPoint?
    private var dragDelta = CGSize.zero
    /// Where a drag began on a layer that auto layout places. Such a drag
    /// reorders the layer among its siblings instead of moving it.
    private var reorderStart: CGPoint?
    /// The frame and place among the layers shown there that the dragged
    /// layer would land at, shown by `dropLayer`.
    private var reorderTarget: (frame: String, index: Int)?
    /// The mouse went down on the selected path, which a drag moves. Without
    /// one, it was a click, and picks what is there.
    private var pressedSelection = false
    private let dropLayer = CAShapeLayer()
    /// The selected auto layout frame's gap and padding, to drag.
    private let spacingLayer = SpacingOverlay()
    private var spacingHandles: [SpacingHandle] = []
    private var spacingDrag: SpacingDrag?
    /// The spacing handle under the pointer, and the frame it is for.
    private var spacingHover: (node: String, field: SpacingField, index: Int)?
    private var spacingElements: [SpacingField: SpacingElement] = [:]
    /// Layers just changed outside the app.
    private let outsideLayer = OutsideOutlines()
    /// The text layer being edited in place, if any.
    private var textEditor: CanvasTextEditor?
    /// Where a drag with a drawing tool began.
    private var drawStart: CGPoint?
    /// Drawing paths and editing their points.
    let paths = PathCanvas()
    /// The space bar is down, so a drag pans the canvas, whatever the tool.
    private var spaceHeld = false
    /// The space bar was held for a pan, so letting go of it does nothing else.
    private var spacePanned = false
    /// Where the pointer last was in a pan, in view points.
    private var panPoint: CGPoint?
    private var a11yElements: [CanvasElement] = []

    override init(frame: NSRect) {
        super.init(frame: frame)
        wantsLayer = true
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        // The renderer draws in Display P3, so OKLCH and P3 colors outside sRGB
        // show as authored on wide-gamut displays.
        metalLayer.colorspace = CGColorSpace(name: CGColorSpace.displayP3)
        metalLayer.framebufferOnly = false
        metalLayer.isOpaque = true
        // Frames land in the same Core Animation commit as the overlay. Presented
        // on their own, the last frame could be dropped and leave an old one up.
        metalLayer.presentsWithTransaction = true
        layer?.addSublayer(metalLayer)
        layer?.addSublayer(textBoxesLayer)
        layer?.addSublayer(nestingLayer)
        for l in [hoverLayer, selectionLayer] {
            l.fillColor = nil
            layer?.addSublayer(l)
        }
        // Above the selection, whose outline would go through a slot's name.
        layer?.addSublayer(slotsLayer)
        hoverLayer.lineDashPattern = [4, 3]
        explorationLayer.fillColor = nil
        explorationLayer.lineDashPattern = [8, 5]
        layer?.addSublayer(explorationLayer)
        layer?.addSublayer(spacingLayer)
        layer?.addSublayer(paths.overlay)
        dropLayer.fillColor = nil
        dropLayer.lineCap = .round
        layer?.addSublayer(dropLayer)
        layer?.addSublayer(outsideLayer)
        layer?.addSublayer(labelsLayer)
        layer?.addSublayer(allScreensLayer)
        layer?.addSublayer(sectionLayer)
        for l in [commentAreasLayer, commentDraftLayer] {
            l.lineDashPattern = [6, 4]
            layer?.addSublayer(l)
        }
        commentsLayer.lineWidth = 1.5
        layer?.addSublayer(commentsLayer)
        setAccessibilityElement(true)
        setAccessibilityRole(.layoutArea)
        setAccessibilityLabel("Canvas")
        // The workspace posts this in a center of its own.
        NSWorkspace.shared.notificationCenter.addObserver(
            self, selector: #selector(displayOptionsChanged),
            name: NSWorkspace.accessibilityDisplayOptionsDidChangeNotification, object: nil)
        // The canvas color and text size in Settings.
        NotificationCenter.default.addObserver(
            self, selector: #selector(settingsChanged),
            name: UserDefaults.didChangeNotification, object: nil)
        // Another window gets the key up, so the space bar counts as let go.
        NotificationCenter.default.addObserver(
            self, selector: #selector(windowResignedKey),
            name: NSWindow.didResignKeyNotification, object: nil)
    }

    required init?(coder: NSCoder) { fatalError() }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }

    override func layout() {
        super.layout()
        sizeDrawable()
        if fitted { fit() } else { redraw() }
    }

    /// The window moved to a display with another scale. The view keeps its
    /// size in points, so AppKit doesn't lay it out again.
    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        sizeDrawable()
        redraw()
    }

    /// Fills the view at the scale of the display it is on, which `redraw` draws at.
    private func sizeDrawable() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        metalLayer.frame = bounds
        let scale = window?.backingScaleFactor ?? 2
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: bounds.width * scale, height: bounds.height * scale)
        CATransaction.commit()
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        redraw()
    }

    @objc private func displayOptionsChanged() {
        if player.displayOptionsChanged() { redraw() } else { updateOverlay() }
    }

    @objc private func settingsChanged() {
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            // Larger names need more room above the screens. Any other setting
            // leaves the view where it is, such as after something was moved.
            let resized = textScale != TextSize.scale
            textScale = TextSize.scale
            if resized, fitted { fit() } else { redraw() }
        }
    }

    // MARK: Drawing

    /// Frame times show in Instruments (Points of Interest / os_signpost,
    /// subsystem "app.screens", category "Canvas") as "Draw" intervals.
    private static let signposter = OSSignposter(subsystem: "app.screens", category: "Canvas")

    func redraw() {
        guard draw() else { return }
        updateOverlay()
        rebuildAccessibility()
    }

    /// Draws the design alone, which is all that changes as images move.
    /// Returns whether there was one to draw.
    @discardableResult
    func draw() -> Bool {
        guard let model, let core = model.core, let screen = model.screenID,
              bounds.width > 0, bounds.height > 0, let drawable = metalLayer.nextDrawable() else { return false }
        let signpost = Self.signposter.beginInterval("Draw", id: Self.signposter.makeSignpostID())
        defer { Self.signposter.endInterval("Draw", signpost) }
        let view = ScreensViewTransform(
            offset_x: offset.x, offset_y: offset.y, zoom: zoom,
            pixel_scale: Double(window?.backingScaleFactor ?? 2))
        let dark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
        let pasteboard = model.canvasBackground(dark: dark)
        let all = shownScreens != nil
        player.show([all ? nil : screen, all ? nil : model.showAll ? "*" : model.breakpoint, all ? nil : model.state])
        if let (motion, next) = core.render(screen: shownScreens == nil ? screen : nil, breakpoint: model.showAll ? "*" : model.breakpoint, state: model.state, modes: model.viewModes, locale: model.viewLocale, device: device, queue: queue, texture: drawable.texture, view: view, pasteboard: pasteboard, time: player.time) {
            let buffer = queue.makeCommandBuffer()!
            buffer.commit()
            buffer.waitUntilScheduled()
            drawable.present()
            player.drew(motion, next: next, in: self)
        }
        return true
    }

    /// A rect in the frame being edited, in view points.
    func viewRect(_ r: CGRect) -> CGRect {
        let o = model?.activeOrigin ?? .zero
        return boardRect(r.offsetBy(dx: o.x, dy: o.y))
    }

    /// A rect in canvas points (all frames), in view points.
    func boardRect(_ r: CGRect) -> CGRect {
        CGRect(x: r.minX * zoom + offset.x, y: r.minY * zoom + offset.y, width: r.width * zoom, height: r.height * zoom)
    }

    /// A view point in canvas points, where every frame sits.
    func docPoint(_ p: CGPoint) -> CGPoint {
        CGPoint(x: (p.x - offset.x) / zoom, y: (p.y - offset.y) / zoom)
    }

    /// A view point in the coordinates of the frame being edited.
    func localPoint(_ p: CGPoint) -> CGPoint {
        let d = docPoint(p), o = model?.activeOrigin ?? .zero
        return CGPoint(x: d.x - o.x, y: d.y - o.y)
    }

    /// How near a path's line a click picks it, in design points: the same
    /// distance on screen at any zoom, and never less than the core's own.
    var pickSlack: Double { max(3, 6 / zoom) }

    /// With every breakpoint shown, a click picks the frame to edit, or the
    /// one whose path reaches out to it. Returns false when it missed them all.
    private func activateFrame(at p: CGPoint) -> Bool {
        guard let model, model.showAll else { return true }
        let at = docPoint(p)
        guard let frame = model.boardFrame(at: at) ?? model.boardFrame(withPathAt: at, slack: pickSlack) else { return false }
        if frame.breakpoint != model.breakpoint { model.breakpoint = frame.breakpoint }
        return true
    }

    private func updateCommentPins() {
        guard let model, let screen = model.reply?.screen else {
            commentsLayer.path = nil
            commentAreasLayer.path = nil
            commentDraftLayer.path = nil
            return
        }
        let path = CGMutablePath()
        let areas = CGMutablePath()
        pins = []
        for c in model.comments where !c.resolved {
            let p: CGPoint
            if let id = c.node, let node = screen.node(id) {
                let r = viewRect(node.rect.cgRect)
                p = CGPoint(x: r.maxX, y: r.minY)
            } else if let x = c.x, let y = c.y, let w = c.w, let h = c.h {
                let r = viewRect(CGRect(x: x, y: y, width: w, height: h))
                areas.addRect(r)
                p = CGPoint(x: r.maxX, y: r.minY)
            } else if let x = c.x, let y = c.y {
                p = viewRect(CGRect(x: x, y: y, width: 0, height: 0)).origin
            } else {
                continue
            }
            path.addEllipse(in: CGRect(x: p.x - 6, y: p.y - 6, width: 12, height: 12))
            pins.append((c.id, p))
        }
        commentsLayer.path = path
        commentAreasLayer.path = areas
        commentDraftLayer.path = commentDraft.map { draft in
            let r = viewRect(draft.rect)
            // A point shows as a small dashed ring where the pin will go.
            return r.width < 1 && r.height < 1
                ? CGPath(ellipseIn: r.insetBy(dx: -8, dy: -8), transform: nil)
                : CGPath(rect: r, transform: nil)
        }
        let wide = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        commentAreasLayer.lineWidth = wide ? 2.5 : 1.5
        commentDraftLayer.lineWidth = wide ? 3 : 2
        effectiveAppearance.performAsCurrentDrawingAppearance {
            commentsLayer.fillColor = NSColor.systemYellow.cgColor
            commentsLayer.strokeColor = NSColor.black.withAlphaComponent(0.6).cgColor
            commentAreasLayer.fillColor = nil
            commentAreasLayer.strokeColor = NSColor.systemYellow.cgColor
            commentDraftLayer.fillColor = NSColor.systemYellow.withAlphaComponent(0.12).cgColor
            commentDraftLayer.strokeColor = NSColor.systemYellow.cgColor
        }
    }

    private func updateLabels() {
        let frames = model?.showAll == true ? model?.board ?? [] : []
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let scale = window?.backingScaleFactor ?? 2
        func label(_ title: String, over r: CGRect, line: CGFloat = 0, width: CGFloat = 120, active: Bool = false) -> CATextLayer {
            let text = CATextLayer()
            text.string = title
            let size = TextSize.canvas(12), height = TextSize.canvas(18)
            text.font = NSFont.systemFont(ofSize: size, weight: active ? .semibold : .regular)
            text.fontSize = size
            text.truncationMode = .end
            text.contentsScale = scale
            let color: NSColor = active ? .controlAccentColor : (contrast ? .labelColor : .secondaryLabelColor)
            effectiveAppearance.performAsCurrentDrawingAppearance { text.foregroundColor = color.cgColor }
            text.frame = CGRect(x: r.minX, y: r.minY - 4 - height * (line + 1), width: max(r.width, TextSize.canvas(width)), height: height)
            return text
        }
        // Zoomed out, a name can be wider than its frame. It then goes a line
        // above the one it would run into.
        var labels: [CATextLayer] = [], taken: [CGRect] = [], lines = 0
        for frame in frames {
            let r = boardRect(frame.rect), active = frame.breakpoint == model?.breakpoint
            var text = label(frame.title, over: r, active: active), line = 0
            while taken.contains(where: { $0.intersects(text.textFrame.insetBy(dx: -4, dy: 1)) }) {
                line += 1
                text = label(frame.title, over: r, line: CGFloat(line), active: active)
            }
            taken.append(text.textFrame)
            labels.append(text)
            lines = max(lines, line + 1)
        }
        let outlines = CGMutablePath()
        if let model, let screen = model.reply?.screen, let title = model.openExploration {
            let rects = frames.isEmpty ? [viewRect(CGRect(x: 0, y: 0, width: screen.width, height: screen.height))] : frames.map { boardRect($0.rect) }
            // Above the breakpoints' own names when those show.
            labels.append(label(title, over: rects[0], line: CGFloat(lines), width: 320))
            for r in rects { outlines.addRect(r.insetBy(dx: -4, dy: -4)) }
        }
        labelsLayer.sublayers = labels
        explorationLayer.path = outlines
        explorationLayer.lineWidth = contrast ? 2.5 : 1.5
        effectiveAppearance.performAsCurrentDrawingAppearance {
            explorationLayer.strokeColor = (contrast ? NSColor.labelColor : .secondaryLabelColor).cgColor
        }
    }

    func updateOverlay() {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        let all = shownScreens
        allScreensLayer.isHidden = all == nil
        sectionLayer.isHidden = all == nil
        // What is about the layers of one screen.
        for l in [selectionLayer, hoverLayer, textBoxesLayer, nestingLayer, slotsLayer, spacingLayer, paths.overlay, dropLayer,
                  labelsLayer, explorationLayer, commentsLayer, commentAreasLayer, commentDraftLayer] {
            l.isHidden = all != nil
        }
        if let model, let all {
            pins = []
            spacingHandles = []
            outsideLayer.show(false, pulse: model.outside.pulse)
            effectiveAppearance.performAsCurrentDrawingAppearance {
                allScreensLayer.update(all, model: model, zoom: zoom, drag: canvasDrag, scale: window?.backingScaleFactor ?? 2, place: boardRect)
                sectionLayer.update(all, model: model, drag: canvasDrag, canvas: self, scale: window?.backingScaleFactor ?? 2)
            }
            return
        }
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        selectionLayer.lineWidth = contrast ? 3 : 1.5
        // A path being edited shows its own outline instead of a box.
        if let node = model?.selectedNode, node.id != model?.editingPath {
            // Component instances are outlined in the component purple, as in the layers panel.
            let color: NSColor = node.component != nil || node.slot != nil ? Palette.component : (contrast ? .systemBlue : .controlAccentColor)
            effectiveAppearance.performAsCurrentDrawingAppearance { selectionLayer.strokeColor = color.cgColor }
            let r = viewRect(node.dropArea).offsetBy(dx: dragDelta.width * zoom, dy: dragDelta.height * zoom)
            selectionLayer.path = CGPath(rect: r.insetBy(dx: -1, dy: -1), transform: nil)
        } else {
            selectionLayer.path = nil
        }
        updateTextBoxes()
        updateNesting()
        updateSlots()
        updateSpacing()
        updatePaths()
        updateLabels()
        updateCommentPins()
        updateOutside()
        positionTextEditor()
    }

    /// In the layout being edited, the one the problems are known for.
    private func updateTextBoxes() {
        textBoxesLayer.isHidden = model?.showTextBoxes != true
        guard let model, model.showTextBoxes, let screen = model.reply?.screen else { return }
        let problems = Set(model.textProblems.compactMap(\.node))
        textBoxesLayer.update(screen.flattened().filter { $0.0.text != nil }.map { node, _ in
            (viewRect(node.rect.cgRect), problems.contains(node.id))
        })
    }

    /// Outlines the frames around the selection, unless a layer or a spacing
    /// handle is being dragged: the drop line and the areas matter more then.
    private func updateNesting() {
        let dragging = dragDelta != .zero || reorderTarget != nil || spacingDrag?.field != nil
        guard !dragging, let model, let node = model.selectedNode, let screen = model.reply?.screen else {
            nestingLayer.isHidden = true
            return
        }
        let frames = model.ancestors(of: node.id).compactMap { screen.node($0)?.rect.cgRect }
        nestingLayer.update(frames.map(viewRect), around: viewRect(node.rect.cgRect))
        nestingLayer.isHidden = false
    }

    /// Outlines the slots of the instance that is selected or that the
    /// selection is in, empty ones too, which the design doesn't show.
    private func updateSlots() {
        let marks = dragDelta == .zero ? model?.slotMarks() ?? [] : []
        slotsLayer.isHidden = marks.isEmpty
        guard !marks.isEmpty else { return }
        effectiveAppearance.performAsCurrentDrawingAppearance {
            slotsLayer.update(marks.map { (viewRect($0.area), $0.label, $0.id != model?.selection) }, scale: window?.backingScaleFactor ?? 2)
        }
    }

    /// Shows the handles for the selected frame's gap and padding, unless a
    /// layer is being dragged or another tool is in use.
    private func updateSpacing() {
        spacingHandles = []
        if let model, model.tool == .select, dragDelta == .zero, textEditor == nil,
           let node = model.selectedNode, let spacing = model.selectedSpacing() {
            // Another frame was selected without the pointer moving.
            if spacingHover?.node != node.id { spacingHover = nil }
            spacingHandles = SpacingHandle.all(for: spacing, frame: viewRect(node.rect.cgRect), zoom: zoom, viewRect: viewRect)
            let at = spacingDrag.map { ($0.handle.field, $0.handle.index) } ?? spacingHover.map { ($0.field, $0.index) }
            let active = spacingHandles.first { h in at.map { $0 == (h.field, h.index) } ?? false }
            let field = spacingDrag?.field ?? active?.field
            var text: String?
            if let field {
                let step = spacingDrag?.step
                let token = step != nil ? step?.token : model.spacingToken(field, on: node.id)
                let value = step?.value ?? spacing.value(field) ?? 0
                text = [field.title, token.map(tokenName), "\(formatted(value)) pt"].compactMap { $0 }.joined(separator: " · ")
            }
            effectiveAppearance.performAsCurrentDrawingAppearance {
                spacingLayer.update(spacingHandles, active: active,
                                    fields: field == .padding ? Set(SpacingField.sides) : Set([field].compactMap { $0 }),
                                    text: text, within: clearRect, scale: window?.backingScaleFactor ?? 2)
            }
        } else {
            spacingHover = nil
            spacingLayer.isHidden = true
        }
    }

    private func spacingHandle(at p: CGPoint) -> SpacingHandle? {
        // Targets can overlap in a small frame: the closest grip wins.
        spacingHandles.filter { $0.target.contains(p) }
            .min { hypot($0.grip.midX - p.x, $0.grip.midY - p.y) < hypot($1.grip.midX - p.x, $1.grip.midY - p.y) }
    }

    /// Follows a dragged handle to the nearest token. Holding Option changes
    /// all four sides of the padding.
    private func dragSpacing(to p: CGPoint, allSides: Bool) {
        guard let model, var drag = spacingDrag else { return }
        let handle = drag.handle
        let distance = handle.horizontal ? p.x - drag.start.x : p.y - drag.start.y
        // A few points of slack so a click never changes anything.
        guard drag.field != nil || abs(distance) > 3, let from = drag.before.value(handle.field) else { return }
        let field = allSides && handle.field.isPadding ? .padding : handle.field
        let raw = max(from + distance * handle.sign / zoom, 0)
        // Back where it began is what it was, even a raw size beside a token.
        let token = model.spacingToken(field, on: drag.node)
        let step = field == handle.field && !model.strictTokens && abs(raw - from) < 0.5
            ? SpacingStep(token: token, reference: token.map { "{\($0)}" }, value: from)
            : model.dragStep(field, to: raw, reach: 5 / zoom)
        guard let step else { return }
        let moved = drag.field != field || drag.step?.value != step.value
        drag.field = field
        drag.step = step
        spacingDrag = drag
        if moved {
            if drag.changes { model.preview(field.path, model.stored(step), on: drag.node) } else { model.endPreview() }
        }
        handle.cursor.set()
        updateOverlay()
    }

    private func endSpacingDrag(save: Bool) {
        guard let model, let drag = spacingDrag else { return }
        spacingDrag = nil
        if save, drag.changes, let field = drag.field, let step = drag.step {
            model.setSpacing(field, to: step, on: drag.node)
        } else if drag.field != nil {
            model.endPreview()
        }
        updateOverlay()
    }

    private func hoverSpacing(at p: CGPoint?) {
        let handle = p.flatMap(spacingHandle), node = model?.selection
        guard handle?.field != spacingHover?.field || handle?.index != spacingHover?.index else { return }
        spacingHover = handle.flatMap { h in node.map { ($0, h.field, h.index) } }
        window?.invalidateCursorRects(for: self)
        updateOverlay()
    }

    /// Outlines what was changed outside the app, on every frame shown.
    private func updateOutside() {
        guard let model else { return }
        let outside = model.outside
        if outside.outlined {
            let origins = model.showAll
                ? Dictionary(model.board.map { ($0.id, CGPoint(x: $0.x, y: $0.y)) }, uniquingKeysWith: { a, _ in a })
                : [model.breakpoint ?? "": .zero]
            let marks = outside.marks.flatMap { bp, layers in
                let o = origins[bp] ?? .zero
                return layers.map { (rect: boardRect($0.rect.cgRect.offsetBy(dx: o.x, dy: o.y)), state: $0.state, title: $0.title) }
            }
            outsideLayer.update(marks, visible: bounds, clear: clearRect, scale: window?.backingScaleFactor ?? 2)
        }
        outsideLayer.show(outside.outlined, pulse: outside.pulse)
    }

    /// The outlines came or went, with the design as it was.
    func outsideChanged() {
        updateOverlay()
        rebuildAccessibility()
    }

    // MARK: View control

    func fit() {
        guard let model, let screen = model.reply?.screen, bounds.width > 0 else { return }
        // Everything shown: every screen, one, or every frame side by side.
        let named = model.showAll || shownScreens != nil
        let content = shownScreens.map(\.bounds) ?? (model.showAll && !model.board.isEmpty
            ? model.board.map(\.rect).reduce(CGRect.null) { $0.union($1) }
            : CGRect(x: 0, y: 0, width: screen.width, height: screen.height))
        // Leave room at the bottom for the floating controls, and above the frames for their names.
        var area = clearRect.insetBy(dx: 40, dy: 0)
        let top = TextSize.canvas(named ? 48 : 24)
        area.origin.y += top
        area.size.height -= top + 72
        zoom = max(min(area.width / content.width, area.height / content.height, 2), 0.05)
        offset = CGPoint(x: area.midX - content.midX * zoom, y: area.midY - content.midY * zoom)
        fitted = true
        onZoomChange?(zoom)
        redraw()
    }

    /// Pans just enough to show the picked screen or note, if it is out of view.
    func revealPicked() {
        guard let model, let picked = shownScreens?.items.first(where: model.isPicked) else { return }
        let shown = if case .note(let n) = picked { noteFrame(n) } else { boardRect(picked.rect) }
        let r = shown.insetBy(dx: -12, dy: -TextSize.canvas(28))
        let area = CGRect(x: clearRect.minX, y: clearRect.minY, width: clearRect.width, height: clearRect.height - 60)
        /// One that doesn't fit shows from its start.
        func shift(_ from: CGFloat, _ to: CGFloat, _ low: CGFloat, _ high: CGFloat) -> CGFloat {
            if from < low || to - from > high - low { return low - from }
            return to > high ? high - to : 0
        }
        guard !area.contains(r), !r.contains(area) else { return }
        pan(dx: shift(r.minX, r.maxX, area.minX, area.maxX), dy: shift(r.minY, r.maxY, area.minY, area.maxY))
    }

    func zoom(by factor: CGFloat, around p: CGPoint? = nil) {
        let anchor = p ?? CGPoint(x: clearRect.midX, y: clearRect.midY)
        let doc = docPoint(anchor)
        zoom = min(max(zoom * factor, 0.05), 32)
        offset = CGPoint(x: anchor.x - doc.x * zoom, y: anchor.y - doc.y * zoom)
        fitted = false
        onZoomChange?(zoom)
        redraw()
    }

    func setZoom(_ z: CGFloat) { zoom(by: z / zoom) }

    // MARK: Mouse and trackpad

    override func mouseDown(with event: NSEvent) {
        textEditor?.finish()
        window?.makeFirstResponder(self)
        onKeyboardFocus?(false)
        // The key itself is checked too: it may have gone down while the
        // keyboard was in a panel, and a pan must not move a layer instead.
        if spaceHeld || CGEventSource.keyState(.combinedSessionState, key: 49) {
            spaceHeld = true
            spacePanned = true
            panPoint = convert(event.locationInWindow, from: nil)
            refreshCursor()
            return
        }
        if event.modifierFlags.contains(.control), let menu = menu(for: event) {
            NSMenu.popUpContextMenu(menu, with: event, for: self)
            return
        }
        if shownScreens != nil { return allScreensMouseDown(with: event) }
        let p = convert(event.locationInWindow, from: nil)
        // A pin opens its thread, whatever the tool.
        if let pin = pins.last(where: { hypot($0.center.x - p.x, $0.center.y - p.y) <= 9 }) {
            openThread(pin.id)
            return
        }
        if event.clickCount == 1, let model, let node = model.selection, let handle = spacingHandle(at: p),
           let before = model.selectedSpacing() {
            spacingDrag = SpacingDrag(node: node, handle: handle, start: p, before: before)
            return
        }
        // The selected path can be dragged from anywhere in its box, so its
        // line need not be hit again.
        if event.clickCount == 1, let model, model.tool == .select, model.editingPath == nil,
           let node = model.selectedNode, model.isPath(node.id),
           viewRect(node.rect.cgRect).insetBy(dx: -4, dy: -4).contains(p) {
            pressedSelection = true
            startDrag(at: p)
            return
        }
        // A pen path stays on the frame it began on.
        guard model?.penDraft != nil || activateFrame(at: p) else {
            model?.selection = nil
            updateOverlay()
            return
        }
        if pathMouseDown(at: p, event: event) {
            updateOverlay()
            return
        }
        if let model, model.tool != .select {
            drawStart = p
            return
        }
        model?.select(at: localPoint(p), slack: pickSlack)
        // Double-clicking a text layer edits its text in place.
        if event.clickCount == 2, model?.selectedNode?.kind == "text" {
            beginTextEditing()
            return
        }
        // And a path shows its points.
        if event.clickCount == 2, let id = model?.selection, model?.isPath(id) == true {
            model?.editPoints(of: id)
            updateOverlay()
            return
        }
        startDrag(at: p)
    }

    /// Auto layout decides where its layers go, so dragging one reorders it
    /// among its siblings; any other layer moves.
    private func startDrag(at p: CGPoint) {
        let inLayout = model?.selection.map { model?.isPlacedByLayout($0) == true } == true
        dragStart = inLayout || model?.selection == nil ? nil : p
        reorderStart = inLayout ? p : nil
        reorderTarget = nil
        dragDelta = .zero
        updateOverlay()
    }

    override func mouseDragged(with event: NSEvent) {
        if let last = panPoint {
            let p = convert(event.locationInWindow, from: nil)
            panPoint = p
            pan(dx: p.x - last.x, dy: p.y - last.y)
            return
        }
        if shownScreens != nil { return dragOnCanvas(to: convert(event.locationInWindow, from: nil)) }
        if pathMouseDragged(to: convert(event.locationInWindow, from: nil), event: event) { return }
        if let start = drawStart {
            drawPreview(to: convert(event.locationInWindow, from: nil), from: start)
            return
        }
        let p = convert(event.locationInWindow, from: nil)
        if spacingDrag != nil {
            dragSpacing(to: p, allSides: event.modifierFlags.contains(.option))
            return
        }
        if let start = reorderStart {
            // A few points of slack so a click never reorders.
            guard reorderTarget != nil || hypot(p.x - start.x, p.y - start.y) > 4,
                  let id = model?.selection, let slot = reorderSlot(for: id, at: localPoint(p)) else { return }
            reorderTarget = (slot.frame, slot.index)
            dragDelta = CGSize(width: (p.x - start.x) / zoom, height: (p.y - start.y) / zoom)
            let other = slot.frame != model?.parents[id]
            showDropLine(slot.line, outlining: other ? model?.reply?.screen.node(slot.frame)?.dropArea : nil)
            updateOverlay()
            return
        }
        guard let start = dragStart, let model, let id = model.selection else { return }
        // A few points of slack so a click never moves the selected path.
        guard !pressedSelection || dragDelta != .zero || hypot(p.x - start.x, p.y - start.y) > 3 else { return }
        dragDelta = CGSize(width: ((p.x - start.x) / zoom).rounded(), height: ((p.y - start.y) / zoom).rounded())
        // Over an auto layout frame, a loose layer goes into its flow. Holding
        // Control moves it freely instead.
        let slot = event.modifierFlags.contains(.control) || hypot(p.x - start.x, p.y - start.y) <= 4
            ? nil : flowFrame(for: id, at: localPoint(p)).flatMap { insertSlot(for: id, in: $0, at: localPoint(p)) }
        reorderTarget = slot.map { ($0.frame, $0.index) }
        showDropLine(slot?.line, outlining: slot.flatMap { model.reply?.screen.node($0.frame)?.dropArea })
        updateOverlay()
    }

    /// Where a layer placed by auto layout would land if dropped at `p` (in
    /// the edited frame's coordinates): the auto layout frame under the
    /// pointer, or else its own, its place among the other layers shown
    /// there, and a line in the gap it would take.
    private func reorderSlot(for id: String, at p: CGPoint) -> (frame: String, index: Int, line: CGRect)? {
        guard let model, let parent = model.parents[id] else { return nil }
        return insertSlot(for: id, in: dropFrame(for: id, at: p) ?? parent, at: p)
    }

    /// The auto layout frame a loose layer dropped at `p` goes into: the
    /// innermost frame there, if it has auto layout. A layer set to ignore
    /// auto layout stays loose.
    private func flowFrame(for id: String, at p: CGPoint) -> String? {
        guard let model, model.sources[id]?["absolute"]?.bool != true else { return nil }
        guard let frame = model.reply?.screen.frame(at: p, moving: id)?.id, model.hasLayout(frame),
              model.canMove(id, into: frame) else { return nil }
        return frame
    }

    /// The place at `p` in an auto layout frame's flow, for the layer `id`.
    private func insertSlot(for id: String, in frame: String, at p: CGPoint) -> (frame: String, index: Int, line: CGRect)? {
        guard let model, let node = model.reply?.screen.node(frame) else { return nil }
        let others = node.listedChildren.filter { $0.id != id }
        if let slot = model.flowSlot(among: others, in: frame, at: p) {
            return (frame, slot.index, slot.line)
        }
        // A frame with nothing in its flow takes the layer first.
        guard frame != model.parents[id] else { return nil }
        let r = node.dropArea.insetBy(dx: 4, dy: 4)
        let row = model.isRow(frame)
        let start = model.reply?.screen.rightToLeft == true ? r.maxX : r.minX
        let line = row ? CGRect(x: start, y: r.minY, width: 0, height: r.height)
            : CGRect(x: r.minX, y: r.minY, width: r.width, height: 0)
        return (frame, 0, line)
    }

    /// The topmost, innermost auto layout frame under `p` that the layer `id`
    /// can go into: not the layer itself, nor inside it, and in an
    /// instance only a slot.
    private func dropFrame(for id: String, at p: CGPoint) -> String? {
        guard let model else { return nil }
        return model.reply?.screen.frame(at: p, moving: id) { model.hasLayout($0.id) && model.canMove(id, into: $0.id) }?.id
    }

    /// Draws where a dragged layer would land, and outlines the frame it
    /// would move into when that is not its own.
    private func showDropLine(_ line: CGRect?, outlining frame: CGRect? = nil) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        if let line {
            let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
            let v = viewRect(line)
            let path = CGMutablePath()
            path.move(to: CGPoint(x: v.minX, y: v.minY))
            path.addLine(to: CGPoint(x: v.maxX, y: v.maxY))
            if let frame { path.addRect(viewRect(frame)) }
            dropLayer.path = path
            dropLayer.lineWidth = contrast ? 4 : 2.5
            effectiveAppearance.performAsCurrentDrawingAppearance {
                dropLayer.strokeColor = NSColor.controlAccentColor.cgColor
            }
        } else {
            dropLayer.path = nil
        }
        CATransaction.commit()
    }

    private func drawPreview(to p: CGPoint, from start: CGPoint) {
        if model?.tool == .comment {
            // Comment areas are dashed, in the comment color.
            let a = localPoint(start), b = localPoint(p)
            commentDraft = .area(CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y)))
            updateOverlay()
            return
        }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        effectiveAppearance.performAsCurrentDrawingAppearance {
            hoverLayer.strokeColor = NSColor.controlAccentColor.cgColor
        }
        hoverLayer.lineWidth = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast ? 3 : 1.5
        hoverLayer.path = CGPath(rect: CGRect(origin: start, size: .zero).union(CGRect(origin: p, size: .zero)), transform: nil)
        CATransaction.commit()
    }

    /// The pointer for the current tool. Cursor rects alone lose to the
    /// SwiftUI views around the canvas, so a tracking area sets it as well.
    private var toolCursor: NSCursor {
        if panPoint != nil { return .closedHand }
        if spaceHeld { return .openHand }
        if shownScreens != nil { return allScreensCursor }
        return switch model?.tool {
        case .comment?: Self.commentCursor
        case .select?, nil:
            spacingDrag?.handle.cursor
                ?? spacingHandles.first { $0.field == spacingHover?.field && $0.index == spacingHover?.index }?.cursor
                ?? .arrow
        default: .crosshair
        }
    }

    override func resetCursorRects() {
        addCursorRect(bounds, cursor: toolCursor)
    }

    override func updateTrackingAreas() {
        super.updateTrackingAreas()
        trackingAreas.forEach(removeTrackingArea)
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.cursorUpdate, .mouseMoved, .mouseEnteredAndExited, .activeInKeyWindow, .inVisibleRect],
                                       owner: self, userInfo: nil))
    }

    override func cursorUpdate(with event: NSEvent) { toolCursor.set() }

    override func mouseMoved(with event: NSEvent) {
        super.mouseMoved(with: event)
        if shownScreens != nil { return toolCursor.set() }
        hoverSpacing(at: spaceHeld ? nil : convert(event.locationInWindow, from: nil))
        pathMouseMoved(to: convert(event.locationInWindow, from: nil), event: event)
        toolCursor.set()
    }

    override func mouseExited(with event: NSEvent) { hoverSpacing(at: nil) }

    /// Shows the new tool's pointer at once, without waiting for it to move.
    func refreshCursor() {
        guard let window else { return }
        window.invalidateCursorRects(for: self)
        let p = convert(window.mouseLocationOutsideOfEventStream, from: nil)
        if bounds.contains(p) { toolCursor.set() }
    }

    /// A white speech bubble with a thin black outline, so it shows on light
    /// and dark surfaces alike, pointing with the tip of its tail.
    static let commentCursor: NSCursor = {
        func symbol(_ color: NSColor) -> NSImage? {
            NSImage(systemSymbolName: "bubble.left.fill", accessibilityDescription: "Comment")?
                .withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 18, weight: .regular)
                    .applying(.init(paletteColors: [color])))
        }
        guard let body = symbol(.white), let outline = symbol(.black) else { return .crosshair }
        let stroke: CGFloat = 1, pad: CGFloat = 2
        let size = NSSize(width: body.size.width + pad * 2, height: body.size.height + pad * 2)
        let image = NSImage(size: size, flipped: false) { _ in
            let origin = CGPoint(x: pad, y: pad)
            // The outline: the bubble in black, nudged all the way around.
            for i in 0..<16 {
                let a = CGFloat(i) / 16 * 2 * .pi
                outline.draw(at: CGPoint(x: origin.x + cos(a) * stroke, y: origin.y + sin(a) * stroke),
                             from: .zero, operation: .sourceOver, fraction: 1)
            }
            body.draw(at: origin, from: .zero, operation: .sourceOver, fraction: 1)
            return true
        }
        // The tip of the bubble's tail, which sits in from the symbol's left edge.
        return NSCursor(image: image, hotSpot: NSPoint(x: pad + 7, y: size.height - pad - 1))
    }()

    override func mouseUp(with event: NSEvent) {
        if panPoint != nil {
            panPoint = nil
            refreshCursor()
            return
        }
        if canvasDrag != nil { return endCanvasDrag(save: true) }
        if pathMouseUp(at: convert(event.locationInWindow, from: nil)) { return }
        if let drag = spacingDrag {
            endSpacingDrag(save: true)
            // A click on a handle picks the layer there, as anywhere else.
            if drag.field == nil {
                model?.select(at: localPoint(drag.start), slack: pickSlack)
                updateOverlay()
            }
            return
        }
        if let start = drawStart, model?.tool == .comment {
            drawStart = nil
            let end = convert(event.locationInWindow, from: nil)
            if hypot(end.x - start.x, end.y - start.y) < 4 {
                // A click drops a pin right there.
                beginComment(.point(localPoint(end)))
            } else if let draft = commentDraft {
                beginComment(draft)
            }
            return
        }
        if let start = drawStart {
            drawStart = nil
            hoverLayer.path = nil
            let a = localPoint(start), b = localPoint(convert(event.locationInWindow, from: nil))
            model?.place(CGRect(x: min(a.x, b.x), y: min(a.y, b.y), width: abs(a.x - b.x), height: abs(a.y - b.y)))
            return
        }
        let clicked = pressedSelection, up = convert(event.locationInWindow, from: nil)
        pressedSelection = false
        if reorderStart != nil {
            let target = reorderTarget
            reorderStart = nil
            reorderTarget = nil
            dragDelta = .zero
            showDropLine(nil)
            updateOverlay()
            if let target { drop(on: target) } else if clicked { pick(at: up) }
            return
        }
        let target = reorderTarget
        reorderTarget = nil
        showDropLine(nil)
        defer { dragStart = nil; dragDelta = .zero; updateOverlay() }
        guard dragStart != nil, dragDelta != .zero else {
            if clicked { pick(at: up) }
            return
        }
        if let target { return drop(on: target) }
        model?.moveSelection(dx: dragDelta.width, dy: dragDelta.height)
    }

    /// A click selects the layer there.
    private func pick(at p: CGPoint) {
        if activateFrame(at: p) { model?.select(at: localPoint(p), slack: pickSlack) } else { model?.selection = nil }
        updateOverlay()
    }

    /// Puts the dragged layer in its new place in an auto layout frame.
    private func drop(on target: (frame: String, index: Int)) {
        guard let model, let id = model.selection else { return }
        let name = model.selectedNode?.displayName ?? "layer"
        if target.frame == model.parents[id] {
            if model.shownPosition(of: id)?.index != target.index {
                model.reorder(id, to: target.index, "Moved \(name)")
            }
        } else {
            let into = model.reply?.screen.node(target.frame)?.displayName ?? "the frame"
            model.moveInto(id, frame: target.frame, place: target.index, "Moved \(name) into \(into)")
        }
    }

    /// A right-click picks the layer under the pointer, then offers its actions.
    override func menu(for event: NSEvent) -> NSMenu? {
        guard let model, model.reply != nil else { return nil }
        window?.makeFirstResponder(self)
        if shownScreens != nil { return allScreensMenu(for: event) }
        let p = convert(event.locationInWindow, from: nil)
        let onFrame = activateFrame(at: p)
        if onFrame { model.select(at: localPoint(p), slack: pickSlack) } else { model.selection = nil }
        updateOverlay()
        // On a screen's empty space, Add Comment drops a pin right there.
        let here = localPoint(p)
        return LayerAction.menu(for: model.selection, model: model,
                                commentHere: onFrame ? { [weak self] in self?.beginComment(.point(here)) } : nil)
    }

    /// Shows the selected layer's menu beside it, for VoiceOver (VO-Shift-M)
    /// and the keyboard.
    func showMenu(for id: String?) {
        guard let model else { return }
        if shownScreens != nil { return showAllScreensMenu() }
        if let id { model.selection = id }
        let menu = LayerAction.menu(for: model.selection, model: model)
        let at = model.selectedNode.map { viewRect($0.rect.cgRect) }
            ?? CGRect(x: clearRect.midX, y: clearRect.midY, width: 0, height: 0)
        menu.popUp(positioning: nil, at: CGPoint(x: at.minX, y: at.maxY), in: self)
    }

    override func accessibilityPerformShowMenu() -> Bool {
        showMenu(for: nil)
        return true
    }

    // MARK: Edit menu: Cut, Copy, Paste and Delete act on the selected layer

    @objc func copy(_ sender: Any?) { perform(.copy) }
    @objc func cut(_ sender: Any?) { perform(.cut) }
    @objc func paste(_ sender: Any?) { perform(.paste) }
    @objc func delete(_ sender: Any?) {
        // While a path's points are edited, Delete is about them.
        if model?.editingPath != nil { model?.deletePoints() } else { perform(.delete) }
    }

    private func perform(_ action: LayerAction) {
        guard let model else { return }
        action.perform(model, on: model.selection)
    }

    override func scrollWheel(with event: NSEvent) {
        if event.modifierFlags.contains(.command) || event.modifierFlags.contains(.control) {
            zoom(by: 1 + event.scrollingDeltaY * 0.01, around: convert(event.locationInWindow, from: nil))
        } else {
            pan(dx: event.scrollingDeltaX, dy: event.scrollingDeltaY)
        }
    }

    private func pan(dx: CGFloat, dy: CGFloat) {
        offset.x += dx
        offset.y += dy
        fitted = false
        redraw()
    }

    override func magnify(with event: NSEvent) {
        zoom(by: 1 + event.magnification, around: convert(event.locationInWindow, from: nil))
    }

    // MARK: Comments

    /// Opens the box for a new comment beside what it is about.
    func beginComment(_ target: CommentTarget) {
        guard let model else { return }
        commentPopover?.close()
        commentDraft = target
        let place: String
        switch target {
        case .layer(let id, _): place = "On \(model.reply?.screen.node(id)?.displayName ?? id)"
        case .point: place = "On the screen"
        case .area(let r): place = "On an area, \(formatted(r.width.rounded())) × \(formatted(r.height.rounded())) pt"
        }
        let popover = NSPopover()
        popover.behavior = .transient
        popover.delegate = self
        popover.contentViewController = NSHostingController(rootView: CommentComposer(place: place) { [weak self] text in
            guard let self else { return }
            if let text, let draft = self.commentDraft {
                model.addComment(text, at: draft)
                model.tool = .select
            }
            self.commentPopover?.close()
        })
        commentPopover = popover
        updateOverlay()
        let anchor = viewRect(target.rect).insetBy(dx: -2, dy: -2)
        popover.show(relativeTo: anchor, of: self, preferredEdge: .maxX)
        model.announce("\(place). Write a comment.")
    }

    /// Opens the box for a new comment on a layer, from Add Comment in a menu.
    /// With no layer, the comment goes in the middle of the screen.
    func beginComment(on id: String?) {
        guard let model, let screen = model.reply?.screen else { return }
        if let id, let node = screen.node(id) {
            model.selection = id
            beginComment(.layer(id, node.rect.cgRect))
        } else {
            beginComment(.point(CGPoint(x: screen.width / 2, y: screen.height / 2)))
        }
    }

    /// Opens a comment's thread in a popover over its pin.
    func openThread(_ id: String) {
        guard let model else { return }
        threadPopover?.close()
        guard let pin = pins.first(where: { $0.id == id }) else {
            // Resolved comments have no pin; the comments list shows them.
            model.showingComments = true
            return
        }
        model.showingComments = false
        let popover = NSPopover()
        popover.behavior = .transient
        popover.delegate = self
        popover.contentViewController = NSHostingController(rootView: CommentThread(model: model, id: id) { [weak self] in
            self?.threadPopover?.close()
        })
        threadPopover = popover
        if let node = model.comments.first(where: { $0.id == id })?.node { model.selection = node }
        popover.show(relativeTo: CGRect(x: pin.center.x - 7, y: pin.center.y - 7, width: 14, height: 14),
                     of: self, preferredEdge: .maxX)
    }

    // MARK: Editing text in place

    /// Opens an editor over the selected text layer (double-click or Return).
    func beginTextEditing() {
        guard textEditor == nil, let model, let node = model.selectedNode, node.kind == "text",
              model.sources[node.id]?["text"]?.string != nil else { return }
        // A string is changed in the language shown, starting from the words
        // on the canvas when it has no translation.
        let target = model.editableText("text", of: node.id)
        let language = target.locale.map(languageName)
        let editor = CanvasTextEditor(nodeID: node.id, text: target.shown, name: node.displayName, language: language,
                                      drawsText: target.shown != node.text?.content,
                                      style: node.text, fontFiles: model.fontFiles(for: node.text?.fontFamily), zoom: zoom)
        editor.onChange = { [weak model] draft in model?.preview(draft, in: target) }
        editor.onFinish = { [weak self, weak model] final in
            guard let self else { return }
            self.textEditor?.removeFromSuperview()
            self.textEditor = nil
            if let final { model?.save(final, to: target) } else { model?.endPreview() }
            self.window?.makeFirstResponder(self)
            self.updateOverlay()
        }
        editor.onStyle = { [weak self, weak model] words, kind in
            // What was typed is saved first, so the words are in the text.
            self?.finishTextEditing()
            guard let model, let problem = model.addSpan(words.words, nth: words.nth, as: kind, to: node.id) else { return }
            NSSound.beep()
            model.announce("Not changed. \(problem)")
        }
        textEditor = editor
        addSubview(editor)
        positionTextEditor()
        window?.makeFirstResponder(editor)
        let uses = target.string?.uses ?? 1
        model.announce("Editing \(language.map { "\($0) " } ?? "")text\(uses > 1 ? ", used in \(uses) places" : ""). Return to save.")
    }

    /// Saves text being edited in place, as a click elsewhere does.
    func finishTextEditing() { textEditor?.finish() }

    /// Keeps the editor over its layer as the text reflows or the view moves.
    private func positionTextEditor() {
        guard let editor = textEditor, let node = model?.reply?.screen.node(editor.nodeID) else { return }
        editor.place(over: viewRect(node.rect.cgRect), wraps: node.text?.wrap ?? false)
    }

    // MARK: Keyboard: everything a pointer does is reachable from the keyboard

    override func keyDown(with event: NSEvent) {
        if event.keyCode == 49, event.modifierFlags.isDisjoint(with: [.command, .option, .control]) {
            if !event.isARepeat {
                spaceHeld = true
                spacePanned = false
                hoverSpacing(at: nil)
                refreshCursor()
            }
            return
        }
        if shownScreens != nil {
            if !allScreensKeyDown(with: event) { super.keyDown(with: event) }
            return
        }
        if pathKeyDown(with: event) {
            updateOverlay()
            return
        }
        let step: Double = event.modifierFlags.contains(.shift) ? 10 : 1
        switch event.specialKey {
        case .leftArrow?: model?.moveSelection(dx: -step, dy: 0)
        case .rightArrow?: model?.moveSelection(dx: step, dy: 0)
        case .upArrow?: model?.moveSelection(dx: 0, dy: -step)
        case .downArrow?: model?.moveSelection(dx: 0, dy: step)
        case .tab?, .backTab?:
            // Past the last layer Tab goes on to the next control, and with
            // Control from any layer, so the keyboard is never stuck here.
            let backwards = event.specialKey == .backTab
            if event.modifierFlags.contains(.control) || model?.hasNext(backwards: backwards) != true {
                if backwards { window?.selectKeyView(preceding: self) } else { window?.selectKeyView(following: self) }
            } else {
                model?.selectNext(backwards: backwards)
            }
        default:
            switch event.keyCode {
            case 53 where spacingDrag != nil: endSpacingDrag(save: false)
            case 53: // Escape leaves the tool first, then the selection
                drawStart = nil
                hoverLayer.path = nil
                if let model, model.tool != .select { model.tool = .select } else { model?.selection = nil }
            case 36 where model?.tool == .select && model?.selectedNode?.kind == "text",
                 76 where model?.tool == .select && model?.selectedNode?.kind == "text":
                beginTextEditing()
            case 51, 117: model?.deleteSelection()
            case 36 where model?.tool == .comment, 76 where model?.tool == .comment:
                // From the keyboard, comment on the selected layer or the screen.
                beginComment(on: model?.selection)
            case 36 where model?.tool != .select, 76 where model?.tool != .select: model?.place()
            default:
                let plain = event.modifierFlags.isDisjoint(with: [.command, .option, .control])
                switch plain ? event.charactersIgnoringModifiers?.lowercased() : nil {
                case "v"?: model?.tool = .select
                case "f"?: model?.tool = .frame
                case "t"?: model?.tool = .text
                case "p"?: model?.tool = event.modifierFlags.contains(.shift) ? .pencil : .pen
                case "c"?: model?.tool = .comment
                default: super.keyDown(with: event)
                }
            }
        }
        updateOverlay()
    }

    /// Letting go of the space bar ends panning, once the button is up too.
    /// Pressed without a pan, it places a point with the pen.
    override func keyUp(with event: NSEvent) {
        guard event.keyCode == 49, spaceHeld else { return super.keyUp(with: event) }
        let pressed = !spacePanned
        releaseSpace()
        if pressed, model?.tool == .pen {
            penSpace()
            updateOverlay()
        }
    }

    override func becomeFirstResponder() -> Bool {
        let key = NSApp.currentEvent.flatMap { $0.type == .keyDown ? $0.specialKey : nil }
        onKeyboardFocus?(key == .tab || key == .backTab)
        return super.becomeFirstResponder()
    }

    /// A window gives the keyboard to the canvas when it opens, but not when a
    /// project takes the place of the welcome screen.
    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        // The display link keeps the view, so it can't outlive the window.
        if window == nil { player.stop() }
        DispatchQueue.main.async { [weak self] in
            guard let self, let window, window.firstResponder === window else { return }
            window.makeFirstResponder(self)
        }
    }

    override func resignFirstResponder() -> Bool {
        releaseSpace()
        onKeyboardFocus?(false)
        return super.resignFirstResponder()
    }

    @objc private func windowResignedKey(_ notification: Notification) {
        if let window, notification.object as? NSWindow === window { releaseSpace() }
    }

    private func releaseSpace() {
        guard spaceHeld else { return }
        spaceHeld = false
        refreshCursor()
    }

    // MARK: VoiceOver: each accessible layer is an element in reading order

    private func rebuildAccessibility() {
        guard let model, let reply = model.reply, let window else { a11yElements = []; return }
        if let all = shownScreens {
            setAccessibilityLabel("Canvas, all screens")
            a11yElements = allScreensAccessibility(all, in: window)
            return
        }
        let name = [reply.screen.name, model.openExploration?.lowercasedFirst, model.state.map { "\(stateTitle($0)) state" }].compactMap { $0 }.joined(separator: ", ")
        setAccessibilityLabel(model.showAll
            ? "Canvas, \(name), all breakpoints, editing \(model.breakpointTitle)"
            : "Canvas, \(name)")
        // With every breakpoint shown, each frame is an element that picks it for editing.
        let frames: [CanvasElement] = (model.showAll ? model.board : []).map { f in
            let el = LayerElement()
            el.press = { [weak model] in model?.breakpoint = f.breakpoint }
            el.setAccessibilityParent(self)
            el.setAccessibilityEnabled(true)
            el.setAccessibilityRole(.button)
            el.setAccessibilityLabel(f.breakpoint.map { "Breakpoint \($0), \(formatted(f.minWidth ?? f.width)) points and wider" } ?? "Base design")
            el.setAccessibilityValue(f.breakpoint == model.breakpoint ? "editing" : nil)
            el.setAccessibilityFrame(window.convertToScreen(convert(boardRect(f.rect), to: nil)))
            return el
        }
        let unfit = model.textProblems(among: reply.readingOrder.map(\.node))
        a11yElements = frames + reply.readingOrder.compactMap { entry -> CanvasElement? in
            // A link in a text is no layer; its text is.
            let places = entry.rects ?? []
            let layer = places.isEmpty ? entry.node : entry.node.components(separatedBy: "/").dropLast().joined(separator: "/")
            guard let node = reply.screen.node(layer) else { return nil }
            let el = LayerElement()
            let id = entry.node.components(separatedBy: "/").first
            el.press = { [weak self] in self?.model?.selection = id }
            el.showMenu = { [weak self] in self?.showMenu(for: id) }
            el.setAccessibilityParent(self)
            el.setAccessibilityEnabled(true)
            let (role, subrole) = Self.accessibilityRole(entry.role)
            el.setAccessibilityRole(role)
            if let subrole { el.setAccessibilitySubrole(subrole) }
            if entry.role == "heading", let level = entry.level {
                el.setAccessibilityRoleDescription("heading level \(level)")
            }
            el.language = entry.lang
            el.setAccessibilityLabel(entry.name.isEmpty ? "Unlabeled \(entry.role)" : entry.name)
            let outside = id.flatMap { model.outside.state(ofLayer: $0) }.map { "\($0.rawValue.capitalized) outside the app" }
            let help = [entry.hint, unfit[entry.node]?.joined(separator: ". "), id.flatMap(model.nesting), outside].compactMap { $0 }
            if !help.isEmpty { el.setAccessibilityHelp(help.joined(separator: ". ")) }
            let place = places.dropFirst().reduce(places.first?.cgRect ?? node.rect.cgRect) { $0.union($1.cgRect) }
            let inWindow = convert(viewRect(place), to: nil)
            el.setAccessibilityFrame(window.convertToScreen(inWindow))
            el.setAccessibilityIdentifier(entry.node)
            return el
        }
        a11yElements += slotsAccessibility(in: window) + spacingAccessibility(in: window) + pathAccessibility(in: window)
    }

    /// The empty slots that are outlined. They aren't part of the design, so
    /// they come after it, and only while their instance is selected.
    private func slotsAccessibility(in window: NSWindow) -> [CanvasElement] {
        (model?.slotMarks() ?? []).filter(\.isEmpty).map { mark in
            let el = LayerElement()
            el.press = { [weak model] in model?.selection = mark.id }
            el.showMenu = { [weak self] in self?.showMenu(for: mark.id) }
            el.setAccessibilityParent(self)
            el.setAccessibilityEnabled(true)
            el.setAccessibilityRole(.button)
            el.setAccessibilityLabel("Empty \(mark.name) slot, in \(mark.instance)")
            el.setAccessibilityHelp("Select it, then paste or place a layer to fill it")
            el.setAccessibilityFrame(window.convertToScreen(convert(viewRect(mark.area), to: nil)))
            el.setAccessibilityIdentifier(mark.id)
            return el
        }
    }

    /// The selected frame's gap and padding as sliders, after its layers.
    private func spacingAccessibility(in window: NSWindow) -> [CanvasElement] {
        guard let model, let id = model.selection, let node = model.selectedNode,
              let spacing = model.selectedSpacing(), !spacingHandles.isEmpty else {
            spacingElements = [:]
            return []
        }
        // The gaps change together, so they are one slider.
        return spacingHandles.filter { $0.index == 0 }.map { handle in
            let field = handle.field
            let el = spacingElements[field] ?? SpacingElement()
            spacingElements[field] = el
            el.step = { [weak model] up in model?.stepSpacing(field, up: up) }
            el.setAccessibilityParent(self)
            el.setAccessibilityEnabled(true)
            el.setAccessibilityRole(.slider)
            el.setAccessibilityLabel("\(field.title), \(node.displayName)")
            el.setAccessibilityValue(spacingDescription(model.spacingToken(field, on: id), spacing.value(field) ?? 0))
            el.setAccessibilityFrame(window.convertToScreen(convert(handle.target, to: nil)))
            return el
        }
    }

    override func accessibilityChildren() -> [Any]? { a11yElements }
    /// Without this VoiceOver goes by where things are, which puts a link before
    /// the text it is in and passes over the design's own reading order.
    override func accessibilityChildrenInNavigationOrder() -> [any NSAccessibilityElementProtocol]? { a11yElements }

    static func accessibilityRole(_ role: String) -> (NSAccessibility.Role, NSAccessibility.Subrole?) {
        switch role {
        case "button": return (.button, nil)
        case "link": return (.link, nil)
        case "heading": return (NSAccessibility.Role(rawValue: "AXHeading"), nil)
        case "image": return (.image, nil)
        case "textfield": return (.textField, nil)
        case "checkbox": return (.checkBox, nil)
        case "switch": return (.checkBox, .switch)
        case "radio": return (.radioButton, nil)
        case "slider": return (.slider, nil)
        case "tab": return (.radioButton, NSAccessibility.Subrole(rawValue: "AXTabButton"))
        case "list": return (.list, nil)
        case "listitem": return (.group, nil)
        case "text": return (.staticText, nil)
        default: return (.group, nil)
        }
    }
}

/// Anything on the canvas that VoiceOver can go to. AppKit's class has all that
/// the protocol asks for but doesn't say so, and the canvas can only give a
/// reading order of elements that do.
class CanvasElement: NSAccessibilityElement, NSAccessibilityElementProtocol {
    override func accessibilityIdentifier() -> String { super.accessibilityIdentifier() ?? "" }
}

/// A layer as assistive technology sees it. Pressing it selects the layer;
/// VO-Shift-M opens its context menu.
final class LayerElement: CanvasElement {
    var press: (() -> Void)?
    var showMenu: (() -> Void)?
    /// What language its label is in, when the canvas shows a chosen one.
    var language: String?

    /// `NSAccessibilityLanguageAttribute`, which Swift has no name for.
    private static let languageAttribute = NSAccessibility.Attribute(rawValue: "AXLanguage")

    // There is no newer way to give an element's language.
    @available(macOS, deprecated: 10.10)
    override func accessibilityAttributeNames() -> [NSAccessibility.Attribute] {
        super.accessibilityAttributeNames() + (language == nil ? [] : [Self.languageAttribute])
    }

    @available(macOS, deprecated: 10.10)
    override func accessibilityAttributeValue(_ attribute: NSAccessibility.Attribute) -> Any? {
        attribute == Self.languageAttribute ? language : super.accessibilityAttributeValue(attribute)
    }

    override func accessibilityPerformPress() -> Bool {
        press?()
        return press != nil
    }

    override func accessibilityPerformShowMenu() -> Bool {
        showMenu?()
        return showMenu != nil
    }
}

extension CanvasNSView: NSMenuItemValidation {
    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        guard let model else { return false }
        let action: LayerAction? = switch item.action {
        case #selector(copy(_:)): .copy
        case #selector(cut(_:)): .cut
        case #selector(paste(_:)): .paste
        case #selector(delete(_:)): .delete
        default: nil
        }
        return action?.isEnabled(model, on: model.selection) ?? true
    }
}

/// SwiftUI wrapper.
struct CanvasView: NSViewRepresentable {
    @ObservedObject var model: DocumentModel
    let canvasRef: CanvasRef
    let insets: EdgeInsets

    func makeNSView(context: Context) -> CanvasNSView {
        let view = CanvasNSView(frame: .zero)
        view.model = model
        canvasRef.view = view
        model.outside.onChange = { [weak view] in view?.outsideChanged() }
        // Layout can trigger this during a SwiftUI update, so publish afterwards.
        view.onKeyboardFocus = { [weak canvasRef] focus in
            DispatchQueue.main.async { if canvasRef?.keyboardFocus != focus { canvasRef?.keyboardFocus = focus } }
        }
        view.onMotionChange = { [weak canvasRef] motion in
            DispatchQueue.main.async { if canvasRef?.motion != motion { canvasRef?.motion = motion } }
        }
        view.onZoomChange = { [weak canvasRef] zoom in
            DispatchQueue.main.async { if canvasRef?.zoom != zoom { canvasRef?.zoom = zoom } }
        }
        return view
    }

    func updateNSView(_ view: CanvasNSView, context: Context) {
        view.model = model
        // Out of reach of the keyboard and VoiceOver while something from the library covers it.
        view.isHidden = model.showsLibraryItem
        view.refreshCursor()
        view.obstructed = NSEdgeInsets(top: insets.top, left: insets.leading, bottom: insets.bottom, right: insets.trailing)
        if model.showAllScreens { DispatchQueue.main.async { view.finishTextEditing() } }
        // Before anything that opens over a place on the canvas.
        if context.coordinator.fitRequest != model.fitRequest {
            context.coordinator.fitRequest = model.fitRequest
            DispatchQueue.main.async { view.fit() }
        } else {
            view.redraw()
            if context.coordinator.screen != model.screenID || context.coordinator.row != model.pickedRow
                || context.coordinator.moved != model.movedPicked {
                DispatchQueue.main.async { view.revealPicked() }
            }
        }
        context.coordinator.screen = model.screenID
        context.coordinator.row = model.pickedRow
        context.coordinator.moved = model.movedPicked
        if let id = model.commentRequest {
            DispatchQueue.main.async {
                model.commentRequest = nil
                view.beginComment(on: id)
            }
        }
        if let id = model.threadRequest {
            DispatchQueue.main.async {
                model.threadRequest = nil
                view.openThread(id)
            }
        }
    }

    func makeCoordinator() -> Coordinator { Coordinator() }

    final class Coordinator {
        var fitRequest = -1
        var screen: String?
        var row: SectionRow?
        var moved = 0
    }
}

/// Lets menus and the floating controls reach the canvas.
final class CanvasRef: ObservableObject {
    weak var view: CanvasNSView?
    @Published var zoom: CGFloat = 1
    @Published var motion = CanvasMotion.none
    /// The canvas has the keyboard, and got it from Tab rather than a click.
    @Published var keyboardFocus = false
}

extension CanvasNSView: NSPopoverDelegate {
    /// However the comment box closes, the draft outline goes with it.
    func popoverDidClose(_ notification: Notification) {
        if (notification.object as? NSPopover) === threadPopover { threadPopover = nil }
        guard (notification.object as? NSPopover) === commentPopover else { return }
        commentPopover = nil
        commentDraft = nil
        updateOverlay()
    }
}
