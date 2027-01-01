import Foundation

/// What "System" is saved as among the view choices.
let systemModeChoice = "system"

/// Said below the modes a layer always uses.
let savedModesNote = "Saved with the layer, for it and everything inside."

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
        c.modes.first { $0.lowercased() == (Host.isDark ? "dark" : "light") }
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

    /// A choice in the list to choose from: "Default (Light)".
    func modeChoiceTitle(_ choice: String?, _ c: TokenCollection) -> String {
        switch choice {
        case nil: "Default (\(modeTitle(c.default)))"
        case systemModeChoice?: "System (\(systemMode(of: c).map(modeTitle) ?? "None"))"
        case let mode?: modeTitle(mode)
        }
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

    /// What leaving a mode unset on a layer or the screen (nil) gives, as a choice in a list.
    func inheritedModeTitle(of c: TokenCollection, on node: String?) -> String {
        if overriding, modeHere(of: c.name, on: node) == nil, let narrower = ownMode(of: c.name, on: node) {
            return "Same as \(state == nil ? "Narrower" : "Normal Design") (\(modeTitle(narrower)))"
        }
        // A component may set its own.
        if let node, sources[node]?["type"]?.string == "instance" { return "Inherited" }
        return (node == nil ? "Default" : "Inherited") + " (\(modeTitle(inheritedMode(of: c, on: node))))"
    }

    /// What a layer can set a mode to; "" inherits it.
    func modeChoices(of c: TokenCollection, on node: String) -> [(value: String, name: String)] {
        [("", inheritedModeTitle(of: c, on: node))] + c.modes.map { ($0, modeTitle($0)) }
    }

    /// Whether a layer can set the modes of what is in it.
    func setsModes(_ node: String) -> Bool { ["frame", "instance"].contains(sources[node]?["type"]?.string) }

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
            try core.save(request)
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
