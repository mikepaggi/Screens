import AppKit

extension UITests {
    /// Screen states: choosing, making, editing and reviewing one, and what a
    /// layer does.
    func states() async {
        await open(work.appendingPathComponent("states/mine"))
        await wait("the project") { model.reply != nil && model.project != nil }
        model.showAllScreens = false
        model.screenID = "home"
        model.inspectorTab = .design
        await choosingStates()
        await editingStates()
        await notDecorativeHere()
        await stateSheet()
        await layerBehavior()
        await instanceStates()
        await dottedProp()
        await reviewingStates()
        await designedStates()
    }

    /// The multi-brand example, whose Rooms screen has three states designed.
    private func designedStates() async {
        group("States: ones that are designed")
        await open(work.appendingPathComponent("states/rooms"))
        await wait("the project") { model.project?.screen("rooms") != nil }
        model.showAllScreens = false
        model.screenID = "rooms"
        await wait("the screen") { model.reply?.screen.id == "rooms" }
        for state in ["empty", "error", "loading"] {
            await checkSaid("\(state) has no problems", ["\(stateTitle(state)) state. No problems"]) { model.showState(state) }
            await pause(300)
            await screenshot("state-rooms-\(state)")
        }
        model.breakpoint = "md"
        await pause(300)
        check("a wider one still shows the state", [model.state, model.breakpoint], is: ["loading", "md"])
        model.showAll = true
        await pause(500)
        await screenshot("state-rooms-all")
        model.showAll = false
        model.showState(nil)
    }

    private var home: String { read("states/mine/screens/home.json") }
    private func saved(_ path: String...) -> Any? {
        var value = try? JSONSerialization.jsonObject(with: Data(home.utf8))
        for key in path { value = (value as? [String: Any])?[key] }
        return value
    }

    private func choosingStates() async {
        group("States: choosing one")
        await wait("the bar") { window?.first("MenuButton", "State") != nil }
        check("the bar says which is shown", window?.first("MenuButton", "State")?.state, is: "Normal design")
        await checkSaid("choosing one says its name and problems", ["Error state, not designed yet. No problems"]) { model.showState("error") }
        await checkSoon("the bar follows", window?.first("MenuButton", "State")?.state, is: "Error")
        check("with no look yet, it is shown as the normal design", model.reply?.screen.node("title") != nil)
        check("looking writes nothing", saved("states") == nil)
        await checkSaid("and going back", ["Normal design. No problems"]) { model.showState(nil) }
    }

    private func editingStates() async {
        group("States: editing one")
        model.showState("error")
        model.breakpoint = "md"
        check("a breakpoint keeps the state", [model.state, model.breakpoint], is: ["error", "md"])
        model.selection = "title"
        await checkSaid("Delete hides the layer in the state", ["Hid “Welcome back” in Error. Checks: 1 warning"]) { model.deleteSelection() }
        check("the file has it in the state", saved("states", "error", "overrides", "title", "visible") as? Bool, is: false)
        check("not at the breakpoint", !(saved("breakpoints", "md", "overrides", "title", "visible") is Bool))
        await checkSoon("the canvas has no title", model.reply?.screen.node("title") == nil)
        model.breakpoint = nil
        await checkSoon("nor at another width", model.reply?.screen.node("title") == nil)
        await screenshots("state-error")
        if let window { checkBasics(window, in: "a state") }
        model.showState(nil)
        await checkSoon("the normal design still does", model.reply?.screen.node("title") != nil)
        await press(.text("]"), [.command, .control, .shift])
        await checkSoon("Shift-Control-Cmd-] shows the next designed state", model.state, is: "error")
        await press(.text("["), [.command, .control, .shift])
        await checkSoon("Shift-Control-Cmd-[ goes back", model.state, is: nil)

        model.showState("error")
        check("what is announced is saved", model.describeState("error", ["announce": "Home didn’t load"]))
        check("in the state", saved("states", "error", "announce") as? String, is: "Home didn’t load")
        model.screenID = "settings"
        check("another screen opens in its normal design", model.state, is: nil)
        model.screenID = "home"
    }

