import SwiftUI

/// Switches the canvas between a view's platforms, or shows them all to
/// compare. The last button shows the strip of small ones under the canvas.
struct PlatformBar: View {
    @ObservedObject var model: DocumentModel
    /// One menu in place of a button for each, where those don't fit.
    var compact = false

    var body: some View {
        HStack(spacing: 2) {
            if compact { menu } else { choices }
            Divider().frame(height: TextSize.scaled(18, upTo: barScale)).padding(.horizontal, 4)
            stripButton
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Platforms")
    }

    private func title(_ screen: ProjectInfo.ScreenInfo) -> String { platformTitle(screen.platform ?? "") }

    private var shown: String { model.showAllPlatforms ? "All platforms" : model.currentScreen.map(title) ?? "" }

    @ViewBuilder private var options: some View {
        ForEach(model.platforms) { Text(title($0)).tag(DocumentModel.CanvasPlatform.one($0.id)) }
        Text("All platforms").tag(DocumentModel.CanvasPlatform.all)
    }

    private var menu: some View {
        Menu {
            Picker("Platforms", selection: $model.canvasPlatform) { options }
                .pickerStyle(.inline)
                .labelsHidden()
        } label: {
            HStack(spacing: 6) {
                Text(model.showAllPlatforms ? "All" : shown)
                Image(systemName: "chevron.down").font(.ui(.caption2, upTo: barScale).weight(.semibold))
            }
            .font(.ui(upTo: barScale))
            .padding(.horizontal, 10)
            .frame(height: TextSize.scaled(28, upTo: barScale))
            .contentShape(.capsule)
        }
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Choose a platform, or all of them side by side")
        .accessibilityLabel("Platform")
        .accessibilityValue(shown)
    }

    /// Each platform and All: one single-select group, as in `BreakpointBar`.
    private var choices: some View {
        HStack(spacing: 2) {
            ForEach(model.platforms) { screen in
                segment(.one(screen.id), title(screen), help: "Edit \(screen.name)")
            }
            segment(.all, "All", help: "Show every platform side by side (Control-Cmd-P). Click one to edit it.")
        }
        .accessibilityRepresentation {
            Picker("Platforms", selection: $model.canvasPlatform) { options }
                .pickerStyle(.radioGroup)
                .labelsHidden()
        }
    }

    private func segment(_ choice: DocumentModel.CanvasPlatform, _ title: String, help: String) -> some View {
        Button { model.canvasPlatform = choice } label: {
            toolFace(title, nil, active: model.canvasPlatform == choice)
        }
        .help(help)
    }

    private var stripButton: some View {
        Button { model.setPlatformStrip(!model.showsPlatformStrip) } label: {
            toolFace("Platform strip", "rectangle.bottomthird.inset.filled", active: model.showsPlatformStrip, iconOnly: true)
        }
        .help(model.showsPlatformStrip ? "Hide the strip of platforms" : "Show every platform small, under this one")
        .accessibilityRepresentation {
            Toggle("Platform strip", isOn: Binding(get: { model.showsPlatformStrip }, set: { model.setPlatformStrip($0) }))
        }
    }
}

/// Every platform of the open view, small and at one scale, under the canvas.
/// The one being edited is outlined, with its name in bold. Clicking another
/// makes that the large one, and nothing here moves.
struct PlatformStrip: View {
    @ObservedObject var model: DocumentModel
    @Environment(\.displayScale) private var displayScale
    @Environment(\.colorSchemeContrast) private var contrast
    @State private var pictures: [String: NSImage] = [:]

    /// What the pictures show, to draw them again when it changes.
    private struct Look: Hashable {
        let project: String?
        let screens: [ProjectInfo.ScreenInfo]
        let revision: Int
        let state: String?
        let modes: [String: String]
        let locale: String?
        let scale: Double
    }

    /// Points in the strip for each point of a design.
    private var scale: Double {
        let tallest = model.platforms.map(\.height).max() ?? 1, widest = model.platforms.map(\.width).max() ?? 1
        return min(72 / max(tallest, 1), 132 / max(widest, 1))
    }

