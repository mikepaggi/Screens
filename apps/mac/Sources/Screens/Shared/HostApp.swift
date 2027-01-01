import Foundation

/// What the code both apps share needs from the app it is in. The Mac app's is
/// in `MacHost.swift`. It is an enum named `Host`, so each app has exactly one.
///
/// Code in this folder can't use AppKit or UIKit, or anything outside the folder
/// but `Host` and, in `Views`, the text-size helpers each app's `TextSize.swift`
/// has; `apps/mac/check-shared.sh` builds it for iPad to make sure.
@MainActor
protocol HostApp {
    /// The sound for something that can't be done.
    static func beep()
    /// Whether the app is shown in dark mode.
    static var isDark: Bool { get }
    /// Runs `changed` when that may have changed, for as long as the result is kept.
    static func watchAppearance(_ changed: @escaping @MainActor () -> Void) -> AnyObject
    /// Text on the clipboard.
    static var copiedText: String? { get }
    static func copy(_ text: String)
    /// Whether reading the clipboard can ask the person first, so nothing may
    /// read it only to see what is there.
    static var pastingAsks: Bool { get }
    /// The name to put on a comment.
    static var personName: String { get }
    /// Adds a project to the system's list of recent ones.
    static func noteOpened(_ project: URL)
    /// Whether a sheet, a text being typed or a drag has the person's attention.
    static var isInUse: Bool { get }
    /// Whether a screen reader or switches are on, so a note has to wait for the person.
    static var needsUnlimitedTime: Bool { get }
    /// Whether getting around by keyboard is on, so a note has to stay longer.
    static var needsMoreTime: Bool { get }
    /// "this Mac", for words about what is on it.
    static var device: String { get }
    /// Whether it can run `git`. Without it, nothing asks about the project's history.
    static var hasGit: Bool { get }
    /// Runs `work`, which reads the project's files, on whichever thread this is.
    /// The one place for what a system wants around that.
    nonisolated static func read<T>(_ project: URL, _ work: () throws -> T) throws -> T
    /// The same for `work` that writes them, on the main thread.
    static func write<T>(_ project: URL, _ work: () throws -> T) throws -> T
    /// Has the screen reader say something. `DocumentModel.announce` says what
    /// the rest is for.
    static func announce(_ message: String, priority: AnnouncementPriority, follows: Bool, afterSheet: Bool, movesFocus: Bool)
}

enum AnnouncementPriority { case medium, high }
