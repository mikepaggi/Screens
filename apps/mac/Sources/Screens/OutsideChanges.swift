import AppKit
import SwiftUI

// MARK: - Note

/// A short note over the canvas about outside changes, with Undo. It takes no
/// focus by itself, and sits at the side, where it hides little of the design.
struct OutsideNote: View {
    @ObservedObject var outside: OutsideChanges
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            if let report = outside.report {
                NoteBody(outside: outside, model: model, canvas: canvas, report: report)
                    .transition(reduceMotion ? .identity : .opacity)
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: outside.report != nil)
    }
}

private struct NoteBody: View {
    @ObservedObject var outside: OutsideChanges
    @ObservedObject var model: DocumentModel
    let canvas: CanvasRef
    let report: OutsideReport

    private enum Target: Hashable { case undo, dismiss, screen(String), more }
    @FocusState private var focus: Target?
    @State private var hovering = false
    @State private var expanded = false

    private static let few = 3

    /// Other screens are listed; so is the open one, to find its outlines again.
    private var rows: [OutsideReport.Screen] {
        let all = report.shown.sorted { a, b in a.id == model.screenID && b.id != model.screenID }
        if all.count == 1, all[0].id == model.screenID || all[0].id == nil { return [] }
        return expanded ? all : Array(all.prefix(Self.few))
    }
    private var hiddenRows: Int { rows.isEmpty ? 0 : report.shown.count - rows.count }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            // Large text needs the whole width, so the buttons go below it.
            let layout = TextSize.stacks ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8)) : AnyLayout(HStackLayout(spacing: 12))
            layout {
                VStack(alignment: .leading, spacing: 2) {
                    Text(report.headline).font(.ui(.headline))
                    Text(report.caption).font(.ui(.callout)).foregroundStyle(.secondary)
                    if let note = outside.problem ?? (report.group?.undoable == false ? "Undo your own edits first to undo these." : nil) {
                        Text(note).font(.ui(.callout)).foregroundStyle(.secondary)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine)
                if !TextSize.stacks { Spacer(minLength: 0) }
                HStack(spacing: 12) {
                    if report.group?.undoable == true {
                        NoteButton(label: "Undo", hint: "Undoes everything changed outside the app", focus: $focus, target: Target.undo, action: outside.undo) {
                            Text("Undo").fontWeight(.medium).padding(.horizontal, 10).frame(minHeight: 28)
                                .background(.quaternary, in: .capsule)
                        }
                    }
                    NoteButton(label: "Dismiss", hint: "Keeps the changes", focus: $focus, target: Target.dismiss, action: outside.dismiss) {
                        Image(systemName: "xmark").font(.ui(.body).weight(.medium)).frame(width: TextSize.scaled(28), height: TextSize.scaled(28))
                    }
                    .help("Keep the changes and close this note")
                }
            }
            if !rows.isEmpty {
                Divider()
                list
            }
        }
        .padding(.leading, 16)
        .padding([.trailing, .vertical], 10)
        .followsTextSize()
        // Less where a narrow canvas has no room for it.
        .frame(maxWidth: TextSize.panel(320, growth: 0.4))
        // Nearly opaque, as it has small text and a design behind it.
        .background(Color(nsColor: .windowBackgroundColor).opacity(0.92), in: .rect(cornerRadius: 20))
        .glassEffect(.regular, in: .rect(cornerRadius: 20))
        .onHover { hovering = $0 }
        .onKeyPress(.escape) { outside.dismiss(); return .handled }
        .onChange(of: hovering || focus != nil) { _, inUse in outside.inUse = inUse }
        .onChange(of: outside.wantsFocus, initial: true) { _, wanted in
            guard wanted else { return }
            DispatchQueue.main.async {
                if focus == nil { takeFocus() }
                outside.wantsFocus = false
            }
        }
        .onDisappear {
            // The keyboard goes back to the canvas, not nowhere.
            if focus != nil, let view = canvas.view { view.window?.makeFirstResponder(view) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Changes made outside the app")
    }

    private func takeFocus() { focus = report.group?.undoable == true ? .undo : .dismiss }

    private var list: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 2) {
                ForEach(rows, id: \.path) { screen in
                    let open = screen.id == model.screenID
                    if screen.id == nil {
                        row(screen, open: false).accessibilityElement(children: .combine)
                    } else {
                        NoteButton(label: "\(screen.name), \(detail(screen))", hint: open ? "Outlines the changes again" : "Opens the screen",
                                   focus: $focus, target: Target.screen(screen.path), action: { outside.go(to: screen) }) { row(screen, open: open) }
                    }
                }
                if hiddenRows > 0 {
                    NoteButton(label: "Show \(hiddenRows) more", hint: nil, focus: $focus, target: Target.more, action: { expanded = true }) {
                        Text("Show \(hiddenRows) More").foregroundStyle(.secondary).padding(.horizontal, 6).frame(minHeight: 24)
                    }
                }
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(maxHeight: 220)
        .fixedSize(horizontal: false, vertical: true)
    }

    private func detail(_ screen: OutsideReport.Screen) -> String {
        [screen.kinds ?? screen.what, screen.place].compactMap { $0 }.joined(separator: " ")
    }

    private func row(_ screen: OutsideReport.Screen, open: Bool) -> some View {
        HStack(spacing: 8) {
            Text(screen.name).lineLimit(1)
            Text(open ? "\(detail(screen)) · open" : detail(screen)).foregroundStyle(.secondary).lineLimit(1)
            Spacer(minLength: 0)
            if !open, screen.id != nil { Image(systemName: "arrow.right").foregroundStyle(.secondary) }
        }
        .padding(.horizontal, 6)
        .frame(minHeight: 24)
    }
}

