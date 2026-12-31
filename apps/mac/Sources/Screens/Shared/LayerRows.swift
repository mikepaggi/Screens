import Foundation

/// A layer in the layers list, and the frames it is inside, outermost first.
struct LayerListRow {
    let node: DocNode
    let path: [String]
    var depth: Int { path.count }
    var isGroup: Bool { !node.listedChildren.isEmpty }
}

extension DocScreen {
    /// The layers to list, without those inside the ones that are `closed`. They
    /// are flat because SwiftUI's outline rows linger after a group loses its last child.
    func layerRows(closed: Set<String>) -> [LayerListRow] {
        var out: [LayerListRow] = []
        func go(_ nodes: [DocNode], _ path: [String]) {
            for n in nodes {
                out.append(LayerListRow(node: n, path: path))
                if !closed.contains(n.id) { go(n.listedChildren, path + [n.id]) }
            }
        }
        go(children, [])
        return out
    }
}
