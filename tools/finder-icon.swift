// Draw an app bundle's icon the way Finder and the Dock get it from the system.
//   swift tools/finder-icon.swift APP OUT.png [SIZE]
// On macOS 26 this includes any shape the system imposes on a non-conforming icon.
import AppKit

let arguments = CommandLine.arguments
guard arguments.count >= 3 else {
    FileHandle.standardError.write("usage: finder-icon.swift APP OUT.png [SIZE]\n".data(using: .utf8)!)
    exit(2)
}
let side = arguments.count > 3 ? Int(arguments[3]) ?? 512 : 512
// The system needs an absolute path; a relative one yields the generic document icon.
let icon = NSWorkspace.shared.icon(forFile: URL(fileURLWithPath: arguments[1]).standardizedFileURL.path)
guard let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8,
                                    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
                                    bytesPerRow: 0, bitsPerPixel: 0),
      let context = NSGraphicsContext(bitmapImageRep: bitmap) else { exit(1) }
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = context
icon.draw(in: NSRect(x: 0, y: 0, width: side, height: side))
NSGraphicsContext.restoreGraphicsState()
guard let data = bitmap.representation(using: .png, properties: [:]) else { exit(1) }
try data.write(to: URL(fileURLWithPath: arguments[2]))