    /// A layer that is decorative in the base design, but not at a breakpoint.
    private func notDecorativeHere() async {
        group("States: turning Decorative off at a breakpoint")
        let before = home
        func toggle() -> Element? {
            window?.first("CheckBox", "Decorative (hidden from VoiceOver)") ?? window?.first("Switch", "Decorative (hidden from VoiceOver)")
        }
        func isDecorative() -> Bool { model.reply?.screen.node("subtitle")?.a11y.hidden ?? false }
        model.breakpoint = nil
        model.inspectorTab = .accessibility
        model.selection = "subtitle"
        await wait("the switch") { toggle() != nil }
        toggle()?.press()
        await checkSoon("it is decorative in the base design", isDecorative(), is: true)
        model.breakpoint = "md"
        await checkSoon("and so at a wider one", isDecorative(), is: true)
        // The switch does what it last drew, so it has to have drawn this.
        await pause(300)
        toggle()?.press()
        await checkSoon("it can be turned off there", isDecorative(), is: false)
        check("the breakpoint says so", saved("breakpoints", "md", "overrides", "subtitle", "a11y", "hidden") as? Bool, is: false)
        model.breakpoint = nil
        await checkSoon("the base design still has it", isDecorative(), is: true)
        for _ in 0..<2 { model.undo() }
        await checkSoon("undo takes both back", home, is: before)
        model.selection = "title"
        await checkSoon("a role reads as a name", window?.first("PopUpButton", "Role")?.state, is: "Heading")
        check("and in the reading order", window?.all.contains { $0.line.contains("Heading 1") } == true)
        await pause(500)
        await screenshots("inspector-role")
        model.selection = nil
        model.inspectorTab = .design
    }

    private func stateSheet() async {
        group("States: a new one")
        model.showState(nil)
        model.stateSheet = .new
        await wait("the sheet") { sheet != nil }
        await pause(400)
        if let sheet { checkBasics(sheet) }
        await type("Save failed")
        check("it needs to say when", sheet?.first("Button", "Create")?.enabled, is: false)
        await press(.tab)
        await type("Saving did not work")
        await press(.enter)
        await wait("the sheet to close") { sheet == nil }
        await checkSoon("Return makes it and shows it", model.state, is: "save-failed")
        check("with what was typed", saved("states", "save-failed", "when") as? String, is: "Saving did not work")

        model.stateSheet = .rename("save-failed")
        await wait("the sheet") { sheet != nil }
        await largeText("rename state")
        check("a name can change", model.finish(.rename("save-failed"), name: "not-saved", text: ""), is: nil)
        model.stateSheet = nil
        await wait("the sheet to close") { sheet == nil }
        check("the state shown follows", model.state, is: "not-saved")
        await checkSaid("removing it is said", ["Removed the Not saved state"]) { model.removeState("not-saved") }
        check("and shows the normal design", model.state, is: nil)
        model.undo()
        await checkSoon("undo brings it back", model.progress(of: "not-saved"), is: .described)
        model.showState("not-saved")
        model.undo()
        model.undo()
        await checkSoon("undoing the state shown leaves it", model.state, is: nil)

        model.showState("offline")
        check("one can be marked as not needed", model.finish(.notNeeded("offline"), name: "", text: "It works offline"), is: nil)
        check("which the core knows", model.progress(of: "offline"), is: .notNeeded)
        await pause(300)
        await screenshot("state-not-needed")
        model.showState(nil)
    }

    /// The states of a component, such as focus, on one of its instances.
    private func instanceStates() async {
        group("States: of a component")
        let saved = { (id: String) in
            let source = self.model.sources[id]
            return (source?["states"]?.array ?? []).compactMap(\.string)
        }
        guard var button = model.reply?.screen.flattened().first(where: { $0.0.component == "button" })?.0.id else {
            return check("home has a button", false)
        }
        model.selection = button
        await wait("the toggles") { window?.first("Switch", "Focus") != nil || window?.first("CheckBox", "Focus") != nil }
        check("they are in the inspector", ["Hover", "Pressed", "Disabled", "Focus"].allSatisfy { name in
            window?.all.contains { $0.name == name } == true
        })
        check("Tab reaches one", await tab(to: "Focus"))
        // On the canvas, Tab went on to the next layer, the other button.
        button = model.selection ?? button
        check("of a button", model.reply?.screen.node(button)?.component, is: "button")
        await press(.space)
        await checkSoon("Space turns it on", saved(button), is: ["focus"])
        await screenshots("state-component")
        if let window { checkBasics(window, in: "component states") }
        await press(.space)
        await checkSoon("and off, which leaves nothing in the file", saved(button).isEmpty && model.sources[button]?["states"] == nil)

        model.showState("error")
        check("it can be disabled in a state of the screen", model.set("states", ["disabled"], on: button))
        await checkSoon("which the canvas shows", saved(button), is: ["disabled"])
        model.showState(nil)
        await checkSoon("and the normal design doesn’t", saved(button), is: [])
        model.undo()
        model.selection = nil
    }

