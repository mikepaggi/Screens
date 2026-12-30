// Tests a project in a folder picked in Files, for issue 396. A throwaway: it
// writes what happened in a log to share, and isn't the start of the iPad app.
import SwiftUI
import UniformTypeIdentifiers

@main
struct FilesTestApp: App {
    @StateObject private var test = FilesTest()

    var body: some Scene {
        WindowGroup { FilesTestView(test: test) }
    }
}

@MainActor
final class FilesTest: ObservableObject {
    @Published private(set) var project: Project?
    @Published private(set) var screens: [String] = []
    @Published var screen = ""
    @Published private(set) var version = 0
    /// Kept between launches, as quitting is part of the test.
    @Published private(set) var log = UserDefaults.standard.stringArray(forKey: "log") ?? [] {
        didSet { UserDefaults.standard.set(log, forKey: "log") }
    }
    @Published private(set) var busy = false
    /// Tells the app that owns the folder about reads and writes. Off shows
    /// whether plain file access, as on the Mac, is enough.
    @Published var coordinates = true

    private static let bookmarkKey = "folder"
    private let queue = DispatchQueue(label: "core")
    private var access: URL?
    private var checking = false

    func say(_ text: String) {
        log.append("\(Date.now.formatted(date: .omitted, time: .standard))  \(text)")
        NSLog("files test: %@", text)
    }

    func clearLog() { log = [] }

    // MARK: Opening

    func reopen() {
        guard project == nil, !busy, let data = UserDefaults.standard.data(forKey: Self.bookmarkKey) else { return }
        do {
            var stale = false
            let url = try URL(resolvingBookmarkData: data, bookmarkDataIsStale: &stale)
            say("REOPEN: found the last folder without picking it\(stale ? " (bookmark is stale)" : "")")
            open(url)
        } catch {
            say("FAILED: could not find the last folder again: \(error.localizedDescription)")
        }
    }

    func open(_ url: URL) {
        let allowed = url.startAccessingSecurityScopedResource()
        say("OPEN: \(url.lastPathComponent), access \(allowed ? "given" : "NOT given")")
        project = nil
        (screens, screen) = ([], "")
        access?.stopAccessingSecurityScopedResource()
        access = allowed ? url : nil
        do {
            UserDefaults.standard.set(try url.bookmarkData(), forKey: Self.bookmarkKey)
        } catch {
            say("FAILED: could not remember the folder: \(error.localizedDescription)")
        }
        busy = true
        let (queue, coordinates) = (queue, coordinates)
        queue.async {
            let waiting = Self.notDownloaded(in: url)
            let start = Date.now
            let result = Result { () throws -> (Project, [String: Any]) in
                try Self.coordinate(coordinates, url, writing: false) {
                    let project = try Project(url, on: queue)
                    return (project, project.call(["cmd": "project"]))
                }
            }
            let seconds = Date.now.timeIntervalSince(start)
            DispatchQueue.main.async { self.opened(result, seconds: seconds, waiting: waiting) }
        }
    }

    private func opened(_ result: Result<(Project, [String: Any]), Error>, seconds: Double, waiting: Int) {
        busy = false
        say("\(waiting) files were not downloaded before opening")
        switch result {
        case .failure(let error):
            say("FAILED: could not open the project: \(error.localizedDescription)")
        case .success((let project, let about)):
            self.project = project
            screens = (about["screens"] as? [[String: Any]] ?? []).compactMap { $0["id"] as? String }
            screen = screens.first ?? ""
            say("OPENED: \(screens.count) screens in \(String(format: "%.2f", seconds)) s")
            let system = about["designSystem"] as? [String: Any]
            if let library = system?["library"] as? [String: Any] {
                say("LIBRARY: \(library["path"] ?? "?"), \(library["missing"].map { "NOT available: \($0)" } ?? "available")")
            }
        }
    }

    /// Files a sync service has listed but not downloaded.
    nonisolated private static func notDownloaded(in folder: URL) -> Int {
        let keys: [URLResourceKey] = [.isUbiquitousItemKey, .ubiquitousItemDownloadingStatusKey]
        let files = FileManager.default.enumerator(at: folder, includingPropertiesForKeys: keys)
        return (files?.compactMap { $0 as? URL } ?? []).filter {
            let values = try? $0.resourceValues(forKeys: Set(keys))
            return values?.ubiquitousItemDownloadingStatus == .notDownloaded
        }.count
    }

    // MARK: Changing

