import CScreens
import Metal
import QuartzCore
import UIKit

/// The canvas: the design drawn by the core with Metal, outlines and names over
/// it, touch, trackpad and keyboard, and an element for each layer. Adding, moving
/// and resizing layers is in `CanvasEditing.swift`, and typing in `CanvasTyping.swift`.
final class CanvasUIView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    let model: DocumentModel
    weak var comments: CommentPanel?
    var onZoomChange: ((CGFloat) -> Void)?
    var onMotionChange: ((CanvasMotion) -> Void)?
    var onTypingChange: ((Typing?) -> Void)?
    /// The images that move.
    let player = MotionPlayer(reduced: UIAccessibility.isReduceMotionEnabled)

    private let device = MTLCreateSystemDefaultDevice()!
    private lazy var queue = device.makeCommandQueue()!
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    private let selectionLayer = SelectionOutline()
    private let overlay = AllScreensOverlay()
    private let boardNames = BoardNames()
    private let textBoxesLayer = TextBoxOutlines()
    /// Layers just changed outside the app.
    private let outsideLayer = OutsideOutlines()
    let spacingLayer = SpacingOverlay()
    let editOverlay = EditOverlay()
    /// What a drag is doing to the design.
    var edit: CanvasEdit?
    /// The text being typed in.
    var editor: CanvasTextEditor?
    /// What the last edit here did or couldn't do, beside the selected layer until the next one.
    var note: String? { didSet { if oldValue != note { setNeedsLayout() } } }
    /// A drag was canceled, and the finger is still down.
    var ignoresDrag = false
    /// Where the first finger went down. A pan's translation leaves out how far it
    /// went before it counted as one.
    private var touchStart = CGPoint.zero
    /// It was a click of a trackpad or mouse.
    private var touchIsPointer = false
    /// How many taps in a row the last one was.
    private var taps = 1
    private let pinsLayer = CAShapeLayer(), commentAreasLayer = CAShapeLayer(), draftLayer = CAShapeLayer()
    /// Where a drag that outlines an area for a comment began and is.
    private var drawn: (from: CGPoint, to: CGPoint)?
    /// What the new comment being written is for, once it has been brought into view.
    private var revealed: CommentTarget?
    /// The keyboard's frame on the display, while it is up.
    private var keyboard = CGRect.null

    // View point = document point * zoom + offset.
    private(set) var zoom: CGFloat = 1
    private var offset = CGPoint.zero
    /// True until the person pans or zooms, so the design stays fitted while the
    /// canvas changes size.
    private var fitted = true
    /// True while a fitted design is moved only to show what a comment is about, or a
    /// text being typed.
    private var fitsAgain = false

    private var elements: [String: CanvasElement] = [:]
    /// The layer `note` is about.
    private var noted: String?
    /// How much of the bottom the buttons over the canvas cover.
    var barRoom: CGFloat = 84 { didSet { if oldValue != barRoom { setNeedsLayout() } } }
    private var shown: (revision: Int, screen: String?, all: Bool)?

    init(_ model: DocumentModel) {
        self.model = model
        super.init(frame: .zero)
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.colorspace = CGColorSpace(name: CGColorSpace.displayP3)
        metalLayer.framebufferOnly = false
        // Keeps the outlines on the design while it moves.
        metalLayer.presentsWithTransaction = true
        layer.addSublayer(overlay)
        layer.addSublayer(boardNames)
        layer.addSublayer(spacingLayer)
        layer.addSublayer(selectionLayer)
        layer.addSublayer(editOverlay)
        layer.addSublayer(textBoxesLayer)
        layer.addSublayer(outsideLayer)
        // They come and go with the design as it was. VoiceOver says them too.
        model.outside.onChange = { [weak self] in self?.documentChanged() }
        for l in [commentAreasLayer, draftLayer, pinsLayer] { layer.addSublayer(l) }
        for l in [commentAreasLayer, draftLayer] {
            l.fillColor = nil
            l.lineDashPattern = [6, 4]
        }

        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned))
        pan.allowedScrollTypesMask = .all
        pan.delegate = self
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        pinch.delegate = self
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        tap.delegate = self
        [pan, pinch, tap].forEach(addGestureRecognizer)

        addInteraction(UIContextMenuInteraction(delegate: self))

        accessibilityContainerType = .semanticGroup
        for name in [UIAccessibility.darkerSystemColorsStatusDidChangeNotification, UIContentSizeCategory.didChangeNotification,
                     UIAccessibility.reduceMotionStatusDidChangeNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(settingsChanged), name: name, object: nil)
        }
        // iPadOS can end the app without another word once it is away.
        NotificationCenter.default.addObserver(self, selector: #selector(wentAway), name: UIApplication.didEnterBackgroundNotification, object: nil)
        NotificationCenter.default.addObserver(self, selector: #selector(keyboardMoved), name: UIResponder.keyboardWillChangeFrameNotification, object: nil)
        registerForTraitChanges([UITraitUserInterfaceStyle.self, UITraitDisplayScale.self]) { (view: CanvasUIView, _) in view.setNeedsLayout() }
    }

    required init?(coder: NSCoder) { fatalError() }

    @objc private func settingsChanged() {
        _ = player.reduceMotion(UIAccessibility.isReduceMotionEnabled)
        setNeedsLayout()
    }

    @objc private func wentAway() { finishTyping() }

    var allScreens: AllScreensReply? { model.showAllScreens ? model.allScreens : nil }

    /// The canvas without what the sidebar and toolbar cover.
    var clear: CGRect { bounds.inset(by: safeAreaInsets) }

    // MARK: Drawing

    /// Draws again, once, however often this is called before the next frame.
    func documentChanged() {
        dropStaleEdit()
        followTyping()
        if model.selection != noted { (noted, note) = (model.selection, nil) }
        setNeedsLayout()
        updateElements()
        if revealed != comments?.target {
            revealed = comments?.target
            if revealed == nil, fitsAgain { fit() } else { revealTarget() }
        }
    }

    /// It turns gray while a panel is open over the canvas.
    override func tintColorDidChange() {
        super.tintColorDidChange()
        setNeedsLayout()
    }

    override func safeAreaInsetsDidChange() {
        super.safeAreaInsetsDidChange()
        setNeedsLayout()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard bounds.width > 0, bounds.height > 0 else { return }
        if fitted { fitNow() }
        let scale = traitCollection.displayScale
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: bounds.width * scale, height: bounds.height * scale)
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        draw(scale)
        drawOutlines(scale)
        placeEditor()
        CATransaction.commit()
    }

    private func draw(_ scale: CGFloat) {
        guard let core = model.core, let screen = model.screenID, let drawable = metalLayer.nextDrawable() else { return }
        let view = ScreensViewTransform(offset_x: offset.x, offset_y: offset.y, zoom: zoom, pixel_scale: scale)
        let pasteboard = model.canvasBackground(dark: traitCollection.userInterfaceStyle == .dark)
        let all = allScreens != nil, breakpoint = model.showAll ? "*" : model.breakpoint
        player.show(all ? [nil, nil, nil] : [screen, breakpoint, model.state])
        guard let (motion, next) = core.render(screen: all ? nil : screen, breakpoint: breakpoint, state: model.state, modes: model.viewModes,
                                               locale: model.viewLocale, device: device, queue: queue, texture: drawable.texture, view: view,
                                               pasteboard: pasteboard, time: player.time) else { return }
        let buffer = queue.makeCommandBuffer()!
        buffer.commit()
        buffer.waitUntilScheduled()
        drawable.present()
        player.drew(motion, next: next, in: self)
    }

    private func drawOutlines(_ scale: CGFloat) {
        overlay.isHidden = allScreens == nil
        if let all = allScreens { overlay.update(all, model: model, view: self, scale: scale) }
        boardNames.isHidden = !model.showAll
        if model.showAll { boardNames.update(model, view: self, scale: scale) }
        let node = allScreens == nil ? model.selectedNode : nil
        let contrast = traitCollection.accessibilityContrast == .high, color = tintColor.resolvedColor(with: traitCollection).cgColor
        selectionLayer.show(node.map { viewRect($0.rect.cgRect) }, color: color, width: contrast ? 4 : 2)
        drawEdit(scale, color: color, contrast: contrast)
        drawTextBoxes()
        drawOutside(scale)
        drawComments()
    }

    /// In the layout that is picked, the one the problems are known for.
    private func drawTextBoxes() {
        let screen = model.showTextBoxes && allScreens == nil ? model.reply?.screen : nil
        textBoxesLayer.isHidden = screen == nil
        guard let screen else { return }
        let problems = Set(model.textProblems.compactMap(\.node))
        textBoxesLayer.update(screen.flattened().filter { $0.0.text != nil }.map { node, _ in
            (viewRect(node.rect.cgRect), problems.contains(node.id))
        }, contrast: traitCollection.accessibilityContrast == .high)
    }

    /// Outlines what was changed outside the app, on every layout shown.
    private func drawOutside(_ scale: CGFloat) {
        let outside = model.outside, on = outside.outlined && allScreens == nil
        if on {
            let origins = model.showAll
                ? Dictionary(model.board.map { ($0.id, CGPoint(x: $0.x, y: $0.y)) }, uniquingKeysWith: { a, _ in a })
                : [model.breakpoint ?? "": .zero]
            let marks = outside.marks.flatMap { bp, layers in
                let o = origins[bp] ?? .zero
                return layers.map { (rect: boardRect($0.rect.cgRect.offsetBy(dx: o.x, dy: o.y)), state: $0.state, title: $0.title) }
            }
            outsideLayer.update(marks, visible: bounds, clear: clear, scale: scale, look: OutsideOutlines.look(traitCollection))
        }
        outsideLayer.show(on, pulse: outside.pulse, still: UIAccessibility.isReduceMotionEnabled)
    }

    /// A pin for each open comment, dashes around areas they are about, and
    /// around what a new one is being written for.
    private func drawComments() {
        let pins = CGMutablePath(), areas = CGMutablePath(), wide = traitCollection.accessibilityContrast == .high
        for place in allScreens == nil ? model.commentPlaces : [] {
            let p = viewPoint(place.pin)
            pins.addEllipse(in: CGRect(x: p.x - 9, y: p.y - 9, width: 18, height: 18))
            if let area = place.area { areas.addRect(viewRect(area)) }
        }
        let yellow = UIColor.systemYellow.resolvedColor(with: traitCollection).cgColor
        pinsLayer.path = pins
        pinsLayer.fillColor = yellow
        pinsLayer.strokeColor = UIColor.black.withAlphaComponent(wide ? 1 : 0.6).cgColor
        pinsLayer.lineWidth = wide ? 2.5 : 1.5
        commentAreasLayer.path = areas
        draftLayer.path = (drawnArea ?? (allScreens == nil ? comments?.target?.rect : nil)).map { rect in
            let r = viewRect(rect)
            // A point shows as a ring where the pin will go.
            return r.width < 1 && r.height < 1 ? CGPath(ellipseIn: r.insetBy(dx: -12, dy: -12), transform: nil) : CGPath(rect: r, transform: nil)
        }
        for (l, width) in [(commentAreasLayer, 2.0), (draftLayer, 3.0)] {
            l.strokeColor = yellow
            l.lineWidth = wide ? width + 1.5 : width
        }
    }

    private var drawnArea: CGRect? {
        drawn.map { CGRect(x: min($0.from.x, $0.to.x), y: min($0.from.y, $0.to.y), width: abs($0.from.x - $0.to.x), height: abs($0.from.y - $0.to.y)) }
    }

    private func viewPoint(_ p: CGPoint) -> CGPoint { viewRect(CGRect(origin: p, size: .zero)).origin }

    private var isPlacing: Bool { model.tool == .comment && allScreens == nil }

    /// A rect in the layout that is picked, in view points.
    func viewRect(_ r: CGRect) -> CGRect {
        let o = model.activeOrigin
        return boardRect(r.offsetBy(dx: o.x, dy: o.y))
    }

    /// A rect where every breakpoint has a place, in view points.
    func boardRect(_ r: CGRect) -> CGRect {
        CGRect(x: r.minX * zoom + offset.x, y: r.minY * zoom + offset.y, width: r.width * zoom, height: r.height * zoom)
    }

    /// A view point in the layout that is picked.
    func localPoint(_ p: CGPoint) -> CGPoint {
        let d = docPoint(p), o = model.activeOrigin
        return CGPoint(x: d.x - o.x, y: d.y - o.y)
    }

    /// With every breakpoint shown, picks the one at a point.
    func pickLayout(at p: CGPoint) {
        guard model.showAll, let frame = model.boardFrame(at: docPoint(p)), frame.breakpoint != model.breakpoint else { return }
        model.breakpoint = frame.breakpoint
    }

    private func docPoint(_ p: CGPoint) -> CGPoint { CGPoint(x: (p.x - offset.x) / zoom, y: (p.y - offset.y) / zoom) }

    // MARK: Moving around

    func fit() {
        fitted = true
        fitsAgain = false
        setNeedsLayout()
    }

    private func fitNow() {
        if let all = allScreens {
            show(all.bounds, below: 48, atMost: 2)
        } else if model.showAll, !model.board.isEmpty {
            show(model.board.map(\.rect).reduce(CGRect.null) { $0.union($1) }, below: 60, atMost: 2)
        } else if let screen = model.reply?.screen {
            show(CGRect(x: 0, y: 0, width: screen.width, height: screen.height), below: 24, atMost: 2)
        }
    }

    private func show(_ content: CGRect, below top: CGFloat, atMost most: CGFloat) {
        // Room at the bottom for the buttons, and above for names.
        var area = clear.insetBy(dx: 40, dy: 0)
        area.origin.y += top
        area.size.height -= top + barRoom
        guard area.width > 0, area.height > 0, content.width > 0, content.height > 0 else { return }
        zoom = max(min(area.width / content.width, area.height / content.height, most), 0.05)
        offset = CGPoint(x: area.midX - content.midX * zoom, y: area.midY - content.midY * zoom)
        onZoomChange?(zoom)
    }

    /// Fits a section or note in view.
    func show(_ row: SectionRow) {
        guard let item = allScreens?.items.first(where: { item in
            switch (item, row) {
            case (.section(let s), .section(let id)): s.id == id
            case (.note(let n), _): n.row == row
            default: false
            }
        }) else { return }
        fitted = false
        show(item.rect, below: 60, atMost: 1)
        setNeedsLayout()
    }

    func zoom(by factor: CGFloat, around p: CGPoint? = nil) {
        let anchor = p ?? CGPoint(x: clear.midX, y: clear.midY), doc = docPoint(anchor)
        zoom = min(max(zoom * factor, 0.05), 32)
        offset = CGPoint(x: anchor.x - doc.x * zoom, y: anchor.y - doc.y * zoom)
        moved()
        onZoomChange?(zoom)
    }

    func setZoom(_ z: CGFloat) { zoom(by: z / zoom) }

    private func pan(dx: CGFloat, dy: CGFloat) {
        offset.x += dx
        offset.y += dy
        moved()
    }

    private func moved() {
        fitted = false
        fitsAgain = false
        setNeedsLayout()
    }

    /// Looks further in a direction, by half of what is in view.
    func page(dx: CGFloat, dy: CGFloat) { pan(dx: -dx * clear.width / 2, dy: -dy * clear.height / 2) }

    /// Where nothing is over the canvas: no panel, buttons or keyboard.
    var free: CGRect {
        var area = clear.insetBy(dx: 12, dy: 12)
        if let window, !keyboard.isNull {
            let top = convert(window.convert(keyboard, from: window.screen.coordinateSpace), from: window).minY
            area.size.height = min(area.maxY, top) - area.minY
        }
        // The buttons at the bottom, and the ring around a point.
        area.size.height -= barRoom
        return area
    }

    /// Moves just enough to show something, from its start when it doesn't fit.
    func reveal(_ r: CGRect) {
        let area = free
        guard !area.contains(r), !r.contains(area) else { return }
        func shift(_ from: CGFloat, _ to: CGFloat, _ low: CGFloat, _ high: CGFloat) -> CGFloat {
            if from < low || to - from > high - low { return low - from }
            return to > high ? high - to : 0
        }
        pan(dx: shift(r.minX, r.maxX, area.minX, area.maxX), dy: shift(r.minY, r.maxY, area.minY, area.maxY))
    }

    /// Brings the selected layer into view, after the canvas has what is shown now.
    func revealSelection() {
        DispatchQueue.main.async { [self] in
            layoutIfNeeded()
            if allScreens == nil, let node = model.selectedNode { reveal(viewRect(node.rect.cgRect)) }
        }
    }

    @objc private func keyboardMoved(_ n: Notification) {
        guard let window, let frame = n.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
        // It leaves by moving below the display.
        keyboard = frame.intersects(window.screen.bounds) ? frame : .null
        if !keyboard.isNull {
            revealTarget()
            revealTyping()
        }
    }

    /// Stops fitting the design in view as it changes, until `letFit`.
    func holdStill() {
        guard fitted else { return }
        fitted = false
        fitsAgain = true
    }

    /// Fits it again, unless the person has moved the canvas since.
    func letFit() {
        if fitsAgain, comments?.target == nil { fit() }
    }

    /// Shows something without that counting as the person moving the canvas.
    func revealQuietly(_ r: CGRect) {
        let fits = fitted || fitsAgain
        reveal(r)
        fitsAgain = fits && !fitted
    }

    /// Keeps what a new comment is about in view beside the panel and above the
    /// keyboard, after they have taken their places.
    private func revealTarget() {
        guard comments?.target != nil else { return }
        DispatchQueue.main.async { [self] in
            layoutIfNeeded()
            guard let rect = comments?.target?.rect else { return }
            revealQuietly(viewRect(rect))
        }
    }

    @objc private func panned(_ g: UIPanGestureRecognizer) {
        // One finger outlines an area for a comment. Two still move the canvas,
        // as does a trackpad, which has no touches.
        if g.state == .began, isPlacing, g.numberOfTouches == 1 {
            pickLayout(at: touchStart)
            drawn = (localPoint(touchStart), localPoint(g.location(in: self)))
        }
        if let from = drawn?.from {
            if g.numberOfTouches == 1 { drawn = (from, localPoint(g.location(in: self))) }
            setNeedsLayout()
            guard [.ended, .cancelled, .failed].contains(g.state) else { return }
            let area = drawnArea
            drawn = nil
            if g.state == .ended, let area { comments?.write(at: .area(area)) }
            return
        }
        if ignoresDrag, g.state != .began {
            if [.ended, .cancelled, .failed].contains(g.state) { ignoresDrag = false }
            return
        }
        ignoresDrag = false
        // While typing, one finger only moves the canvas. A pointer drags a layer, as a click
        // elsewhere ends typing.
        if g.state == .began, g.numberOfTouches == 1, touchIsPointer { finishTyping() }
        if g.state == .began, g.numberOfTouches == 1, allScreens == nil, editor == nil {
            beginEdit(at: touchStart, pointer: touchIsPointer)
        }
        if edit != nil {
            switch g.state {
            case .cancelled, .failed: cancelEdit(ignoringRest: false)
            case .ended: finishEdit()
            case _ where g.numberOfTouches > 1:
                // The canvas moves with both from here.
                cancelEdit(ignoringRest: false)
                g.setTranslation(.zero, in: self)
            default: updateEdit(to: g.location(in: self), free: g.modifierFlags.contains(.control), allSides: g.modifierFlags.contains(.alternate))
            }
            return
        }
        let d = g.translation(in: self)
        g.setTranslation(.zero, in: self)
        if d != .zero { pan(dx: d.x, dy: d.y) }
    }

    @objc private func pinched(_ g: UIPinchGestureRecognizer) {
        guard g.state == .changed else { return }
        zoom(by: g.scale, around: g.location(in: self))
        g.scale = 1
    }

    @objc private func tapped(_ g: UITapGestureRecognizer) {
        finishTyping()
        becomeFirstResponder()
        let p = g.location(in: self)
        guard let all = allScreens else {
            if isPlacing {
                pickLayout(at: p)
                comments?.write(at: .point(localPoint(p)))
                return
            }
            if model.tool.addsLayer {
                pickLayout(at: p)
                return add(CGRect(origin: localPoint(p), size: .zero))
            }
            // The nearest pin within what a finger covers.
            let near = model.commentPlaces.map { place in (place.comment.id, hypot(viewPoint(place.pin).x - p.x, viewPoint(place.pin).y - p.y)) }
            if let pin = near.min(by: { $0.1 < $1.1 }), pin.1 <= 22 {
                comments?.open(pin.0)
                return
            }
            pickLayout(at: p)
            // A finger is less exact than a pointer.
            model.select(at: localPoint(p), slack: max(3, 12 / zoom))
            if taps == 2 { startTyping() }
            return
        }
        let at = docPoint(p)
        if let n = all.notes.first(where: { $0.rect.contains(at) }) { return model.pick(.note(n)) }
        if let s = all.screens.first(where: { $0.rect.contains(at) }) { return model.openScreen(s.id) }
        // A section by its name too, which is above it.
        if let s = all.sections.first(where: { viewRect($0.rect).insetBy(dx: 0, dy: -22).contains(p) }) { model.pick(.section(s)) }
    }

    // MARK: Keyboard

    override var canBecomeFirstResponder: Bool { !isHidden }
    override var canBecomeFocused: Bool { !isHidden }

    /// A page from the library is in place of the canvas, which then gets no keys.
    /// `documentChanged` has to follow, for what VoiceOver finds.
    func cover(_ covered: Bool) {
        guard isHidden != covered else { return }
        isHidden = covered
        accessibilityElementsHidden = covered
        guard covered else { return }
        // Giving up the keyboard asks SwiftUI about its views, which never answers while it updates them.
        DispatchQueue.main.async { [self] in
            guard isHidden else { return }
            finishTyping()
            resignFirstResponder()
        }
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        // The display link keeps the view, so it can't outlive the window.
        if window == nil { player.stop() }
        if window != nil { DispatchQueue.main.async { self.becomeFirstResponder() } }
    }

    override func didUpdateFocus(in context: UIFocusUpdateContext, with coordinator: UIFocusAnimationCoordinator) {
        super.didUpdateFocus(in: context, with: coordinator)
        // The keys below are the list's while that has the keyboard.
        if context.nextFocusedView === self { becomeFirstResponder() } else if context.nextFocusedView != nil { resignFirstResponder() }
    }

    override var keyCommands: [UIKeyCommand]? {
        // The text being typed is inside the canvas, so these would take its letters.
        guard editor == nil else { return nil }
        let arrows = [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow, UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow]
        // They move the selected layer, with Shift further, and with Option resize it.
        let uses: [UIKeyModifierFlags] = nudges ? [[], .shift, .alternate, [.alternate, .shift]] : [[]]
        var keys = uses.flatMap { modifiers in arrows.map { ($0, modifiers) } }
        // Tab goes through the layers, or screens, then on to the next control.
        if hasNext(backwards: false) { keys.append(("\t", [])) }
        if hasNext(backwards: true) { keys.append(("\t", .shift)) }
        if allScreens != nil || isPlacing || model.tool.addsLayer || canType { keys.append(("\r", [])) }
        if allScreens == nil {
            if edit != nil || model.selection != nil || model.tool != .select { keys.append((UIKeyCommand.inputEscape, [])) }
            keys += ["c", "v", "f", "t"].map { ($0, []) }
            if LayerAction.delete.isOffered(model, on: model.selection) { keys.append(("\u{8}", [])) }
        }
        return keys.map { input, modifiers in
            let key = UIKeyCommand(input: input, modifierFlags: modifiers, action: #selector(pressed))
            key.wantsPriorityOverSystemBehavior = true
            return key
        }
    }

    private var canType: Bool { model.tool == .select && model.canType(in: model.selection) }

    /// Whether the arrow keys are for the selected layer, or else move the canvas.
    private var nudges: Bool { allScreens == nil && model.tool == .select && model.selection.map { model.sources[$0] != nil } == true }

    private func hasNext(backwards: Bool) -> Bool {
        allScreens == nil ? model.hasNext(backwards: backwards) : itemBeside(backwards: backwards) != nil
    }

    /// Skips the handles on sections' edges, which only the Mac app has.
    private func itemBeside(backwards: Bool) -> AllScreensReply.Item? {
        guard let items = allScreens?.items.filter({ if case .edge = $0 { false } else { true } }),
              let at = items.firstIndex(where: model.isPicked) else { return nil }
        let next = at + (backwards ? -1 : 1)
        return items.indices.contains(next) ? items[next] : nil
    }

    @objc private func pressed(_ key: UIKeyCommand) {
        let arrows: [String: (dx: Double, dy: Double)] = [
            UIKeyCommand.inputLeftArrow: (-1, 0), UIKeyCommand.inputRightArrow: (1, 0),
            UIKeyCommand.inputUpArrow: (0, -1), UIKeyCommand.inputDownArrow: (0, 1),
        ]
        let input = key.input ?? "", backwards = key.modifierFlags.contains(.shift)
        guard allScreens != nil else {
            if let (dx, dy) = arrows[input], nudges {
                return nudge(dx: dx, dy: dy, resizes: key.modifierFlags.contains(.alternate), far: backwards)
            }
            if let (dx, dy) = arrows[input] { return pan(dx: -dx * 60, dy: -dy * 60) }
            if input == "\t" {
                model.selectNext(backwards: backwards)
                if let node = model.selectedNode { reveal(viewRect(node.rect.cgRect)) }
            } else if input == "\u{8}" {
                delete(nil)
            } else if input == "c" {
                comments?.choosePlace()
            } else if let tool = ["v": Tool.select, "f": .frame, "t": .text][input] {
                model.tool = tool
            } else if input == "\r", model.tool.addsLayer {
                add()
            } else if input == "\r", canType {
                startTyping()
            } else if input == "\r" {
                // Without pointing: on the selected layer, or the screen.
                comments?.write(on: model.selection)
            } else if edit != nil {
                cancelEdit(ignoringRest: true)
            } else if model.tool != .select {
                model.tool = .select
            } else {
                model.selection = nil
            }
            return
        }
        if input == "\r" {
            if model.pickedRow == nil { model.showAllScreens = false }
            return
        }
        let next = arrows[input].map { model.itemBeside(dx: $0.dx, dy: $0.dy) } ?? itemBeside(backwards: backwards)
        guard let next else { return }
        model.pick(next)
        reveal(viewRect(next.rect))
    }

    // MARK: The Edit menu acts on the selected layer

    override func cut(_ sender: Any?) { LayerAction.cut.run(model, on: model.selection) }
    override func copy(_ sender: Any?) { LayerAction.copy.run(model, on: model.selection) }
    override func paste(_ sender: Any?) { LayerAction.paste.run(model, on: model.selection) }
    override func delete(_ sender: Any?) { LayerAction.delete.run(model, on: model.selection) }

    override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        let layerAction: LayerAction? = switch action {
        case #selector(cut(_:)): .cut
        case #selector(copy(_:)): .copy
        case #selector(paste(_:)): .paste
        case #selector(delete(_:)): .delete
        default: nil
        }
        return layerAction.map { $0.isOffered(model, on: model.selection) } ?? super.canPerformAction(action, withSender: sender)
    }

    // MARK: Elements for assistive technology

    /// Not what is under the sidebar and toolbar, where a touch is for those.
    override var accessibilityFrame: CGRect {
        get { UIAccessibility.convertToScreenCoordinates(clear, in: self) }
        set {}
    }

    override func accessibilityHitTest(_ point: CGPoint, event: UIEvent?) -> Any? {
        clear.contains(point) ? super.accessibilityHitTest(point, event: event) : nil
    }

    /// Makes an element for each layer, in reading order. One that is still
    /// there is kept, so that VoiceOver stays on it.
    private func updateElements() {
        accessibilityLabel = model.canvasName
        // Hiding the view leaves these to be found.
        if isHidden { return accessibilityElements = [] }
        var kept: [String: CanvasElement] = [:], order: [Any] = []
        func element(_ key: String, _ rect: CGRect) -> CanvasElement {
            let el = elements[key] ?? CanvasElement(accessibilityContainer: self)
            el.rect = rect
            el.canvas = self
            kept[key] = el
            order.append(el)
            return el
        }
        if let all = allScreens {
            for item in all.items {
                guard let words = model.words(for: item, in: all) else { continue }
                let el = element("all/\(words.id)", item.rect)
                el.accessibilityLabel = words.label
                el.accessibilityTraits = words.isPicked ? [.button, .selected] : .button
                el.accessibilityIdentifier = words.id
                el.press = { [weak self] in self?.activate(item) }
                switch item {
                case .screen: el.accessibilityHint = "Opens the screen"
                case .section(let s):
                    el.accessibilityHint = "Fits the section in view"
                    // Only where its name is, as the screens are inside it.
                    el.isName = s.rect.minY
                default: el.accessibilityHint = "Fits the note in view"
                }
            }
        } else {
            let places = model.commentPlaces
            var read: Set<String> = []
            // Each layout's name picks it, and its layers follow.
            for f in model.showAll ? model.board : [] {
                let o = model.activeOrigin, el = element("layout/\(f.id)", f.rect.offsetBy(dx: -o.x, dy: -o.y))
                el.isName = f.rect.minY
                el.accessibilityLabel = f.breakpoint.map { "Breakpoint \(model.breakpointChoiceTitle($0))" } ?? "Base design"
                el.accessibilityTraits = f.breakpoint == model.breakpoint ? [.button, .selected] : .button
                el.accessibilityHint = "Goes through this layout’s layers"
                el.accessibilityIdentifier = "layout/\(f.id)"
                el.press = { [weak self] in self?.model.breakpoint = f.breakpoint }
            }
            for layer in model.canvasLayers() {
                // The text being typed is read in its place.
                if let editor, layer.node == editor.typing.node {
                    order.append(editor)
                    continue
                }
                let el = element("\(model.screenID ?? "")/\(layer.node)", layer.rect)
                let (traits, kind) = Self.traits(layer.role)
                el.accessibilityTraits = layer.layer == model.selection ? traits.union(.selected) : traits
                el.accessibilityValue = layer.role == "heading" ? layer.level.map { "level \($0)" } : kind
                el.accessibilityLabel = layer.label
                let on = places.map(\.comment).filter { $0.node != nil && $0.node == layer.layer }
                read.formUnion(on.map(\.id))
                let adds = model.tool.addsLayer
                let hint = [adds ? "Places the new layer here" : nil, on.isEmpty ? nil : counted(on.count, "open comment"), layer.help].compactMap { $0 }
                el.accessibilityHint = hint.isEmpty ? nil : hint.joined(separator: ". ")
                let layerID = layer.layer
                el.layerActions = { [weak self] in
                    guard let model = self?.model else { return [] }
                    let moves = LayerNudge.moves.filter { $0.isEnabled(model, on: layerID) }.map { nudge in
                        UIAccessibilityCustomAction(name: nudge.title) { _ in layerID.map { nudge.perform(model, on: $0) } ?? false }
                    }
                    // The sides are sliders once the frame is picked.
                    let spacing = model.hasLayout(layerID) ? [SpacingField.gap, .padding].flatMap { [($0, true), ($0, false)] } : []
                    let steps = spacing.map { field, up in
                        UIAccessibilityCustomAction(name: SpacingMenu.title(field, up: up)) { _ in
                            model.changeSpacing(field, up: up, on: layerID)
                            return true
                        }
                    }
                    let others = LayerAction.onIPad.joined().filter { $0.isOffered(model, on: layerID) }.map { action in
                        UIAccessibilityCustomAction(name: action.title(model)) { _ in action.run(model, on: layerID); return true }
                    }
                    return moves + steps + others
                }
                el.accessibilityCustomActions = on.map { c in
                    UIAccessibilityCustomAction(name: "Open comment: \(c.text)") { [weak self] _ in self?.comments?.open(c.id); return true }
                } + [UIAccessibilityCustomAction(name: "Add comment") { [weak self] _ in self?.comments?.write(on: layer.layer); return true }]
                el.accessibilityLanguage = layer.language
                el.accessibilityIdentifier = layer.node
                el.press = { [weak self] in
                    self?.model.selection = layer.layer
                    if adds { self?.add() }
                }
            }
            addSliders(element)
            // Those on a place, an area, or a layer that isn't read itself.
            for place in places where !read.contains(place.comment.id) {
                let c = place.comment
                let el = element("\(model.screenID ?? "")/comment/\(c.id)", place.area ?? CGRect(origin: place.pin, size: .zero))
                el.isPin = place.area == nil
                el.accessibilityTraits = .button
                el.accessibilityLabel = "Comment, \(c.text)"
                el.accessibilityValue = model.details(of: c)
                el.accessibilityHint = "Opens the thread"
                el.accessibilityIdentifier = "comment/\(c.id)"
                el.press = { [weak self] in self?.comments?.open(c.id) }
            }
        }
        elements = kept
        accessibilityElements = order
        let now = (model.revision, model.screenID, allScreens != nil)
        if let shown, shown != now { UIAccessibility.post(notification: .layoutChanged, argument: nil) }
        shown = now
    }

    /// The selected layer's width and height, and a frame's padding and gap, as sliders. They
    /// come after the layers, as they aren't part of the design.
    private func addSliders(_ element: (String, CGRect) -> CanvasElement) {
        guard model.tool == .select, editor == nil, let id = model.selection, let node = model.selectedNode else { return }
        for edge in model.resizeEdges(of: id) where edge != .both {
            let isWidth = edge == .width, name = isWidth ? "Width" : "Height"
            let el = element("\(model.screenID ?? "")/\(name)", node.rect.cgRect)
            el.edge = edge
            el.accessibilityTraits = .adjustable
            el.accessibilityLabel = "\(name), \(node.displayName)"
            el.accessibilityValue = "\(formatted((isWidth ? node.rect.w : node.rect.h).rounded())) points"
            el.accessibilityIdentifier = "size/\(name.lowercased())"
            el.step = { [weak self] up in
                guard let self else { return }
                (isWidth ? up ? LayerNudge.wider : .narrower : up ? .taller : .shorter).perform(model, on: id)
            }
        }
        guard let spacing = model.selectedSpacing() else { return }
        // The gaps change together, so they are one slider.
        for field in SpacingField.sides + (spacing.gaps.isEmpty ? [] : [.gap]) {
            let el = element("\(model.screenID ?? "")/\(field.title)", node.rect.cgRect)
            el.spacing = field
            el.accessibilityTraits = .adjustable
            el.accessibilityLabel = "\(field.title), \(node.displayName)"
            el.accessibilityValue = spacingDescription(model.spacingToken(field, on: id), spacing.value(field) ?? 0)
            el.accessibilityIdentifier = "spacing/\(field.key)"
            el.step = { [weak self] up in self?.model.changeSpacing(field, up: up, on: id) }
        }
    }

    private func activate(_ item: AllScreensReply.Item) {
        switch item {
        case .screen(let s): model.openScreen(s.id)
        case .section(let s):
            model.pick(item)
            show(.section(s.id))
        case .note(let n):
            model.pick(item)
            show(n.row)
        case .edge: break
        }
    }

    /// Traits for a role, and its name where there is no trait for it.
    private static func traits(_ role: String) -> (UIAccessibilityTraits, String?) {
        switch role {
        case "button": (.button, nil)
        case "link": (.link, nil)
        case "heading": (.header, nil)
        case "image": (.image, nil)
        case "switch": (.toggleButton, nil)
        case "text", "group", "listitem": (.staticText, nil)
        case "textfield": (.staticText, "text field")
        case "radio": (.staticText, "radio button")
        default: (.staticText, role)
        }
    }

    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        switch direction {
        case .up: page(dx: 0, dy: -1)
        case .down: page(dx: 0, dy: 1)
        case .left: page(dx: -1, dy: 0)
        case .right: page(dx: 1, dy: 0)
        default: return false
        }
        return true
    }
}

