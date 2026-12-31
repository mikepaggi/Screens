import SwiftUI

/// What was changed outside the app, with Undo, and Redo after that. It goes by
/// itself once it was seen.
struct OutsideNote: View {
    @ObservedObject var outside: OutsideChanges
    @ObservedObject var model: DocumentModel
    @Environment(\.dynamicTypeSize) private var textSize
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private enum Target: Hashable { case main, dismiss }
    /// Return and Escape press the buttons, once it was asked for with Show
    /// Outside Changes. Until then those are the canvas's.
    @State private var takesKeys = false
    @AccessibilityFocusState private var spoken: Target?
    @State private var hovering = false
    @State private var expanded = false

    private static let few = 3

    var body: some View {
        ZStack {
            if let report = outside.report {
                note(report.headline, report.caption, problem(report), rows: rows(report), more: hidden(report)) {
                    if report.group?.undoable == true {
                        main("Undo", "Undoes everything changed outside the app") { outside.undo(offersRedo: true) }
                    }
                }
            } else if let undone = outside.undone {
                note("Changes undone\(undone.place)", "Those made outside the app", nil, rows: [], more: 0) {
                    main("Redo", "Brings the changes back") { outside.redo() }
                }
                // Undo, which VoiceOver was on, is gone.
                .onAppear { spoken = .main }
            }
        }
        .animation(reduceMotion ? nil : .easeOut(duration: 0.2), value: outside.report != nil || outside.undone != nil)
        .onChange(of: hovering) { outside.inUse = hovering }
        .onChange(of: outside.report == nil) { expanded = false }
        .onChange(of: outside.report == nil && outside.undone == nil) { _, gone in if gone { takesKeys = false } }
        .onChange(of: outside.wantsFocus, initial: true) { _, wanted in
            guard wanted else { return }
            takesKeys = true
            // Once the note is there.
            DispatchQueue.main.async {
                spoken = outside.report?.group?.undoable == true ? .main : .dismiss
                outside.wantsFocus = false
            }
        }
    }

    private func problem(_ report: OutsideReport) -> String? {
        outside.problem ?? (report.group?.undoable == false ? "They can’t be undone here, as you have changed something since." : nil)
    }

    /// Other screens are listed; so is the open one, to find its outlines again.
    private func rows(_ report: OutsideReport) -> [OutsideReport.Screen] {
        let all = report.shown.sorted { a, b in a.id == model.screenID && b.id != model.screenID }
        if all.count == 1, all[0].id == model.screenID || all[0].id == nil { return [] }
        return expanded ? all : Array(all.prefix(Self.few))
    }

    private func hidden(_ report: OutsideReport) -> Int {
        let shown = rows(report).count
        return shown == 0 ? 0 : report.shown.count - shown
    }

