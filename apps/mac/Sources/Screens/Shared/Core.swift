import CScreens
import Foundation
import Metal

/// Swift side of the Rust core. Every request is a JSON command; the same
/// commands will back the MCP server, so the app and agents edit the same way.
final class Core {
    let handle: OpaquePointer
    let root: URL

    private init(_ handle: OpaquePointer, root: URL) {
        self.handle = handle
        self.root = root
    }

    deinit { screens_close(handle) }

    /// A pointer from the core on its way to the main thread. Only one thread
    /// has it at a time.
    private struct Passed: @unchecked Sendable { let pointer: OpaquePointer }

    /// Opens a project. Its files are read on a background thread, as that can
    /// take long, such as when they have to be downloaded first.
    @MainActor
    static func open(_ root: URL) async throws -> Core {
        let passed: Passed = try await withCheckedThrowingContinuation { done in
            DispatchQueue.global(qos: .userInitiated).async {
                done.resume(with: Result { try Host.read(root) { Passed(pointer: try openHandle(root)) } })
            }
        }
        return Core(passed.pointer, root: root)
    }

    /// Reads the project's files, on whichever thread this is.
    static func openHandle(_ root: URL) throws -> OpaquePointer {
        var error: UnsafeMutablePointer<CChar>?
        if let handle = screens_open(root.path, &error) { return handle }
        let message = error.map { String(cString: $0) } ?? "Could not open project"
        if let error { screens_string_free(error) }
        throw CoreError.message(message)
    }

    /// Reads the project's files again on a background thread, after
    /// `reload_if_changed` said that some are `pending`, and takes them over.
    /// Nil when `wanted` says that nobody needs them anymore.
    @MainActor
    func readAgain(fonts: Bool, wanted: () -> Bool) async throws -> ChangedReply? {
        let root = root
        let passed: Passed = try await withCheckedThrowingContinuation { done in
            DispatchQueue.global(qos: .userInitiated).async {
                done.resume(with: Result { try Host.read(root) { Passed(pointer: screens_read(root.path, fonts)) } })
            }
        }
        guard wanted() else {
            _ = screens_take(nil, passed.pointer)
            return nil
        }
        return try JSONDecoder().decode(ChangedReply.self, from: Self.reply(screens_take(handle, passed.pointer)))
    }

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

    /// Runs a command that writes the project's files, so that other apps that
    /// use them can finish first.
    @MainActor @discardableResult
    func save(_ request: [String: Any]) throws -> [String: Any] {
        try Host.write(root) { try call(request) }
    }

    private func callData(_ request: [String: Any]) throws -> Data {
        let json = try JSONSerialization.data(withJSONObject: request)
        let text = String(decoding: json, as: UTF8.self)
        return try Self.reply(screens_call(handle, text))
    }

    /// Runs a command that only reads or prepares a project's git state
    /// (`git_status`, `git_prepare`, `git_branches` or `git_screens`) on a
    /// background thread, one at a time for each project folder, whichever
    /// window or `Core` asks.
    @MainActor
    static func localCall<T: Decodable & Sendable>(_ command: String, at root: URL, as type: T.Type) async throws -> T {
        let path = root.resolvingSymlinksInPath().path
        let queue = queues[path] ?? DispatchQueue(label: "git \(path)", qos: .userInitiated)
        queues[path] = queue
        return try await remoteCall(command, at: root, on: queue, as: type)
    }
    @MainActor private static var queues: [String: DispatchQueue] = [:]

