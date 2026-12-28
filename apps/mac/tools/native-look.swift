// Finds out what a Mac app's own controls look like, to draw them in Screens.
// docs/native-controls.md says when to use each command.
//
//   swift apps/mac/tools/native-look.swift tree PID
//   swift apps/mac/tools/native-look.swift system
//   swift apps/mac/tools/native-look.swift pick IMAGE X,Y...
//   swift apps/mac/tools/native-look.swift compare IMAGE IMAGE OUT.png
//   swift apps/mac/tools/native-look.swift symbol FOLDER NAME[@SIZE[@WEIGHT]]...
//
// It only reads, apart from `symbol` and `compare`, which write the files named.
import AppKit
import ApplicationServices
import Vision

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("native-look: \(message)\n".utf8))
    exit(1)
}

func hex(_ color: NSColor) -> String {
    guard let c = color.usingColorSpace(.sRGB) else { return "?" }
    let parts = [c.redComponent, c.greenComponent, c.blueComponent].map { String(format: "%02x", Int(($0 * 255).rounded())) }
    let alpha = c.alphaComponent < 0.999 ? String(format: "%02x", Int((c.alphaComponent * 255).rounded())) : ""
    return "#" + parts.joined() + alpha
}

func number(_ value: Double) -> String { String(format: "%g", (value * 100).rounded() / 100) }

// MARK: tree

func attribute<T>(_ element: AXUIElement, _ name: String) -> T? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, name as CFString, &value) == .success else { return nil }
    return value as? T
}

func frame(_ element: AXUIElement) -> CGRect? {
    var position: CFTypeRef?, size: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, kAXPositionAttribute as CFString, &position) == .success,
          AXUIElementCopyAttributeValue(element, kAXSizeAttribute as CFString, &size) == .success else { return nil }
    var frame = CGRect.zero
    AXValueGetValue(position as! AXValue, .cgPoint, &frame.origin)
    AXValueGetValue(size as! AXValue, .cgSize, &frame.size)
    return frame
}

/// The front window's controls, each with its role, name, value and frame in
/// points, from the window's top left corner.
func tree(_ pid: pid_t) {
    guard AXIsProcessTrusted() else {
        fail("allow your terminal under System Settings > Privacy & Security > Accessibility, then run this again")
    }
    let app = AXUIElementCreateApplication(pid)
    guard let window = (attribute(app, kAXWindowsAttribute) as [AXUIElement]?)?.first, let origin = frame(window)?.origin else {
        fail("no window for the process \(pid)")
    }
    func walk(_ element: AXUIElement, _ depth: Int) {
        let role: String = attribute(element, kAXRoleAttribute) ?? "?"
        let subrole: String? = attribute(element, kAXSubroleAttribute)
        var line = String(repeating: "  ", count: depth) + ([role] + (subrole.map { [$0] } ?? [])).joined(separator: "/").replacingOccurrences(of: "AX", with: "")
        if let f = frame(element) {
            line += " \(number(f.minX - origin.x)),\(number(f.minY - origin.y)) \(number(f.width))x\(number(f.height))"
        }
        for name in [kAXTitleAttribute, kAXDescriptionAttribute] {
            if let text: String = attribute(element, name), !text.isEmpty { line += " \"\(text)\"" }
        }
        if let value: String = attribute(element, kAXValueAttribute), !value.isEmpty { line += " = \"\(value.prefix(80))\"" }
        else if let value: NSNumber = attribute(element, kAXValueAttribute) { line += " = \(value)" }
        if attribute(element, kAXEnabledAttribute) as Bool? == false { line += " disabled" }
        print(line)
        for child in attribute(element, kAXChildrenAttribute) as [AXUIElement]? ?? [] { walk(child, depth + 1) }
    }
    walk(window, 0)
}

// MARK: system

