import AppKit

/// The names, notes and labels the app itself draws on the canvas. They are
/// layers, not controls, so the accessibility tree doesn't show their size.
extension UITests {
    /// The main project's canvas: breakpoints, spacing, removed layers and what
    /// a display setting changes while the app is open.
    func canvasText() async {
        group("Canvas: names in large text")
        guard let canvas else { return check("the canvas", false) }
        model.inspectorTab = .design
        model.selection = nil
        model.showAll = true
        await pause(500)
        await checkCanvasText("breakpoints")
        model.showAll = false
        model.selection = "card"
        await pause(400)
        guard let window = mainWindow, let card = model.selectedNode?.rect.cgRect else { return check("the card", false) }
        func move(to point: CGPoint) {
            guard let event = NSEvent.mouseEvent(
                with: .mouseMoved, location: canvas.convert(point, to: nil), modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 0, pressure: 0) else { return }
            canvas.mouseMoved(with: event)
        }
        // Over the top padding, whose size shows beside the pointer. Its place
        // moves with the text size, as the design makes room for larger names.
        await checkCanvasText("spacing") {
            let r = canvas.viewRect(card)
            move(to: CGPoint(x: r.midX, y: r.minY + 3))
        }
        move(to: .zero)

        let path = "main/mine/screens/home.json", saved = read(path)
        if let cut = Self.removing("subtitle", from: saved) {
            try? cut.write(to: work.appendingPathComponent(path), atomically: true, encoding: .utf8)
            await wait("the note") { model.outside.report != nil }
            model.selection = nil
            await pause(400)
            await checkCanvasText("removed layer")
            try? saved.write(to: work.appendingPathComponent(path), atomically: true, encoding: .utf8)
            await wait("the layer again") { model.reply?.screen.node("subtitle") != nil }
            model.outside.dismiss()
            await pause(400)
        } else {
            check("a layer to remove", false)
        }

        group("Canvas: a display setting changed while the app is open")
        model.selection = "title"
        await pause(300)
        func widths() -> [CGFloat] { Self.layers(canvas.layer).compactMap { ($0 as? CAShapeLayer)?.lineWidth } }
        let before = widths()
        DisplaySettings.use(.increaseContrast)
        await checkSoon("Increase Contrast thickens the outlines at once", zip(before, widths()).contains { $0 < $1 }, "\(before) to \(widths())")
        DisplaySettings.use(nil)
        await checkSoon("and turning it off thins them again", widths(), is: before)
    }

    /// Text on the canvas now is larger at the two larger sizes, up to 1.5
    /// times, and has room for its letters. `again` brings back what moving
    /// the design hid.
    func checkCanvasText(_ name: String, again: () -> Void = {}) async {
        guard let canvas else { return check("the canvas", false) }
        func texts() -> [CATextLayer] { Self.layers(canvas.layer).compactMap { $0 as? CATextLayer }.filter { $0.string != nil } }
        again()
        await pause(200)
        let before = texts().map(\.fontSize)
        check("\(name): there is text", !before.isEmpty)
        for step in [TextSize.Step.larger, .largest] {
            TextSize.shared.step = step
            await pause(500)
            again()
            await pause(200)
            let now = texts()
            // Fewer names can fit, so each is compared with the sizes there were.
            let wanted = Set(before.map { ($0 * min(step.scale, 1.5)).rounded() })
            check("\(name), \(step): it follows the text size", !now.isEmpty && now.allSatisfy { wanted.contains($0.fontSize) }, "\(before) to \(now.map(\.fontSize))")
            let low = now.filter { text in
                let font = text.font as? NSFont ?? .systemFont(ofSize: text.fontSize)
                return text.frame.height < (font.ascender - font.descender).rounded(.down)
            }
            check("\(name), \(step): its letters aren't cut off", low.isEmpty, low.map { "\($0.string ?? "") in \($0.frame)" }.joined(separator: "\n"))
            let places = now.map { text in
                (text.string ?? "", (text.superlayer ?? text).convert(text.textFrame, to: canvas.layer).insetBy(dx: 1, dy: 1))
            }
            var overlaps: [String] = []
            for (i, a) in places.enumerated() {
                for b in places[(i + 1)...] where a.1.intersects(b.1) { overlaps.append("\(a.0) \(a.1) and \(b.0) \(b.1)") }
            }
            check("\(name), \(step): no two run into each other", overlaps.isEmpty, overlaps.joined(separator: "\n"))
            let under = places.filter { $0.1.minX < canvas.clearRect.maxX && $0.1.maxX > canvas.clearRect.maxX }
            check("\(name), \(step): none goes under the inspector", under.isEmpty, under.map { "\($0.0) \($0.1)" }.joined(separator: "\n"))
            await screenshot("text-\(step)-canvas-\(name)".replacingOccurrences(of: " ", with: "-"))
        }
        TextSize.shared.step = .standard
        await pause(500)
        again()
        await pause(200)
        check("\(name): the default size is as it was", texts().map(\.fontSize), is: before)
    }

    /// The layers that show, at any depth.
    private static func layers(_ layer: CALayer?) -> [CALayer] {
        guard let layer, !layer.isHidden, layer.opacity > 0 else { return [] }
        return [layer] + (layer.sublayers ?? []).flatMap(layers)
    }

    /// The JSON of a screen without one layer.
    private static func removing(_ id: String, from text: String) -> String? {
        guard var screen = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any] else { return nil }
        var found = false
        func without(_ node: [String: Any]) -> [String: Any] {
            var node = node
            if let children = node["children"] as? [[String: Any]] {
                let kept = children.filter { $0["id"] as? String != id }
                found = found || kept.count < children.count
                node["children"] = kept.map(without)
            }
            return node
        }
        screen = without(screen)
        guard found, let data = try? JSONSerialization.data(withJSONObject: screen, options: [.prettyPrinted, .sortedKeys]) else { return nil }
        return String(decoding: data, as: UTF8.self)
    }
}
