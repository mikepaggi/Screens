import AppKit
import SwiftUI

// Showing the box of every text on the canvas, and which texts don't fit
// theirs, in the language and modes in view. Only a way of looking: the app
// keeps the choice, and no file has it.

extension DocumentModel {
    static let textBoxesKey = "showTextBoxes"

    func setTextBoxes(_ on: Bool) {
        guard on != showTextBoxes else { return }
        showTextBoxes = on
        UserDefaults.standard.set(on, forKey: Self.textBoxesKey)
        guard on else { return announce("Text boxes hidden") }
        let count = textProblems.count
        announce("Showing text boxes. " + (count == 0 ? "All text fits." : count == 1 ? "1 problem." : "\(count) problems."))
    }

    /// Text that doesn't fit, as the canvas shows it.
    var textProblems: [Diagnostic] { reply?.textProblems ?? [] }

    /// Those that `diagnostics`, which is about the source language, can't have.
    var languageProblems: [Diagnostic] {
        guard viewLocale != nil else { return [] }
        let known = Set((reply?.diagnostics ?? []).filter { ($0.breakpoint == nil || $0.breakpoint == breakpoint) && ($0.state == nil || $0.state == state) }.map { [$0.code, $0.node ?? "", $0.message] })
        return textProblems.filter { !known.contains([$0.code, $0.node ?? "", $0.message]) }
    }

    /// What doesn't fit in each element VoiceOver finds. A problem inside a
    /// component is told on the element closest around it.
    func textProblems(among elements: [String]) -> [String: [String]] {
        textProblems.reduce(into: [:]) { out, problem in
            guard let node = problem.node else { return }
            let around = elements.filter { node == $0 || node.hasPrefix($0 + "/") }
            if let closest = around.max(by: { $0.count < $1.count }) { out[closest, default: []].append(problem.message) }
        }
    }
}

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
    private static let warning = NSColor(srgbRed: 0xB3 / 255, green: 0x47 / 255, blue: 0, alpha: 1).cgColor

    override init() {
        super.init()
        for l in [under, fits, problems, signs, marks] {
            l.fillColor = nil
            addSublayer(l)
        }
        under.strokeColor = NSColor.white.cgColor
        problems.strokeColor = Self.warning
        signs.fillColor = Self.warning
        signs.strokeColor = NSColor.white.cgColor
        signs.lineWidth = 1.5
        signs.lineJoin = .round
        marks.fillColor = NSColor.white.cgColor
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// Boxes are in view points. Call with Core Animation actions off.
    func update(_ boxes: [(rect: CGRect, problem: Bool)]) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let wide: CGFloat = contrast ? 3 : 2
        fits.lineWidth = contrast ? 1.5 : 1
        fits.strokeColor = NSColor(white: contrast ? 0 : 0.35, alpha: 1).cgColor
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