    /// Runs a git command that can take long, over the network or on the disk,
    /// on a background thread, leaving this core free for the app meanwhile.
    static func remoteCall<T: Decodable & Sendable>(_ command: String, _ arguments: [String: Any] = [:], at root: URL,
                                                    on queue: DispatchQueue = .global(qos: .userInitiated), as type: T.Type) async throws -> T {
        let request = arguments.merging(["cmd": command]) { $1 }
        let text = String(decoding: try JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        return try await withCheckedThrowingContinuation { done in
            queue.async {
                done.resume(with: Result {
                    let data = try reply(screens_remote_call(root.path, text))
                    return try JSONDecoder().decode(T.self, from: data)
                })
            }
        }
    }

    /// Takes a reply from the core, throwing its error when it has one.
    static func reply(_ out: UnsafeMutablePointer<CChar>?) throws -> Data {
        guard let out else { throw CoreError.message("No reply") }
        defer { screens_string_free(out) }
        let data = Data(String(cString: out).utf8)
        if let obj = try? JSONSerialization.jsonObject(with: data) as? [String: Any], obj["ok"] as? Bool == false {
            if let reasons = obj["rejected"] as? [[String: Any]] {
                throw CoreError.rejected(reasons.compactMap { r in
                    (r["message"] as? String).map { inModes($0, r["modes"] as? [String: String]) }
                })
            }
            let message = obj["error"] as? String ?? "Unknown error"
            if let field = obj["field"] as? String { throw CoreError.field(field, message) }
            throw CoreError.message(message)
        }
        return data
    }

    /// Draws a screen, at a breakpoint and in a state when they are given, or every screen for nil, previewing `modes` and `locale`.
    /// Images that move are as they are `time` seconds after they started, or still for nil. Returns what they did and, when one in view moves, the time from which it looks different; nil if it could not draw.
    func render(screen: String?, breakpoint: String?, state: String?, modes: [String: String], locale: String?, device: MTLDevice, queue: MTLCommandQueue, texture: MTLTexture,
                view: ScreensViewTransform, pasteboard: UInt32, time: Double?) -> (motion: CanvasMotion, next: Double)? {
        let d = Unmanaged.passUnretained(device as AnyObject).toOpaque()
        let q = Unmanaged.passUnretained(queue as AnyObject).toOpaque()
        let t = Unmanaged.passUnretained(texture as AnyObject).toOpaque()
        let (w, h) = (Int32(texture.width), Int32(texture.height))
        // The bridge turns a nil string into a null pointer.
        let previewed = modes.isEmpty ? nil : (try? JSONEncoder().encode(modes)).flatMap { String(data: $0, encoding: .utf8) }
        var motion: Int32 = 0
        var next = 0.0
        let drawn = withOptionalCString(breakpoint) { bp in
            withOptionalCString(previewed) { modes in
                withOptionalCString(locale) { locale in
                    withOptionalCString(state) { state in
                        withOptionalCString(screen) { screen in
                            screens_render_metal(handle, screen, bp, state, modes, locale, d, q, t, w, h, view, pasteboard, time ?? -1, &motion, &next)
                        }
                    }
                }
            }
        }
        guard drawn, let motion = CanvasMotion(rawValue: motion) else { return nil }
        return (motion, next)
    }
}

/// What the images that move did when the canvas was drawn. The numbers are the core's.
enum CanvasMotion: Int32 {
    /// There are none.
    case none
    case stopped
    case outOfView
    case inView

    var isPlaying: Bool { self == .inView || self == .outOfView }
}

/// An image file that moves, from `motion`.
struct MotionReply: Decodable {
    struct Motion: Decodable {
        /// In seconds.
        let duration: Double
        /// The time of the frame shown where nothing moves, unless the layer says another.
        let still: Double
    }
    let motion: Motion?
}

private func withOptionalCString<R>(_ s: String?, _ body: (UnsafePointer<CChar>?) -> R) -> R {
    guard let s else { return body(nil) }
    return s.withCString { body($0) }
}

enum CoreError: LocalizedError {
    case message(String)
    /// An edit that would break the design system or accessibility rules.
    case rejected([String])
    /// A value of a new project's setup that can't be used, by its field.
    case field(String, String)

    var errorDescription: String? {
        switch self {
        case .message(let m), .field(_, let m): return m
        case .rejected(let reasons):
            return reasons.map { $0.prefix(1).uppercased() + $0.dropFirst() + "." }.joined(separator: "\n\n")
        }
    }
}

// MARK: - Replies

/// One of the design system's breakpoints.
struct BreakpointInfo: Decodable, Identifiable, Hashable {
    let name: String
    let token: String
    let minWidth: Double
    let description: String?
    /// True for the built-in set used when the design system defines no breakpoints.
    let isDefault: Bool
    var id: String { name }

    private enum Keys: String, CodingKey { case name, token, minWidth, description, isDefault = "default" }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        name = try c.decode(String.self, forKey: .name)
        token = try c.decode(String.self, forKey: .token)
        minWidth = try c.decode(Double.self, forKey: .minWidth)
        description = try c.decodeIfPresent(String.self, forKey: .description)
        isDefault = try c.decodeIfPresent(Bool.self, forKey: .isDefault) ?? false
    }
}

