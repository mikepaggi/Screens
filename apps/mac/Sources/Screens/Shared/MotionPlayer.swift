import Foundation
import QuartzCore

// Playing images that move, such as Lottie animations. The core draws each
// frame; this only keeps the time, for the canvas of either app.

/// What `MotionPlayer` needs from a canvas.
@MainActor
protocol MotionCanvas: AnyObject {
    /// In a window, with nothing in its place.
    var isOnShow: Bool { get }
    func displayLink(target: Any, selector: Selector) -> CADisplayLink
    /// Draws the design alone, which is all that changes as images move.
    func drawFrame()
    func redraw()
    func motionChanged(_ motion: CanvasMotion)
    /// Has the screen reader say something.
    func say(_ message: String)
}

/// The clock of the images that move on a canvas. They start together when a
/// screen is shown, unless Reduce Motion is on or the person paused them.
@MainActor
final class MotionPlayer: NSObject {
    private enum Clock {
        /// Each image shows its still frame.
        case still
        case running(since: CFTimeInterval)
        case paused(at: Double)
    }

    private var clock = Clock.still
    /// Whether what is shown next should play.
    private var plays: Bool
    private var reduced: Bool
    private var shown: [String?]?
    private var motion = CanvasMotion.none
    private weak var view: MotionCanvas?
    private var link: CADisplayLink?
    /// The time from which the canvas looks different.
    private var next = 0.0
    /// When the display's current refresh was, while drawing for it. Its refreshes are evenly
    /// apart, which the moments this gets to run are not, so frames stay up for equally long.
    private var refresh: CFTimeInterval?

    /// `reduced` is whether Reduce Motion is on.
    init(reduced: Bool) {
        self.reduced = reduced
        plays = !reduced
    }

    /// Seconds since the images started, or nil to show them still.
    var time: Double? {
        switch clock {
        case .still: nil
        case .running(let since): max(0, (refresh ?? CACurrentMediaTime()) - since)
        case .paused(let at): at
        }
    }

    /// Another screen, breakpoint or state starts from the beginning.
    func show(_ what: [String?]) {
        guard what != shown else { return }
        shown = what
        clock = plays ? .running(since: CACurrentMediaTime()) : .still
    }

    /// Draws the next frame only while something in view moves, and not before it is due.
    func drew(_ motion: CanvasMotion, next: Double, in view: MotionCanvas) {
        self.view = view
        self.next = next
        // The core says what would go on moving; it doesn't know the clock is stopped.
        var motion = motion
        if case .paused = clock, motion.isPlaying { motion = .stopped }
        self.motion = motion
        view.motionChanged(motion)
        guard motion == .inView, view.isOnShow else { return stop() }
        guard link == nil else { return }
        let link = view.displayLink(target: self, selector: #selector(tick))
        link.preferredFrameRateRange = CAFrameRateRange(minimum: 24, maximum: 60, preferred: 60)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    func stop() {
        link?.invalidate()
        link = nil
    }

    @objc private func tick() {
        // The canvas redraws when it is back.
        guard let view, view.isOnShow else { return stop() }
        refresh = link?.timestamp
        defer { refresh = nil }
        guard let time, time >= next else { return }
        view.drawFrame()
    }

    func toggle() {
        if motion.isPlaying {
            plays = false
            clock = .paused(at: time ?? 0)
        } else {
            plays = true
            // Goes on where it was paused; what came to its end starts again.
            if case .paused(let at) = clock {
                clock = .running(since: CACurrentMediaTime() - at)
            } else {
                clock = .running(since: CACurrentMediaTime())
            }
        }
        view?.redraw()
        // The button's new name isn't read by itself.
        view?.say(plays ? "Motion playing" : "Motion paused")
    }

    /// Turning on Reduce Motion stops everything at its still frame. Returns
    /// whether it was turned on or off.
    func reduceMotion(_ now: Bool) -> Bool {
        guard now != reduced else { return false }
        reduced = now
        plays = !now
        clock = plays ? .running(since: CACurrentMediaTime()) : .still
        return true
    }
}

extension DocumentModel {
    /// How a layer's image moves; nil when it doesn't.
    func motion(of node: DocNode) -> MotionReply.Motion? {
        guard let src = node.src else { return nil }
        return try? core?.call(["cmd": "motion", "src": src], as: MotionReply.self).motion
    }
}

extension MotionReply.Motion {
    /// "2 seconds", "1.5 seconds".
    var length: String {
        let tenths = (duration * 10).rounded() / 10
        let digits = duration < 10 && tenths != tenths.rounded() ? 1 : 0
        return Duration.seconds(duration).formatted(.units(allowed: [.minutes, .seconds], width: .wide, fractionalPart: .show(length: digits)))
    }
}
