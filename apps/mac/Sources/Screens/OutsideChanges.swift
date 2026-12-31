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
                        NoteButton(label: "Undo", hint: "Undoes everything changed outside the app", focus: $focus, target: Target.undo, action: { outside.undo() }) {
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

extension OutsideOutlines {
    private static let badges: [LayerState: CGImage] = Dictionary(uniqueKeysWithValues: LayerState.allCases.compactMap { s in badge(s).map { (s, $0) } })

    @MainActor
    static var look: Look {
        Look(contrast: NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast,
             font: NSFont.systemFont(ofSize: TextSize.canvas(11), weight: .medium) as CTFont,
             nameHeight: TextSize.canvas(16), longestName: TextSize.canvas(220), badges: badges)
    }

    func show(_ on: Bool, pulse: Int) {
        show(on, pulse: pulse, still: NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
    }

    private static func badge(_ state: LayerState) -> CGImage? {
        let size = NSSize(width: badgeSize, height: badgeSize)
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
