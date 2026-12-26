import AppKit
import SwiftUI

// Token modes, such as light and dark or compact and comfortable. Which ones
// the canvas shows is the designer's view, chosen once for the whole project
// on the Design tab and kept by the app, never in a file: people using the
// product pick their own, as they set light or dark on their Mac. Setting a
// mode on a layer is an edit, in the inspector.

/// What "System" is saved as among the view choices.
let systemModeChoice = "system"

extension DocumentModel {
    /// Collections people can set and view. One picked by width follows
    /// the breakpoint instead.
    var collections: [TokenCollection] { (project?.collections ?? []).filter { $0.byWidth != true } }

    // MARK: Viewing

    /// "As designed", or "Color mode: Dark".
    var viewTitle: String { viewModes.isEmpty ? "As designed" : modesSummary(viewModes) }

    /// Shows every screen in a mode, "system" to follow the Mac's appearance,
    /// or the design's own for nil. Kept for this project, not saved in it.
    func setViewMode(_ choice: String?, of collection: String) {
        var choices = viewChoices
        choices[collection] = choice
        guard choices != viewChoices else { return }
        viewChoices = choices
        var all = UserDefaults.standard.dictionary(forKey: "viewModes") as? [String: [String: String]] ?? [:]
        if let key = viewModesKey { all[key] = choices.isEmpty ? nil : choices }
        UserDefaults.standard.set(all, forKey: "viewModes")
        showViewModes()
        let title = collections.first { $0.name == collection }?.title ?? modeTitle(collection)
        announce("Showing \(title): \(choiceTitle(choice, of: collection)), not saved in the design")
    }

    /// Reads this project's choices, when it opens.
    func loadViewModes() {
        let all = UserDefaults.standard.dictionary(forKey: "viewModes") as? [String: [String: String]] ?? [:]
        viewChoices = viewModesKey.flatMap { all[$0] } ?? [:]
        showViewModes(reloading: false)
    }

    /// Works the choices out into modes, after the project or the Mac's
    /// appearance changes. Collections and modes can be renamed or removed.
    func showViewModes(reloading: Bool = true) {
        var modes: [String: String] = [:]
        for (name, choice) in viewChoices {
            guard let c = collections.first(where: { $0.name == name }) else { continue }
            if choice == systemModeChoice {
                if let mode = systemMode(of: c) { modes[name] = mode }
            } else if c.modes.contains(choice) {
                modes[name] = choice
            }
        }
        guard modes != viewModes else { return }
        viewModes = modes
        if reloading { reload() }
    }

    /// The mode matching the Mac's light or dark appearance, for a collection
    /// with modes named light and dark.
    func systemMode(of c: TokenCollection) -> String? {
        let dark = NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        return c.modes.first { $0.lowercased() == (dark ? "dark" : "light") }
    }

    /// Whether a collection can follow the Mac's appearance.
    func followsSystem(_ c: TokenCollection) -> Bool {
        let names = Set(c.modes.map { $0.lowercased() })
        return names.contains("light") && names.contains("dark")
    }

    func choiceTitle(_ choice: String?, of collection: String) -> String {
        guard let choice else { return "Default" }
        return choice == systemModeChoice ? "System" : modeTitle(choice)
    }

    // MARK: Setting

