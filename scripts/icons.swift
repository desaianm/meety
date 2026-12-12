// Original vector artwork for both app bundles. Run with swift scripts/icons.swift.
import AppKit
let output = URL(fileURLWithPath: "packaging")
for voice in [false,true] {
    let name = voice ? "Dictation" : "Meetlocal"
    let set = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString + ".iconset")
    try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: set) }
    for base in [16,32,128,256,512] {
        for scale in 1...2 {
            let n = base * scale
            let image = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:n,pixelsHigh:n,bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,bytesPerRow:0,bitsPerPixel:0)!
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep:image)!
            let context = NSGraphicsContext.current!.cgContext
            context.scaleBy(x:CGFloat(n)/1024,y:CGFloat(n)/1024)
            func color(_ hex: Int) -> NSColor {
                NSColor(srgbRed:CGFloat(hex >> 16)/255,green:CGFloat(hex >> 8 & 255)/255,blue:CGFloat(hex & 255)/255,alpha:1)
            }
            let tile = NSBezierPath(roundedRect:NSRect(x:100,y:100,width:824,height:824),xRadius:190,yRadius:190)
            context.saveGState()
            context.setShadow(offset:CGSize(width:0,height:-13),blur:26,color:color(0x192324).withAlphaComponent(0.35).cgColor)
            color(0x243739).setFill()
            tile.fill()
            context.restoreGState()
            NSGradient(starting:color(voice ? 0x49328D : 0x103E3E),ending:color(voice ? 0x8B70EA : 0x228976))!.draw(in:tile,angle:70)
            let heights = voice ? [126,312,498,312,126] : [370,236,130,236,370]
            for (i,h) in heights.enumerated() {
                let y = voice ? 512-h/2 : 690-h
                color(i == 2 ? (voice ? 0xFFDA88 : 0xBBFF99) : 0xF4FFF9).setFill()
                NSBezierPath(roundedRect:NSRect(x:230+i*120,y:y,width:84,height:h),xRadius:42,yRadius:42).fill()
            }
            NSGraphicsContext.restoreGraphicsState()
            let suffix = scale == 2 ? "@2x" : ""
            try image.representation(using:.png,properties:[:])!.write(to:set.appendingPathComponent("icon_\(base)x\(base)\(suffix).png"))
        }
    }
    let tool = Process()
    tool.executableURL = URL(fileURLWithPath:"/usr/bin/iconutil")
    tool.arguments = ["-c","icns",set.path,"-o",output.appendingPathComponent(name+".icns").path]
    try tool.run()
    tool.waitUntilExit()
    precondition(tool.terminationStatus == 0)
}
