import Foundation

/// What the code both apps share needs from the app it is in. The Mac app's is
/// in `MacHost.swift`. It is an enum named `Host`, so each app has exactly one.
///
/// Code in this folder can't use AppKit or UIKit, or anything outside the
/// folder but `Host`; `apps/mac/check-shared.sh` builds it for iPad to make sure.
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
    /// A section note's Markdown as words.
    static func spoken(note: String) -> String
    /// Has the screen reader say something. `DocumentModel.announce` says what
    /// the rest is for.
    static func announce(_ message: String, priority: AnnouncementPriority, follows: Bool, afterSheet: Bool, movesFocus: Bool)
}

enum AnnouncementPriority { case medium, high }