/// The system's colors, text styles and control sizes, on this Mac's version.
func system() {
    print("macOS \(ProcessInfo.processInfo.operatingSystemVersionString)\n\nColors, light and dark:")
    let colors: [(String, NSColor)] = [
        ("labelColor", .labelColor), ("secondaryLabelColor", .secondaryLabelColor),
        ("tertiaryLabelColor", .tertiaryLabelColor), ("placeholderTextColor", .placeholderTextColor),
        ("separatorColor", .separatorColor), ("windowBackgroundColor", .windowBackgroundColor),
        ("controlBackgroundColor", .controlBackgroundColor), ("controlColor", .controlColor),
        ("controlAccentColor", .controlAccentColor), ("linkColor", .linkColor),
    ]
    for (name, color) in colors {
        let looks = [NSAppearance.Name.aqua, .darkAqua].map { look -> String in
            var text = ""
            NSAppearance(named: look)!.performAsCurrentDrawingAppearance { text = hex(color) }
            return text
        }
        print("  \(name): \(looks.joined(separator: "  "))")
    }
    print("\nText styles, size and line height:")
    let styles: [(String, NSFont.TextStyle)] = [
        ("title2", .title2), ("title3", .title3), ("headline", .headline), ("body", .body),
        ("callout", .callout), ("subheadline", .subheadline), ("caption1", .caption1),
    ]
    for (name, style) in styles {
        let font = NSFont.preferredFont(forTextStyle: style)
        print("  \(name): \(font.fontName) \(number(font.pointSize)) / \(number(NSLayoutManager().defaultLineHeight(for: font)))")
    }
    _ = NSApplication.shared
    print("\nControls, at the size they take:")
    let popup = NSPopUpButton()
    popup.addItem(withTitle: "Default")
    let segments = NSSegmentedControl(labels: ["One", "Two"], trackingMode: .selectOne, target: nil, action: nil)
    let controls: [(String, NSView)] = [
        ("NSButton", NSButton(title: "Cancel", target: nil, action: nil)), ("NSPopUpButton", popup),
        ("NSSwitch", NSSwitch()), ("checkbox", NSButton(checkboxWithTitle: "Check", target: nil, action: nil)),
        ("NSSegmentedControl", segments), ("NSTextField", NSTextField(string: "Text")), ("NSColorWell", NSColorWell()),
    ]
    for (name, view) in controls {
        let size = view.intrinsicContentSize
        func part(_ value: Double) -> String { value < 0 ? "any" : number(value) }
        print("  \(name): \(part(size.width)) x \(part(size.height))")
    }
}

// MARK: pick

/// An image's pixels in sRGB, as a capture is in the display's own color space.
struct Pixels {
    let width: Int, height: Int
    let context: CGContext
    let bytes: UnsafeMutablePointer<UInt8>

    init(_ path: String) {
        guard let source = CGImageSourceCreateWithURL(URL(fileURLWithPath: path) as CFURL, nil),
              let image = CGImageSourceCreateImageAtIndex(source, 0, nil) else { fail("can't read \(path)") }
        (width, height) = (image.width, image.height)
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                      space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue),
              let bytes = context.data?.assumingMemoryBound(to: UInt8.self) else { fail("can't draw \(path)") }
        context.draw(image, in: CGRect(x: 0, y: 0, width: width, height: height))
        (self.context, self.bytes) = (context, bytes)
    }
}

/// Colors at points in an image. A window captured on a Retina display has two
/// pixels to a point.
func pick(_ path: String, _ points: [String]) {
    let image = Pixels(path)
    for point in points {
        let parts = point.split(separator: ",").compactMap { Double($0) }.map { Int($0 * 2) }
        guard parts.count == 2, (0..<image.width).contains(parts[0]), (0..<image.height).contains(parts[1]) else { fail("no such point: \(point)") }
        let at = (parts[1] * image.width + parts[0]) * 4
        print("\(point) #" + (0..<3).map { String(format: "%02x", image.bytes[at + $0]) }.joined())
    }
}

// MARK: compare

/// Writes where two images of the same size differ: the first in gray, with what
/// differs in red. A small shift of text or a line shows as a red edge.
func compare(_ first: String, _ second: String, to out: String) {
    let (a, b) = (Pixels(first), Pixels(second))
    guard a.width == b.width, a.height == b.height else { fail("the images are \(a.width) x \(a.height) and \(b.width) x \(b.height)") }
    var different = 0
    for at in stride(from: 0, to: a.width * a.height * 4, by: 4) {
        let most = (0..<3).map { abs(Int(a.bytes[at + $0]) - Int(b.bytes[at + $0])) }.max()!
        let gray = UInt8(200 + (Int(a.bytes[at]) + Int(a.bytes[at + 1]) + Int(a.bytes[at + 2])) / 3 * 55 / 255)
        // Less than this is glass and shadow, too faint to see.
        let differs = most > 24
        if differs { different += 1 }
        (a.bytes[at], a.bytes[at + 1], a.bytes[at + 2], a.bytes[at + 3]) = differs ? (214, 0, 28, 255) : (gray, gray, gray, 255)
    }
    guard let image = a.context.makeImage(),
          let file = CGImageDestinationCreateWithURL(URL(fileURLWithPath: out) as CFURL, "public.png" as CFString, 1, nil) else { fail("can't write \(out)") }
    CGImageDestinationAddImage(file, image, nil)
    guard CGImageDestinationFinalize(file) else { fail("can't write \(out)") }
    print(String(format: "%.1f%% of the pixels differ", Double(different) * 100 / Double(a.width * a.height)))
}

