import CScreens
import Foundation

/// An open project. Everything but `init` runs on `queue`, as the core's handle
/// is for one thread at a time.
final class Project: @unchecked Sendable {
    let handle: OpaquePointer
    let folder: URL
    let queue: DispatchQueue

    init(_ folder: URL, on queue: DispatchQueue) throws {
        var error: UnsafeMutablePointer<CChar>?
        guard let handle = screens_open(folder.path, &error) else {
            defer { screens_string_free(error) }
            throw Failure(error.map { String(cString: $0) } ?? "The project could not be opened")
        }
        (self.handle, self.folder, self.queue) = (handle, folder, queue)
    }

    deinit { screens_close(handle) }

    func call(_ request: [String: Any]) -> [String: Any] {
        let text = String(decoding: try! JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        let reply = screens_call(handle, text)!
        defer { screens_string_free(reply) }
        let json = try? JSONSerialization.jsonObject(with: Data(String(cString: reply).utf8))
        return json as? [String: Any] ?? ["ok": false, "error": "The reply is not JSON"]
    }
}

struct Failure: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}
