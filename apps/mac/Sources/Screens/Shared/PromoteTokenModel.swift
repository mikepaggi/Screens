import Foundation

extension DocumentModel {
    /// Turns a layer's raw color or size into a new design token and points
    /// the field at it, as one undo step over the screen and the token file.
    /// Returns why it failed, or nil once the token is saved.
    func promoteToToken(_ field: String, on node: String, token: String) -> String? {
        guard let core, let request = command("promote_to_token", ["node": node, "field": field, "token": token]) else {
            return "No screen is open"
        }
        do {
            try core.save(request)
            loadTokens()
            reload()
            announce("Created token \(tokenName(token))")
            return nil
        } catch {
            reload()
            return error.localizedDescription
        }
    }
}
