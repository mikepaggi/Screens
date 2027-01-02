import AppKit

// What only the Mac app needs for changing spacing on the canvas. The handles, their
// drawing and what a drag does are in `Shared/SpacingOverlay.swift`, and the menu in
// `Shared/Views/SpacingMenu.swift`.

extension SpacingHandle {
    var cursor: NSCursor { horizontal ? .resizeLeftRight : .resizeUpDown }
}

/// A padding side or the gap as a slider for assistive technology, stepping
/// through the tokens. Kept while its frame is selected, so VoiceOver stays on
/// it as the value changes.
final class SpacingElement: CanvasElement {
    var step: ((_ up: Bool) -> Void)?

    override func accessibilityPerformIncrement() -> Bool {
        step?(true)
        return step != nil
    }

    override func accessibilityPerformDecrement() -> Bool {
        step?(false)
        return step != nil
    }
}
