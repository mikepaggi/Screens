import ImageIO
import SwiftUI
import UniformTypeIdentifiers
import WebKit

/// Captures pages of a running web app as screens. The person opens the app by
/// its address and signs in as they would in a browser. The core has the script
/// that reads a page, and turns what it returns into a screen.
@MainActor
final class PageCapture: ObservableObject {
    /// A page of the app that was chosen in the list, or one that was open.
    struct Item: Identifiable {
        enum State {
            case waiting, capturing
            case added(Imported)
            case failed(String)
        }
        let id = UUID()
        var name: String
        /// The page the app's files say it is; nil for one opened by hand.
        let screen: AppScreens.Screen?
        var state = State.waiting

        var isAdded: Bool { if case .added = state { true } else { false } }
        /// A route such as `/orders/[id]` has no address of its own.
        var needsValue: Bool { screen?.route.contains("[") == true }
    }

    /// The one that is open, for the UI tests: what is in a web view is another
    /// process's, so they can't see it as they see the rest.
    private(set) static weak var open: PageCapture?

    let model: DocumentModel
    let page: WebPage
    @Published var items: [Item]
    /// The address in the field, and that of the app, without a path.
    @Published var address: String
    /// Why the page couldn't be opened.
    @Published private(set) var problem: String?
    @Published private(set) var isCapturing = false
    /// Whether to capture each page at the project's breakpoints too, and in dark.
    @Published var everyWidth = true
    @Published var darkToo = true
    /// The sizes of the project's screens, narrowest first, from the core.
    private(set) var sizes = [Size(breakpoint: nil, width: 390, height: 844)]
    /// How the page is shown. Only a capture changes it.
    @Published private(set) var view = Look(size: Size(breakpoint: nil, width: 390, height: 844), isDark: false)
    private var script = ""
    private let decider: Decider
    private var work: Task<Void, Never>?

    init(_ model: DocumentModel, address: URL, screens: [AppScreens.Screen]) {
        self.model = model
        self.address = address.absoluteString
        items = screens.map { Item(name: $0.name, screen: $0) }
        decider = Decider()
        var configuration = WebPage.Configuration()
        // Nobody stays signed in after the sheet closes.
        configuration.websiteDataStore = .nonPersistent()
        let reply = try? model.core?.call(["cmd": "capture_script"], as: ScriptReply.self)
        if let reply {
            configuration.userContentController.addUserScript(
                WKUserScript(source: reply.watch, injectionTime: .atDocumentStart, forMainFrameOnly: true, in: .page))
        }
        page = WebPage(configuration: configuration, navigationDecider: decider)
        decider.openHere = { [weak self] request in self?.follow(request) }
        if let reply {
            script = reply.script
            if let first = reply.sizes.first {
                sizes = reply.sizes
                view = Look(size: first, isDark: false)
            }
        }
        Self.open = self
        go()
    }

    struct Size: Decodable, Equatable {
        /// Nil for the base design.
        let breakpoint: String?
        let width, height: Double
    }

    /// One way to show the page.
    struct Look: Equatable {
        let size: Size
        let isDark: Bool
        var name: String { "\(Int(size.width)) wide\(isDark ? ", dark" : "")" }
    }

    private struct ScriptReply: Decodable {
        let script, watch: String
        let sizes: [Size]
    }

    /// How each page is captured. In dark only the narrowest and the widest, as
    /// that is just for the colors.
    var looks: [Look] {
        let all = everyWidth ? sizes : Array(sizes.prefix(1))
        let dark = all.count > 1 ? [all[0], all[all.count - 1]] : all
        return all.map { Look(size: $0, isDark: false) } + (darkToo ? dark.map { Look(size: $0, isDark: true) } : [])
    }

    /// What a person types as an address. Without a scheme it is a local one.
    static func url(_ text: String) -> URL? {
        let text = text.trimmingCharacters(in: .whitespaces)
        let full = text.contains("://") ? text : "http://\(text)"
        guard let url = URL(string: full), ["http", "https"].contains(url.scheme?.lowercased()), url.host()?.isEmpty == false else { return nil }
        return url
    }

    /// The pages that can be opened without a person's help and aren't captured yet.
    var remaining: [Item] { items.filter { $0.screen != nil && !$0.needsValue && !$0.isAdded } }

