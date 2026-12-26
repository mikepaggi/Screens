import AppKit

/// The places a component is used (`ComponentView.swift`), shown when it is
/// picked in the library.
extension UITests {
    private var view: Element? { window?.first("Group", "Button component") }

    /// Puts the keyboard on the sidebar's tabs or its list. `MainWindowTests`
    /// checks that Tab gets there.
    func focusSidebar<V: NSView>(_ type: V.Type) {
        func find(_ view: NSView) -> V? {
            if let found = view as? V, found is NSOutlineView || found.accessibilityLabel() == "Sidebar" { return found }
            for child in view.subviews { if let found = find(child) { return found } }
            return nil
        }
        guard let window = mainWindow, let view = window.contentView.flatMap(find) else {
            return check("the sidebar has a \(type)", false)
        }
        window.makeFirstResponder(view)
    }

    /// Chooses the sidebar tab beside the one shown.
    func switchTab(_ key: Key) async {
        focusSidebar(NSSegmentedControl.self)
        await press(key)
        await press(.space)
        await pause(300)
    }

    /// The way a person does: the Library tab, past the design system, then
    /// the first component.
    private func pickButton() async -> Bool {
        await switchTab(.right)
        await wait("the library") { window?.all.contains { $0.line == "Heading Components" } == true }
        check("the Library tab alone keeps the screen", model.componentID, is: nil)
        focusSidebar(NSOutlineView.self)
        await press(.down)
        await wait("the design system") { model.libraryItem == .designSystem }
        await press(.down)
        return await wait("the component") { view?.all.contains { $0.role == "Image" && $0.name.hasPrefix("Picture of") } == true }
    }

    func componentView() async {
        group("Component: what VoiceOver finds")
        await open(work.appendingPathComponent("component/mine"))
        await wait("the project") { model.reply?.screen.id == "home" }
        var opened = false
        await checkSaid("the component and where it is used", ["Showing \(starterSystem)", "Showing Button component, used in 4 screens, 1 component, 1 template"]) {
            opened = await pickButton()
        }
        save(window?.outline() ?? "", as: "component-window.txt")
        guard opened, let view else { return }
        save(view.outline(), as: "component.txt")
        checkBasics(view)
        check("reading order", view.reading.map(\.line), are: [
            "Group Button component", "Heading Button, used in 4 screens, 1 component, 1 template", "Button Back to Home",
            "Outline Uses of Button", "StaticText Button itself, components/button.json",
            "Heading Home", "StaticText sign-in, in Home", "StaticText create-account, in Home",
            "Heading Offers", "StaticText Offer, in Offers, Inside Card", "StaticText sign-in, in Offers", "StaticText Wide, in Offers, Hidden at base design",
            "Heading Settings", "StaticText sign-out, in Settings",
            "Heading What's new", "StaticText open-library, in What's new",
            "Heading Card component", "StaticText Action, in Card component, Hidden at kind: plain",
            "Heading Form template", "StaticText primary, in Form template", "StaticText secondary, in Form template",
            "Heading Button, Default, 1 variant, and 4 states", "Image Picture of Button = Default, variant: secondary, Hover, Pressed, Disabled, Focus",
        ])
        check("the canvas behind it can’t be reached", window?.all.contains { $0.name.hasPrefix("Canvas") } == false)
        await screenshots("component")

        group("Component: in another language")
        let picture = { self.view?.all.first { $0.role == "Image" && $0.name == "Picture of Button" }?.frame.width ?? 0 }
        let width = picture()
        model.setViewLocale(testLocale)
        await wait("a longer label") { picture() > width }
        check("the picture follows the language", picture() > width, "\(width) then \(picture())")
        check("the window says which", mainWindow?.subtitle ?? "", is: "Button, Test Language")
        await screenshot("component-language")
        model.setViewLocale(rightToLeftTestLocale)
        await pause(500)
        await screenshot("component-right-to-left")
        model.setViewLocale(nil)
        await wait("the source again") { picture() == width }

        group("Component: large text")
        TextSize.shared.step = .largest
        await pause(500)
        // Its variants need room for their names, so it no longer fits.
        check("Tab reaches a picture that scrolls", await tab(to: "Picture of Button"))
        let top = { self.view?.all.first { $0.role == "Image" && $0.name == "Picture of Button" }?.frame.minY ?? 0 }
        let before = top()
        await press(.down)
        await pause(300)
        await checkSoon("↓ scrolls it", top() < before, "\(before) then \(top())")
        await screenshot("component-large-text")
        TextSize.shared.step = .standard
        await wait("the usual size") { picture() == width }

        group("Component: keyboard")
        check("Tab reaches the list", await tab(to: "Uses of Button"))
        await press(.down)
        await wait("the first use") { self.view?.first("Button", "Open Home") != nil }
        await pause(300)
        await screenshots("component-use")
        await press(.enter)
        await wait("the screen") { model.componentID == nil }
        await checkSoon("Return opens the use on its screen", [model.screenID, model.breakpoint, model.selection], is: ["home", nil, model.selection])
        await checkSoon("with its layer selected", model.selectedNode?.component, is: "button")
        await pause(300)
        await checkSoon("and the keyboard on the canvas", NSApp.keyWindow?.firstResponder is CanvasNSView)

        guard await pickButton() else { return }
        await tab(to: "Uses of Button")
        let wanted = "Wide, in Offers"
        for _ in 0..<12 where self.view?.first("Image", "Picture of Offers")?.state != "Wide is outlined" { await press(.down); await pause(150) }
        await checkSoon("arrows reach \(wanted)", self.view?.first("Image", "Picture of Offers")?.state ?? "", is: "Wide is outlined")
        await press(.enter)
        await wait("the screen") { model.componentID == nil }
        await checkSoon("a use only wider layouts show opens at the first of them", [model.screenID, model.breakpoint, model.selection], is: ["offers", "md", "wide"])

        guard await pickButton() else { return }
        await tab(to: "Uses of Button")
        await checkSaid("the screen it goes back to", ["Showing Offers"]) { await press(.escape) }
        await checkSoon("Escape goes back to the screen", [model.componentID, model.screenID, model.breakpoint], is: [nil, "offers", "md"])

        // Escape leaves the library open, to pick another.
        await switchTab(.left)
        guard await pickButton(), let main = mainWindow else { return }
        let size = main.frame
        main.setFrame(CGRect(origin: size.origin, size: CGSize(width: 1400, height: 800)), display: true)
        await pause(400)
        if let view = self.view { checkBasics(view) }
        await screenshots("component-wide")
        await editingLooks()
        main.setFrame(size, display: true)
        await switchTab(.left)
        check("the Layers tab goes back too", [model.componentID, model.screenID, model.breakpoint], is: [nil, "offers", "md"])
    }

