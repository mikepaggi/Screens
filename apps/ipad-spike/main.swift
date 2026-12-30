// The iPad spike for issue 183: one screen, drawn by Skia on Metal. Not an app
// yet: no touch, no editing, no accessibility. Build and run with ./build.sh.
import CScreens
import Metal
import QuartzCore
import UIKit

final class ScreenView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }
    private var metalLayer: CAMetalLayer { layer as! CAMetalLayer }
    private let device = MTLCreateSystemDefaultDevice()!
    private lazy var queue = device.makeCommandQueue()!
    private let project: OpaquePointer
    private let screen: String
    private let size: CGSize

    init(project: OpaquePointer, screen: String) {
        self.project = project
        self.screen = screen
        size = Self.size(of: screen, in: project)
        super.init(frame: .zero)
        metalLayer.device = device
        metalLayer.pixelFormat = .bgra8Unorm
        metalLayer.colorspace = CGColorSpace(name: CGColorSpace.displayP3)
        metalLayer.framebufferOnly = false
    }

    required init?(coder: NSCoder) { fatalError() }

    /// The base design's size, from the same JSON command the Mac app uses.
    private static func size(of screen: String, in project: OpaquePointer) -> CGSize {
        let reply = screens_call(project, "{\"cmd\":\"board\",\"screen\":\"\(screen)\"}")!
        defer { screens_string_free(reply) }
        let text = String(cString: reply)
        NSLog("spike board: %@", text)
        let json = try! JSONSerialization.jsonObject(with: Data(text.utf8)) as! [String: Any]
        let frame = (json["frames"] as! [[String: Any]])[0]
        return CGSize(width: frame["width"] as! Double, height: frame["height"] as! Double)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let scale = window?.screen.scale ?? 2
        metalLayer.contentsScale = scale
        metalLayer.drawableSize = CGSize(width: bounds.width * scale, height: bounds.height * scale)
        guard bounds.width > 0, let drawable = metalLayer.nextDrawable() else { return }

        let zoom = min((bounds.width - 80) / size.width, (bounds.height - 80) / size.height)
        let view = ScreensViewTransform(
            offset_x: (bounds.width - size.width * zoom) / 2, offset_y: (bounds.height - size.height * zoom) / 2,
            zoom: zoom, pixel_scale: scale)
        func pointer(_ object: AnyObject) -> UnsafeMutableRawPointer { Unmanaged.passUnretained(object).toOpaque() }
        let start = CACurrentMediaTime()
        let drawn = screens_render_metal(
            project, screen, nil, nil, nil, nil, pointer(device), pointer(queue), pointer(drawable.texture),
            Int32(drawable.texture.width), Int32(drawable.texture.height), view, 0xD8D8D8FF, -1, nil, nil)
        NSLog("spike drawn: %@ in %.1f ms", drawn ? "yes" : "no", (CACurrentMediaTime() - start) * 1000)
        let buffer = queue.makeCommandBuffer()!
        buffer.present(drawable)
        buffer.commit()
    }
}

final class Scene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        let env = ProcessInfo.processInfo.environment
        let folder = Bundle.main.resourceURL!.appending(path: "project.screens")
        var error: UnsafeMutablePointer<CChar>?
        guard let project = screens_open(folder.path, &error) else {
            fatalError(error.map { String(cString: $0) } ?? "could not open the project")
        }
        let root = UIViewController()
        root.view = ScreenView(project: project, screen: env["SPIKE_SCREEN"] ?? "home")
        window = UIWindow(windowScene: scene as! UIWindowScene)
        window?.rootViewController = root
        window?.makeKeyAndVisible()
    }
}

final class App: UIResponder, UIApplicationDelegate {
    func application(_ app: UIApplication, configurationForConnecting session: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        config.delegateClass = Scene.self
        return config
    }
}

UIApplicationMain(CommandLine.argc, CommandLine.unsafeArgv, nil, NSStringFromClass(App.self))