    /// The modes set where `node` is, by collection: the nearest of its own,
    /// its parents' and, unless the view sets one, the screen's. A component's own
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
        modes.merge(viewModes) { $1 }
        var chain: [String] = []
        var next = node
        while let id = next { chain.append(id); next = parents[id] }
        chain.reversed().forEach { apply(sources[$0]) }
        return modes
    }

    /// The mode a layer or the screen (nil) inherits in the saved design,
    /// whatever the canvas shows.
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

    /// The mode the state or breakpoint shown sets itself.
    func modeHere(of collection: String, on node: String?) -> String? {
        if state != nil, let node { return reply?.overrides[node]?["modes"]?.object?[collection]?.string }
        guard state == nil, let breakpoint else { return ownMode(of: collection, on: node) }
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

// MARK: - Setting

/// The modes a frame or an instance uses. Unlike the view modes, these are
/// saved in the design, for parts that always look one way, such as a dark
/// player in a light app.
struct ModesSection: View {
    @ObservedObject var model: DocumentModel
    let node: String?

    private var isInstance: Bool { node.flatMap { model.sources[$0]?["type"]?.string } == "instance" }

    var body: some View {
        if !model.collections.isEmpty {
            Section {
                ForEach(model.collections) { c in
                    SizedPicker(c.title, selection: Binding(
                        get: { model.modeHere(of: c.name, on: node) ?? "" },
                        set: { model.setMode($0.isEmpty ? nil : $0, of: c, on: node) }),
                        value: model.modeHere(of: c.name, on: node).map(modeTitle) ?? inherited(c)) {
                        Text(inherited(c)).tag("")
                        Divider()
                        ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
                    }
                    .help(c.description ?? "The \(c.title.lowercased()) this uses")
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
        if model.overriding, model.modeHere(of: c.name, on: node) == nil,
           let narrower = model.ownMode(of: c.name, on: node) {
            return "Same as \(model.state == nil ? "Narrower" : "Normal Design") (\(modeTitle(narrower)))"
        }
        // A component may set its own.
        if isInstance { return "Inherited" }
        return (node == nil ? "Default" : "Inherited") + " (\(modeTitle(model.inheritedMode(of: c, on: node))))"
    }
}

// MARK: - Viewing

/// The language and modes every screen of the project is shown in, on the Design tab
/// when nothing is selected. Kept by the app for this project, not saved in
/// the design: light, dark or compact is up to the people using the product.
struct ViewModesSection: View {
    @ObservedObject var model: DocumentModel

    /// What is chosen, by its name in the list.
    private func shown(_ c: TokenCollection) -> String { title(model.viewChoices[c.name], c) }

    private func title(_ choice: String?, _ c: TokenCollection) -> String {
        switch choice {
        case nil: "Default (\(modeTitle(c.default)))"
        case systemModeChoice?: "System (\(model.systemMode(of: c).map(modeTitle) ?? "None"))"
        case let mode?: modeTitle(mode)
        }
    }

    var body: some View {
        if model.project != nil {
            Section {
                LanguageRow(model: model)
                Toggle("Text boxes", isOn: Binding(get: { model.showTextBoxes }, set: { model.setTextBoxes($0) }))
                    .help("Outline every text’s box, and mark text that doesn’t fit (⇧⌘T)")
                    .accessibilityHint("Changes only what you see. Nothing is saved in the design.")
                ForEach(model.collections) { c in
                    SizedPicker(c.title, selection: Binding(
                        get: { model.viewChoices[c.name] ?? "" },
                        set: { model.setViewMode($0.isEmpty ? nil : $0, of: c.name) }), value: shown(c)) {
                        if model.followsSystem(c) { Text(title(systemModeChoice, c)).tag(systemModeChoice) }
                        Text(title(nil, c)).tag("")
                        Divider()
                        ForEach(c.modes, id: \.self) { Text(modeTitle($0)).tag($0) }
                    }
                    .help(c.description ?? "The \(c.title.lowercased()) every screen is shown in")
                    .accessibilityHint("Changes only what you see. Nothing is saved in the design.")
                    // Older files may set one on the screen, which the view wins over.
                    if let saved = model.ownMode(of: c.name, on: nil) {
                        HStack {
                            Text("This screen’s file sets \(modeTitle(saved)).")
                                .font(.ui(.caption1))
                                .foregroundStyle(.secondary)
                            Spacer()
                            Button("Remove") { model.setMode(nil, of: c, on: nil) }
                                .controlSize(TextSize.control(.small))
                                .sizedButtons()
                                .help("Leave the \(c.title.lowercased()) to the people using the product")
                        }
                    }
                }
            } header: {
                Text("View")
            } footer: {
                Text("How you see every screen in this project. Not saved in the design: people using the product choose these, as they choose a language and light or dark on their Mac. Agents work in the defaults.")
                    .foregroundStyle(.secondary)
            }
        }
    }
}