/// A button that takes the keyboard whether or not Keyboard Navigation is on
/// in System Settings, as the note would otherwise be out of reach.
private struct NoteButton<Target: Hashable, Face: View>: View {
    let label: String
    let hint: String?
    var focus: FocusState<Target?>.Binding
    let target: Target
    let action: () -> Void
    @ViewBuilder let face: Face
    @State private var hovering = false

    var body: some View {
        face
            .contentShape(.rect(cornerRadius: 14))
            .background(.primary.opacity(hovering ? 0.08 : 0), in: .rect(cornerRadius: 14))
            .onHover { hovering = $0 }
            .onTapGesture(perform: action)
            .contentShape(.focusEffect, .rect(cornerRadius: 14))
            .focusable()
            .focused(focus, equals: target)
            .onKeyPress(keys: [.return, .space]) { _ in action(); return .handled }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(label)
            .accessibilityHint(hint ?? "")
            .accessibilityAddTraits(.isButton)
            .accessibilityAction(.default, action)
    }
}

// MARK: - Canvas

/// Outlines over the canvas for layers changed outside the app, drawn as in
/// the comparison with the last commit: added is solid with a plus, removed
/// dashed with a minus where the layer used to be, changed dotted with a
/// pencil, all on a white keyline so they show on any design.
final class OutsideOutlines: CALayer {
    private let keyline = CAShapeLayer()
    private var lines: [LayerState: CAShapeLayer] = [:]
    private var badges: [CALayer] = []
    /// The names of removed layers, whose place another layer may have now.
    private var names: [CATextLayer] = []
    private var pulse = 0
    private static let symbols: [LayerState: CGImage] = Dictionary(uniqueKeysWithValues: LayerState.allCases.compactMap { s in badge(s).map { (s, $0) } })
    /// More than this is a change to the whole screen, where badges would
    /// hide the design. The lines still tell the kinds apart.
    private static let mostBadges = 60
    private static let badgeSize: CGFloat = 16

