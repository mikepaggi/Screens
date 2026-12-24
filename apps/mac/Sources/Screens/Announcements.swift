import SwiftUI

/// Has VoiceOver say something that isn't read from the screen, such as what
/// an action did. The only way to send these, so the UI tests hear them all.
///
/// VoiceOver drops a message when another comes right after it, and also when
/// the focus moves. So a message waits a moment for the screen to settle, and
/// one that `follows` another, such as how the checks went, is added to it.
/// One about what a sheet did, which then closes, waits for that with
/// `afterSheet`: VoiceOver says where the focus went, and would drop it. Where
/// something else moves the focus, such as an alert that closes, `movesFocus`.
@MainActor
func postAnnouncement(_ message: String, priority: NSAccessibilityPriorityLevel = .high, follows: Bool = false, afterSheet: Bool = false, movesFocus: Bool = false) {
    Announcer.post(message, priority: priority, follows: follows, afterSheet: afterSheet, movesFocus: movesFocus)
}

@MainActor
enum Announcer {
    /// Whether a message is still to be sent.
    static var isWaiting: Bool { waiting != nil }

    private static var waiting: (message: String, priority: NSAccessibilityPriorityLevel)?
    private static var timer: Task<Void, Never>?

    fileprivate static func post(_ message: String, priority: NSAccessibilityPriorityLevel, follows: Bool, afterSheet: Bool, movesFocus: Bool) {
        if follows, let first = waiting {
            let end = first.message.last.map { ".!?…".contains($0) } ?? false
            waiting?.message = "\(first.message)\(end ? "" : ".") \(message)"
            return
        }
        send()
        // Too late to be added, it shouldn't cut off what it follows.
        waiting = (message, follows ? .medium : priority)
        // Longer while the app is busy, such as opening a sheet: this runs after that.
        let closing = afterSheet && hasSheet
        timer = Task {
            try? await Task.sleep(for: .milliseconds(100))
            if closing {
                // It may stay open after all, so not for ever.
                for _ in 0..<60 where hasSheet && !Task.isCancelled { try? await Task.sleep(for: .milliseconds(50)) }
            }
            // VoiceOver says what closed, and what has the focus now.
            if closing || movesFocus { try? await Task.sleep(for: .milliseconds(600)) }
            if !Task.isCancelled { send() }
        }
    }

    private static var hasSheet: Bool { NSApp.windows.contains { $0.attachedSheet != nil } }

    private static func send() {
        timer?.cancel()
        guard let (message, priority) = waiting else { return }
        waiting = nil
        UITests.heard(message)
        NSAccessibility.post(
            element: NSApp.mainWindow as Any,
            notification: .announcementRequested,
            userInfo: [.announcement: message, .priority: priority.rawValue]
        )
    }
}

extension View {
    /// Makes a list row one text to VoiceOver: its name, then details such as
    /// "level 2" or "expanded". They are one label because VoiceOver reads only
    /// the value of a text that has both, and would leave out the name.
    func spokenRow(_ name: String, _ details: String?...) -> some View {
        accessibilityElement(children: .ignore)
            // Without a role of its own, VoiceOver can't say what the row is.
            .accessibilityAddTraits(.isStaticText)
            .accessibilityLabel(([name] + details.compactMap { $0 }.filter { !$0.isEmpty }).joined(separator: ", "))
            // Without a value, the label is given as one.
            .accessibilityValue("")
    }
}

extension View {
    /// What VoiceOver calls a sheet. Without it, that is the example in its
    /// first field.
    func sheetName(_ name: String) -> some View { background(SheetName(name: name)) }
}

private struct SheetName: NSViewRepresentable {
    let name: String

    final class Finder: NSView {
        var name = "" { didSet { apply() } }
        override func viewDidMoveToWindow() { apply() }
        private func apply() {
            window?.setAccessibilityLabel(name)
            window?.setAccessibilityTitle(name)
        }
    }

    func makeNSView(context: Context) -> Finder { Finder() }
    func updateNSView(_ view: Finder, context: Context) { view.name = name }
}
