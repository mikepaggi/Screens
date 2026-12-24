import AppKit

/// Has VoiceOver say something that isn't read from the screen, such as what
/// an action did. The only place that sends these, so the UI tests hear them all.
@MainActor
func postAnnouncement(_ message: String, priority: NSAccessibilityPriorityLevel = .high) {
    UITests.heard(message)
    NSAccessibility.post(
        element: NSApp.mainWindow as Any,
        notification: .announcementRequested,
        userInfo: [.announcement: message, .priority: priority.rawValue]
    )
}
