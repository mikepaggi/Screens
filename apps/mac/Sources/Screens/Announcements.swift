import SwiftUI

/// Has VoiceOver say something that isn't read from the screen, such as what
/// an action did. The only way to send these, so the UI tests hear them all.
///
/// VoiceOver drops a message when another comes right after it, and also when
/// the focus moves. So a message waits a moment for the screen to settle, and
/// one that `follows` another, such as how the checks went, is added to it.
@MainActor
func postAnnouncement(_ message: String, priority: NSAccessibilityPriorityLevel = .high, follows: Bool = false) {
    Announcer.post(message, priority: priority, follows: follows)
}

@MainActor
enum Announcer {
    /// Whether a message is still to be sent.
    static var isWaiting: Bool { waiting != nil }

    private static var waiting: (message: String, priority: NSAccessibilityPriorityLevel)?
    private static var timer: Task<Void, Never>?

    fileprivate static func post(_ message: String, priority: NSAccessibilityPriorityLevel, follows: Bool) {
        if follows, let first = waiting {
            let end = first.message.last.map { ".!?…".contains($0) } ?? false
            waiting?.message = "\(first.message)\(end ? "" : ".") \(message)"
            return
        }
        send()
        // Too late to be added, it shouldn't cut off what it follows.
        waiting = (message, follows ? .medium : priority)
        // Longer while the app is busy, such as opening a sheet: this runs after that.
        timer = Task {
            try? await Task.sleep(for: .milliseconds(100))
            if !Task.isCancelled { send() }
        }
    }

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