    /// Ends it, and shows the last screen that was added.
    func stop() {
        work?.cancel()
        page.stopLoading()
        let added = items.compactMap { item in if case .added(let imported) = item.state { imported.screen } else { nil } }
        if let last = added.last { model.screenID = last }
    }

    // MARK: Opening

    func go() {
        guard let url = Self.url(address) else {
            problem = "That isn’t a web address, such as http://localhost:3000."
            model.announce(problem ?? "")
            return
        }
        follow(URLRequest(url: url))
    }

    func reload() {
        guard let url = page.url else { return go() }
        follow(URLRequest(url: url, cachePolicy: .reloadIgnoringLocalCacheData))
    }

    private func follow(_ request: URLRequest) {
        guard !isCapturing else { return }
        work?.cancel()
        work = Task { _ = await open(request, says: true) }
    }

    /// Whether it opened. Otherwise `problem` says why.
    private func open(_ request: URLRequest, says: Bool) async -> Bool {
        problem = nil
        decider.status = nil
        do {
            for try await event in page.load(request) where event == .finished {}
            try Task.checkCancellation()
            return true
        } catch {
            // Another address was opened meanwhile.
            guard !Task.isCancelled else { return false }
            problem = "Couldn’t open \(request.url?.absoluteString ?? "the page"). \(sentence(Self.reason(error)))"
            if says { model.announce(problem ?? "") }
            return false
        }
    }

    private static func reason(_ error: any Error) -> String {
        var inner = error
        if case WebPage.NavigationError.failedProvisionalNavigation(let first) = error { inner = first }
        if (inner as? URLError)?.code == .cannotConnectToHost || (inner as NSError).code == NSURLErrorCannotConnectToHost {
            return "Is the app running?"
        }
        return inner.localizedDescription
    }

    // MARK: Capturing

    func captureThisPage() {
        start { [self] in
            let found = try? await self.appPage()
            let known = found?.object == nil ? nil : items.firstIndex { !$0.isAdded && matches($0.screen, found) }
            // Trying again isn't another page.
            if known == nil { items.removeAll { if $0.screen == nil, case .failed = $0.state { true } else { false } } }
            let index = known ?? items.count
            if known == nil {
                items.append(Item(name: found?["name"]?.string ?? page.url?.path() ?? "Page", screen: nil))
            }
            await capture(index, as: found)
            sayResult(of: [index])
        }
    }

    /// Opens each page that was chosen and captures it.
    func captureChosen() {
        guard let base = page.url ?? Self.url(address) else { return }
        let wanted = Set(remaining.map(\.id))
        start { [self] in
            let all = items.indices.filter { wanted.contains(items[$0].id) }
            for (done, index) in all.enumerated() {
                guard !Task.isCancelled, let screen = items[index].screen else { return }
                if done > 0 { model.announce("Capturing \(done + 1) of \(all.count)", priority: .medium) }
                items[index].state = .capturing
                await openAndCapture(index, screen, base: base)
            }
            sayResult(of: all)
        }
    }

    private func openAndCapture(_ index: Int, _ screen: AppScreens.Screen, base: URL) async {
        var parts = URLComponents()
        parts.scheme = base.scheme
        parts.host = base.host()
        parts.port = base.port
        parts.path = screen.route
        guard let url = parts.url else { return fail(index, "Its address isn’t known. Open it in the page, and capture it there.") }
        guard await open(URLRequest(url: url), says: false) else {
            if !Task.isCancelled { fail(index, problem ?? "Couldn’t open it.") }
            return
        }
        if let status = decider.status, status >= 400 {
            return fail(index, "The app answered with error \(status).")
        }
        // An app can go elsewhere once it runs, such as to a page to sign in.
        await settle()
        guard !Task.isCancelled else { return }
        do {
            let found = try await appPage()
            guard matches(screen, found) else {
                return fail(index, went)
            }
            await capture(index, as: found)
        } catch {
            fail(index, sentence(error.localizedDescription))
        }
    }

    private func start(_ action: @escaping () async -> Void) {
        guard !isCapturing else { return }
        work?.cancel()
        isCapturing = true
        work = Task {
            await action()
            isCapturing = false
            for i in items.indices { if case .capturing = items[i].state { items[i].state = .waiting } }
        }
    }

