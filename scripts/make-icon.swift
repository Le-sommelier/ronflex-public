// Draws the app icon (1024×1024 PNG): graphite tile, brass ring, Didot "R".
// Usage: swift scripts/make-icon.swift assets/icon-1024.png
import AppKit

let size: CGFloat = 1024
let out = CommandLine.arguments.count > 1 ? CommandLine.arguments[1] : "icon-1024.png"
let img = NSImage(size: NSSize(width: size, height: size))
img.lockFocus()
let ctx = NSGraphicsContext.current!.cgContext

let inset: CGFloat = 100
let tile = CGRect(x: inset, y: inset, width: size - 2 * inset, height: size - 2 * inset)
let path = CGPath(roundedRect: tile, cornerWidth: 185, cornerHeight: 185, transform: nil)
ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 30, color: NSColor(white: 0, alpha: 0.45).cgColor)
ctx.addPath(path)
ctx.setFillColor(NSColor(red: 0.13, green: 0.13, blue: 0.145, alpha: 1).cgColor)
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(path)
ctx.clip()
let grad = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: [
    NSColor(red: 0.20, green: 0.20, blue: 0.22, alpha: 1).cgColor,
    NSColor(red: 0.10, green: 0.10, blue: 0.11, alpha: 1).cgColor,
] as CFArray, locations: [0, 1])!
ctx.drawLinearGradient(grad, start: CGPoint(x: 0, y: size - inset), end: CGPoint(x: 0, y: inset), options: [])
ctx.restoreGState()

let brass = NSColor(red: 0.84, green: 0.66, blue: 0.39, alpha: 1)
ctx.setStrokeColor(brass.cgColor)
ctx.setLineWidth(18)
ctx.strokeEllipse(in: CGRect(x: 262, y: 262, width: 500, height: 500))

let font = NSFont(name: "Didot", size: 400) ?? NSFont.systemFont(ofSize: 400)
let attrs: [NSAttributedString.Key: Any] = [.font: font, .foregroundColor: NSColor(white: 0.95, alpha: 1)]
let s = NSAttributedString(string: "R", attributes: attrs)
let b = s.size()
s.draw(at: NSPoint(x: (size - b.width) / 2, y: (size - b.height) / 2 + 6))

// Small blue dot, like a selection handle.
ctx.setFillColor(NSColor(red: 0.30, green: 0.55, blue: 0.96, alpha: 1).cgColor)
ctx.fillEllipse(in: CGRect(x: 690, y: 690, width: 64, height: 64))
img.unlockFocus()

let rep = NSBitmapImageRep(data: img.tiffRepresentation!)!
try! rep.representation(using: .png, properties: [:])!.write(to: URL(fileURLWithPath: out))
