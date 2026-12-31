import Accessibility
import UIKit

/// What the shared code needs from the iPad app; see `Shared/HostApp.swift` in
/// the Mac app's sources.
enum Host: HostApp {
    /// iPadOS has no alert sound for apps to play.
    static func beep() {}

    /// Kept by `ContentView`, which SwiftUI tells about it.
    static var isDark = false {
        didSet { if isDark != oldValue { watchers.allObjects.forEach { $0.changed() } } }
    }
    private static let watchers = NSHashTable<Watcher>.weakObjects()

    private final class Watcher: NSObject {
        let changed: @MainActor () -> Void
        init(_ changed: @escaping @MainActor () -> Void) { self.changed = changed }
    }

    static func watchAppearance(_ changed: @escaping @MainActor () -> Void) -> AnyObject {
        let watcher = Watcher(changed)
        watchers.add(watcher)
        return watcher
    }

    static var copiedText: String? { UIPasteboard.general.string }
    static func copy(_ text: String) { UIPasteboard.general.string = text }
    /// When it was copied in another app.
    static let pastingAsks = true

    /// Asked for with the first comment.
    static var personName: String { PersonName.saved }
    /// The app opens the last project again by itself; see `ProjectFolder`.
    static func noteOpened(_ project: URL) {}

    static let isInUse = false
    static var needsUnlimitedTime: Bool { UIAccessibility.isVoiceOverRunning || UIAccessibility.isSwitchControlRunning }
    /// There is no way to ask about Full Keyboard Access.
    static let needsMoreTime = true

    static let device = "this iPad"
    static let hasGit = false

    /// Tells the app that owns the folder, such as iCloud Drive, so that it can
    /// finish writing a file or download it first.
    nonisolated static func read<T>(_ project: URL, _ work: () throws -> T) throws -> T {
        var refused: NSError?, result: Result<T, Error>?
        coordinator().coordinate(readingItemAt: project, options: [], error: &refused) { _ in result = Result(catching: work) }
        if let refused { throw refused }
        return try result!.get()
    }

    /// Merging, as the screen's file is read again and gets the comment added.
    static func write<T>(_ project: URL, _ work: () throws -> T) throws -> T {
        var refused: NSError?, result: Result<T, Error>?
        coordinator().coordinate(writingItemAt: project, options: .forMerging, error: &refused) { _ in result = Result(catching: work) }
        if let refused { throw refused }
        return try result!.get()
    }

    /// With one purpose, so that a comment never waits for this app's own reading.
    nonisolated private static func coordinator() -> NSFileCoordinator {
        let coordinator = NSFileCoordinator()
        coordinator.purposeIdentifier = "io.github.mikepaggi.Screens.iPad"
        return coordinator
    }

    static func announce(_ message: String, priority: AnnouncementPriority, follows: Bool, afterSheet: Bool, movesFocus: Bool) {
        var text = AttributedString(message)
        text.accessibilitySpeechAnnouncementPriority = priority == .high && !follows ? .high : .default
        // One about something that also moves the focus would be cut off by it.
        DispatchQueue.main.asyncAfter(deadline: .now() + (afterSheet || movesFocus ? 0.7 : 0.1)) {
            AccessibilityNotification.Announcement(text).post()
        }
    }
}
