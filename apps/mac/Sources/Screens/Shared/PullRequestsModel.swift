import Foundation

struct DoneReply: Decodable {}

extension DocumentModel {
    func openPulls() {
        showingGit = false
        showingPulls = true
        gitChecks.start()
    }
}
