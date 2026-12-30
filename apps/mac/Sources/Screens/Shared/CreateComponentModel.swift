import Foundation

extension DocumentModel {
    /// Turns a layer into a new component, with an instance in its place.
    /// Texts inside become props. Returns whether it was made.
    @discardableResult
    func createComponent(from id: String, componentID: String, name: String) -> Bool {
        guard let core, var request = command("create_component", ["node": id, "id": componentID, "name": name]) else {
            return false
        }
        // Every state shares the layers.
        request["state"] = nil
        do {
            try core.call(request)
            refreshProject()
            reload()
            selection = id
            announce("Created component \(name)", afterSheet: true)
            return true
        } catch {
            report(error, "Couldn’t create the component")
            return false
        }
    }
}
