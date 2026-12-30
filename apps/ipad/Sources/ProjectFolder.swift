import Foundation

/// The folder picked in Files that the project is in, and the permission for it.
/// Everything the app reads goes through here or `Host.read`.
///
/// iPadOS gives permission for the picked folder and what is inside it, and no
/// more. A project whose design system is in a folder beside it therefore needs
/// the folder around both to be picked, and this then finds the project in it.
@MainActor
final class ProjectFolder: ObservableObject {
    /// Whether the picker is open.
    @Published var picking = false
    /// The projects in the picked folder, when there are several.
    @Published var choices: [URL] = []
    /// Why nothing was opened.
    @Published var problem: String?

    /// The picked folder, while the app may read it.
    private var access: URL?
    /// The one the choices are in.
    private var offered: URL?

    private static let bookmarkKey = "projectFolder", insideKey = "projectInFolder"

    /// Opens the last project again. False when there is none.
    func reopen(in model: DocumentModel) -> Bool {
        let defaults = UserDefaults.standard
        guard let data = defaults.data(forKey: Self.bookmarkKey) else { return false }
        var stale = false
        guard let folder = try? URL(resolvingBookmarkData: data, bookmarkDataIsStale: &stale) else {
            problem = "The last project’s folder can’t be found. It may have been moved or deleted."
            return false
        }
        let inside = defaults.string(forKey: Self.insideKey) ?? ""
        open(inside.isEmpty ? folder : folder.appending(path: inside), in: folder, allowed: folder.startAccessingSecurityScopedResource(), model)
        return true
    }

    /// Opens the project that a picked folder is, or the one inside it.
    func pick(_ folder: URL, in model: DocumentModel) {
        let allowed = folder.startAccessingSecurityScopedResource()
        Task {
            let found = await Self.projects(in: folder)
            switch found.count {
            case 0:
                if allowed { folder.stopAccessingSecurityScopedResource() }
                problem = "There is no Screens project in “\(folder.lastPathComponent)”. Choose the folder that has screens.json in it, or the folder around it."
            case 1:
                open(found[0], in: folder, allowed: allowed, model)
            default:
                offered = allowed ? folder : nil
                choices = found
            }
        }
    }

    func choose(_ project: URL, in model: DocumentModel) {
        let folder = offered
        offered = nil
        choices = []
        open(project, in: folder ?? project, allowed: folder != nil, model)
    }

    func cancelChoice() {
        offered?.stopAccessingSecurityScopedResource()
        offered = nil
        choices = []
    }

    private func open(_ project: URL, in folder: URL, allowed: Bool, _ model: DocumentModel) {
        Task {
            model.open(project)
            await model.opening?.value
            guard model.core?.root == project else {
                // It couldn't be read, or another was opened. The model says why.
                if allowed { folder.stopAccessingSecurityScopedResource() }
                return
            }
            access?.stopAccessingSecurityScopedResource()
            access = allowed ? folder : nil
            // A folder that can't be remembered only has to be picked again.
            let defaults = UserDefaults.standard
            defaults.set(try? folder.bookmarkData(), forKey: Self.bookmarkKey)
            defaults.set(project == folder ? "" : project.lastPathComponent, forKey: Self.insideKey)
        }
    }

    /// The folder itself when it is a project, or the projects right inside it.
    nonisolated private static func projects(in folder: URL) async -> [URL] {
        await Task.detached {
            func isProject(_ url: URL) -> Bool { FileManager.default.fileExists(atPath: url.appending(path: "screens.json").path) }
            return (try? Host.read(folder) {
                if isProject(folder) { return [folder] }
                return try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil, options: .skipsHiddenFiles)
                    .map { folder.appending(path: $0.lastPathComponent) }
                    .filter(isProject)
                    .sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
            }) ?? []
        }.value
    }
}
