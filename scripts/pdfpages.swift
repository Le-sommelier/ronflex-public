// Renders every page of a PDF to PNG files, for the in-app preview of supplier pieces.
// Usage: ronflex-pdfpages <in.pdf> <out-dir> <width-px>
// Prints the page count. Pages are written as page-001.png, page-002.png…
import AppKit
import PDFKit

let args = CommandLine.arguments
guard args.count >= 4, let doc = PDFDocument(url: URL(fileURLWithPath: args[1])) else {
    FileHandle.standardError.write("PDF illisible\n".data(using: .utf8)!)
    exit(1)
}
let out = URL(fileURLWithPath: args[2])
let width = CGFloat(Double(args[3]) ?? 1400)
try? FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)

for i in 0..<min(doc.pageCount, 60) {
    guard let page = doc.page(at: i) else { continue }
    let box = page.bounds(for: .cropBox)
    let turned = page.rotation % 180 != 0
    let (w, h) = turned ? (box.height, box.width) : (box.width, box.height)
    guard w > 0, h > 0 else { continue }
    let scale = width / w
    let size = NSSize(width: (w * scale).rounded(), height: (h * scale).rounded())
    // Draw on white: thumbnails of transparent PDFs would otherwise be see-through.
    guard let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width), pixelsHigh: Int(size.height),
                                     bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
                                     colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { continue }
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    NSColor.white.setFill()
    NSRect(origin: .zero, size: size).fill()
    page.thumbnail(of: size, for: .cropBox).draw(in: NSRect(origin: .zero, size: size))
    NSGraphicsContext.restoreGraphicsState()
    if let png = rep.representation(using: .png, properties: [:]) {
        try? png.write(to: out.appendingPathComponent(String(format: "page-%03d.png", i + 1)))
    }
}
print(doc.pageCount)
