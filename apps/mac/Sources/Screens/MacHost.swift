import AppKit
import SwiftUI
import UniformTypeIdentifiers

/// What the shared code needs from the Mac app; see `Shared/HostApp.swift`.
enum Host: HostApp {
    static func beep() { NSSound.beep() }

    static var isDark: Bool { NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua }

    static func watchAppearance(_ changed: @escaping @MainActor () -> Void) -> AnyObject {
        NSApp.observe(\.effectiveAppearance) { _, _ in
            Task { @MainActor in changed() }
        }
    }

    static var copiedText: String? { NSPasteboard.general.string(forType: .string) }
    static let pastingAsks = false

    static func copy(_ text: String) {
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
    }

    static var personName: String { NSFullUserName() }

    static func noteOpened(_ project: URL) { NSDocumentController.shared.noteNewRecentDocumentURL(project) }

    static var isInUse: Bool {
        NSApp.windows.contains { $0.attachedSheet != nil }
            || NSApp.keyWindow?.firstResponder is NSText || NSEvent.pressedMouseButtons != 0
    }

    static var needsUnlimitedTime: Bool {
        NSWorkspace.shared.isVoiceOverEnabled || NSWorkspace.shared.isSwitchControlEnabled
    }

    static var needsMoreTime: Bool { NSApp.isFullKeyboardAccessEnabled }

    static let device = "this Mac"
    static var hasGit: Bool { true }

    nonisolated static func read<T>(_ project: URL, _ work: () throws -> T) throws -> T { try work() }
    static func write<T>(_ project: URL, _ work: () throws -> T) throws -> T { try work() }

    static func announce(_ message: String, priority: AnnouncementPriority, follows: Bool, afterSheet: Bool, movesFocus: Bool) {
        postAnnouncement(message, priority: priority == .high ? .high : .medium, follows: follows, afterSheet: afterSheet, movesFocus: movesFocus)
    }
}

// MARK: - Choosing files and folders

extension DocumentModel {
    /// File > Open Project (Cmd-O).
    func openPanel() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.message = "Choose a Screens project folder (it contains screens.json)"
        panel.prompt = "Open"
        if panel.runModal() == .OK, let url = panel.url { open(url) }
    }

    /// File > Attach Design System, and Locate for one that is gone: asks for
    /// the folder, then shows what using it would do.
    func chooseLibrary() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.message = "Choose a design system’s folder (it contains tokens or components)"
        panel.prompt = "Choose"
        panel.directoryURL = core?.root.deletingLastPathComponent()
        if panel.runModal() == .OK, let url = panel.url { attachingLibrary = AttachLibrary(self, folder: url) }
    }

    func importSVGPanel() {
        let panel = NSOpenPanel()
        panel.allowedContentTypes = [.svg]
        panel.message = "Choose an SVG file to add as layers"
        panel.prompt = "Import"
        if panel.runModal() == .OK, let url = panel.url { importSVG(from: url) }
    }

    func exportSVGPanel(_ node: String? = nil) {
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.svg]
        panel.nameFieldStringValue = "\(node ?? screenID ?? "screen").svg"
        if panel.runModal() == .OK, let url = panel.url, exportSVG(node, to: url) { announce("Exported \(url.lastPathComponent)") }
    }
}

extension NewProject {
    func choosePanel() {
        let panel = Self.panel("Choose the folder your app is in, or any folder if there is no app yet", prompt: "Look Here")
        if panel.runModal() == .OK, let url = panel.url { look(in: url) }
    }

    func chooseParent() {
        let panel = Self.panel("Choose where to put the project’s folder", prompt: "Choose")
        panel.directoryURL = URL(fileURLWithPath: folder).deletingLastPathComponent()
        if panel.runModal() == .OK, let url = panel.url { put(in: url) }
    }

    private static func panel(_ message: String, prompt: String) -> NSOpenPanel {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.message = message
        panel.prompt = prompt
        return panel
    }
}
