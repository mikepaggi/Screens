import CoreText
import Foundation

// Typing in a text layer on the canvas. Each app puts its system's own text view over
// the layer, without visible letters, as the canvas draws those with every key. What
// it edits, where it goes, its font and what is said about it are the same in both.

/// A text layer being typed in on the canvas.
struct CanvasTyping {
    let target: EditableText
    /// What the layer is called.
    let name: String
    /// The language typed in, where the text is a string shown in one.
    let language: String?
    /// The editor shows the text itself. That is for words the canvas shows differently,
    /// such as with examples in place of placeholders, so the cursor has nothing to match.
    let drawsText: Bool
    let style: TextInfo?
    /// The project's own files for the font.
    let fontFiles: [URL]
    /// The language the canvas was shown in.
    let locale: String?

    var node: String { target.node }
    var text: String { target.shown }
    var label: String { "\(language.map { "\($0) text" } ?? "Text") of \(name)" }

    /// What a screen reader says as it starts.
    var opening: String {
        let uses = target.string?.uses ?? 1
        return "Editing \(language.map { "\($0) " } ?? "")text\(uses > 1 ? ", used in \(uses) places" : ""). Return to save."
    }

    /// The edge lines start from, or nil for their middle.
    var startsLeft: Bool? {
        let isReversed = style?.rightToLeft == true
        return switch style?.align ?? "start" {
        case "center": nil
        case "end": isReversed
        default: !isReversed
        }
    }

    // MARK: Where the editor goes

    /// The editor's frame for a layer at `box`. A text that `wraps` there does so in the
    /// editor too. Any other gets the width it needs, so that no character hides on a second line.
    func frame(over box: CGRect, wraps: Bool, needs width: CGFloat, height: CGFloat) -> CGRect {
        let width = wraps ? max(box.width, 40) : max(box.width, width, 40)
        // Extra width grows away from the text's alignment edge, as the layer does.
        let x = switch startsLeft {
        case nil: box.midX - width / 2
        case false?: box.maxX - width
        case true?: box.minX
        }
        return CGRect(x: x, y: box.minY, width: width, height: max(box.height, height))
    }

    /// How wide a text is on one line, with room for the cursor.
    static func width(of text: String, in font: CTFont) -> CGFloat {
        let widest = text.components(separatedBy: "\n").map { line in
            CTLineGetTypographicBounds(CTLineCreateWithAttributedString(NSAttributedString(string: line, attributes: [
                NSAttributedString.Key(kCTFontAttributeName as String): font,
            ])), nil, nil, nil)
        }.max() ?? 0
        return ceil(widest) + 2
    }

    // MARK: Its font

    /// How both systems give a weight for the CSS one (100–900) that the layer uses.
    var weight: CGFloat {
        switch style?.fontWeight ?? 400 {
        case ..<150: -0.8
        case ..<250: -0.6
        case ..<350: -0.4
        case ..<450: 0
        case ..<550: 0.23
        case ..<650: 0.3
        case ..<750: 0.4
        case ..<850: 0.56
        default: 0.62
        }
    }

    private var isItalic: Bool { style?.fontStyle == "italic" }

    /// The font the canvas draws with, so that the cursor and selection land on its letters:
    /// the project's own when it has the family, else the installed one. Nil for the system's.
    func font(size: CGFloat) -> CTFont? {
        guard let family = style?.fontFamily else { return nil }
        if let font = projectFont(family, size: size) { return font }
        let traits = [kCTFontWeightTrait: weight] as CFDictionary
        func installed(_ family: String) -> CTFont? {
            let wanted = CTFontDescriptorCreateWithAttributes([kCTFontFamilyNameAttribute: family, kCTFontTraitsAttribute: traits] as CFDictionary)
            guard CTFontDescriptorCreateMatchingFontDescriptor(wanted, Set([kCTFontFamilyNameAttribute as String]) as CFSet) != nil else { return nil }
            let slanted = isItalic ? CTFontDescriptorCreateCopyWithSymbolicTraits(wanted, .traitItalic, .traitItalic) : nil
            return CTFontCreateWithFontDescriptor(slanted ?? wanted, size, nil)
        }
        #if os(iOS)
        // What the core draws with on iPadOS when a font is missing, which is most of them there.
        return installed(family) ?? (family.lowercased() == "system-ui" ? nil : installed("Helvetica"))
        #else
        return installed(family)
        #endif
    }

    /// The font in the project's files closest to the weight, italic or upright as asked if
    /// there is one. The files are read without registering them, so one project's fonts
    /// never show up in another project's window.
    private func projectFont(_ family: String, size: CGFloat) -> CTFont? {
        func distance(_ font: CTFontDescriptor) -> CGFloat {
            let traits = CTFontDescriptorCopyAttribute(font, kCTFontTraitsAttribute) as? [CFString: Any]
            let own = (traits?[kCTFontWeightTrait] as? NSNumber).map { CGFloat($0.doubleValue) } ?? 0
            let symbolic = CTFontSymbolicTraits(rawValue: (traits?[kCTFontSymbolicTrait] as? NSNumber)?.uint32Value ?? 0)
            return abs(own - weight) + (symbolic.contains(.traitItalic) == isItalic ? 0 : 10)
        }
        let closest = fontFiles
            .flatMap { CTFontManagerCreateFontDescriptorsFromURL($0 as CFURL) as? [CTFontDescriptor] ?? [] }
            .filter { (CTFontDescriptorCopyAttribute($0, kCTFontFamilyNameAttribute) as? String)?.caseInsensitiveCompare(family) == .orderedSame }
            .min { distance($0) < distance($1) }
        guard let closest else { return nil }
        let font = CTFontCreateWithFontDescriptor(closest, size, nil)
        // The weights a variable font has names for are only some of them.
        let weightAxis = 0x7767_6874 // "wght"
        let axes = CTFontCopyVariationAxes(font) as? [[String: Any]] ?? []
        guard axes.contains(where: { $0[kCTFontVariationAxisIdentifierKey as String] as? Int == weightAxis }) else { return font }
        let exact = [kCTFontVariationAttribute: [weightAxis: style?.fontWeight ?? 400]] as CFDictionary
        return CTFontCreateCopyWithAttributes(font, size, nil, CTFontDescriptorCreateWithAttributes(exact))
    }
}

extension DocumentModel {
    /// Whether a layer is a text with words of its own, which can be typed in.
    func canType(in id: String?) -> Bool {
        guard let id else { return false }
        return reply?.screen.node(id)?.kind == "text" && sources[id]?["text"]?.string != nil
    }

    /// What typing in the selected layer on the canvas edits; nil when it is no text. A string
    /// is changed in the language shown, starting from the words on the canvas when it
    /// has no translation.
    func typing() -> CanvasTyping? {
        guard canType(in: selection), let node = selectedNode else { return nil }
        let target = editableText("text", of: node.id)
        return CanvasTyping(target: target, name: node.displayName, language: target.locale.map(languageName),
                            drawsText: target.shown != node.text?.content, style: node.text,
                            fontFiles: fontFiles(for: node.text?.fontFamily), locale: viewLocale)
    }
}
