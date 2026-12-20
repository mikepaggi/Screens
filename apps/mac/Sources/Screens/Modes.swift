import AppKit
import SwiftUI

// Token modes, such as light and dark. Previewing one is a way of looking at
// the design, in the glass bar over the canvas and the View menu. Setting one
// is an edit, in the inspector.

extension DocumentModel {
    /// Collections people can set and preview. One picked by width follows
    /// the breakpoint instead.
    var collections: [TokenCollection] { (project?.collections ?? []).filter { $0.byWidth != true } }

    // MARK: Previewing

    /// "As designed", or "Color mode: Dark".
    var previewTitle: String { previewModes.isEmpty ? "As designed" : modesSummary(previewModes) }

    /// Shows the canvas in a mode, or in the design's own for nil.
    func previewMode(_ mode: String?, of collection: String) {
        var modes = previewModes
        modes[collection] = mode
        preview(modes: modes)
    }

    func preview(modes: [String: String]) {
        guard modes != previewModes else { return }
        previewModes = modes
        reload()
        announce(modes.isEmpty ? "Showing modes as designed" : "Previewing \(previewTitle), not saved")
    }

    /// Steps through the design as it is and each other mode it can be in,
    /// one collection at a time, as the checks do.
    func previewNextMode() {
        guard let document = reply?.document else { return NSSound.beep() }
        var stops: [[String: String]] = [[:]]
        for c in collections {
            let own = document["modes"]?.object?[c.name]?.string ?? c.default
            stops += c.modes.filter { $0 != own }.map { [c.name: $0] }
        }
        let i = stops.firstIndex(of: previewModes) ?? 0
        preview(modes: stops[(i + 1) % stops.count])
    }

    /// Collections and modes can be renamed or removed while previewed.
    func previewModesStillThere() -> [String: String] {
        previewModes.filter { name, mode in collections.contains { $0.name == name && $0.modes.contains(mode) } }
    }

    // MARK: Setting

    /// The modes set where `node` is, by collection: the nearest of its own,
    /// its parents' and, unless previewing, the screen's. A component's own
    /// modes are not known here.
    func modesShown(on node: String?) -> [String: String] {
        var modes = Dictionary(uniqueKeysWithValues: collections.map { ($0.name, $0.default) })
        func apply(_ from: JSONValue?) {
            for (name, mode) in from?["modes"]?.object ?? [:] {
                if let mode = mode.string, collections.contains(where: { $0.name == name && $0.modes.contains(mode) }) {
                    modes[name] = mode
                }
            }
        }
        apply(reply?.document)
        modes.merge(previewModes) { $1 }
        var chain: [String] = []
        var next = node
        while let id = next { chain.append(id); next = parents[id] }
        chain.reversed().forEach { apply(sources[$0]) }
        return modes
    }

    /// The mode a layer or the screen (nil) inherits in the saved design,
    /// whatever the canvas previews.
    func inheritedMode(of collection: TokenCollection, on node: String?) -> String {
        var next = node.flatMap { parents[$0] }
        while let id = next {
            if let mode = sources[id]?["modes"]?.object?[collection.name]?.string { return mode }
            next = parents[id]
        }
        let screen = node == nil ? nil : reply?.document["modes"]?.object?[collection.name]?.string
        return screen ?? collection.default
    }

    /// The mode set on a layer or the screen (nil), narrower layouts included.
    func ownMode(of collection: String, on node: String?) -> String? {
        let from = node.map { sources[$0] } ?? reply?.document
        return from?["modes"]?.object?[collection]?.string
    }

    /// The mode the breakpoint shown sets itself.
    func modeHere(of collection: String, on node: String?) -> String? {
        guard let breakpoint else { return ownMode(of: collection, on: node) }
        let from = node.map { reply?.overrides[$0] } ?? reply?.document["breakpoints"]?.object?[breakpoint]
        return from?["modes"]?.object?[collection]?.string
    }

    /// Saves the mode a layer or the screen (nil) uses; nil inherits it again.
    func setMode(_ mode: String?, of collection: TokenCollection, on node: String?) {
        guard let core, let request = command("set_mode", [
            "node": node ?? NSNull(), "collection": collection.name, "mode": mode ?? NSNull(),
        ] as [String: Any]) else { return }
        let target = node.map { reply?.screen.node($0)?.displayName ?? $0 } ?? reply?.screen.name ?? "screen"
        do {
            try core.call(request)
            clearRefusal()
            reload()
            announce(mode.map { "\(target) set to \(collection.title): \(modeTitle($0))" }
                ?? "\(target) inherits \(collection.title) again")
        } catch CoreError.rejected(let reasons) {
            refuse("modes", on: node ?? "", reasons, pending: false)
            reload()
        } catch {
            report(error, "Couldn’t set the mode")
            reload()
        }
    }
}

