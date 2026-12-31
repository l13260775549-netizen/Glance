// Format conversion for the timestamped Rust demo frames. Uses macOS ImageIO.
// Run from the repository root after the GLANCE_CAPTURE test.
import Foundation
import ImageIO
import UniformTypeIdentifiers

let root = URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
let out = root.appendingPathComponent("docs/media")
try FileManager.default.createDirectory(at: out, withIntermediateDirectories: true)
for lang in ["zh", "en"] {
    let folder = root.appendingPathComponent("work/walkthrough/\(lang)")
    let manifest = try String(contentsOf: folder.appendingPathComponent("frames.txt"), encoding: .utf8)
    let records = manifest.split(separator: "\n")
    let path = out.appendingPathComponent("demo-\(lang).gif")
    let dest = CGImageDestinationCreateWithURL(path as CFURL, UTType.gif.identifier as CFString, records.count, nil)!
    let config = [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFLoopCount: 0]] as CFDictionary
    CGImageDestinationSetProperties(dest, config)
    var duration = 0
    for row in records {
        let fields = row.split(separator: " ")
        let url = folder.appendingPathComponent(String(fields[0]))
        let ms = Int(fields[1])!
        duration += ms
        autoreleasepool {
            let source = CGImageSourceCreateWithURL(url as CFURL, nil)!
            let image = CGImageSourceCreateImageAtIndex(source, 0, nil)!
            let args = [kCGImagePropertyGIFDictionary: [kCGImagePropertyGIFDelayTime: Double(ms)/1000.0]] as CFDictionary
            CGImageDestinationAddImage(dest, image, args)
        }
    }
    precondition(CGImageDestinationFinalize(dest))
    let gif = CGImageSourceCreateWithURL(path as CFURL, nil)!
    precondition(CGImageSourceGetCount(gif) == records.count)
    var actual = 0.0
    for index in 0..<records.count {
        let properties = CGImageSourceCopyPropertiesAtIndex(gif, index, nil)! as NSDictionary
        let group = properties[kCGImagePropertyGIFDictionary] as! NSDictionary
        actual += group[kCGImagePropertyGIFDelayTime] as! Double
    }
    precondition(duration == 12000 && abs(actual - 12) < 0.01)
    print("\(path.lastPathComponent) — \(records.count) frames, \(duration) ms")
}