    override init() {
        super.init()
        keyline.fillColor = nil
        keyline.strokeColor = NSColor.white.cgColor
        addSublayer(keyline)
        for state in LayerState.allCases {
            let line = CAShapeLayer()
            line.strokeColor = state.inkColor.cgColor
            // A removed layer leaves nothing to outline but its place.
            line.fillColor = state == .removed ? state.inkColor.withAlphaComponent(0.08).cgColor : nil
            line.lineDashPattern = state.dash.map { NSNumber(value: Double($0)) }
            lines[state] = line
            addSublayer(line)
        }
        opacity = 0
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `marks` are in view points, and `clear` is the part of the canvas
    /// that nothing covers. Call inside a transaction without actions.
    @MainActor
    func update(_ marks: [(rect: CGRect, state: LayerState, title: String)], visible: CGRect, clear: CGRect, scale: CGFloat) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let width: CGFloat = contrast ? 3 : 2
        let all = CGMutablePath()
        var paths = Dictionary(uniqueKeysWithValues: LayerState.allCases.map { ($0, CGMutablePath()) })
        let near = marks.filter { $0.rect.insetBy(dx: -20, dy: -20).intersects(visible) }
        for mark in near {
            let r = mark.rect.insetBy(dx: -2, dy: -2)
            all.addRect(r)
            paths[mark.state]?.addRect(r)
        }
        keyline.path = all
        keyline.lineWidth = width + (contrast ? 3 : 2)
        for (state, line) in lines {
            line.path = paths[state]
            line.lineWidth = width
        }
        paths = [:]
        let badged = marks.count > Self.mostBadges ? [] : near
        while badges.count < badged.count {
            let badge = CALayer()
            badges.append(badge)
            addSublayer(badge)
        }
        while badges.count > badged.count { badges.removeLast().removeFromSuperlayer() }
        let d = Self.badgeSize + 3
        for (badge, mark) in zip(badges, badged) {
            badge.contents = Self.symbols[mark.state]
            badge.contentsScale = scale
            badge.frame = CGRect(x: mark.rect.minX - 2 - d / 2, y: mark.rect.minY - 2 - d / 2, width: d, height: d)
        }
        let gone = badged.filter { $0.state == .removed }
        while names.count < gone.count {
            let name = CATextLayer()
            name.alignmentMode = .center
            name.truncationMode = .end
            name.foregroundColor = NSColor.white.cgColor
            name.backgroundColor = LayerState.removed.inkColor.cgColor
            name.cornerRadius = 4
            names.append(name)
            addSublayer(name)
        }
        while names.count > gone.count { names.removeLast().removeFromSuperlayer() }
        let font = NSFont.systemFont(ofSize: TextSize.canvas(11), weight: .medium), height = TextSize.canvas(16)
        for (name, mark) in zip(names, gone) {
            let text = "Removed: \(mark.title)"
            name.font = font
            name.fontSize = font.pointSize
            name.string = text
            name.contentsScale = scale
            let width = min((text as NSString).size(withAttributes: [.font: font]).width.rounded(.up) + 10, TextSize.canvas(220), max(clear.width - 8, 40))
            // Above the outline, beside its badge, and not under the inspector.
            let x = mark.rect.minX + d / 2 + 2
            name.frame = CGRect(x: x < clear.maxX ? max(min(x, clear.maxX - width - 4), clear.minX + 4) : x, y: mark.rect.minY - 4 - height, width: width, height: height)
        }
    }

    /// Fades the outlines in or out, pulsing twice when `pulse` is new. With
    /// Reduce Motion they just appear and go.
    func show(_ on: Bool, pulse new: Int) {
        let still = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        let was = opacity
        opacity = on ? 1 : 0
        if on, new != pulse {
            removeAllAnimations()
            if !still {
                let beat = CAKeyframeAnimation(keyPath: "opacity")
                beat.values = [0, 1, 0.3, 1, 0.3, 1]
                beat.duration = 2
                add(beat, forKey: "pulse")
            }
        } else if was != opacity, !still {
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = was
            fade.duration = 0.3
            removeAllAnimations()
            add(fade, forKey: "fade")
        }
        pulse = new
    }

    private static func badge(_ state: LayerState) -> CGImage? {
        let size = NSSize(width: badgeSize + 3, height: badgeSize + 3)
        let config = NSImage.SymbolConfiguration(pointSize: 9, weight: .bold).applying(.init(paletteColors: [.white]))
        guard let symbol = NSImage(systemSymbolName: state.symbol, accessibilityDescription: nil)?.withSymbolConfiguration(config) else { return nil }
        let image = NSImage(size: size, flipped: false) { r in
            NSColor.white.setFill()
            NSBezierPath(ovalIn: r).fill()
            state.inkColor.setFill()
            NSBezierPath(ovalIn: r.insetBy(dx: 1.5, dy: 1.5)).fill()
            symbol.draw(at: CGPoint(x: r.midX - symbol.size.width / 2, y: r.midY - symbol.size.height / 2), from: .zero, operation: .sourceOver, fraction: 1)
            return true
        }
        // Sharp on any display.
        var rect = NSRect(origin: .zero, size: size)
        let scaled = NSAffineTransform()
        scaled.scale(by: 3)
        return image.cgImage(forProposedRect: &rect, context: nil, hints: [.ctm: scaled])
    }
}
