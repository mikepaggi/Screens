import AppKit

/// Filling a component's slots (`Slots.swift`) from the layers panel, the
/// keyboard and the canvas.
extension UITests {
    func slots() async {
        group("Slots: in the layers panel")
        await open(work.appendingPathComponent("slots/mine"))
        model.screenID = "panels"
        await wait("the screen") { model.reply?.screen.id == "panels" }
        let slots = { (self.model.reply?.screen.node("panel")?.listedChildren ?? []).map(\.displayName) }
        check("an instance lists its slots", slots(), are: ["body slot", "actions slot"])
        model.selection = "panel"
        await wait("the rows") { window?.all.contains { $0.line.contains("body slot") } == true }
        await pause(400)
        save(window?.outline() ?? "", as: "slots-window.txt")
        let spoken = { (name: String) in self.window?.all.map(\.line).first { $0.contains(name) } ?? "no row" }
        check("an empty slot says so", spoken("body slot, level").contains("empty"), spoken("body slot, level"))
        check("so does one with the component's own content", spoken("actions slot, level").contains("default content"), spoken("actions slot, level"))
        check("the canvas offers the empty one beside its instance", window?.first("Button", "Empty body slot, in Offer") != nil)
        check("the design doesn't mention it", model.reply?.readingOrder.contains { $0.name.contains("slot") } == false)
        if let window { checkBasics(window) }
        await screenshots("slots-instance")
        await checkCanvasText("slots")

        group("Slots: keyboard")
        await checkSaid("that the slot is empty", ["Selected body slot, empty, in Offer"]) {
            window?.first("Button", "Empty body slot, in Offer")?.press()
        }
        await checkSoon("pressing it selects the slot", model.selection, is: "panel/body")
        check("the instance's slots stay outlined", model.slotMarks().map { $0.label ?? "" }, are: ["body, empty", "actions"])
        await wait("the inspector") { window?.all.contains { $0.line.contains("What the panel is about") } == true }
        await screenshots("slots-empty")
        check("a slot itself can't be deleted", LayerAction.delete.isEnabled(model, on: model.selection) == false)

        // Paste goes in it.
        model.copyLayer("note")
        await checkSaid("what was pasted", ["Selected A note, text, in body slot", "Pasted “A note”"]) { model.paste(near: "panel/body") }
        let pasted = model.selection ?? ""
        check("a pasted layer is in the slot", [model.parents[pasted], model.sources[pasted]?["slot"]?.string], is: ["panel/body", "body"])
        check("where it is, for VoiceOver", model.nesting(of: pasted), is: "Level 4, in body slot")
        await pause(400)
        await screenshots("slots-filled")

        // Move Into Frame Above, from after the instance, takes its last slot
        // and then the one before; Move Out of Frame leaves the instance.
        model.selection = "note"
        LayerAction.moveIntoFrameAbove.perform(model, on: "note")
        check("into the last slot", model.parents["note"], is: "panel/actions")
        check("which replaces the default content", model.reply?.screen.node("panel/ok") == nil)
        LayerAction.moveIntoFrameAbove.perform(model, on: "note")
        check("then the slot before", model.parents["note"], is: "panel/body")
        check("after what is there", model.layers(in: model.slots["panel/body"]!), are: [pasted, "note"])
        check("and the default content is back", model.reply?.screen.node("panel/ok") != nil)
        LayerAction.sendToBack.perform(model, on: "note")
        check("layers reorder in a slot", model.layers(in: model.slots["panel/body"]!), are: ["note", pasted])
        LayerAction.duplicate.perform(model, on: "note")
        check("a copy goes beside it", model.parents[model.selection ?? ""], is: "panel/body")
        model.undo()
        LayerAction.moveOutOfFrame.perform(model, on: "note")
        check("out of the slot, after the instance", [model.parents["note"], model.sources["note"]?["slot"]?.string], is: ["stack", nil])
        check("in its place", model.sources["stack"]?["children"]?.array?.compactMap { $0["id"]?.string } ?? [], are: ["heading", "panel", "note", "save"])

        group("Slots: dragging")
        // The rows: stack, heading, Offer, body slot, the pasted layer, actions slot, note, save.
        let depths = [0, 1, 1, 2, 3, 2, 1, 1]
        let parents: [String?] = [nil, "stack", "stack", "panel", "panel/body", "panel", "stack", "stack"]
        let rows: [String?] = [nil, nil, nil, "panel/body", nil, "panel/actions", nil, nil]
        let target = { (to: Int) -> String in
            Sidebar.slotTarget(to: to, depths: depths, parents: parents, slots: rows).map { "\($0.frame) \($0.place.map(String.init) ?? "end")" } ?? "none"
        }
        check("dropped in the rows", (1...8).map(target), are: [
            "none", "none", "panel/body 0", "none", "panel/body end", "panel/actions end", "none", "none",
        ])
        let area = model.reply?.screen.node("panel/actions")?.dropArea ?? .zero
        let middle = CGPoint(x: area.midX, y: area.midY)
        check("the canvas finds a slot under the pointer", model.reply?.screen.frame(at: middle)?.id, is: "panel/actions")
        check("but not one of the layer that is dragged", model.reply?.screen.frame(at: middle, moving: "panel")?.id, is: "stack")
        model.moveInto("save", frame: "panel/actions", place: 0, "Moved")
        check("a layer dropped there is in it", model.sources["save"]?["slot"]?.string, is: "actions")
        model.selection = "save"
        check("beside a layer in one, the others are outlined without names", model.slotMarks().map { "\($0.name) \($0.label ?? "-")" }, are: ["body -"])
        await pause(400)
        if let window { checkBasics(window) }
        await screenshots("slots-layer")
        model.selection = nil
        model.componentID = "panel"
        await pause(600)
        await screenshot("slots-component")
        model.componentID = nil
    }
}
