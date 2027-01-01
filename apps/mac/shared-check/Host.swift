import Foundation

/// Stands in for an app's `Host`, for `check-shared.sh`.
enum Host: HostApp {
    static func beep() {}
    static let isDark = false
    static func watchAppearance(_ changed: @escaping @MainActor () -> Void) -> AnyObject { NSObject() }
    static let copiedText: String? = nil
    static func copy(_ text: String) {}
    static let pastingAsks = false
    static let personName = ""
    static func noteOpened(_ project: URL) {}
    static let isInUse = false
    static let needsUnlimitedTime = false
    static let needsMoreTime = false
    static let device = "this iPad"
    static let hasGit = false
    nonisolated static func read<T>(_ project: URL, _ work: () throws -> T) throws -> T { try work() }
    static func write<T>(_ project: URL, _ work: () throws -> T) throws -> T { try work() }
    static func announce(_ message: String, priority: AnnouncementPriority, follows: Bool, afterSheet: Bool, movesFocus: Bool) {}
}