extension CanvasUIView: ControlledCanvas {
    var isOnShow: Bool { window != nil }
    func displayLink(target: Any, selector: Selector) -> CADisplayLink { CADisplayLink(target: target, selector: selector) }
    func drawFrame() { draw(traitCollection.displayScale) }
    func redraw() { setNeedsLayout() }
    func motionChanged(_ motion: CanvasMotion) { onMotionChange?(motion) }
    func say(_ message: String) { model.announce(message) }
    func takeKeyboard() { becomeFirstResponder() }
}

extension CanvasUIView: UIGestureRecognizerDelegate {
    /// Two fingers can move and pinch at once. A tap is never a drag too: iPadOS still takes
    /// it for one after the finger has moved a little, and it would pick what is behind a handle.
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        g.view === self && other.view === self && !(g is UITapGestureRecognizer) && !(other is UITapGestureRecognizer)
    }

    /// One finger in the text being typed is for its cursor and selection. Two move the canvas.
    override func gestureRecognizerShouldBegin(_ g: UIGestureRecognizer) -> Bool {
        guard g is UIPanGestureRecognizer, g.view === self, g.numberOfTouches == 1, let editor else { return super.gestureRecognizerShouldBegin(g) }
        return !editor.point(inside: convert(touchStart, to: editor), with: nil)
    }

    func gestureRecognizer(_ g: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        if g is UITapGestureRecognizer {
            taps = touch.tapCount
            if let editor, editor.point(inside: touch.location(in: editor), with: nil) { return false }
        }
        if g is UIPanGestureRecognizer, g.numberOfTouches == 0 {
            touchStart = touch.location(in: self)
            touchIsPointer = touch.type == .indirectPointer
        }
        return true
    }
}

