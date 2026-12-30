import AppKit
import SwiftUI

// Component slots: the frames of an instance that take layers of its own. In
// the file those layers are the instance's `children`, each naming its slot.
// Here a slot stands between them, as a frame does: it is a row in the layers
// panel, an outline on the canvas, and somewhere to put layers.

/// Outlines an instance's slots: long purple dashes on white, so they read on
/// any design and differ from the gray outlines of frames by more than color.
final class SlotOutlines: CALayer {
    private let under = CAShapeLayer()
    private let line = CAShapeLayer()
    private var labels: [CATextLayer] = []

    override init() {
        super.init()
        for l in [under, line] {
            l.fillColor = nil
            addSublayer(l)
        }
    }

    override init(layer: Any) { super.init(layer: layer) }
    required init?(coder: NSCoder) { fatalError() }

    /// `slots` are in view points. The selected one has the selection's outline
    /// in place of its own. Call with the view's appearance current and
    /// Core Animation actions off: nothing here animates.
    @MainActor
    func update(_ slots: [(rect: CGRect, label: String?, outlined: Bool)], scale: CGFloat) {
        let contrast = NSWorkspace.shared.accessibilityDisplayShouldIncreaseContrast
        let path = CGMutablePath()
        for slot in slots where slot.outlined { path.addRect(slot.rect) }
        under.path = path
        line.path = path
        under.lineWidth = contrast ? 4 : 3
        line.lineWidth = contrast ? 2 : 1
        line.lineDashPattern = [8, 3]
        under.strokeColor = NSColor.white.withAlphaComponent(0.8).cgColor
        line.strokeColor = Palette.component.cgColor

        labels.forEach { $0.removeFromSuperlayer() }
        var taken: [CGRect] = []
        labels = slots.compactMap { rect, label, _ in
            guard let label else { return nil }
            let text = CATextLayer()
            let font = NSFont.systemFont(ofSize: TextSize.canvas(11), weight: .medium)
            text.string = label
            text.font = font
            text.fontSize = font.pointSize
            text.alignmentMode = .center
            text.contentsScale = scale
            text.foregroundColor = NSColor.textBackgroundColor.cgColor
            text.backgroundColor = Palette.component.cgColor
            text.cornerRadius = 3
            let size = (label as NSString).size(withAttributes: [.font: font])
            // On the line, at the end, away from the start of the content.
            let width = ceil(size.width) + 10, height = TextSize.canvas(15)
            text.frame = CGRect(x: rect.maxX - width, y: rect.minY - (height / 2).rounded(), width: width, height: height)
            // A low slot's name would cover the next one's, which goes beside it.
            while let other = taken.first(where: { $0.intersects(text.frame) }) { text.frame.origin.x = other.minX - width - 4 }
            taken.append(text.frame)
            addSublayer(text)
            return text
        }
    }
}

/// The selected slot: where it is, what it is for and how to fill it.
struct SlotSection: View {
    @ObservedObject var model: DocumentModel
    let id: String
    let slot: ShownSlot

    private var definition: ProjectInfo.ComponentInfo.Slot? {
        let component = model.sources[slot.instance]?["component"]?.string
        return model.project?.components.first { $0.id == component }?.slots?[slot.name]
    }

    var body: some View {
        let count = model.layers(in: slot).count
        Section {
            LabeledContent("In", value: model.layerName(slot.instance))
            if let definition { LabeledContent("Takes", value: definition.takes) }
            LabeledContent("Layers", value: count == 0 ? "None" : "\(count)")
        } header: {
            Text(model.layerName(id))
        } footer: {
            VStack(alignment: .leading, spacing: 4) {
                if let about = definition?.description { Text(about) }
                Text("To fill it, paste a layer, drag one in, or choose a tool and press Return on the canvas.")
            }
            .foregroundStyle(.secondary)
        }
    }
}
