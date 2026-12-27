import AppKit
import QuartzCore
import SwiftUI

// Images that move, such as Lottie animations: playing them on the canvas, the
// button that pauses them, and how one plays in the inspector. The core draws
// each frame; this only keeps the time.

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
    private var plays = !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    private var reduced = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
    private var shown: [String?]?
    private var motion = CanvasMotion.none
    private weak var view: CanvasNSView?
    private var link: CADisplayLink?
    /// The time from which the canvas looks different.
    private var next = 0.0
    /// When the display's current refresh was, while drawing for it. Its refreshes are evenly
    /// apart, which the moments this gets to run are not, so frames stay up for equally long.
    private var refresh: CFTimeInterval?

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
    func drew(_ motion: CanvasMotion, next: Double, in view: CanvasNSView) {
        self.view = view
        self.next = next
        // The core says what would go on moving; it doesn't know the clock is stopped.
        var motion = motion
        if case .paused = clock, motion.isPlaying { motion = .stopped }
        self.motion = motion
        view.onMotionChange?(motion)
        guard motion == .inView, view.window != nil else { return stop() }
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
        // Something from the library can cover the canvas, which then redraws when it is back.
        guard let view, !view.isHiddenOrHasHiddenAncestor else { return stop() }
        refresh = link?.timestamp
        defer { refresh = nil }
        guard let time, time >= next else { return }
        view.draw()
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
        view?.model?.announce(plays ? "Motion playing" : "Motion paused")
    }

    /// Turning on Reduce Motion stops everything at its still frame. Returns
    /// whether it was turned on or off.
    func displayOptionsChanged() -> Bool {
        let now = NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
        guard now != reduced else { return false }
        reduced = now
        plays = !now
        clock = plays ? .running(since: CACurrentMediaTime()) : .still
        return true
    }
}

/// Pauses and plays the images that move. On glass over the canvas, only there
/// while the canvas has any.
struct MotionControl: View {
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        if canvas.motion != .none {
            let playing = canvas.motion.isPlaying
            Button { canvas.view?.player.toggle() } label: {
                Label(playing ? "Pause Motion" : "Play Motion", systemImage: playing ? "pause.fill" : "play.fill")
                    .labelStyle(.iconOnly)
                    .font(.ui(upTo: barScale))
                    .frame(width: TextSize.scaled(28, upTo: barScale), height: TextSize.scaled(28, upTo: barScale))
                    .contentShape(.rect)
            }
            .help(playing ? "Pause Motion (⌥⌘P)" : "Play Motion (⌥⌘P)")
            .buttonStyle(.plain)
            .padding(4)
            .fixedSize()
            .canvasBarGlass()
        }
    }
}

/// The same in the View menu.
struct MotionCommand: View {
    @ObservedObject var canvas: CanvasRef

    var body: some View {
        Button(canvas.motion.isPlaying ? "Pause Motion" : "Play Motion") { canvas.view?.player.toggle() }
            .keyboardShortcut("p", modifiers: [.command, .option])
            .disabled(canvas.motion == .none)
    }
}

/// How an image that moves plays.
struct PlaybackSection: View {
    @ObservedObject var model: DocumentModel
    let node: DocNode
    let source: JSONValue

    private var motion: MotionReply.Motion? {
        guard let src = node.src else { return nil }
        return try? model.core?.call(["cmd": "motion", "src": src], as: MotionReply.self).motion
    }

    var body: some View {
        if let motion {
            Section("Playback") {
                LabeledContent("Length", value: seconds(motion.duration))
                Toggle("Loop", isOn: Binding(
                    get: { source["playback.loop"]?.bool ?? true },
                    // At a breakpoint or in a state, playing again can be the change.
                    set: { model.set("playback.loop", $0 && !model.overriding ? nil : $0, on: node.id) }))
                CommitField(title: "Still frame, in seconds", value: formatted(source["playback.still"]?.number ?? motion.still)) { save($0, motion) }
                    .help("The frame shown where nothing moves: in exported images, and with Reduce Motion on")
                    .accessibilityHint("The frame shown where nothing moves: in exported images, and with Reduce Motion on")
            }
        }
    }

    private func seconds(_ value: Double) -> String {
        let tenths = (value * 10).rounded() / 10
        let digits = value < 10 && tenths != tenths.rounded() ? 1 : 0
        return Duration.seconds(value).formatted(.units(allowed: [.minutes, .seconds], width: .wide, fractionalPart: .show(length: digits)))
    }

    private func save(_ text: String, _ motion: MotionReply.Motion) -> Bool {
        guard let time = parseNumber(text), (0...motion.duration).contains(time) else {
            NSSound.beep()
            model.announce("Enter a time from 0 to \(formatted(motion.duration)) seconds")
            return false
        }
        return model.set("playback.still", time, on: node.id)
    }
}