extension CanvasUIView: UIContextMenuInteractionDelegate {
    func contextMenuInteraction(_ interaction: UIContextMenuInteraction, configurationForMenuAtLocation p: CGPoint) -> UIContextMenuConfiguration? {
        guard allScreens == nil, model.tool == .select, edit == nil, model.reply != nil else { return nil }
        if let editor, editor.point(inside: convert(p, to: editor), with: nil) { return nil }
        // This is asked as soon as a finger rests, which may be the start of a slow drag.
        // So the layer is picked only when the menu opens.
        return UIContextMenuConfiguration(actionProvider: { [weak self] _ in
            UIMenu(children: [UIDeferredMenuElement.uncached { done in
                guard let self, self.edit == nil else { return done([]) }
                self.becomeFirstResponder()
                self.pickLayout(at: p)
                self.model.select(at: self.localPoint(p), slack: max(3, 12 / self.zoom))
                done(LayerAction.menu(for: self.model.selection, self.model).children)
            }])
        })
    }

    /// The menu is beside the layer. Without this, the whole canvas would lift.
    func contextMenuInteraction(_ interaction: UIContextMenuInteraction, configuration: UIContextMenuConfiguration,
                                highlightPreviewForItemWithIdentifier identifier: NSCopying) -> UITargetedPreview? {
        let parameters = UIPreviewParameters()
        parameters.backgroundColor = .clear
        parameters.shadowPath = UIBezierPath()
        let point = UIView(frame: CGRect(x: 0, y: 0, width: 1, height: 1))
        return UITargetedPreview(view: point, parameters: parameters, target: UIPreviewTarget(container: self, center: interaction.location(in: self)))
    }
}