/// One thing the design system varies, such as color mode or density, with
/// its modes.
struct TokenCollection: Decodable, Identifiable, Hashable {
    let name: String
    let description: String?
    let modes: [String]
    let `default`: String
    /// Picked by the frame's width, so it can't be set or previewed.
    let byWidth: Bool?
    var id: String { name }
    var title: String { modeTitle(name) }
}

/// "color-mode" as people read it: "Color mode". An operating system is written
/// as Apple does, so `ipados` is "iPadOS".
func modeTitle(_ name: String) -> String {
    let systems = ["iOS", "iPadOS", "macOS", "watchOS", "tvOS", "visionOS"]
    if let system = systems.first(where: { $0.lowercased() == name.lowercased() }) { return system }
    let words = name.replacingOccurrences(of: "-", with: " ").replacingOccurrences(of: "_", with: " ")
    return words.prefix(1).uppercased() + words.dropFirst()
}

/// "Color mode: Dark, Density: Compact".
func modesSummary(_ modes: [String: String]) -> String {
    modes.sorted { $0.key < $1.key }.map { "\(modeTitle($0.key)): \(modeTitle($0.value))" }.joined(separator: ", ")
}

/// A problem with the modes it shows up in: "… (Color mode: Dark)".
func inModes(_ message: String, _ modes: [String: String]?) -> String {
    guard let modes, !modes.isEmpty else { return message }
    return "\(message) (\(modesSummary(modes)))"
}

struct ProjectInfo: Decodable {
    struct ScreenInfo: Decodable, Identifiable, Hashable {
        /// A breakpoint this screen uses, with its frame size.
        struct Breakpoint: Decodable, Hashable {
            let name: String
            let width: Double
            let height: Double
        }
        let id: String
        let name: String
        let file: String
        let width: Double
        let height: Double
        let breakpoints: [Breakpoint]
        /// `production`, or `exploration` for one that tries an idea.
        let area: String?
        /// For an exploration: the id of its final, production screen, if any.
        let explores: String?
        /// The id of the section it is in, if any.
        let section: String?
        /// The view it is one platform's version of, and that platform, if it says.
        let view: String?
        let platform: String?
        var isExploration: Bool { area == "exploration" }
    }
    struct ComponentInfo: Decodable, Identifiable {
        struct Prop: Decodable {
            let type: String
            let options: [String]?
            let `default`: JSONValue?
            let description: String?
        }
        struct Binding: Decodable {
            let name: String
            let `import`: String?
            let source: String?
        }
        /// A place an instance can put layers of its own.
        struct Slot: Decodable {
            let description: String?
            /// The components it is meant for; nil for any layer.
            let allow: [String]?
            /// How many layers it is meant for.
            let max: Int?
        }
        let id: String
        let name: String
        let file: String
        let props: [String: Prop]?
        let slots: [String: Slot]?
        let code: [String: Binding]?
        /// The looks it has, such as `focus`, in the order they apply.
        let states: [String]?
        /// The states an instance can show, without combinations of them.
        var ownStates: [String] { (states ?? []).filter { !$0.contains("+") } }
        /// It is in the shared folder, so read-only.
        let library: Bool?
        var isShared: Bool { library == true }
    }
    let name: String
    /// The design system's breakpoints, narrowest first.
    let breakpoints: [BreakpointInfo]
    /// The design system's token collections, in the order they apply.
    let collections: [TokenCollection]
    /// The languages with a string file, the source first.
    let locales: [ProjectLocale]
    /// The language the design is written in, which may have no file.
    let sourceLocale: String
    let screens: [ScreenInfo]
    /// Screens that try an idea, kept apart from the final ones in `screens`.
    let explorations: [ScreenInfo]
    /// Named groups of screens, in the order they are shown.
    let sections: [SectionInfo]
    let components: [ComponentInfo]
    let designSystem: DesignSystemInfo
    /// The project's own canvas colors, when it sets them in `screens.json`.
    let canvas: Canvas
    /// The `strictTokens` rule: raw colors and sizes are refused.
    let strictTokens: Bool?

    var allScreens: [ScreenInfo] { screens + explorations }
    func screen(_ id: String) -> ScreenInfo? { allScreens.first { $0.id == id } }

