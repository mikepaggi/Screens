import QuartzCore
import UIKit

/// Names, outlines and notes over All Screens, which the core draws without.
final class AllScreensOverlay: CALayer {
    private let sections = CAShapeLayer(), explorations = CAShapeLayer(), picked = CAShapeLayer()
    private let texts = CALayer()

    override init() {
        super.init()
        for l in [sections, explorations, picked] {
            l.fillColor = nil
            addSublayer(l)
        }
        explorations.lineDashPattern = [8, 5]
        addSublayer(texts)
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    @MainActor
    func update(_ all: AllScreensReply, model: DocumentModel, view: CanvasUIView, scale: CGFloat) {
        let traits = view.traitCollection, contrast = traits.accessibilityContrast == .high
        func color(_ c: UIColor) -> CGColor { c.resolvedColor(with: traits).cgColor }
        let accent = color(view.tintColor), quiet = color(contrast ? .label : .secondaryLabel)
        var made: [CALayer] = []

        func text(_ words: String, size: CGFloat, weight: UIFont.Weight, _ ink: CGColor, in frame: CGRect, wraps: Bool = false) {
            let l = CATextLayer()
            l.string = words
            l.font = UIFont.systemFont(ofSize: size, weight: weight)
            l.fontSize = size
            l.contentsScale = scale
            l.truncationMode = .end
            l.isWrapped = wraps
            l.foregroundColor = ink
            l.frame = frame
            made.append(l)
        }
        /// Names keep their size as the canvas zooms, and follow the text size.
        func name(_ words: String, over r: CGRect, style: UIFont.TextStyle, width: CGFloat, _ weight: UIFont.Weight, _ ink: CGColor) {
            let size = min(UIFont.preferredFont(forTextStyle: style, compatibleWith: traits).pointSize, 28), height = ceil(size * 1.3)
            text(words, size: size, weight: weight, ink, in: CGRect(x: r.minX, y: r.minY - height - 4, width: width, height: height))
        }

        let around = CGMutablePath(), dashed = CGMutablePath(), chosen = CGMutablePath()
        for s in all.sections {
            let r = view.viewRect(s.rect), open = model.isPicked(.section(s)), corner = min(12, r.width / 2, r.height / 2)
            around.addRoundedRect(in: r, cornerWidth: corner, cornerHeight: corner)
            if open { chosen.addRoundedRect(in: r, cornerWidth: corner, cornerHeight: corner) }
            name(model.project?.section(s.id)?.name ?? s.id, over: r, style: .headline, width: max(r.width, 160), .semibold, open ? accent : color(.label))
        }
        let gap = AllScreensReply.gap * view.zoom
        for s in all.screens {
            let r = view.viewRect(s.rect), open = model.isPicked(.screen(s)), info = model.project?.screen(s.id)
            if open {
                chosen.addRect(r.insetBy(dx: -4, dy: -4))
            } else if info?.isExploration == true {
                dashed.addRect(r.insetBy(dx: -4, dy: -4))
            }
            // Zoomed far out there is no room, but the picked one still says.
            guard gap >= 24 || open else { continue }
            let title = info.map { $0.isExploration ? "\($0.name) · \(model.explorationTitle($0))" : $0.name } ?? s.id
            name(title, over: r.offsetBy(dx: 0, dy: -2), style: .caption1, width: max(r.width + gap - 8, open ? 160 : 0), open ? .semibold : .regular, open ? accent : quiet)
        }
        for n in all.notes {
            let r = view.viewRect(n.rect), open = model.isPicked(.note(n)), card = CALayer()
            card.frame = r
            card.cornerRadius = min(6, r.width / 4)
            card.backgroundColor = color(Self.note)
            card.borderColor = open ? accent : color(contrast ? .label : .separator)
            card.borderWidth = contrast ? 2 : 1
            if open { card.borderWidth = contrast ? 4 : 2.5 }
            made.append(card)
            // It grows with the canvas, but starts large enough to read.
            let size = max(18 * view.zoom, min(UIFont.preferredFont(forTextStyle: .caption1, compatibleWith: traits).pointSize, 28))
            guard r.width >= size * 4 else { continue }
            text(NoteText.of(model.noteMarkdown(n)).spoken, size: size, weight: .regular, color(.label), in: r.insetBy(dx: size * 0.7, dy: size * 0.7), wraps: true)
        }
        texts.sublayers = made
        sections.path = around
        sections.strokeColor = color(contrast ? .label : .separator)
        sections.lineWidth = contrast ? 2 : 1
        explorations.path = dashed
        explorations.strokeColor = quiet
        explorations.lineWidth = contrast ? 2.5 : 1.5
        picked.path = chosen
        picked.strokeColor = accent
        picked.lineWidth = contrast ? 4 : 2.5
    }

    /// The Mac app's note color.
    private static let note = UIColor { $0.userInterfaceStyle == .dark
        ? UIColor(red: 0x45 / 255, green: 0x3C / 255, blue: 0x1C / 255, alpha: 1)
        : UIColor(red: 0xFF / 255, green: 0xF3 / 255, blue: 0xC4 / 255, alpha: 1) }
}
