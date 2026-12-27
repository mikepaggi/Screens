import AppKit

/// An image whose file and name come from a token, in the multi-brand example.
extension UITests {
    func images() async {
        group("Images: from a token")
        await open(work.appendingPathComponent("images/mine"))
        await wait("the project") { model.reply?.screen.id == "rooms" }
        model.inspectorTab = .design
        model.selection = "logo"
        await wait("the logo’s file") { window?.first("Button", "File") != nil }
        guard let file = window?.first("Button", "File") else { return check("the inspector has the file", false) }
        check("the file is a token, by name", file.state, is: "image.logo")
        if let window { checkBasics(window) }
        await screenshots("image")

        file.press()
        await wait("the tokens") { front?.all.contains { $0.name.hasPrefix("image.logo") } == true }
        let names = front?.all.map(\.name) ?? []
        check("each token says which file it is", names.contains { $0 == "image.logo, assets/logos/harbor-on-light.png" })
        check("an image can't be left without one", names.contains("None") == false)
        if let front { checkBasics(front, in: "image tokens") }
        await press(.escape)
        await wait("the popover closing") { front?.role != "Popover" }

        model.inspectorTab = .accessibility
        await wait("the label") { window?.first("TextField", "Label") != nil }
        check("the token's name is what VoiceOver reads", model.selectedNode?.a11y.label, is: "Harbor")
        model.selection = nil
        await motion()
    }

    /// A Lottie animation: pausing it, how it plays, and Reduce Motion.
    private func motion() async {
        group("Images: one that moves")
        model.inspectorTab = .design
        model.screenID = "loading"
        await wait("the animation") { model.reply?.screen.id == "loading" && window?.first("Button", "Pause Motion") != nil }
        check("it plays when its screen opens", window?.first("Button", "Pause Motion") != nil)
        fillMenu("View")
        await checkSaid("pausing", ["Motion paused"]) { await press(.text("p"), [.command, .option]) }
        await wait("the pause") { window?.first("Button", "Play Motion") != nil }
        check("Option-Cmd-P pauses it", window?.first("Button", "Play Motion") != nil)

        model.selection = "moving"
        await wait("Playback") { window?.first("TextField", "Still frame, in seconds") != nil }
        check("the still frame is halfway", window?.first("TextField", "Still frame, in seconds")?.state, is: "1")
        if let window { checkBasics(window, in: "an image that moves") }
        await screenshots("motion")

        await checkSaid("playing", ["Motion playing"]) { window?.first("Button", "Play Motion")?.press() }
        await wait("it playing") { window?.first("Button", "Pause Motion") != nil }
        check("the button plays it again", window?.first("Button", "Pause Motion") != nil)
        DisplaySettings.use(.reduceMotion)
        await wait("it stopping") { window?.first("Button", "Play Motion") != nil }
        check("Reduce Motion stops it", window?.first("Button", "Play Motion") != nil)
        DisplaySettings.use(nil)
        await wait("it going on") { window?.first("Button", "Pause Motion") != nil }

        model.set("playback.loop", false, on: "moving")
        await wait("its end") { window?.first("Button", "Play Motion") != nil }
        check("without Loop it stops at its end", window?.first("Button", "Play Motion") != nil)

        model.selection = nil
        model.screenID = "rooms"
        await wait("no animation") { model.reply?.screen.id == "rooms" && window?.first("Button", "Play Motion") == nil }
        check("a screen where nothing moves has no button", window?.first("Button", "Play Motion") == nil && window?.first("Button", "Pause Motion") == nil)
    }
}