// MARK: symbol

/// Writes a system symbol as an SVG, at a text size and weight, for `screens svg import`.
/// macOS gives symbols only as pixels, so it is drawn large and its outline traced.
func symbol(_ request: String, in folder: String) {
    let parts = request.split(separator: "@").map(String.init)
    let size = parts.count > 1 ? Double(parts[1]) ?? 13 : 13
    let weights: [String: NSFont.Weight] = ["light": .light, "regular": .regular, "medium": .medium, "semibold": .semibold, "bold": .bold]
    guard let weight = weights[parts.count > 2 ? parts[2] : "regular"] else { fail("weights are \(weights.keys.sorted().joined(separator: ", "))") }
    guard let image = NSImage(systemSymbolName: parts[0], accessibilityDescription: nil)?
        .withSymbolConfiguration(.init(pointSize: size, weight: weight)) else { fail("no symbol named \(parts[0]) on this Mac") }
    // Drawn in the middle of a square, as Vision distorts a wide one such as `minus`.
    let (pixels, side) = (2048, max(image.size.width, image.size.height) + 2)
    let inset = CGPoint(x: (side - image.size.width) / 2, y: (side - image.size.height) / 2)
    guard let context = CGContext(data: nil, width: pixels, height: pixels, bitsPerComponent: 8, bytesPerRow: pixels * 4,
                                  space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else { fail("can't draw") }
    context.setFillColor(.white)
    context.fill(CGRect(x: 0, y: 0, width: pixels, height: pixels))
    context.scaleBy(x: Double(pixels) / side, y: Double(pixels) / side)
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context, flipped: false)
    NSAppearance(named: .aqua)!.performAsCurrentDrawingAppearance { image.draw(in: CGRect(origin: inset, size: image.size)) }
    let trace = VNDetectContoursRequest()
    trace.detectsDarkOnLight = true
    trace.contrastAdjustment = 1
    trace.maximumImageDimension = 2048
    do { try VNImageRequestHandler(cgImage: context.makeImage()!).perform([trace]) } catch { fail(error.localizedDescription) }
    guard let found = trace.results?.first, found.contourCount > 0 else { fail("\(parts[0]) has no outline") }
    var d = ""
    for index in 0..<found.contourCount {
        // Within a pixel and a half of 2048: too little to see at any size it is used.
        guard let contour = try? found.contour(at: index), let outline = try? contour.polygonApproximation(epsilon: 0.00075) else { continue }
        let points = outline.normalizedPoints.map { "\(number(Double($0.x) * side - inset.x)) \(number((1 - Double($0.y)) * side - inset.y))" }
        if points.count > 2 { d += "M" + points.joined(separator: " L") + " Z " }
    }
    let box = "width=\"\(number(image.size.width))\" height=\"\(number(image.size.height))\" viewBox=\"0 0 \(number(image.size.width)) \(number(image.size.height))\""
    let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" \(box)>\n  <path fill-rule=\"evenodd\" d=\"\(d.trimmingCharacters(in: .whitespaces))\"/>\n</svg>\n"
    let file = URL(fileURLWithPath: folder).appendingPathComponent(request.replacingOccurrences(of: "@", with: "-") + ".svg")
    do {
        try FileManager.default.createDirectory(atPath: folder, withIntermediateDirectories: true)
        try svg.write(to: file, atomically: true, encoding: .utf8)
    } catch { fail(error.localizedDescription) }
    print("\(file.lastPathComponent) \(number(image.size.width)) x \(number(image.size.height)), \(svg.count) bytes")
}

let arguments = Array(CommandLine.arguments.dropFirst())
switch arguments.first {
case "tree" where arguments.count == 2:
    guard let pid = pid_t(arguments[1]) else { fail("give the app's process id, from `pgrep -n AppName`") }
    tree(pid)
case "system" where arguments.count == 1: system()
case "pick" where arguments.count > 2: pick(arguments[1], Array(arguments.dropFirst(2)))
case "compare" where arguments.count == 4: compare(arguments[1], arguments[2], to: arguments[3])
case "symbol" where arguments.count > 2: arguments.dropFirst(2).forEach { symbol($0, in: arguments[1]) }
default: fail("usage: native-look.swift tree PID | system | pick IMAGE X,Y... | compare IMAGE IMAGE OUT.png | symbol FOLDER NAME[@SIZE[@WEIGHT]]...")
}