    /// A section, with its screens and notes in the order they are shown.
    struct SectionInfo: Decodable, Identifiable, Equatable {
        struct Note: Decodable, Identifiable, Equatable {
            let id: String
            let text: String
            /// The screen it follows; nil before the first one.
            let after: String?
        }
        let id: String
        let name: String
        let screens: [String]
        /// Screens in a row, when the section says.
        let columns: Int?
        let notes: [Note]
    }

    struct Canvas: Decodable, Equatable {
        struct Swatch: Decodable, Equatable {
            /// The sRGB color the canvas draws.
            let hex: String
            /// As written in the file.
            let css: String
        }
        let light: Swatch?
        /// Falls back to `light` unless `darkIsOwn`.
        let dark: Swatch?
        let darkIsOwn: Bool

        func color(dark: Bool) -> Swatch? { dark ? self.dark : light }
    }
}

/// Any JSON value, for reading a layer exactly as it is stored.
enum JSONValue: Decodable, Equatable {
    case null, bool(Bool), number(Double), string(String), array([JSONValue]), object([String: JSONValue])

    init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .null }
        else if let v = try? c.decode(Bool.self) { self = .bool(v) }
        else if let v = try? c.decode(Double.self) { self = .number(v) }
        else if let v = try? c.decode(String.self) { self = .string(v) }
        else if let v = try? c.decode([JSONValue].self) { self = .array(v) }
        else { self = .object(try c.decode([String: JSONValue].self)) }
    }

    /// Looks up a dotted path, such as `layout.gap`. As in the core's
    /// `field_keys`, what follows `props.` is one prop's name, dots and all.
    subscript(path: String) -> JSONValue? {
        var value = self
        for key in path.split(separator: ".", maxSplits: path.hasPrefix("props.") ? 1 : .max) {
            guard case .object(let o) = value, let next = o[String(key)] else { return nil }
            value = next
        }
        return value
    }

    var string: String? { if case .string(let s) = self { s } else { nil } }
    var number: Double? { if case .number(let n) = self { n } else { nil } }
    var bool: Bool? { if case .bool(let b) = self { b } else { nil } }
    var object: [String: JSONValue]? { if case .object(let o) = self { o } else { nil } }
    var array: [JSONValue]? { if case .array(let a) = self { a } else { nil } }
}

/// How a color token reads in each format, as the core reports it.
struct ColorInfo: Decodable, Hashable {
    /// The color as authored, such as `oklch(0.62 0.19 260)`.
    let css: String
    /// The DTCG color space it was authored in.
    let space: String
    /// False when the color is wider than sRGB, so sRGB screens show it gamut-mapped.
    let inSrgb: Bool
    /// Display P3 red, green, blue and alpha, for an accurate swatch.
    let displayP3: [Double]
    /// The same color as text in each `ColorFormat`, keyed by its raw value.
    let formats: [String: String]
}

/// The formats the token picker can show colors in.
enum ColorFormat: String, CaseIterable, Identifiable {
    case authored, hex, oklch, displayP3, hsl
    var id: String { rawValue }

    var label: String {
        switch self {
        case .authored: "As Authored"
        case .hex: "Hex"
        case .oklch: "OKLCH"
        case .displayP3: "Display P3"
        case .hsl: "HSL"
        }
    }
}

struct TokenInfo: Decodable, Identifiable, Hashable {
    let path: String
    let type: String?
    /// Resolved hex for colors (gamut-mapped into sRGB when wider).
    let hex: String?
    /// The image a file token names, from the project's folder.
    let file: String?
    /// Resolved points for dimensions.
    let points: Double?
    /// A motion token's value in words, such as `150 ms`.
    let text: String?
    /// The control points of an easing curve, x1, y1, x2 and y2, for easings and transitions.
    let curve: [Double]?
    /// Formats and gamut for colors.
    let color: ColorInfo?
    /// The fields the core offers the token for, such as `radius`.
    var fields: [String]
    /// The scopes its file gives it; `nil` when it has none.
    let scopes: [String]?
    /// How its value was worked out, when it wasn't read from the design system's source.
    let inferred: String?
    /// Its value comes from the shared folder.
    let isShared: Bool

    var id: String { path }
    var reference: String { "{\(path)}" }
    var group: String { path.split(separator: ".").dropLast().joined(separator: ".") }
    /// What the app calls it. `path` and `reference` are what files say.
    var name: String { tokenName(path) }

