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
        main.setFrame(size, display: true)
        await switchTab(.left)
        check("so does the Layers tab", [model.componentID, model.screenID, model.breakpoint], is: [nil, "offers", "md"])
    }
}
