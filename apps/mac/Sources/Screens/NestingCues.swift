import AppKit
import SwiftUI

// How deep the selected layer is nested: broken outlines around the frames it
// is inside on the canvas, and indent guides in the layers panel.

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

/// Outlines the frames around the selection: dashes for the frame it is in,
/// and lighter dots for the ones around that. Thin, broken and gray, they
/// differ from the solid accent selection outline by more than color. White
/// underneath keeps them visible on any design, light or dark.
final class NestingOutlines: CALayer {
    private let under = CAShapeLayer()
    private let outer = CAShapeLayer()
    private let parent = CAShapeLayer()

    override init() {
        super.init()
        for l in [under, outer, parent] {
            l.fillColor = nil
            addSublayer(l)
        }
        under.strokeColor = NSColor.white.cgColor
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `frames` are in view points, innermost first. Call with Core Animation
    /// actions off: nothing here animates.
    func update(_ frames: [CGRect], around selection: CGRect) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let rects = Self.spread(frames, around: selection, by: contrast ? 5 : 3)
        func path(_ rects: some Sequence<CGRect>) -> CGPath {
            let path = CGMutablePath()
            rects.forEach { path.addRect($0) }
            return path
        }
        under.path = path(rects)
        parent.path = path(rects.prefix(1))
        outer.path = path(rects.dropFirst())
        for l in [under, parent] { l.lineWidth = contrast ? 2 : 1 }
        outer.lineWidth = contrast ? 1.5 : 1
        parent.lineDashPattern = contrast ? [6, 3] : [4, 2]
        outer.lineDashPattern = contrast ? [3, 3] : [1.5, 2.5]
        parent.strokeColor = NSColor(white: contrast ? 0 : 0.3, alpha: 1).cgColor
        outer.strokeColor = NSColor(white: contrast ? 0 : 0.45, alpha: 1).cgColor
    }

    /// Moves an edge out where it would sit on the outline inside it, as when
    /// a layer fills its frame, so every level shows as a line of its own.
    static func spread(_ frames: [CGRect], around selection: CGRect, by gap: CGFloat) -> [CGRect] {
        /// `at` is an edge's place, counted outward, and `line` where it is drawn.
        typealias Edge = (at: CGFloat, line: CGFloat)
        func next(_ inner: Edge, _ at: CGFloat) -> Edge {
            // A layer that sticks out of its frame leaves the frame's edge as it is.
            (at, at <= inner.at - gap ? at : max(at, inner.line + gap))
        }
        func edges(_ r: CGRect) -> [CGFloat] { [-r.minX, -r.minY, r.maxX, r.maxY] }
        var inner: [Edge] = edges(selection).map { ($0, $0) }
        return frames.map { r in
            inner = zip(inner, edges(r)).map(next)
            let (x, y) = (-inner[0].line, -inner[1].line)
            return CGRect(x: x, y: y, width: inner[2].line - x, height: inner[3].line - y)
        }
    }
}

/// A line for each frame a row of the layers panel is inside, under that
/// frame's arrow. The lines of the frames around the selection are thicker as
/// well as darker.
struct IndentGuides: View {
    /// How far each level is indented.
    static let step: CGFloat = 14

    /// The frames the row is inside, outermost first.
    let path: [String]
    let selected: Set<String>
    @Environment(\.colorSchemeContrast) private var contrast

    var body: some View {
        HStack(spacing: 0) {
            ForEach(path, id: \.self) { frame in
                let on = selected.contains(frame)
                Rectangle()
                    .fill(on ? AnyShapeStyle(.primary.opacity(contrast == .increased ? 1 : 0.6))
                          : AnyShapeStyle(.primary.opacity(contrast == .increased ? 0.5 : 0.18)))
                    .frame(width: on ? (contrast == .increased ? 3 : 2) : 1)
                    .frame(width: Self.step)
            }
        }
        .accessibilityHidden(true)
        .allowsHitTesting(false)
    }
}