    /// A prop with a dot in its name is one prop, not a field inside another.
    private func dottedProp() async {
        group("Components: a prop with a dot in its name")
        let path = "states/mine/components/button.json", file = read(path)
        func write(_ text: String) {
            try? text.write(to: work.appendingPathComponent(path), atomically: true, encoding: .utf8)
        }
        let start = #""props": {"#
        guard let at = file.range(of: start), let button = model.reply?.screen.flattened().first(where: { $0.0.component == "button" })?.0.id else {
            return check("home has a button with props", false)
        }
        write(file.replacingCharacters(in: at, with: start + #" "icon.size": { "type": "number", "default": 16 },"#))
        func field() -> Element? { window?.first("TextField", "Icon.Size") }
        func own() -> Double? { model.sources[button]?["props"]?.object?["icon.size"]?.number }
        model.selection = button
        await wait("its field") { field() != nil }
        check("it shows the default", field()?.state, is: "16")
        let before = home
        // Asked again, as the inspector can be drawing the new field the first time.
        await wait("the field to have the keyboard") {
            if focused?.name == "Icon.Size" { return true }
            field()?.focus()
            return false
        }
        (mainWindow?.firstResponder as? NSTextView)?.selectAll(nil)
        await type("24")
        await press(.enter)
        await checkSoon("typing a value saves it", own(), is: 24)
        await checkSoon("the field shows it", field()?.state, is: "24")
        model.undo()
        await checkSoon("undo takes it back", home, is: before)
        write(file)
        await wait("the field to go") { field() == nil }
        model.outside.dismiss()
        model.selection = nil
    }

    private func layerBehavior() async {
        group("States: what a layer does")
        model.selection = "title"
        await checkSoon("the inspector has it", window?.first("PopUpButton", "Shows state") != nil)
        check("a layer can show a state", model.setBehavior("shows", "error", of: "title"))
        check("and open a screen", model.setBehavior("goesTo", "settings", of: "title"))
        check("both are saved", [saved("behavior", "layers", "title", "shows") as? String, saved("behavior", "layers", "title", "goesTo") as? String], is: ["error", "settings"])
        check("a layer that is gone is left alone", !model.setBehavior("notes", "Late", of: "gone") && saved("behavior", "layers", "gone") == nil)
        model.selection = nil
        await wait("the screen’s notes") { window?.first("TextField", "New note") != nil }
        check("a screen has notes", model.setScreenNotes(["Scrolls"]) && saved("behavior", "notes") as? [String] == ["Scrolls"])
        await checkSoon("the inspector shows them", window?.first("TextField", "Note 1") != nil)
        model.selection = "title"
        await wait("the buttons") { window?.first("Button", "Show Error") != nil }
        await screenshot("state-behavior")
        window?.first("Button", "Show Error")?.press()
        await checkSoon("Show Error shows it", model.state, is: "error")
        model.showState(nil)
        model.selection = "title"
        await wait("the button") { window?.first("Button", "Open Settings") != nil }
        window?.first("Button", "Open Settings")?.press()
        await checkSoon("Open Settings opens the screen", model.screenID, is: "settings")
        model.screenID = "home"
    }

    private func reviewingStates() async {
        group("States: reviewing a change to one")
        _ = git("states/mine", "commit", "--quiet", "-am", "States")
        model.showState("error")
        check("a layer moves in the state", model.set("opacity", 0.95, on: "subtitle"))
        model.showState(nil)
        model.comparing = CompareTarget(path: "screens/home.json")
        await wait("the comparison") { sheet?.first("Image", "Home, after") != nil }
        await checkSoon("it opens on the state that changed", sheet?.first("PopUpButton", "Layout")?.state, is: "Error: changed")
        await screenshot("state-review")
        model.comparing = nil
        await wait("the sheet to close") { sheet == nil }
        await pause(500)
        model.showingGit = false
        await pause(500)
    }
}