    /// How the component looks in a state, in the inspector.
    private func editingLooks() async {
        func saved(_ path: String...) -> Any? {
            var value = try? JSONSerialization.jsonObject(with: Data(read("component/mine/components/button.json").utf8))
            for key in ["states"] + path { value = (value as? [String: Any])?[key] }
            return value
        }
        let picture = { self.view?.all.first { $0.role == "Image" && $0.name == "Picture of Button" }?.state ?? "" }

        group("Component: editing a state")
        model.inspectorTab = .design
        await wait("the picker") { window?.first("PopUpButton", "State") != nil }
        check("it starts on the normal look", window?.first("PopUpButton", "State")?.state, is: "Normal look")
        check("Tab reaches it", await tab(to: "State"))
        model.componentLook = ComponentLook(name: "focus")
        await wait("the fields") { window?.first("Button", "Outline") != nil }
        await checkSoon("the picture shows it beside the normal look", picture(),
                        is: "Default, Default, Focus, variant: secondary, variant: secondary, Focus")
        check("a size from a token is shown as that", window?.first("Button", "Outline offset")?.state, is: "border.width.focus")
        check("on the layer it changes", model.componentLook?.layer, is: "button")
        if let window { checkBasics(window, in: "a look") }
        await screenshots("component-look")

        check("a number can be changed", model.setLook("opacity", 0.95, of: "button"))
        check("the file has it in the state", saved("focus", "overrides", "button", "opacity") as? Double, is: 0.95)
        await wait("the reset") { window?.first("Button", "Reset Opacity") != nil }
        await checkSaid("Reset takes it back", ["Opacity is as in the normal look"]) { window?.first("Button", "Reset Opacity")?.press() }
        check("and out of the file", saved("focus", "overrides", "button", "opacity") == nil)
        check("but nothing else", saved("focus", "overrides", "button", "outline") != nil)

        model.componentLook?.variant = .init(prop: "variant", option: "secondary")
        check("one variant can differ", model.setLook("outline.color", "{color.accent.default}", of: "button"))
        check("which is saved for it alone", saved("focus", "variants", "variant", "secondary", "button") != nil)
        await pause(300)
        await screenshot("component-look-variant")
        model.undo()
        await checkSoon("undo takes it out", saved("focus", "variants") == nil)

        model.componentLook = ComponentLook(name: "hover", layer: "label")
        await wait("the text’s fields") { window?.first("Button", "Color") != nil }
        check("text that can’t be read is refused", !model.setLook("style.color", "{color.accent.default}", of: "button"))
        await checkSoon("and the inspector says why", window?.all.contains { $0.line.contains("Change not applied") } == true)
        await screenshot("component-look-refused")

        model.componentLook = ComponentLook(name: "selected")
        await checkSoon("a state with no look yet says so", window?.first("PopUpButton", "State")?.state, is: "Selected (no look yet)")
        check("looking writes nothing", saved("selected") == nil)

        group("Component: a state of its own")
        model.stateSheet = .component
        await wait("the sheet") { sheet != nil }
        await pause(400)
        if let sheet { checkBasics(sheet) }
        await type("Being dragged")
        await press(.tab)
        await type("Someone is moving it")
        await press(.enter)
        await wait("the sheet to close") { sheet == nil }
        await checkSoon("Return makes it and shows it", model.componentLook?.name, is: "being-dragged")
        check("with what was typed", saved("being-dragged", "when") as? String, is: "Someone is moving it")
        await checkSaid("removing it is said", ["Removed Being dragged"]) { model.removeLook(of: "button") }
        check("and shows the normal look", model.componentLook, is: nil)

        TextSize.shared.step = .largest
        model.componentLook = ComponentLook(name: "focus")
        await pause(500)
        await screenshot("component-look-large-text")
        TextSize.shared.step = .standard
        model.componentLook = nil
        await pause(300)
    }
}
