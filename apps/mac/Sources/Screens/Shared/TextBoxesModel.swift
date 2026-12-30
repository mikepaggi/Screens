import Foundation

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
