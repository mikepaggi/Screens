import Foundation

extension DocumentModel {
    /// The frames a layer is inside, innermost first.
    func ancestors(of id: String) -> [String] {
        var out: [String] = []
        var next = parents[id]
        while let frame = next {
            out.append(frame)
            next = parents[frame]
        }
        return out
    }

    /// Where a layer is nested, for VoiceOver: "Level 3, in Card". Nil at the
    /// top level.
    func nesting(of id: String) -> String? {
        let frames = ancestors(of: id)
        guard let frame = frames.first else { return nil }
        return "Level \(frames.count + 1), in \(layerName(frame))"
    }
}
