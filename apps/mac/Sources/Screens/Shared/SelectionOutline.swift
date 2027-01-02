import CoreGraphics
import Foundation
import QuartzCore

extension CGColor {
    /// This color for a mark on the design, whose colors don't follow the app's
    /// appearance: a white screen stays white while the app is dark. Keeps the hue,
    /// and is darker only where it has less than 4.5:1 against white. Black still
    /// gets 4.6:1 or more.
    var onDesign: CGColor {
        guard let c = converted(to: CGColorSpace(name: CGColorSpace.sRGB)!, intent: .defaultIntent, options: nil),
              let parts = c.components, parts.count == 4 else { return self }
        let linear = parts.prefix(3).map { v in
            let v = min(max(v, 0), 1)
            return v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
        }
        let luminance = 0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2], most = 1.05 / 4.5 - 0.05
        guard luminance > most else { return c }
        let rgb = linear.map { v in
            let v = v * most / luminance
            return v <= 0.0031308 ? v * 12.92 : 1.055 * pow(v, 1 / 2.4) - 0.055
        }
        return CGColor(srgbRed: rgb[0], green: rgb[1], blue: rgb[2], alpha: c.alpha)
    }
}

/// The outline around the selected layer. A white edge underneath shows it on dark
/// designs, and on ones of about its own color.
final class SelectionOutline: CALayer {
    private let keyline = CAShapeLayer()
    private let line = CAShapeLayer()
    /// What the line is drawn in.
    var color: CGColor? { line.strokeColor }

    override init() {
        super.init()
        for l in [keyline, line] {
            l.fillColor = nil
            addSublayer(l)
        }
        keyline.strokeColor = CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1)
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `rect` is the layer's, in view points. Call with Core Animation actions off.
    func show(_ rect: CGRect?, color: CGColor, width: CGFloat) {
        let path = rect.map { CGPath(rect: $0.insetBy(dx: -1, dy: -1), transform: nil) }
        for l in [keyline, line] { l.path = path }
        line.strokeColor = color.onDesign
        line.lineWidth = width
        keyline.lineWidth = width + 2
    }
}