/// A layer, screen, section or note as assistive technology sees it.
final class CanvasElement: UIAccessibilityElement {
    weak var canvas: CanvasUIView?
    var press: (() -> Void)?
    /// What can be done to a layer, asked for only when it is needed.
    var layerActions: (() -> [UIAccessibilityCustomAction])?
    /// In canvas points, so that it follows as the canvas moves.
    var rect = CGRect.zero
    /// Where a section starts, for the element of its name above that.
    var isName: CGFloat?
    /// The handle this is, for a slider of a layer's size.
    var edge: ResizeEdge?
    /// The handle this is, for a slider of a frame's padding or gap.
    var spacing: SpacingField?
    var step: ((_ up: Bool) -> Void)?
    /// A point, which has no size of its own.
    var isPin = false

    private var place: CGRect {
        guard let r = canvas?.viewRect(rect) else { return .zero }
        if let edge, let canvas, let id = canvas.model.selection { return ResizeHandle(edge, on: r, growsLeft: canvas.model.growsLeft(id)).target }
        // The whole frame where there is no room for the handle.
        if let spacing { return canvas?.spacingHandles.first { $0.field == spacing && !$0.grip.isNull }?.touchTarget ?? r }
        if isPin { return r.insetBy(dx: -22, dy: -22) }
        return isName == nil ? r : CGRect(x: r.minX, y: r.minY - 22, width: r.width, height: 22)
    }

    override var accessibilityFrame: CGRect {
        get { canvas.map { UIAccessibility.convertToScreenCoordinates(place, in: $0) } ?? .zero }
        set {}
    }

    override var accessibilityCustomActions: [UIAccessibilityCustomAction]? {
        get { (super.accessibilityCustomActions ?? []) + (layerActions?() ?? []) }
        set { super.accessibilityCustomActions = newValue }
    }

    override func accessibilityActivate() -> Bool {
        press?()
        return press != nil
    }

    override func accessibilityIncrement() { step?(true) }
    override func accessibilityDecrement() { step?(false) }

    /// What VoiceOver goes to comes into view.
    override func accessibilityElementDidBecomeFocused() { canvas?.reveal(place) }

    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        canvas?.accessibilityScroll(direction) ?? false
    }
}
