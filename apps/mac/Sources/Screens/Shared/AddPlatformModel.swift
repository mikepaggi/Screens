import Combine
import Foundation

/// What a platform would change in the project; `PlatformPlan` in the core.
struct PlatformPlan: Decodable {
    let label: String
    let changes: [Change]
    let notes: [String]
    let problems: [File]

    struct Change: Decodable, Identifiable {
        let id: String
        let message: String
        let included: Bool
    }

    /// The problems the changes bring to one screen or component.
    struct File: Decodable, Identifiable {
        let file: String
        let name: String
        let diagnostics: [Diagnostic]
        var id: String { file }
    }

    var included: [String] { changes.filter(\.included).map(\.id) }

    /// The plan in a sentence or two, for VoiceOver.
    var summary: String {
        guard !changes.isEmpty else { return nothing }
        let count = included.count
        let what = count == 1 ? "1 change" : "\(count) changes"
        return problems.isEmpty ? what : "\(what). New warnings in \(problems.map(\.name).formatted())"
    }

    var nothing: String { "Nothing needs to change for \(label)." }
}

/// A platform being added. The core works out the changes each time one is
/// left out or put back. Nothing is written before `add`.
@MainActor
final class AddPlatform: ObservableObject, Identifiable {
    @Published private(set) var platform: Platform?
    @Published private(set) var plan: PlatformPlan?
    private let model: DocumentModel

    init(_ model: DocumentModel) { self.model = model }

    func choose(_ new: Platform?) {
        guard let new, new != platform else { return }
        platform = new
        look()
    }

    func include(_ change: PlatformPlan.Change, _ on: Bool) {
        guard let plan else { return }
        look(changes: plan.changes.filter { $0.id == change.id ? on : $0.included }.map(\.id))
    }

    /// Shows what would change, with only the `changes` given, or all of them.
    private func look(changes: [String]? = nil) {
        guard let core = model.core, let platform else { return }
        do {
            let plan = try core.call(request("plan_platform", platform, changes), as: PlatformPlan.self)
            self.plan = plan
            model.announce(plan.summary)
        } catch {
            plan = nil
            model.report(error, "Couldn’t look at \(platform.label)")
        }
    }

    /// Makes the changes, as one undo step. Returns whether that worked.
    func add() -> Bool {
        guard let core = model.core, let platform, let plan else { return false }
        do {
            try core.call(request("add_platform", platform, plan.included))
            model.refreshProject()
            model.reload()
            model.announce("Added \(platform.label)", afterSheet: true)
            return true
        } catch {
            model.report(error, "Couldn’t add \(platform.label)")
            return false
        }
    }

    private func request(_ command: String, _ platform: Platform, _ changes: [String]?) -> [String: Any] {
        var request: [String: Any] = ["cmd": command, "platform": platform.rawValue]
        if let changes { request["changes"] = changes }
        return request
    }
}
