import Foundation
import QuartzCore

// Showing the box of every text on the canvas, and which texts don't fit
// theirs, in the language and modes in view. Only a way of looking: the app
// keeps the choice, and no file has it.

/// An outline around each text's box: thin where the text fits, and thick with
/// a warning sign at the corner where it doesn't, so color isn't the only
/// difference. White underneath keeps them visible on any design. Solid and
/// orange, they differ from the dashes around the selection.
final class TextBoxOutlines: CALayer {
    private let under = CAShapeLayer()
    private let fits = CAShapeLayer()
    private let problems = CAShapeLayer()
    private let signs = CAShapeLayer()
    private let marks = CAShapeLayer()

    /// At least 5:1 against the white under it.
    private static let warning = CGColor(srgbRed: 0xB3 / 255, green: 0x47 / 255, blue: 0, alpha: 1)
    private static let white = CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1)

    override init() {
        super.init()
        for l in [under, fits, problems, signs, marks] {
            l.fillColor = nil
            addSublayer(l)
        }
        under.strokeColor = Self.white
        problems.strokeColor = Self.warning
        signs.fillColor = Self.warning
        signs.strokeColor = Self.white
        signs.lineWidth = 1.5
        signs.lineJoin = .round
        marks.fillColor = Self.white
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// Boxes are in view points. Call with Core Animation actions off.
    func update(_ boxes: [(rect: CGRect, problem: Bool)], contrast: Bool) {
        let wide: CGFloat = contrast ? 3 : 2
        fits.lineWidth = contrast ? 1.5 : 1
        fits.strokeColor = contrast ? CGColor(srgbRed: 0, green: 0, blue: 0, alpha: 1) : CGColor(srgbRed: 0.35, green: 0.35, blue: 0.35, alpha: 1)
        problems.lineWidth = wide
        let all = CGMutablePath(), fitting = CGMutablePath(), bad = CGMutablePath()
        let triangles = CGMutablePath(), exclamations = CGMutablePath()
        for box in boxes {
            // Just outside, so it doesn't cover the edges of letters.
            let line = box.rect.insetBy(dx: -wide / 2, dy: -wide / 2)
            (box.problem ? bad : fitting).addRect(line)
            all.addRect(line.insetBy(dx: -1, dy: -1))
            guard box.problem else { continue }
            let at = CGPoint(x: box.rect.maxX, y: box.rect.minY)
            triangles.addLines(between: [CGPoint(x: at.x, y: at.y - 9), CGPoint(x: at.x + 9, y: at.y + 7), CGPoint(x: at.x - 9, y: at.y + 7)])
            triangles.closeSubpath()
            exclamations.addRect(CGRect(x: at.x - 1, y: at.y - 4, width: 2, height: 6))
            exclamations.addEllipse(in: CGRect(x: at.x - 1.2, y: at.y + 3.2, width: 2.4, height: 2.4))
        }
        under.lineWidth = wide
        under.path = all
        fits.path = fitting
        problems.path = bad
        signs.path = triangles
        marks.path = exclamations
    }
}
