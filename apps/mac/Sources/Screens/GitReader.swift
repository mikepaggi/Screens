import CScreens
import Foundation
import os

/// Compares the project with its history in the background, so the window never
/// waits for git: `git_compare`, `git_render`, `git_diff` and `git_screens`. It
/// has a session of its own, which keeps the last commit it read, and picks up
/// what changed on disk before each command. Commands run one at a time.
final class GitReader: @unchecked Sendable {
    private let root: URL
    private let queue: DispatchQueue
    /// Only used on `queue`.
    private var handle: OpaquePointer?

    init(_ root: URL) {
        self.root = root
        queue = DispatchQueue(label: "git reader \(root.path)", qos: .userInitiated)
    }

    deinit { if let handle { screens_close(handle) } }

    /// Runs a command, unless the task that asks is canceled before its turn.
    func call<T: Decodable & Sendable>(_ request: [String: Any], as type: T.Type) async throws -> T {
        let text = String(decoding: try JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        let canceled = OSAllocatedUnfairLock(initialState: false)
        return try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { done in
                queue.async {
                    done.resume(with: Result {
                        if canceled.withLock({ $0 }) { throw CancellationError() }
                        return try JSONDecoder().decode(T.self, from: self.run(text))
                    })
                }
            }
        } onCancel: {
            canceled.withLock { $0 = true }
        }
    }

    private func run(_ request: String) throws -> Data {
        if let handle {
            // A file that can't be read now, such as one being written, is
            // read the next time.
            _ = try? Core.reply(screens_call(handle, #"{"cmd":"reload_if_changed"}"#))
        } else {
            handle = try Core.openHandle(root)
        }
        return try Core.reply(screens_call(handle, request))
    }
}
