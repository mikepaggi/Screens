import AppKit

/// An image whose file and name come from a token, in the multi-brand example.
extension UITests {
    func images() async {
        group("Images: from a token")
        model.open(work.appendingPathComponent("images/mine"))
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
    }
}
