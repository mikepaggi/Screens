import Foundation

/// Whose version to keep.
enum ConflictSide: String, CaseIterable {
    case mine, theirs
    var title: String { self == .mine ? "Yours" : "Theirs" }
    var other: ConflictSide { self == .mine ? .theirs : .mine }
}

/// What a pull can't decide by itself, from the core's `git_pull`.
struct GitConflicts: Decodable, Identifiable {
    struct File: Decodable, Identifiable {
        /// Relative to the project folder.
        let path: String
        let kind: GitStatus.Change.Kind
        let clashes: [Clash]
        var id: String { path }
    }

    /// One thing both sides changed: a layer, a token, a setting or a file.
    struct Clash: Decodable {
        enum Kind: String, Decodable { case layer, document, token, value, file }
        enum Did: String, Decodable { case changed, added, deleted }
        struct Field: Decodable, Hashable {
            let field: String
            let breakpoint: String?
            let state: String?
            var place: LayoutPlace { LayoutPlace(breakpoint: breakpoint, state: state) }
            let mine: String?
            let theirs: String?

            var name: String {
                let name = FieldChange(field: field.hasPrefix("$") ? String(field.dropFirst()) : field, before: nil, after: nil).name
                if let state { return "\(name) in \(stateTitle(state))" }
                return breakpoint.map { "\(name) at \($0)" } ?? name
            }
        }
        let key: String
        let kind: Kind
        let node: String?
        let title: String
        let mine: Did
        let theirs: Did
        let fields: [Field]

        func did(_ side: ConflictSide) -> Did { side == .mine ? mine : theirs }

        /// What happened, when it is more than fields with two values.
        var note: String? {
            switch (mine, theirs) {
            case (.changed, .changed): kind == .file ? "You both changed this file, and it can’t be merged in parts." : nil
            case (.added, .added): kind == .layer ? "You both added a layer with this id." : "You both added this."
            case (.deleted, _): "You deleted this. They changed it."
            case (_, .deleted): "You changed this. They deleted it."
            default: nil
            }
        }
    }

    let upstream: String
    /// The commits being merged.
    let mine: String
    let theirs: String
    let files: [File]

    var id: String { mine + theirs }
    var count: Int { files.reduce(0) { $0 + $1.clashes.count } }
    var title: String { count == 1 ? "1 conflict to resolve" : "\(count) conflicts to resolve" }
}
