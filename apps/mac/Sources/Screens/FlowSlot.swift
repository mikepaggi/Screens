import CoreGraphics

/// A gap between the layers of an auto layout frame, found from a point: where
/// a layer dragged or placed there would go.
struct FlowSlot {
    /// How many of the layers come before it.
    let index: Int
    /// A line in the gap, to draw while dragging.
    let line: CGRect

    /// `rects` are the frame's flow layers in order. In a frame that `wraps`,
    /// the point first picks a line of layers, then a place on it.
    init?(at point: CGPoint, among rects: [CGRect], row: Bool, wraps: Bool, rightToLeft: Bool = false) {
        // Worked out left to right; the other way is its mirror image.
        func mirror(_ r: CGRect) -> CGRect {
            rightToLeft ? CGRect(x: -r.maxX, y: r.minY, width: r.width, height: r.height) : r
        }
        let point = rightToLeft ? CGPoint(x: -point.x, y: point.y) : point
        // Worked out as a row; a column is the same with x and y swapped.
        func turn(_ r: CGRect) -> CGRect {
            row ? r : CGRect(x: r.minY, y: r.minX, width: r.height, height: r.width)
        }
        let p = row ? point : CGPoint(x: point.y, y: point.x)
        let rects = rects.map { turn(mirror($0)) }
        guard !rects.isEmpty else { return nil }

        let bottom = { (l: Range<Int>) in l.map { rects[$0].maxY }.max() ?? 0 }
        let top = { (l: Range<Int>) in l.map { rects[$0].minY }.min() ?? 0 }
        // However a line is aligned, its layers overlap across it, and the
        // next line starts below them all.
        var lines: [Range<Int>] = [0..<1]
        for i in rects.indices.dropFirst() {
            let last = lines[lines.count - 1]
            if wraps, rects[i].minY >= bottom(last) - 0.01 {
                lines.append(i..<(i + 1))
            } else {
                lines[lines.count - 1] = last.lowerBound..<(i + 1)
            }
        }
        let picked = lines.indices.dropLast().first { p.y < (bottom(lines[$0]) + top(lines[$0 + 1])) / 2 }
        let line = lines[picked ?? lines.count - 1]

        let mark: CGRect
        if let next = line.first(where: { p.x < rects[$0].midX }) {
            let r = rects[next]
            index = next
            mark = CGRect(x: r.minX - 2, y: r.minY, width: 0, height: r.height)
        } else {
            let r = rects[line.upperBound - 1]
            index = line.upperBound
            mark = CGRect(x: r.maxX + 2, y: r.minY, width: 0, height: r.height)
        }
        self.line = mirror(turn(mark))
    }
}