    private struct PageReply: Decodable, Sendable { let page: JSONValue }

    /// Which of the app's pages is open, by its address, or null.
    private func appPage() async throws -> JSONValue {
        guard let root = model.core?.root, let url = page.url else { return .null }
        // Without what comes after `?`, as nothing needs it.
        let address = "\(url.scheme ?? "http")://\(url.host() ?? "")\(url.path())"
        return try await Core.remoteCall("captured_page", ["url": address], at: root, as: PageReply.self).page
    }

    private func matches(_ screen: AppScreens.Screen?, _ found: JSONValue?) -> Bool {
        screen != nil && screen?.route == found?["route"]?.string && screen?.source == found?["source"]?.string
    }

    private func capture(_ index: Int, as found: JSONValue?) async {
        items[index].state = .capturing
        do {
            defer { view = Look(size: sizes[0], isDark: false) }
            await settle()
            let path = page.url?.path()
            var captures: [[String: Any]] = []
            for look in looks { captures.append(try await read(as: look, at: path)) }
            guard let core = model.core else { return }
            let request: [String: Any] = ["cmd": "import_capture", "captures": captures, "page": (found ?? .null).any]
            let imported = try core.call(request, as: Imported.self)
            items[index].name = imported.name
            items[index].state = .added(imported)
            model.refreshProject()
        } catch {
            if !Task.isCancelled { fail(index, sentence(error.localizedDescription)) }
        }
    }

    /// Shows the page in one way and reads it.
    private func read(as look: Look, at path: String?) async throws -> [String: Any] {
        view = look
        // The page gets its full height now too, and draws itself again.
        try await Task.sleep(for: .milliseconds(150))
        let isShown = "return innerWidth === width && matchMedia('(prefers-color-scheme: dark)').matches === dark"
        let wanted: [String: Any] = ["width": Int(look.size.width), "dark": look.isDark]
        var tries = 0
        while try await ask(isShown, wanted, at: path) as? Bool != true {
            tries += 1
            guard tries < 40 else { throw CoreError.message("the page couldn’t be shown \(look.name)") }
            try await Task.sleep(for: .milliseconds(50))
        }
        // Another size can make it ask for more.
        await settle()
        let text = try await ask(script, in: .world(name: "Screens"), at: path, seconds: 60) as? String
        guard var read = try JSONSerialization.jsonObject(with: Data((text ?? "").utf8)) as? [String: Any] else {
            throw CoreError.message("the page couldn’t be read")
        }
        // Whatever the page says itself: an app can always be dark.
        read["dark"] = look.isDark
        if look.isDark {
            // Only its colors count.
            read["images"] = [String: String]()
        } else {
            read = await PagePictures.complete(read)
        }
        try Task.checkCancellation()
        return read
    }

    private var went: String {
        "The app went to \(page.url?.path() ?? "another page") instead. If that is to sign in, do so in the page, then capture again."
    }

    /// Waits until what the page asked for has come and nothing changes, but not
    /// for one that is never done.
    private func settle() async {
        let end = ContinuousClock.now + .seconds(10)
        while !Task.isCancelled, ContinuousClock.now < end {
            let quiet = try? await ask("return window.__screensQuiet?.() ?? 400", at: nil, seconds: 2) as? Double
            if !page.isLoading, let quiet, quiet >= 400 { return }
            try? await Task.sleep(for: .milliseconds(50))
        }
    }

    /// Runs a script in the page. WebKit never answers when the page is left
    /// meanwhile, so this ends by itself then, if `path` says where it was. It runs
    /// among the page's own scripts, unless `world` is another.
    private func ask(_ script: String, _ arguments: [String: Any] = [:], in world: WKContentWorld? = nil, at path: String?, seconds: Double = 5) async throws -> Any? {
        let (answers, answer) = AsyncThrowingStream<Answer, any Error>.makeStream()
        let call = Task {
            do {
                answer.yield(Answer(value: try await page.callJavaScript(script, arguments: arguments, contentWorld: world ?? .page)))
            } catch { answer.finish(throwing: error) }
        }
        let watch = Task {
            let end = ContinuousClock.now + .seconds(seconds)
            while !Task.isCancelled {
                if let path, page.url?.path() != path { return answer.finish(throwing: CoreError.message(went)) }
                if ContinuousClock.now > end { return answer.finish(throwing: CoreError.message("the page didn’t answer")) }
                try? await Task.sleep(for: .milliseconds(50))
            }
        }
        defer {
            call.cancel()
            watch.cancel()
        }
        for try await first in answers {
            // It can be the answer of the page it went to.
            if let path, page.url?.path() != path { throw CoreError.message(went) }
            return first.value
        }
        throw CancellationError()
    }

