import AppKit

/// The Connect an Agent sheet: each agent's setup for the open project, and
/// copying it. It never runs or writes one.
extension UITests {
    private var lines: [String] { sheet?.all.map(\.line) ?? [] }
    private func says(_ text: String) -> Bool { lines.contains { $0.contains(text) } }
    private var copied: String { NSPasteboard.general.string(forType: .string) ?? "" }

    /// Shows another agent, without going through the menu each time.
    private func pick(_ agent: String, shows text: String) async {
        UserDefaults.standard.set(agent, forKey: "connectAgent")
        await checkSoon("\(agent) shows its setup", says(text), lines.joined(separator: "\n"))
    }

    func connectAgent() async {
        // The person's own clipboard comes back at the end.
        let clipboard = (NSPasteboard.general.pasteboardItems ?? []).map { item in
            let copy = NSPasteboardItem()
            for type in item.types { if let data = item.data(forType: type) { copy.setData(data, forType: type) } }
            return copy
        }
        defer {
            NSPasteboard.general.clearContents()
            NSPasteboard.general.writeObjects(clipboard)
            UserDefaults.standard.removeObject(forKey: "connectAgent")
        }
        await open(work.appendingPathComponent("platform/mine"))
        let project = model.core?.root.path ?? ""
        let before = git("platform/mine", "status", "--porcelain")

        group("Connect an Agent")
        await wait("the menu item") {
            fillMenu("File")
            return connectItem?.isEnabled == true
        }
        if let item = connectItem, let menu = item.menu { menu.performActionForItem(at: menu.index(of: item)) }
        await wait("the sheet") { sheet?.first("Button", "Copy Command") != nil }
        check("it starts with the first agent", sheet?.first("PopUpButton", "Agent")?.state, is: "Claude Code")
        check("the command has the project’s path", lines.contains { $0.contains("claude mcp add screens") && $0.contains(project) }, lines.joined(separator: "\n"))
        check("an agent without a team setup doesn’t offer one", sheet?.first("CheckBox", "Setup for a team to commit") == nil)
        check("its documentation is linked", sheet?.first("Link", "What to Expect") != nil || sheet?.first("Button", "What to Expect") != nil, lines.joined(separator: "\n"))
        if let sheet {
            checkBasics(sheet, in: "command")
            save(sheet.outline(), as: "connect-agent.txt")
        }
        await screenshots("connect-agent")
        await tab(to: "Copy Command")
        await checkSaid("that it copied the command", ["Copied the command"]) { await press(.space) }
        check("Space copies exactly what is shown", lines.contains("StaticText = \(copied)") && copied.hasPrefix("claude mcp add"), copied)
        await checkSoon("and says so on the screen", says("Copied"))
        await screenshot("connect-agent-copied")

        await tab(to: "Agent")
        await press(.space)
        await pause(300)
        await press(.down)
        await press(.enter)
        await checkSoon("the keys pick another agent", says("codex mcp add screens"), lines.joined(separator: "\n"))
        await pick("vscode", shows: "~/.copilot/mcp-config.json")
        check("what was copied before isn’t this", !says("Copied"))
        sheet?.first("CheckBox", "Setup for a team to commit")?.press()
        await checkSoon("the team’s file is in the repository", says("\(project)/.mcp.json"), lines.joined(separator: "\n"))
        if let sheet {
            checkBasics(sheet, in: "team")
            save(sheet.outline(), as: "connect-agent-team.txt")
        }
        await screenshots("connect-agent-team")
        await largeText("connect-agent-team")
        await tab(to: "Copy JSON")
        await checkSaid("that it copied the JSON", ["Copied the JSON"]) { await press(.space) }
        let json = try? JSONSerialization.jsonObject(with: Data(copied.utf8)) as? [String: Any]
        check("the JSON is whole", json?["mcpServers"] != nil, copied)

        await pick("grok", shows: "grok mcp add screens")
        check("an agent with two parts can copy each", sheet?.first("Button", "Copy JSON") != nil && sheet?.first("Button", "Copy Command") != nil)
        await screenshot("connect-agent-two")
        await checkTabRounds(in: "connect-agent")
        await press(.escape)
        await wait("the sheet closing") { sheet == nil && NSApp.keyWindow === mainWindow }
        check("nothing was written", git("platform/mine", "status", "--porcelain"), is: before)
    }

    private var connectItem: NSMenuItem? {
        NSApp.mainMenu?.items.first { $0.title == "File" }?.submenu?.items.first { $0.title == "Connect an Agent…" }
    }
}
