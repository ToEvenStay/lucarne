// Dessine l'icône de Lucarne : deux fenêtres au-dessus d'un Dock. Usage : swift icone.swift <dossier.iconset>
import AppKit

let out = CommandLine.arguments[1]
try FileManager.default.createDirectory(atPath: out, withIntermediateDirectories: true)

func draw(_ px: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let s = CGFloat(px) / 1024
    func box(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat) -> NSBezierPath {
        NSBezierPath(roundedRect: NSRect(x: x * s, y: y * s, width: w * s, height: h * s), xRadius: r * s, yRadius: r * s)
    }
    func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1) -> NSColor {
        NSColor(srgbRed: r, green: g, blue: b, alpha: a)
    }
    NSGradient(starting: color(0.95, 0.47, 0.22), ending: color(0.99, 0.74, 0.36))!
        .draw(in: box(100, 100, 824, 824, 185), angle: 90)
    // Deux fenêtres ; celle de devant est choisie.
    func window(_ x: CGFloat, _ y: CGFloat, _ alpha: CGFloat) {
        color(1, 1, 1, alpha).setFill()
        box(x, y, 360, 270, 40).fill()
        color(0.80, 0.33, 0.12, alpha).setFill()
        for i in 0..<3 { box(x + 36 + CGFloat(i) * 46, y + 206, 28, 28, 14).fill() }
    }
    window(420, 500, 0.55)
    window(244, 420, 1)
    // Dock, avec l'icône survolée.
    color(0.45, 0.16, 0.06, 0.55).setFill()
    box(212, 200, 600, 140, 48).fill()
    for i in 0..<4 {
        color(1, 1, 1, i == 1 ? 1 : 0.45).setFill()
        box(244 + CGFloat(i) * 142, 225, 110, 90, 26).fill()
    }
    return rep.representation(using: .png, properties: [:])!
}

for size in [16, 32, 128, 256, 512] {
    try draw(size).write(to: URL(fileURLWithPath: "\(out)/icon_\(size)x\(size).png"))
    try draw(size * 2).write(to: URL(fileURLWithPath: "\(out)/icon_\(size)x\(size)@2x.png"))
}
