import CScreens
import Metal
import QuartzCore
import SwiftUI
import UIKit

/// Draws one screen's base design, fitted to the view. Redraws when `version` changes.
struct ScreenView: UIViewRepresentable {
    let project: Project
    let screen: String
    let version: Int

    func makeUIView(context: Context) -> MetalView { MetalView() }

    func updateUIView(_ view: MetalView, context: Context) {
        (view.project, view.screen) = (project, screen)
        view.draw()
    }
}

final class MetalView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    var project: Project?
    var screen = ""
    private let device = MTLCreateSystemDefaultDevice()!
    private lazy var commands = device.makeCommandQueue()!

    override init(frame: CGRect) {
        super.init(frame: frame)
        let layer = layer as! CAMetalLayer
        layer.device = device
        layer.pixelFormat = .bgra8Unorm
        layer.colorspace = CGColorSpace(name: CGColorSpace.displayP3)
        layer.framebufferOnly = false
        isAccessibilityElement = true
        accessibilityTraits = .image
    }

    required init?(coder: NSCoder) { fatalError() }

    override func layoutSubviews() {
        super.layoutSubviews()
        draw()
    }

    func draw() {
        guard let project, bounds.width > 0, bounds.height > 0 else { return }
        accessibilityLabel = "Screen \(screen)"
        let (layer, device, commands, screen) = (layer as! CAMetalLayer, device, commands, screen)
        let (bounds, scale) = (bounds.size, traitCollection.displayScale)
        layer.contentsScale = scale
        layer.drawableSize = CGSize(width: bounds.width * scale, height: bounds.height * scale)
        // The core may be waiting for a file, which must not stop the app.
        project.queue.async {
            guard let frames = project.call(["cmd": "board", "screen": screen])["frames"] as? [[String: Any]],
                  let width = frames.first?["width"] as? Double, let height = frames.first?["height"] as? Double,
                  let drawable = layer.nextDrawable() else { return }
            let zoom = min((bounds.width - 40) / width, (bounds.height - 40) / height)
            let view = ScreensViewTransform(
                offset_x: (bounds.width - width * zoom) / 2, offset_y: (bounds.height - height * zoom) / 2,
                zoom: zoom, pixel_scale: scale)
            func pointer(_ object: AnyObject) -> UnsafeMutableRawPointer { Unmanaged.passUnretained(object).toOpaque() }
            _ = screens_render_metal(
                project.handle, screen, nil, nil, nil, nil, pointer(device), pointer(commands), pointer(drawable.texture),
                Int32(drawable.texture.width), Int32(drawable.texture.height), view, 0xD8D8D8FF, -1, nil, nil)
            let buffer = commands.makeCommandBuffer()!
            buffer.present(drawable)
            buffer.commit()
        }
    }
}
