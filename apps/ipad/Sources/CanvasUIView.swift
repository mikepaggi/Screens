import CScreens
import Metal
import QuartzCore
import UIKit

/// The canvas: the design drawn by the core with Metal, outlines and names over
/// it, touch, trackpad and keyboard, and an element for each layer.
final class CanvasUIView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    let model: DocumentModel
    var onZoomChange: ((CGFloat) -> Void)?

    private let device = MTLCreateSystemDefaultDevice()!
    private lazy var queue = device.makeCommandQueue()!
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    private let selectionLayer = CAShapeLayer()
    private let overlay = AllScreensOverlay()

    // View point = document point * zoom + offset.
    private(set) var zoom: CGFloat = 1
    private var offset = CGPoint.zero
    /// True until the person pans or zooms, so the design stays fitted while the
    /// canvas changes size.
    private var fitted = true

    private var elements: [String: CanvasElement] = [:]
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
        selectionLayer.fillColor = nil
        layer.addSublayer(overlay)
        layer.addSublayer(selectionLayer)

        let pan = UIPanGestureRecognizer(target: self, action: #selector(panned))
        pan.allowedScrollTypesMask = .all
        pan.delegate = self
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        pinch.delegate = self
        [pan, pinch, UITapGestureRecognizer(target: self, action: #selector(tapped))].forEach(addGestureRecognizer)

        accessibilityContainerType = .semanticGroup
        for name in [UIAccessibility.darkerSystemColorsStatusDidChangeNotification, UIContentSizeCategory.didChangeNotification] {
            NotificationCenter.default.addObserver(self, selector: #selector(settingsChanged), name: name, object: nil)
        }
        registerForTraitChanges([UITraitUserInterfaceStyle.self, UITraitDisplayScale.self]) { (view: CanvasUIView, _) in view.setNeedsLayout() }
    }

    required init?(coder: NSCoder) { fatalError() }

    @objc private func settingsChanged() { setNeedsLayout() }

    private var allScreens: AllScreensReply? { model.showAllScreens ? model.allScreens : nil }

    /// The canvas without what the sidebar and toolbar cover.
    private var clear: CGRect { bounds.inset(by: safeAreaInsets) }

    // MARK: Drawing

    /// Draws again, once, however often this is called before the next frame.
    func documentChanged() {
        setNeedsLayout()
        updateElements()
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
        CATransaction.commit()
    }

    private func draw(_ scale: CGFloat) {
        guard let core = model.core, let screen = model.screenID, let drawable = metalLayer.nextDrawable() else { return }
        let view = ScreensViewTransform(offset_x: offset.x, offset_y: offset.y, zoom: zoom, pixel_scale: scale)
        let pasteboard = model.canvasBackground(dark: traitCollection.userInterfaceStyle == .dark)
        // Without a time, images that move show their still frame.
        guard core.render(screen: allScreens == nil ? screen : nil, breakpoint: model.breakpoint, state: model.state, modes: model.viewModes,
                          locale: model.viewLocale, device: device, queue: queue, texture: drawable.texture, view: view,
                          pasteboard: pasteboard, time: nil) != nil else { return }
        let buffer = queue.makeCommandBuffer()!
        buffer.commit()
        buffer.waitUntilScheduled()
        drawable.present()
    }

    private func drawOutlines(_ scale: CGFloat) {
        overlay.isHidden = allScreens == nil
        if let all = allScreens { overlay.update(all, model: model, view: self, scale: scale) }
        let node = allScreens == nil ? model.selectedNode : nil
        selectionLayer.path = node.map { CGPath(rect: viewRect($0.rect.cgRect).insetBy(dx: -1, dy: -1), transform: nil) }
        selectionLayer.strokeColor = tintColor.resolvedColor(with: traitCollection).cgColor
        selectionLayer.lineWidth = traitCollection.accessibilityContrast == .high ? 4 : 2
    }

    func viewRect(_ r: CGRect) -> CGRect {
        CGRect(x: r.minX * zoom + offset.x, y: r.minY * zoom + offset.y, width: r.width * zoom, height: r.height * zoom)
    }

    private func docPoint(_ p: CGPoint) -> CGPoint { CGPoint(x: (p.x - offset.x) / zoom, y: (p.y - offset.y) / zoom) }

    // MARK: Moving around

    func fit() {
        fitted = true
        setNeedsLayout()
    }

    private func fitNow() {
        if let all = allScreens {
            show(all.bounds, below: 48, atMost: 2)
        } else if let screen = model.reply?.screen {
            show(CGRect(x: 0, y: 0, width: screen.width, height: screen.height), below: 24, atMost: 2)
        }
    }

    private func show(_ content: CGRect, below top: CGFloat, atMost most: CGFloat) {
        // Room at the bottom for the buttons, and above for names.
        var area = clear.insetBy(dx: 40, dy: 0)
        area.origin.y += top
        area.size.height -= top + 84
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
        setNeedsLayout()
    }

    /// Looks further in a direction, by half of what is in view.
    func page(dx: CGFloat, dy: CGFloat) { pan(dx: -dx * clear.width / 2, dy: -dy * clear.height / 2) }

    /// Moves just enough to show something, from its start when it doesn't fit.
    func reveal(_ r: CGRect) {
        var area = clear.insetBy(dx: 12, dy: 12)
        area.size.height -= 60
        guard !area.contains(r), !r.contains(area) else { return }
        func shift(_ from: CGFloat, _ to: CGFloat, _ low: CGFloat, _ high: CGFloat) -> CGFloat {
            if from < low || to - from > high - low { return low - from }
            return to > high ? high - to : 0
        }
        pan(dx: shift(r.minX, r.maxX, area.minX, area.maxX), dy: shift(r.minY, r.maxY, area.minY, area.maxY))
    }

    @objc private func panned(_ g: UIPanGestureRecognizer) {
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
        becomeFirstResponder()
        let p = g.location(in: self)
        guard let all = allScreens else {
            // A finger is less exact than a pointer.
            return model.select(at: docPoint(p), slack: max(3, 12 / zoom))
        }
        let at = docPoint(p)
        if let n = all.notes.first(where: { $0.rect.contains(at) }) { return model.pick(.note(n)) }
        if let s = all.screens.first(where: { $0.rect.contains(at) }) { return model.openScreen(s.id) }
        // A section by its name too, which is above it.
        if let s = all.sections.first(where: { viewRect($0.rect).insetBy(dx: 0, dy: -22).contains(p) }) { model.pick(.section(s)) }
    }

    // MARK: Keyboard

    override var canBecomeFirstResponder: Bool { true }
    override var canBecomeFocused: Bool { true }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if window != nil { DispatchQueue.main.async { self.becomeFirstResponder() } }
    }

    override func didUpdateFocus(in context: UIFocusUpdateContext, with coordinator: UIFocusAnimationCoordinator) {
        super.didUpdateFocus(in: context, with: coordinator)
        // The keys below are the list's while that has the keyboard.
        if context.nextFocusedView === self { becomeFirstResponder() } else if context.nextFocusedView != nil { resignFirstResponder() }
    }

    override var keyCommands: [UIKeyCommand]? {
        var keys = [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow, UIKeyCommand.inputUpArrow, UIKeyCommand.inputDownArrow].map { ($0, UIKeyModifierFlags()) }
        // Tab goes through the layers, or screens, then on to the next control.
        if hasNext(backwards: false) { keys.append(("\t", [])) }
        if hasNext(backwards: true) { keys.append(("\t", .shift)) }
        if allScreens != nil { keys.append(("\r", [])) } else if model.selection != nil { keys.append((UIKeyCommand.inputEscape, [])) }
        return keys.map { input, modifiers in
            let key = UIKeyCommand(input: input, modifierFlags: modifiers, action: #selector(pressed))
            key.wantsPriorityOverSystemBehavior = true
            return key
        }
    }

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
            if let (dx, dy) = arrows[input] { return pan(dx: -dx * 60, dy: -dy * 60) }
            if input == "\t" {
                model.selectNext(backwards: backwards)
                if let node = model.selectedNode { reveal(viewRect(node.rect.cgRect)) }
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
        var kept: [String: CanvasElement] = [:], order: [CanvasElement] = []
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
            for layer in model.canvasLayers() {
                let el = element("\(model.screenID ?? "")/\(layer.node)", layer.rect)
                let (traits, kind) = Self.traits(layer.role)
                el.accessibilityTraits = layer.layer == model.selection ? traits.union(.selected) : traits
                el.accessibilityValue = layer.role == "heading" ? layer.level.map { "level \($0)" } : kind
                el.accessibilityLabel = layer.label
                el.accessibilityHint = layer.help
                el.accessibilityLanguage = layer.language
                el.accessibilityIdentifier = layer.node
                el.press = { [weak self] in self?.model.selection = layer.layer }
            }
        }
        elements = kept
        accessibilityElements = order
        let now = (model.revision, model.screenID, allScreens != nil)
        if let shown, shown != now { UIAccessibility.post(notification: .layoutChanged, argument: nil) }
        shown = now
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

extension CanvasUIView: UIGestureRecognizerDelegate {
    /// Two fingers can move and pinch at once.
    func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
        g.view === self && other.view === self && !(other is UITapGestureRecognizer)
    }
}

/// A layer, screen, section or note as assistive technology sees it.
final class CanvasElement: UIAccessibilityElement {
    weak var canvas: CanvasUIView?
    var press: (() -> Void)?
    /// In canvas points, so that it follows as the canvas moves.
    var rect = CGRect.zero
    /// Where a section starts, for the element of its name above that.
    var isName: CGFloat?

    private var place: CGRect {
        guard let r = canvas?.viewRect(rect) else { return .zero }
        return isName == nil ? r : CGRect(x: r.minX, y: r.minY - 22, width: r.width, height: 22)
    }

    override var accessibilityFrame: CGRect {
        get { canvas.map { UIAccessibility.convertToScreenCoordinates(place, in: $0) } ?? .zero }
        set {}
    }

    override func accessibilityActivate() -> Bool {
        press?()
        return press != nil
    }

    /// What VoiceOver goes to comes into view.
    override func accessibilityElementDidBecomeFocused() { canvas?.reveal(place) }

    override func accessibilityScroll(_ direction: UIAccessibilityScrollDirection) -> Bool {
        canvas?.accessibilityScroll(direction) ?? false
    }
}