    private func note(_ title: String, _ caption: String, _ problem: String?, rows: [OutsideReport.Screen], more: Int,
                      @ViewBuilder button: () -> some View) -> some View {
        // Large text needs the whole width, so the buttons go below it.
        let layout = textSize.isAccessibilitySize ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 12))
        return VStack(alignment: .leading, spacing: 4) {
            layout {
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.headline)
                    Text(caption).font(.callout).foregroundStyle(.secondary)
                    if let problem { Text(problem).font(.callout).foregroundStyle(.secondary) }
                }
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityElement(children: .combine)
                if !textSize.isAccessibilitySize { Spacer(minLength: 0) }
                HStack(spacing: 4) {
                    button()
                    Button("Dismiss", systemImage: "xmark", action: outside.dismiss)
                        .labelStyle(.iconOnly)
                        .frame(minWidth: 44, minHeight: 44)
                        .contentShape(.rect)
                        .keyboardShortcut(takesKeys ? .cancelAction : nil)
                        .accessibilityHint(outside.report == nil ? "" : "Keeps the changes")
                        .accessibilityFocused($spoken, equals: .dismiss)
                }
            }
            if !rows.isEmpty {
                Divider()
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(rows, id: \.path) { row($0) }
                        if more > 0 { Button("Show \(more) More") { expanded = true }.frame(minHeight: 44) }
                    }
                }
                .scrollBounceBehavior(.basedOnSize)
                .frame(maxHeight: 220)
                .fixedSize(horizontal: false, vertical: true)
            }
        }
        .padding(.leading, 16)
        .padding(.vertical, 8)
        .padding(.trailing, 8)
        .frame(maxWidth: 420)
        // Nearly opaque, as it has small text and a design behind it.
        .background(Color(.systemBackground).opacity(0.92), in: .rect(cornerRadius: 20))
        .glassEffect(.regular, in: .rect(cornerRadius: 20))
        .onHover { hovering = $0 }
        .onDisappear { hovering = false }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Changes made outside the app")
        .transition(reduceMotion ? .identity : .opacity)
    }

    private func main(_ name: String, _ hint: String, action: @escaping () -> Void) -> some View {
        Group {
            // Filled, as for any button that Return presses.
            if takesKeys {
                Button(name, action: action).buttonStyle(.borderedProminent).keyboardShortcut(.defaultAction)
            } else {
                Button(name, action: action).buttonStyle(.bordered)
            }
        }
        .buttonBorderShape(.capsule)
        .frame(minHeight: 44)
        .accessibilityHint(hint)
        .accessibilityFocused($spoken, equals: .main)
    }

    @ViewBuilder private func row(_ screen: OutsideReport.Screen) -> some View {
        let open = screen.id == model.screenID && !model.showAllScreens
        let detail = [screen.kinds ?? screen.what, screen.place].compactMap { $0 }.joined(separator: " ")
        let face = VStack(alignment: .leading, spacing: 0) {
            Text(screen.name)
            Text(open ? "\(detail) · open" : detail).font(.callout).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
        .contentShape(.rect)
        if screen.id == nil {
            face.accessibilityElement(children: .combine)
        } else {
            Button { outside.go(to: screen) } label: { face }
                .buttonStyle(.plain)
                .accessibilityLabel("\(screen.name), \(detail)")
                .accessibilityHint(open ? "Outlines the changes again" : "Opens the screen")
        }
    }
}

// MARK: - Canvas

extension OutsideOutlines {
    private static let badges: [LayerState: CGImage] = Dictionary(uniqueKeysWithValues: LayerState.allCases.compactMap { s in badge(s).map { (s, $0) } })

    @MainActor
    static func look(_ traits: UITraitCollection) -> Look {
        let size = min(UIFont.preferredFont(forTextStyle: .caption1, compatibleWith: traits).pointSize, 24)
        return Look(contrast: traits.accessibilityContrast == .high, font: UIFont.systemFont(ofSize: size, weight: .medium) as CTFont,
                    nameHeight: ceil(size * 1.4), longestName: size * 20, badges: badges)
    }

    private static func badge(_ state: LayerState) -> CGImage? {
        let config = UIImage.SymbolConfiguration(pointSize: 9, weight: .bold)
        guard let symbol = UIImage(systemName: state.symbol, withConfiguration: config)?.withTintColor(.white, renderingMode: .alwaysOriginal) else { return nil }
        let format = UIGraphicsImageRendererFormat()
        // Sharp on any display.
        format.scale = 3
        let r = CGRect(x: 0, y: 0, width: badgeSize, height: badgeSize)
        return UIGraphicsImageRenderer(bounds: r, format: format).image { _ in
            UIColor.white.setFill()
            UIBezierPath(ovalIn: r).fill()
            UIColor(cgColor: state.outline).setFill()
            UIBezierPath(ovalIn: r.insetBy(dx: 1.5, dy: 1.5)).fill()
            symbol.draw(at: CGPoint(x: r.midX - symbol.size.width / 2, y: r.midY - symbol.size.height / 2))
        }.cgImage
    }
}
