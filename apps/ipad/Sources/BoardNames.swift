import QuartzCore
import UIKit

/// Names over the layouts when every breakpoint is shown side by side. The one
/// whose layers can be picked and commented on is in the accent color.
final class BoardNames: CALayer {
    @MainActor
    func update(_ model: DocumentModel, view: CanvasUIView, scale: CGFloat) {
        let traits = view.traitCollection
        let size = min(UIFont.preferredFont(forTextStyle: .subheadline, compatibleWith: traits).pointSize, 28), height = ceil(size * 1.3)
        // Zoomed out, a name can be wider than its layout. It then goes a line
        // above the one it would run into.
        var taken: [CGRect] = []
        sublayers = model.board.map { frame in
            let r = view.boardRect(frame.rect), picked = frame.breakpoint == model.breakpoint
            let font = UIFont.systemFont(ofSize: size, weight: picked ? .semibold : .regular)
            let width = ceil((frame.title as NSString).size(withAttributes: [.font: font]).width) + 2
            var place = CGRect(x: r.minX, y: r.minY - height - 4, width: width, height: height)
            while taken.contains(where: { $0.intersects(place.insetBy(dx: -4, dy: 1)) }) { place.origin.y -= height }
            taken.append(place)
            let l = CATextLayer()
            l.string = frame.title
            l.font = font
            l.fontSize = size
            l.contentsScale = scale
            let ink: UIColor = picked ? view.tintColor : traits.accessibilityContrast == .high ? .label : .secondaryLabel
            l.foregroundColor = ink.resolvedColor(with: traits).cgColor
            l.frame = place
            return l
        }
    }
}