    /// Only passed within the main actor.
    private struct Answer: @unchecked Sendable { let value: Any? }

    private func fail(_ index: Int, _ why: String) { items[index].state = .failed(why) }

    /// The core's errors start in lower case, to follow what failed, and mark
    /// names as code.
    private func sentence(_ text: String) -> String {
        let text = text.replacing("`", with: "")
        let ended = text.last.map { ".!?".contains($0) } == true ? text : text + "."
        return ended.prefix(1).uppercased() + ended.dropFirst()
    }

    private func sayResult(of indexes: [Int]) {
        guard !Task.isCancelled else { return }
        let done = indexes.map { items[$0] }
        if let only = done.first, done.count == 1 {
            switch only.state {
            case .added(let imported): model.announce("Captured \(only.name). \(imported.summary)")
            case .failed(let why): model.announce("Couldn’t capture \(only.name). \(why)")
            case .waiting, .capturing: break
            }
        } else if !done.isEmpty {
            let added = done.filter(\.isAdded).count
            let rest = done.count - added
            model.announce("Captured \(added) of \(done.count) pages\(rest == 0 ? "" : ". \(rest) couldn’t be captured")")
        }
    }

    /// Opens links that ask for a new window in the page there is, and hears how
    /// the app answered.
    @MainActor
    private final class Decider: WebPage.NavigationDeciding {
        var openHere: (URLRequest) -> Void = { _ in }
        var status: Int?

        func decidePolicy(for action: WebPage.NavigationAction, preferences: inout WebPage.NavigationPreferences) async -> WKNavigationActionPolicy {
            let scheme = action.request.url?.scheme?.lowercased() ?? ""
            // Not an app that a link such as `mailto:` would open.
            guard ["http", "https", "about", "blob", "data"].contains(scheme) else { return .cancel }
            if action.target == nil {
                openHere(action.request)
                return .cancel
            }
            return .allow
        }

        func decidePolicy(for response: WebPage.NavigationResponse) async -> WKNavigationResponsePolicy {
            // The page itself answers first, before what is in it.
            if status == nil { status = (response.response as? HTTPURLResponse)?.statusCode }
            return response.canShowMimeType ? .allow : .cancel
        }
    }
}

/// The core's reply about a page that was added.
struct Imported: Decodable {
    struct Report: Decodable {
        struct Lost: Decodable, Identifiable {
            let kind: String
            let text: String
            let count: Int
            var id: String { kind }
        }
        struct Unclear: Decodable {
            let field: String
            let value: String
            let tokens: [String]
        }
        let layers: Int
        let frames: Int
        let autoLayout: Int
        let linked: Int
        let raw: Int
        let unclear: [Unclear]
        let lost: [Lost]
        let widths: [Width]
    }
    struct Width: Decodable {
        let width: Double
        let breakpoint: String?
    }
    /// What the page's dark appearance changed in the tokens.
    struct Dark: Decodable {
        struct Left: Decodable { let text: String }
        let set: [String: String]
        let left: [Left]
        /// Why the values weren't added.
        let problem: String?

        var summary: String? {
            guard !set.isEmpty else { return nil }
            let tokens = "\(set.count) token\(set.count == 1 ? "" : "s")"
            return problem == nil ? "dark values added for \(tokens)" : "dark values left out for \(tokens)"
        }
    }
    struct Problem: Decodable { let message: String }

    let screen: String
    let name: String
    let report: Report
    let problems: [Problem]
    let inOtherModes: Int
    /// Screens for the widths where the page is too different to be this one.
    let apart: [Imported]?
    let dark: Dark?