// MARK: - Previewing

/// The modes to choose from, for the canvas bar and the View menu. A check
/// mark shows the ones in use.
struct PreviewModeItems: View {
    @ObservedObject var model: DocumentModel

    var body: some View {
        ForEach(model.collections) { c in
            Picker(c.title, selection: Binding(
                get: { model.previewModes[c.name] ?? "" },
                set: { model.previewMode($0.isEmpty ? nil : $0, of: c.name) })) {
                Text("As Designed").tag("")
                ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
            }
            .pickerStyle(.inline)
        }
    }
}

/// Shows the canvas in other token modes. Beside the breakpoint bar, with an
/// eye and the word Preview to set it apart from the inspector, which saves.
struct PreviewModeBar: View {
    @ObservedObject var model: DocumentModel
    /// Leaves the word out where the canvas is narrow.
    var compact = false

    private var active: Bool { !model.previewModes.isEmpty }
    private var title: String {
        guard active else { return compact ? "Modes" : "Preview Mode" }
        let modes = model.previewModes.sorted { $0.key < $1.key }.map { modeTitle($0.value) }.joined(separator: ", ")
        return compact ? modes : "Previewing \(modes)"
    }

    var body: some View {
        HStack(spacing: 2) {
            Menu {
                PreviewModeItems(model: model)
                Divider()
                Text("Changes only what you see. To save a mode, use the inspector.")
            } label: {
                toolFace(title, "eye", active: active)
            }
            .menuIndicator(.hidden)
            .fixedSize()
            .help("See the design in another mode. Nothing is saved.")
            .accessibilityLabel("Preview mode")
            .accessibilityValue(model.previewTitle)
            .accessibilityHint("Changes only what you see. Nothing is saved.")
            if active {
                Button { model.preview(modes: [:]) } label: {
                    toolFace("Stop previewing", "xmark", active: false, iconOnly: true)
                }
                .help("Show the modes the design uses")
            }
        }
        .buttonStyle(.plain)
        .padding(4)
        .fixedSize()
        .canvasBarGlass()
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Mode preview")
    }
}

// MARK: - Setting

/// The modes the screen (`node` nil), a frame or an instance uses. Unlike the
/// preview over the canvas, these are saved in the design.
struct ModesSection: View {
    @ObservedObject var model: DocumentModel
    let node: String?

    private var isInstance: Bool { node.flatMap { model.sources[$0]?["type"]?.string } == "instance" }

    var body: some View {
        if !model.collections.isEmpty {
            Section {
                ForEach(model.collections) { c in
                    Picker(c.title, selection: Binding(
                        get: { model.modeHere(of: c.name, on: node) ?? "" },
                        set: { model.setMode($0.isEmpty ? nil : $0, of: c, on: node) })) {
                        Text(inherited(c)).tag("")
                        Divider()
                        ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
                    }
                    .help(c.description ?? "The \(c.title.lowercased()) this uses")
                    // Not when a mode set here or around it wins over the preview.
                    if let shown = model.previewModes[c.name], model.modesShown(on: node)[c.name] == shown,
                       model.ownMode(of: c.name, on: node) != shown {
                        Label("The canvas is previewing \(modeTitle(shown)), which is not saved.", systemImage: "eye")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }
            } header: {
                Text("Modes")
            } footer: {
                Text(node == nil ? "Saved with the screen, for everything in it that doesn’t set its own."
                     : "Saved with the layer, for it and everything inside.")
                    .foregroundStyle(.secondary)
            }
        }
    }

    /// What leaving the mode unset gives.
    private func inherited(_ c: TokenCollection) -> String {
        if model.breakpoint != nil, model.modeHere(of: c.name, on: node) == nil,
           let narrower = model.ownMode(of: c.name, on: node) {
            return "Same as Narrower (\(modeTitle(narrower)))"
        }
        // A component may set its own.
        if isInstance { return "Inherited" }
        return (node == nil ? "Default" : "Inherited") + " (\(modeTitle(model.inheritedMode(of: c, on: node))))"
    }
}
