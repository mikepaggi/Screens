import Foundation

extension DocNode {
    var symbol: String {
        if isSlotFrame { return "square.dashed" }
        if component != nil { return "square.on.square" }
        switch kind {
        case "frame": return "rectangle.dashed"
        case "text": return "textformat"
        case "image": return "photo"
        case "ellipse": return "circle"
        case "path": return "scribble"
        default: return "rectangle"
        }
    }
}
