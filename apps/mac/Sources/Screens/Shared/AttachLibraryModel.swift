import Combine
import Foundation

/// What attaching or detaching a library would do; `LibraryPlan` in the core.
struct LibraryPlan: Decodable {
    /// The folder to attach, from the project's. Nil to detach.
    let path: String?
    /// The one in use now.
    let replaces: String?
    let tokens: Int
    let components: [String]
    let collections: [String]
    let overrides: [String]
    /// The errors the project doesn't have now.
    let problems: [Diagnostic]
}

/// A design system in another folder being attached, or the one in use being
/// detached. Nothing is written before `apply`.
@MainActor
final class AttachLibrary: ObservableObject, Identifiable {
    let plan: LibraryPlan
    private let model: DocumentModel
    /// Nil to detach.
    private let folder: URL?

    /// Nil when the folder can't be used, which the person is told.
    init?(_ model: DocumentModel, folder: URL?) {
        guard let core = model.core else { return nil }
        self.model = model
        self.folder = folder
        do {
            plan = try core.call(["cmd": "plan_library", "path": folder?.path as Any? ?? NSNull()], as: LibraryPlan.self)
        } catch {
            model.report(error, folder == nil ? "Couldn’t detach the design system" : "Couldn’t attach “\(folder?.lastPathComponent ?? "")”")
            return nil
        }
    }

    var detaches: Bool { folder == nil }
    var title: String { detaches ? "Detach Design System" : "Attach Design System" }
    var action: String { (detaches ? "Detach" : "Attach") + (plan.problems.isEmpty ? "" : " Anyway") }
    /// The folder this is about.
    var path: String { (detaches ? plan.replaces : plan.path) ?? "" }

    /// Changes `screens.json`, as one undo step. Returns whether that worked.
    func apply() -> Bool {
        guard let core = model.core else { return false }
        // The sheet has listed the errors, and its button says that it goes ahead.
        var request: [String: Any] = ["cmd": detaches ? "detach_library" : "attach_library", "force": !plan.problems.isEmpty]
        if let folder { request["path"] = folder.path }
        do {
            try core.call(request)
            model.refreshProject()
            model.reload()
            model.announce("\(detaches ? "Detached" : "Attached") \(path)", afterSheet: true)
            return true
        } catch {
            model.report(error, detaches ? "Couldn’t detach the design system" : "Couldn’t attach the design system")
            return false
        }
    }
}

extension DocumentModel {
    func detachLibrary() { attachingLibrary = AttachLibrary(self, folder: nil) }
}