    /// The counts, such as "Left out: 2 kinds of things. 1 problem the app has."
    var summary: String {
        var parts: [String] = []
        let left = report.lost.map(\.count).reduce(0, +)
        if left > 0 { parts.append("\(left) thing\(left == 1 ? "" : "s") left out") }
        if !problems.isEmpty { parts.append("\(problems.count) accessibility problem\(problems.count == 1 ? "" : "s") in the app") }
        if parts.isEmpty { parts = ["Nothing was left out"] }
        if let text = dark?.summary { parts.append(text) }
        if let apart, !apart.isEmpty { parts.append("\(apart.count) more screen\(apart.count == 1 ? "" : "s") for widths that are too different") }
        return parts.joined(separator: ", ")
    }
}

/// Pictures that the page itself may not read, as they are from another site,
/// and those of a kind the core can't show, such as WebP.
enum PagePictures {
    private static let most = 60
    private static let largest = 8 * 1024 * 1024

    static func complete(_ read: [String: Any]) async -> [String: Any] {
        var read = read
        var images = read["images"] as? [String: String] ?? [:]
        let missing = (read["missing"] as? [[String: Any]] ?? []).prefix(most).compactMap { item -> (String, URL)? in
            guard let key = item["key"] as? String, let text = item["url"] as? String, let url = URL(string: text),
                  ["http", "https"].contains(url.scheme?.lowercased()) else { return nil }
            return (key, url)
        }
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 15
        let session = URLSession(configuration: configuration)
        await withTaskGroup(of: (String, Data?).self) { group in
            for (key, url) in missing { group.addTask { (key, await load(url, session)) } }
            for await (key, data) in group { if let data { images[key] = data.base64EncodedString() } }
        }
        session.finishTasksAndInvalidate()
        for (key, text) in images {
            if let data = Data(base64Encoded: text), let png = asPNG(data) { images[key] = png.base64EncodedString() }
        }
        read["images"] = images
        return read
    }

    private static func load(_ url: URL, _ session: URLSession) async -> Data? {
        guard let (data, response) = try? await session.data(from: url), (response as? HTTPURLResponse)?.statusCode == 200,
              data.count <= largest else { return nil }
        return data
    }

    /// Nil for one the core reads as it is, or that isn't a picture.
    private static func asPNG(_ data: Data) -> Data? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil), let type = CGImageSourceGetType(source) as String?,
              ![UTType.png, .jpeg, .gif, .svg].map(\.identifier).contains(type),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { return nil }
        let out = NSMutableData()
        guard let writer = CGImageDestinationCreateWithData(out, UTType.png.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(writer, image, nil)
        return CGImageDestinationFinalize(writer) ? out as Data : nil
    }
}

// MARK: - View

/// The app in a web view, with the pages to capture and how they went beside it.
struct CapturePagesView: View {
    @ObservedObject var capture: PageCapture

    var body: some View {
        HStack(spacing: 0) {
            Form {
                Section("Address") {
                    TextField("Address", text: $capture.address)
                        .labelsHidden()
                        .fixedSize(horizontal: false, vertical: true)
                        .onSubmit(capture.go)
                    HStack {
                        Button("Open", action: capture.go).sizedButtons()
                        Button("Reload", action: capture.reload).sizedButtons()
                        if capture.page.isLoading { ProgressView().controlSize(.small).accessibilityLabel("Opening the page") }
                    }
                    if let problem = capture.problem {
                        Label(problem, systemImage: "exclamationmark.triangle").font(.ui(.callout)).fixedSize(horizontal: false, vertical: true)
                    }
                    note("Sign in on the page if the app asks. Screens forgets it when this closes. What a page shows, with any real names and numbers, goes in the project’s files and to git, so use made-up data where you can.")
                }
                Section("Each Page") {
                    if capture.sizes.count > 1 {
                        Toggle("At every breakpoint", isOn: $capture.everyWidth)
                        note("One screen, from \(capture.sizes.map { "\(Int($0.width))" }.formatted(.list(type: .and))) wide.")
                    }
                    Toggle("In dark appearance", isOn: $capture.darkToo)
                    note("Gives tokens with no dark value the one the page has. The screen stays the same.")
                }
                .font(.ui())
                .disabled(capture.isCapturing)
                if !capture.items.isEmpty {
                    Section("Pages") { ForEach(capture.items) { row($0) } }
                }
            }
            .formStyle(.grouped)
            .frame(width: TextSize.panel(320, growth: 0.6))
            .focusSection()
            Divider()
            browser
        }
    }