    private enum Keys: String, CodingKey { case path, type, value, text, color, fields, scopes, inferred, library }
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: Keys.self)
        path = try c.decode(String.self, forKey: .path)
        type = try c.decodeIfPresent(String.self, forKey: .type)
        let value = try c.decodeIfPresent(JSONValue.self, forKey: .value)
        hex = type == "color" ? value?.string : nil
        file = type == "file" ? value?.string : nil
        points = type == "dimension" ? value?.number : nil
        text = try c.decodeIfPresent(String.self, forKey: .text)
        let easing = type == "cubicBezier" ? value : type == "transition" ? value?["timingFunction"] : nil
        curve = easing?.array?.compactMap(\.number)
        color = try c.decodeIfPresent(ColorInfo.self, forKey: .color)
        fields = try c.decodeIfPresent([String].self, forKey: .fields) ?? []
        scopes = try c.decodeIfPresent([String].self, forKey: .scopes)
        inferred = try c.decodeIfPresent(String.self, forKey: .inferred)
        isShared = try c.decodeIfPresent(Bool.self, forKey: .library) ?? false
    }

    /// What the token resolves to, for showing beside its name.
    var detail: String? { detail(in: .authored) }

    /// What is said after its name in a list.
    func spokenDetails(in format: ColorFormat) -> [String] {
        [detail(in: format), isWideGamut ? "outside sRGB" : nil, inferred == nil ? nil : "inferred"].compactMap { $0 }
    }

    /// What the token resolves to, with colors written in `format`.
    func detail(in format: ColorFormat) -> String? {
        if let color {
            if format == .authored { return color.css }
            return color.formats[format.rawValue] ?? hex
        }
        return hex ?? file ?? points.map { "\(formatted($0)) pt" } ?? text
    }

    /// Whether the token is a color outside sRGB.
    var isWideGamut: Bool { color.map { !$0.inSrgb } ?? false }
}

/// Whether there is something to undo and redo, from `history`.
struct HistoryReply: Decodable, Equatable {
    var undo = false
    var redo = false
}

struct TokensReply: Decodable { let tokens: [TokenInfo] }

func formatted(_ v: Double) -> String {
    v == v.rounded() ? String(Int(v)) : String(format: "%.1f", v)
}

/// Reads a number typed in a field: spaces, a `px` or `pt` unit and a decimal
/// comma are allowed, so `12,5 pt` reads as 12.5.
func parseNumber(_ text: String) -> Double? {
    var t = text.trimmingCharacters(in: .whitespaces).lowercased()
    for unit in ["px", "pt"] where t.hasSuffix(unit) {
        t = String(t.dropLast(unit.count)).trimmingCharacters(in: .whitespaces)
    }
    if !t.contains(".") { t = t.replacingOccurrences(of: ",", with: ".") }
    guard let v = Double(t), v.isFinite else { return nil }
    return v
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
    let fontFamily: String?
    let fontWeight: Double?
    /// "normal" or "italic".
    let fontStyle: String?
    let lineHeight: Double?
    /// "start", "center" or "end".
    let align: String?
    /// True when the text wraps at the layer's width.
    let wrap: Bool?
    /// Lines start from the right, so "start" is the right.
    let rightToLeft: Bool?
    let underline: Bool?
    /// The parts with a look of their own.
    let spans: [SpanInfo]?
}

/// What a font family comes in, from `font_styles`; no styles when it is missing.
struct FontStylesReply: Decodable {
    struct Styles: Decodable {
        let weights: [Int]
        let italic: Bool
    }
    let styles: Styles?
}

/// The font families to choose from, from `fonts`.
struct FontsReply: Decodable {
    struct Family: Decodable {
        let family: String
        /// Paths of the files it is in.
        let files: [String]
    }
    /// The ones that come with the project.
    let fonts: [Family]
    /// The names of the others on this Mac.
    let installed: [String]
}

struct DocNode: Decodable {
    let id: String
    let kind: String
    let name: String?
    let rect: DocRect
    let component: String?
    /// Set on a frame of an instance's component that takes the instance's layers.
    let slot: SlotInfo?
    let text: TextInfo?
    let a11y: A11yInfo
    /// Turned around in right-to-left languages, by its own `mirror` or that of a layer around it.
    let mirrored: Bool?
    /// An image's file.
    let src: String?
    let children: [DocNode]

