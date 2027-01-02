import Foundation

/// How far a screen has got with one state, as the core reports it.
enum StateProgress: String, Decodable { case designed, described, notNeeded, notMentioned }

/// "no-permission" as people read it: "No permission".
func stateTitle(_ name: String) -> String { name.replacingOccurrences(of: "-", with: " ").capitalizedFirst }

/// "Invalid and focus" for `invalid+focus`, a look for both at once.
func componentStateTitle(_ name: String) -> String {
    stateTitle(name.replacingOccurrences(of: "+", with: " and "))
}

/// What the sheet about a state does.
enum StateSheet: Identifiable, Equatable {
    case new
    case rename(String)
    case notNeeded(String)
    /// A state of the component picked in the library.
    case component
    var id: String {
        switch self {
        case .new: "new"
        case .rename(let name): "rename \(name)"
        case .notNeeded(let name): "not needed \(name)"
        case .component: "component"
        }
    }
}

extension DocumentModel {
    /// What the open screen's file says about its states, by name.
    var screenStates: [String: JSONValue] { reply?.document["states"]?.object ?? [:] }

    func progress(of state: String) -> StateProgress? { reply?.states[state] }

    /// Every state to offer: designed ones first, then what is left to do.
    var stateNames: [String] {
        let order: [StateProgress] = [.designed, .described, .notMentioned, .notNeeded]
        return order.flatMap { p in (reply?.states ?? [:]).filter { $0.value == p }.keys.sorted() }
    }

    /// A state in the list to choose from: "Error (not designed)".
    func stateChoiceTitle(_ name: String) -> String {
        if let shown = screenStates[name]?["screen"]?.string {
            return "\(stateTitle(name)) (opens \(project?.screen(shown)?.name ?? shown))"
        }
        return switch progress(of: name) {
        case .designed, nil: stateTitle(name)
        case .described, .notMentioned: "\(stateTitle(name)) (not designed)"
        case .notNeeded: "\(stateTitle(name)) (not needed)"
        }
    }

    /// Whether edits go to a breakpoint or a state, where leaving a field out
    /// means what the design has without it.
    var overriding: Bool { breakpoint != nil || state != nil }

    /// Whether the state shown has a look of its own.
    var stateIsDesigned: Bool { state.flatMap(progress) == .designed }

    /// "Hid Title in Error", "Hid Title at md and wider", or just what was done.
    func placed(_ done: String) -> String {
        if let state { return "\(done) in \(stateTitle(state))" }
        return breakpoint.map { "\(done) at \($0) and wider" } ?? done
    }

    /// Leaving the layer out, as a menu says it.
    var deleteTitle: String {
        if let state { return "Hide in \(stateTitle(state))" }
        return breakpoint.map { "Hide at \($0) and Wider" } ?? "Delete"
    }

    /// What VoiceOver says when another state is shown.
    var stateSummary: String {
        let problems = (reply?.diagnostics ?? []).filter { $0.state == state }.count
        let count = problems == 0 ? "No problems" : problems == 1 ? "1 problem" : "\(problems) problems"
        guard let state else { return "Normal design. \(count)" }
        let undesigned = stateIsDesigned ? "" : ", not designed yet"
        return "\(stateTitle(state)) state\(undesigned). \(count)"
    }

    /// Shows a state, or the normal design for nil. A state that another
    /// screen shows opens that screen.
    func showState(_ name: String?) {
        if let name, let shown = screenStates[name]?["screen"]?.string, let screen = project?.screen(shown) {
            screenID = shown
            announce("\(stateTitle(name)) is shown by \(screen.name)")
            return
        }
        state = name
    }

    /// The next designed state, or the one before; the normal design is first.
    func stepState(forward: Bool) {
        let designed = stateNames.filter { progress(of: $0) == .designed && screenStates[$0]?["screen"] == nil }
        let all: [String?] = [nil] + designed
        let i = all.firstIndex(of: state) ?? 0
        let j = i + (forward ? 1 : -1)
        if all.indices.contains(j) { state = all[j] } else { Host.beep() }
    }

    /// Changes what a state says, besides its look. Nil removes a field. `screen`
    /// is where the change was started, if another may be open by now.
    @discardableResult
    func describeState(_ name: String, _ change: [String: Any], in screen: String? = nil) -> Bool {
        guard let screen = screen ?? screenID else { return false }
        let request = change.merging(["cmd": "set_state", "screen": screen, "name": name]) { $1 }
        return apply(request, "states.\(name)", on: "")
    }

    /// Changes a field of what a layer does. Nil removes it. `screen` is as in
    /// `describeState`.
    @discardableResult
    func setBehavior(_ field: String, _ value: Any?, of node: String, in screen: String? = nil) -> Bool {
        // The layer can be gone when a field commits late.
        guard let screen = screen ?? screenID, screen != screenID || sources[node] != nil else { return false }
        return apply(["cmd": "set_behavior", "screen": screen, "node": node, field: value ?? NSNull()], "behavior.\(field)", on: node)
    }

    /// Replaces the notes on how the whole screen behaves.
    func setScreenNotes(_ notes: [String], in screen: String? = nil) -> Bool {
        guard let screen = screen ?? screenID else { return false }
        return apply(["cmd": "set_behavior", "screen": screen, "screenNotes": notes], "behavior.notes", on: "")
    }

    /// Removes a state with everything it changes. Undo brings it back.
    func removeState(_ name: String) {
        guard let core, let screenID else { return }
        do {
            try core.save(["cmd": "remove_state", "screen": screenID, "name": name])
            switchingQuietly = true
            state = nil
            switchingQuietly = false
            reload()
            announce("Removed the \(stateTitle(name)) state")
        } catch {
            report(error, "Couldn’t remove the state")
        }
    }

    /// Does what the sheet was filled in for. Returns why it failed, or nil.
    func finish(_ sheet: StateSheet, name: String, text: String) -> String? {
        if sheet == .component { return createComponentState(name, when: text) }
        guard let core, let screenID else { return "No screen is open" }
        do {
            switch sheet {
            case .new:
                try core.save(["cmd": "set_state", "screen": screenID, "name": name, "when": text])
            case .rename(let old):
                try core.save(["cmd": "rename_state", "screen": screenID, "name": old, "to": name])
            case .notNeeded(let name):
                try core.save(["cmd": "set_state", "screen": screenID, "name": name, "notNeeded": text,
                               "when": NSNull(), "announce": NSNull(), "focus": NSNull()])
            case .component: break
            }
        } catch {
            return error.localizedDescription
        }
        reload()
        switch sheet {
        case .new: state = name
        case .rename:
            state = name
            announce("Renamed to \(stateTitle(name))", afterSheet: true)
        case .notNeeded(let name): announce("\(stateTitle(name)) is marked as not needed", afterSheet: true)
        case .component: break
        }
        return nil
    }
}