    private var browser: some View {
        GeometryReader { space in
            ScrollView(.horizontal) {
                WebView(capture.page)
                    // As light as the design is by default, whatever the app is in.
                    .environment(\.colorScheme, capture.view.isDark ? .dark : .light)
                    // A page is captured in the whole height of a screen. What
                    // doesn't fit in the sheet is out of sight for a moment.
                    .frame(width: capture.view.size.width, height: capture.isCapturing ? max(capture.view.size.height, space.size.height) : space.size.height)
                    .frame(height: space.size.height, alignment: .top)
                    .clipped()
                    .allowsHitTesting(!capture.isCapturing)
                    .accessibilityLabel("The app’s page")
            }
            .scrollDisabled(capture.view.size.width <= space.size.width)
        }
        // It keeps its place while a capture shows the page wider.
        .frame(width: min(capture.sizes[0].width, 800))
        .focusSection()
    }

    @ViewBuilder private func row(_ item: PageCapture.Item) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text(item.name).font(.ui()).fontWeight(.medium).accessibilityAddTraits(.isHeader)
                Spacer()
                switch item.state {
                case .waiting: EmptyView()
                case .capturing: ProgressView().controlSize(.small).accessibilityLabel("Capturing")
                case .added: Label("Added", systemImage: "checkmark").font(.ui(.callout)).foregroundStyle(.secondary)
                case .failed: Label("Not captured", systemImage: "exclamationmark.triangle").font(.ui(.callout))
                }
            }
            switch item.state {
            case .waiting:
                note(item.needsValue ? "\(item.screen?.route ?? "") needs a value. Open such a page, then choose Capture This Page." : item.screen?.route ?? "")
            case .capturing: note("Now \(capture.view.name)")
            case .failed(let why): note(why)
            case .added(let imported): details(imported)
            }
        }
    }

    @ViewBuilder private func details(_ imported: Imported) -> some View {
        let report = imported.report
        if report.widths.count > 1 { note("One screen from \(report.widths.count) widths.") }
        if let text = imported.dark?.summary { note(text.prefix(1).uppercased() + text.dropFirst() + ".") }
        if let why = imported.dark?.problem { note(why.prefix(1).uppercased() + why.dropFirst()) }
        if let left = imported.dark?.left, !left.isEmpty {
            DisclosureGroup {
                ForEach(Array(left.enumerated()), id: \.offset) { _, token in note(token.text) }
            } label: { note("Tokens with another color in dark: \(left.count)") }
        }
        ForEach(imported.apart ?? [], id: \.screen) { other in
            note("Too different at \(other.report.widths.map { "\(Int($0.width))" }.formatted(.list(type: .and))) wide to be the same screen, so that is “\(other.name)”.")
        }
        if report.lost.isEmpty { note("Nothing was left out.") }
        else {
            DisclosureGroup {
                ForEach(report.lost) { note($0.count == 1 ? $0.text : "\($0.text) (\($0.count) times)") }
            } label: { note("Left out: \(report.lost.count) kind\(report.lost.count == 1 ? "" : "s") of things") }
        }
        if !report.unclear.isEmpty {
            DisclosureGroup {
                ForEach(Array(report.unclear.enumerated()), id: \.offset) { _, value in
                    note("\(value.value) could be \(value.tokens.formatted(.list(type: .or)))")
                }
            } label: { note("Fits several tokens, so left as it is: \(report.unclear.count)") }
        }
        if !imported.problems.isEmpty {
            DisclosureGroup {
                ForEach(Array(imported.problems.enumerated()), id: \.offset) { _, problem in note(problem.message) }
            } label: { note("Accessibility problems the app has: \(imported.problems.count)") }
        }
        if report.raw > 0 { note("\(report.raw) value\(report.raw == 1 ? " has" : "s have") no token.") }
        if imported.inOtherModes > 0 { note("\(imported.inOtherModes) more problem\(imported.inOtherModes == 1 ? "" : "s") in other modes, such as dark. Colors with no token stay the same there.") }
    }

    private func note(_ text: String) -> some View {
        Text(text).font(.ui(.callout)).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
    }
}
