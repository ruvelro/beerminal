// Draws Beerminal's icon and writes it as PNG at the given size.
// Usage: swift script/icon.swift <size> <output.png>
// The icon is drawn from shapes only: a beer mug whose glass shows a prompt.
import AppKit

let size = CGFloat(Double(CommandLine.arguments[1])!)
let output = CommandLine.arguments[2]
let unit = size / 1024

func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: alpha)
}

func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat) -> NSRect {
    NSRect(x: x * unit, y: y * unit, width: w * unit, height: h * unit)
}

let bitmap = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: Int(size), pixelsHigh: Int(size), bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0)!
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)

// The tile: macOS leaves a margin around the rounded square.
let tile = NSBezierPath(roundedRect: rect(100, 100, 824, 824), xRadius: 185 * unit, yRadius: 185 * unit)
NSGradient(starting: color(0x2b2f38), ending: color(0x14161b))!.draw(in: tile, angle: -90)
color(0xffffff, 0.08).setStroke()
tile.lineWidth = 4 * unit
tile.stroke()

// The handle, behind the glass.
let handle = NSBezierPath(roundedRect: rect(610, 330, 190, 300), xRadius: 90 * unit, yRadius: 90 * unit)
handle.lineWidth = 52 * unit
color(0xf2b134).setStroke()
handle.stroke()

// The glass, full of beer.
let glass = NSBezierPath(roundedRect: rect(290, 230, 380, 500), xRadius: 56 * unit, yRadius: 56 * unit)
NSGradient(starting: color(0xf7c552), ending: color(0xe0941c))!.draw(in: glass, angle: -90)

// The prompt on the glass: a chevron and a cursor.
let ink = color(0x14161b)
let chevron = NSBezierPath()
chevron.move(to: NSPoint(x: 370 * unit, y: 560 * unit))
chevron.line(to: NSPoint(x: 470 * unit, y: 470 * unit))
chevron.line(to: NSPoint(x: 370 * unit, y: 380 * unit))
chevron.lineWidth = 46 * unit
chevron.lineCapStyle = .round
chevron.lineJoinStyle = .round
ink.setStroke()
chevron.stroke()
ink.setFill()
NSBezierPath(roundedRect: rect(500, 362, 110, 42), xRadius: 21 * unit, yRadius: 21 * unit).fill()

// The foam, spilling over the rim.
color(0xfdf6e3).setFill()
NSBezierPath(roundedRect: rect(262, 660, 436, 120), xRadius: 60 * unit, yRadius: 60 * unit).fill()
for (x, y, d) in [(270, 700, 150), (370, 730, 170), (500, 725, 160), (590, 690, 130)] as [(CGFloat, CGFloat, CGFloat)] {
    NSBezierPath(ovalIn: rect(x, y, d, d)).fill()
}
NSBezierPath(roundedRect: rect(300, 590, 70, 130), xRadius: 35 * unit, yRadius: 35 * unit).fill()

NSGraphicsContext.current?.flushGraphics()
try! bitmap.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: output))
