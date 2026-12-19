import CScreens
import Foundation
import Metal

/// Swift side of the Rust core. Every request is a JSON command; the same
/// commands will back the MCP server, so the app and agents edit the same way.
final class Core {
    let handle: OpaquePointer
    let root: URL

    init(path: URL) throws {
        var error: UnsafeMutablePointer<CChar>?
        guard let h = screens_open(path.path, &error) else {
            let message = error.map { String(cString: $0) } ?? "Could not open project"
            if let error { screens_string_free(error) }
            throw CoreError.message(message)
        }
        handle = h
        root = path
    }

    deinit { screens_close(handle) }

    /// Runs a command and decodes the reply.
    func call<T: Decodable>(_ request: [String: Any], as type: T.Type) throws -> T {
        let data = try callData(request)
        return try JSONDecoder().decode(T.self, from: data)
    }

    /// Runs a command whose reply only matters for success.
    @discardableResult
    func call(_ request: [String: Any]) throws -> [String: Any] {
        let data = try callData(request)
        return (try JSONSerialization.jsonObject(with: data) as? [String: Any]) ?? [:]
    }

    private func callData(_ request: [String: Any]) throws -> Data {
        let json = try JSONSerialization.data(withJSONObject: request)
        let text = String(decoding: json, as: UTF8.self)
        guard let out = screens_call(handle, text) else { throw CoreError.message("No reply") }
        defer { screens_string_free(out) }
        let data = Data(String(cString: out).utf8)
        if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any], obj["ok"] as? Bool == false {
            throw CoreError.message(obj["error"] as? String ?? "Unknown error")
        }
        return data
    }

    func render(screen: String, device: MTLDevice, queue: MTLCommandQueue, texture: MTLTexture,
                view: ScreensViewTransform, pasteboard: UInt32) -> Bool {
        let d = Unmanaged.passUnretained(device as AnyObject).toOpaque()
        let q = Unmanaged.passUnretained(queue as AnyObject).toOpaque()
        let t = Unmanaged.passUnretained(texture as AnyObject).toOpaque()
        return screens_render_metal(handle, screen, d, q, t, Int32(texture.width), Int32(texture.height), view, pasteboard)
    }
}

enum CoreError: LocalizedError {
    case message(String)
    var errorDescription: String? {
        switch self { case .message(let m): return m }
    }
}

// MARK: - Replies

struct ProjectInfo: Decodable {
    struct ScreenInfo: Decodable, Identifiable, Hashable {
        let id: String
        let name: String
        let file: String
        let width: Double
        let height: Double
    }
    struct ComponentInfo: Decodable, Identifiable {
        struct Prop: Decodable {
            let type: String
            let options: [String]?
            let description: String?
        }
        struct Binding: Decodable {
            let name: String
            let `import`: String?
            let source: String?
        }
        let id: String
        let name: String
        let file: String
        let props: [String: Prop]?
        let code: [String: Binding]?
    }
    let name: String
    let screens: [ScreenInfo]
    let components: [ComponentInfo]
}

struct DocRect: Decodable, Equatable {
    let x: Double, y: Double, w: Double, h: Double
    var cgRect: CGRect { CGRect(x: x, y: y, width: w, height: h) }
}

struct A11yInfo: Decodable {
    let role: String?
    let label: String?
    let hint: String?
    let hidden: Bool?
    let level: Int?
}

struct TextInfo: Decodable {
    let content: String
    let fontSize: Double
}

struct DocNode: Decodable {
    let id: String
    let kind: String
    let name: String?
    let rect: DocRect
    let component: String?
    let text: TextInfo?
    let a11y: A11yInfo
    let children: [DocNode]

    var displayName: String {
        if let name { return name }
        if let text { return "“\(text.content.prefix(24))”" }
        return id
    }
}

struct DocScreen: Decodable {
    let id: String
    let name: String
    let width: Double
    let height: Double
    let children: [DocNode]

    /// Every node with its depth, in paint order.
    func flattened() -> [(DocNode, Int)] {
        var out: [(DocNode, Int)] = []
        func go(_ n: DocNode, _ depth: Int) {
            out.append((n, depth))
            n.children.forEach { go($0, depth + 1) }
        }
        children.forEach { go($0, 0) }
        return out
    }

    func node(_ id: String) -> DocNode? { flattened().first { $0.0.id == id }?.0 }
}

struct ReadingEntry: Decodable, Identifiable {
    let node: String
    let role: String
    let name: String
    let level: Int?
    let hint: String?
    var id: String { node }
}

struct Diagnostic: Decodable, Identifiable {
    let severity: String
    let code: String
    let message: String
    let file: String?
    let node: String?
    var id: String { "\(code)|\(node ?? "")|\(message)" }
    var isError: Bool { severity == "error" }
}

struct ScreenReply: Decodable {
    let screen: DocScreen
    let readingOrder: [ReadingEntry]
    let diagnostics: [Diagnostic]
}

struct HitReply: Decodable { let node: String? }
struct ChangedReply: Decodable { let changed: Bool }