    func addComment() {
        guard let project, !screen.isEmpty else { return }
        let (screen, coordinates) = (screen, coordinates)
        let text = "Files test, \(Date.now.formatted(.iso8601))"
        busy = true
        project.queue.async {
            let result = Result {
                try Self.coordinate(coordinates, project.folder, writing: true) {
                    let reply = project.call(["cmd": "add_comment", "screen": screen, "text": text, "author": "iPad"])
                    if reply["ok"] as? Bool == false { throw Failure(reply["error"] as? String ?? "Unknown error") }
                }
                // Read again from the disk, not from the core.
                let file = project.folder.appending(path: "screens/\(screen).json")
                guard try String(contentsOf: file, encoding: .utf8).contains(text) else { throw Failure("The file doesn't have the comment") }
            }
            DispatchQueue.main.async {
                self.busy = false
                switch result {
                case .success: self.say("SAVED: \"\(text)\" is in screens/\(screen).json here. Look for it on the computer or in the git app")
                case .failure(let error): self.say("FAILED: could not save the comment: \(error.localizedDescription)")
                }
            }
        }
    }

    /// What the Mac app does every half second. Skipped while the last check is
    /// still waiting for a file.
    func checkOutside() {
        guard let project, !busy, !checking else { return }
        checking = true
        project.queue.async {
            let start = Date.now
            let reply = project.call(["cmd": "reload_if_changed"])
            let seconds = Date.now.timeIntervalSince(start)
            DispatchQueue.main.async {
                self.checking = false
                guard self.project === project else { return }
                if reply["ok"] as? Bool == false { self.say("FAILED: could not check for changes: \(reply["error"] ?? "?")") }
                if seconds > 1 { self.say("SLOW: checking for changes took \(String(format: "%.1f", seconds)) s") }
                if let outside = reply["outside"] as? [String: Any] {
                    self.say("CHANGED OUTSIDE: \((outside["files"] as? [String] ?? []).joined(separator: ", "))")
                    self.version += 1
                }
            }
        }
    }

    nonisolated private static func coordinate<T>(_ on: Bool, _ url: URL, writing: Bool, _ work: () throws -> T) throws -> T {
        guard on else { return try work() }
        var (refused, result): (NSError?, Result<T, Error>?) = (nil, nil)
        let coordinator = NSFileCoordinator()
        if writing {
            coordinator.coordinate(writingItemAt: url, options: .forMerging, error: &refused) { _ in result = Result(catching: work) }
        } else {
            coordinator.coordinate(readingItemAt: url, options: [], error: &refused) { _ in result = Result(catching: work) }
        }
        if let refused { throw refused }
        return try result!.get()
    }
}

struct FilesTestView: View {
    @ObservedObject var test: FilesTest
    @State private var picking = false
    @Environment(\.scenePhase) private var phase

    var body: some View {
        NavigationSplitView {
            List {
                Section("Test") {
                    Button("Choose Project Folder", systemImage: "folder") { picking = true }
                    Button("Add Comment", systemImage: "text.bubble") { test.addComment() }.disabled(test.project == nil)
                    Picker("Screen", selection: $test.screen) { ForEach(test.screens, id: \.self) { Text($0).tag($0) } }
                    Toggle("Coordinate file access", isOn: $test.coordinates)
                    ShareLink("Share Log", item: test.log.joined(separator: "\n"))
                    Button("Clear Log", systemImage: "trash", role: .destructive) { test.clearLog() }
                    if test.busy { ProgressView("Working") }
                }
                Section("Log") {
                    ForEach(Array(test.log.enumerated().reversed()), id: \.offset) { Text($1).font(.footnote).textSelection(.enabled) }
                }
            }
            .navigationTitle("Files Test")
        } detail: {
            if let project = test.project, !test.screen.isEmpty {
                ScreenView(project: project, screen: test.screen, version: test.version).ignoresSafeArea()
            } else {
                ContentUnavailableView("No Project", systemImage: "folder", description: Text("Choose the folder that has screens.json in it."))
            }
        }
        .navigationSplitViewStyle(.balanced)
        .fileImporter(isPresented: $picking, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url): test.open(url)
            case .failure(let error): test.say("FAILED: the picker gave no folder: \(error.localizedDescription)")
            }
        }
        .task { test.reopen() }
        .onReceive(Timer.publish(every: 1, on: .main, in: .common).autoconnect()) { _ in
            if phase == .active { test.checkOutside() }
        }
    }
}