    private var look: Look {
        Look(project: model.viewModesKey, screens: model.platforms, revision: model.revision, state: model.state,
             modes: model.viewModes, locale: model.viewLocale, scale: scale * displayScale)
    }

    var body: some View {
        ViewThatFits(in: .horizontal) {
            row
            ScrollViewReader { reader in
                ScrollView(.horizontal) { row }
                    .onAppear { reader.scrollTo(model.screenID, anchor: .center) }
                    .onChange(of: model.screenID) { reader.scrollTo(model.screenID, anchor: .center) }
            }
        }
        .background(Color(nsColor: .windowBackgroundColor).opacity(0.8), in: .rect(cornerRadius: 16))
        .glassEffect(.regular, in: .rect(cornerRadius: 16))
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Platform strip")
        .task(id: look) {
            // Waits out a drag or a run of typing. Nothing to wait for at first.
            if !pictures.isEmpty { try? await Task.sleep(for: .milliseconds(250)) }
            for screen in model.platforms {
                guard !Task.isCancelled else { return }
                pictures[screen.id] = model.platformPicture(screen.id, scale: scale * displayScale).flatMap(NSImage.init(data:))
                await Task.yield()
            }
        }
    }

    private var row: some View {
        HStack(alignment: .top, spacing: 14) {
            ForEach(model.platforms) { item($0).id(Optional($0.id)) }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }

    private func item(_ screen: ProjectInfo.ScreenInfo) -> some View {
        let active = screen.id == model.screenID, name = platformTitle(screen.platform ?? "")
        return Button { model.showPlatform(screen.id) } label: {
            VStack(alignment: .leading, spacing: 5) {
                // The bold name always has its room, so nothing moves.
                Text(name).fontWeight(.semibold).hidden()
                    .overlay(alignment: .leading) { Text(name).fontWeight(active ? .semibold : .regular) }
                    .font(.ui(.callout, upTo: barScale))
                    .lineLimit(1)
                    .fixedSize()
                picture(screen)
                    .frame(width: screen.width * scale, height: screen.height * scale)
                    .overlay {
                        Rectangle().inset(by: -3.5)
                            .strokeBorder(active ? AnyShapeStyle(.tint) : AnyShapeStyle(.clear), lineWidth: contrast == .increased ? 3.5 : 2.5)
                    }
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .help("Edit \(screen.name)")
        .accessibilityLabel(model.platformScreenTitle(screen))
        .accessibilityValue(active ? "editing" : "")
        .accessibilityAddTraits(active ? .isSelected : [])
    }

    @ViewBuilder private func picture(_ screen: ProjectInfo.ScreenInfo) -> some View {
        if let image = pictures[screen.id] {
            Image(nsImage: image).resizable().interpolation(.high)
        } else {
            Rectangle().fill(.quaternary)
        }
    }
}

/// Platforms in the View menu.
struct PlatformCommands: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        // Never dimmed, as an item keeps that until the menu opens again and
        // ignores its shortcut meanwhile. These beep where there is nothing to do.
        Toggle("Show All Platforms", isOn: $model.showAllPlatforms)
            .keyboardShortcut("p", modifiers: [.command, .control])
        Button("Previous Platform") { model.stepPlatform(-1) }
            .keyboardShortcut("[", modifiers: [.command, .control, .option])
        Button("Next Platform") { model.stepPlatform(1) }
            .keyboardShortcut("]", modifiers: [.command, .control, .option])
        Toggle("Show Platform Strip", isOn: Binding(get: { model.showsPlatformStrip }, set: { model.setPlatformStrip($0) }))
            .disabled(model.platforms.isEmpty)
        Toggle("Combine Platforms in Sidebar", isOn: Binding(get: { model.combinesPlatforms }, set: { model.setCombinesPlatforms($0) }))
            .disabled(model.project == nil)
    }
}
