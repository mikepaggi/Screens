import Foundation

/// A template a new screen can start from, from the core's `templates`.
struct TemplateInfo: Decodable, Identifiable, Hashable {
    let id: String
    let name: String
    let description: String?
    let width: Double
    let height: Double
}

private struct TemplatesReply: Decodable { let templates: [TemplateInfo] }

/// A size a new screen can be made for.
struct ScreenType: Identifiable, Hashable {
    let name: String
    let width: Double
    let height: Double
    var id: String { name }

    static let devices = [
        ScreenType(name: "Phone", width: 390, height: 844),
        ScreenType(name: "Tablet", width: 820, height: 1180),
        ScreenType(name: "Desktop", width: 1440, height: 1024),
    ]
}

extension DocumentModel {
    var templates: [TemplateInfo] {
        (try? core?.call(["cmd": "templates"], as: TemplatesReply.self))?.templates ?? []
    }

    /// Makes a screen from a template and opens it. Returns whether it was made.
    @discardableResult
    func newScreen(id: String, name: String, template: String, size: ScreenType) -> Bool {
        guard let core else { return false }
        do {
            try core.save(["cmd": "new_screen", "id": id, "name": name, "template": template,
                           "width": size.width, "height": size.height])
            refreshProject()
            screenID = id
            announce("Created \(name)", afterSheet: true)
            return true
        } catch {
            report(error, "Couldn’t create the screen")
            return false
        }
    }
}
