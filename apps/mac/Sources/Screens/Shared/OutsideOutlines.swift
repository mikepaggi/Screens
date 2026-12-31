import CoreText
import Foundation
import QuartzCore

extension LayerState {
    /// For outlines, which sit on the design's colors, not the app's. Each is
    /// 6:1 or more against the white keyline and the badge's white symbol.
    var outline: CGColor {
        switch self {
        case .added: CGColor(srgbRed: 0x11 / 255, green: 0x6F / 255, blue: 0x2C / 255, alpha: 1)
        case .changed: CGColor(srgbRed: 0x0B / 255, green: 0x57 / 255, blue: 0xD0 / 255, alpha: 1)
        case .removed: CGColor(srgbRed: 0xB8 / 255, green: 0x1E / 255, blue: 0x29 / 255, alpha: 1)
        }
    }
}

/// Outlines over the canvas for layers changed outside the app, drawn as in
/// the comparison with the last commit: added is solid with a plus, removed
/// dashed with a minus where the layer used to be, changed dotted with a
/// pencil, all on a white keyline so they show on any design.
final class OutsideOutlines: CALayer {
    private let keyline = CAShapeLayer()
    private var lines: [LayerState: CAShapeLayer] = [:]
    private var badges: [CALayer] = []
    /// The names of removed layers, whose place another layer may have now.
    private var names: [CATextLayer] = []
    private var pulse = 0
    private static let white = CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1)
    /// More than this is a change to the whole screen, where badges would
    /// hide the design. The lines still tell the kinds apart.
    private static let mostBadges = 60
    /// A badge's width, with its white edge.
    static let badgeSize: CGFloat = 19

    /// What each app has its own way to know or draw.
    struct Look {
        let contrast: Bool
        /// For the names of removed layers.
        let font: CTFont
        let nameHeight: CGFloat
        let longestName: CGFloat
        let badges: [LayerState: CGImage]
    }

    override init() {
        super.init()
        keyline.fillColor = nil
        keyline.strokeColor = Self.white
        addSublayer(keyline)
        for state in LayerState.allCases {
            let line = CAShapeLayer()
            line.strokeColor = state.outline
            // A removed layer leaves nothing to outline but its place.
            line.fillColor = state == .removed ? state.outline.copy(alpha: 0.08) : nil
            line.lineDashPattern = state.dash.map { NSNumber(value: Double($0)) }
            lines[state] = line
            addSublayer(line)
        }
        opacity = 0
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `marks` are in view points, and `clear` is the part of the canvas
    /// that nothing covers. Call inside a transaction without actions.
    @MainActor
    func update(_ marks: [(rect: CGRect, state: LayerState, title: String)], visible: CGRect, clear: CGRect, scale: CGFloat, look: Look) {
        let width: CGFloat = look.contrast ? 3 : 2
        let all = CGMutablePath()
        var paths = Dictionary(uniqueKeysWithValues: LayerState.allCases.map { ($0, CGMutablePath()) })
        let near = marks.filter { $0.rect.insetBy(dx: -20, dy: -20).intersects(visible) }
        for mark in near {
            let r = mark.rect.insetBy(dx: -2, dy: -2)
            all.addRect(r)
            paths[mark.state]?.addRect(r)
        }
        keyline.path = all
        keyline.lineWidth = width + (look.contrast ? 3 : 2)
        for (state, line) in lines {
            line.path = paths[state]
            line.lineWidth = width
        }
        paths = [:]
        let badged = marks.count > Self.mostBadges ? [] : near
        while badges.count < badged.count {
            let badge = CALayer()
            badges.append(badge)
            addSublayer(badge)
        }
        while badges.count > badged.count { badges.removeLast().removeFromSuperlayer() }
        let d = Self.badgeSize
        for (badge, mark) in zip(badges, badged) {
            badge.contents = look.badges[mark.state]
            badge.contentsScale = scale
            badge.frame = CGRect(x: mark.rect.minX - 2 - d / 2, y: mark.rect.minY - 2 - d / 2, width: d, height: d)
        }
        let gone = badged.filter { $0.state == .removed }
        while names.count < gone.count {
            let name = CATextLayer()
            name.alignmentMode = .center
            name.truncationMode = .end
            name.foregroundColor = Self.white
            name.backgroundColor = LayerState.removed.outline
            name.cornerRadius = 4
            names.append(name)
            addSublayer(name)
        }
        while names.count > gone.count { names.removeLast().removeFromSuperlayer() }
        let height = look.nameHeight
        for (name, mark) in zip(names, gone) {
            let text = "Removed: \(mark.title)"
            name.font = look.font
            name.fontSize = CTFontGetSize(look.font)
            name.string = text
            name.contentsScale = scale
            let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: [NSAttributedString.Key(kCTFontAttributeName as String): look.font]))
            let width = min(CTLineGetTypographicBounds(line, nil, nil, nil).rounded(.up) + 10, look.longestName, max(clear.width - 8, 40))
            // Above the outline, beside its badge, and not under the inspector.
            let x = mark.rect.minX + d / 2 + 2
            name.frame = CGRect(x: x < clear.maxX ? max(min(x, clear.maxX - width - 4), clear.minX + 4) : x, y: mark.rect.minY - 4 - height, width: width, height: height)
        }
    }

    /// Fades the outlines in or out, pulsing twice when `pulse` is new. When
    /// `still`, for Reduce Motion, they just appear and go.
    func show(_ on: Bool, pulse new: Int, still: Bool) {
        let was = opacity
        opacity = on ? 1 : 0
        if on, new != pulse {
            removeAllAnimations()
            if !still {
                let beat = CAKeyframeAnimation(keyPath: "opacity")
                beat.values = [0, 1, 0.3, 1, 0.3, 1]
                beat.duration = 2
                add(beat, forKey: "pulse")
            }
        } else if was != opacity, !still {
            let fade = CABasicAnimation(keyPath: "opacity")
            fade.fromValue = was
            fade.duration = 0.3
            removeAllAnimations()
            add(fade, forKey: "fade")
        }
        pulse = new
    }
}