    var displayName: String {
        if let slot, isSlotFrame { return "\(slot.name) slot" }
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
    /// Laid out right to left, as the language shown is written.
    let rightToLeft: Bool?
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

    /// The innermost frame or slot under a point that can take layers, of
    /// those that `fits` picks. It is not `moving` or inside it.
    func frame(at p: CGPoint, moving: String? = nil, where fits: (DocNode) -> Bool = { _ in true }) -> DocNode? {
        func go(_ nodes: [DocNode]) -> DocNode? {
            for n in nodes.reversed() where n.kind == "frame" && n.id != moving {
                // Only an instance's slots take layers. A small one is easier
                // to hit than it looks, so it can reach past the instance.
                let isContainer = n.component == nil || n.slot != nil
                guard !isContainer || n.dropArea.contains(p) else { continue }
                if let inner = go(n.listedChildren) { return inner }
                if isContainer, fits(n) { return n }
            }
            return nil
        }
        return go(children)
    }

    func node(_ id: String) -> DocNode? { flattened().first { $0.0.id == id }?.0 }
}

struct ReadingEntry: Decodable, Identifiable {
    let node: String
    let role: String
    let name: String
    let level: Int?
    let hint: String?
    /// Its role as people read it, such as "Heading 1".
    var roleTitle: String { [role.capitalizedFirst, level.map(String.init)].compactMap { $0 }.joined(separator: " ") }
    /// The language of `name`, when the screen is shown in a chosen one.
    let lang: String?
    /// Where a link inside a text is, on each line it is on.
    let rects: [DocRect]?
    /// One name can mark several links in a text.
    var id: String { rects?.first.map { "\(node) \($0.x) \($0.y)" } ?? node }
}

struct Diagnostic: Decodable, Identifiable {
    let severity: String
    let code: String
    let message: String
    let file: String?
    let node: String?
    /// Set when the problem only shows up at one of the screen's breakpoints.
    let breakpoint: String?
    /// Set when the problem only shows up in one of the screen's states.
    let state: String?
    /// Set when the problem only shows up in some token modes, by collection.
    let modes: [String: String]?
    var id: String { "\(code)|\(node ?? "")|\(breakpoint ?? "")|\(state ?? "")|\(modesSummary(modes ?? [:]))|\(message)" }
    var isError: Bool { severity == "error" }
}

struct ScreenReply: Decodable {
    let screen: DocScreen
    /// The screen with token references intact, as it is at the breakpoint shown.
    let document: JSONValue
    /// Every state suggested or on the screen, and how far each has got.
    let states: [String: StateProgress]
    /// Node id to the fields the state or breakpoint shown changes. Empty for
    /// the base design, and for a state with no look yet.
    let overrides: [String: JSONValue]
    let readingOrder: [ReadingEntry]
    let diagnostics: [Diagnostic]
    /// Text that doesn't fit in the layout, language and modes shown.
    let textProblems: [Diagnostic]
    /// From a preview: the errors the change would add, so saving it would be refused.
    let rejected: [Diagnostic]?
}

/// Where one layout of a screen sits when every breakpoint is shown at once.
struct BoardFrame: Decodable, Identifiable {
    let screen: String
    /// The platform the screen is for, when platforms are side by side.
    let platform: String?
    /// nil for the base design.
    let breakpoint: String?
    let minWidth: Double?
    let x: Double, y: Double, width: Double, height: Double
    /// Unlike any other on the board: what tells its frames apart.
    var id: String { platform == nil ? breakpoint ?? "" : screen }
    var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
    var title: String {
        if let platform { return platformTitle(platform) }
        guard let breakpoint else { return "Base · \(formatted(width))" }
        return "\(breakpoint) · \(formatted(minWidth ?? width))+"
    }
}

struct BoardReply: Decodable { let frames: [BoardFrame] }

struct HitReply: Decodable { let node: String? }
struct ChangedReply: Decodable {
    let changed: Bool
    /// Whether files changed that have to be read first, and fonts with them.
    let pending: Bool?
    let fonts: Bool?
}

/// A change an agent, the CLI or git made to the project's files, which the
/// core records as one undo step.
struct OutsideChange: Decodable {
    let outside: Bool
    let files: [String]

    /// What changed, in words: a file's name, or how many files.
    var summary: String {
        if files.count == 1, let file = files.first {
            return URL(fileURLWithPath: file).deletingPathExtension().lastPathComponent
        }
        return "\(files.count) files"
    }
}
