import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

let size: CGFloat = 1024
let space = CGColorSpace(name: CGColorSpace.sRGB)!
let ctx = CGContext(
    data: nil, width: Int(size), height: Int(size), bitsPerComponent: 8, bytesPerRow: 0,
    space: space, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!

func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> CGColor {
    CGColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255, green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255, alpha: alpha)
}

let body = CGRect(x: 100, y: 100, width: 824, height: 824)
let shape = CGPath(roundedRect: body, cornerWidth: 186, cornerHeight: 186, transform: nil)

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -12), blur: 28, color: color(0x000000, 0.35))
ctx.addPath(shape)
ctx.setFillColor(color(0x282c33))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addPath(shape)
ctx.clip()
let gradient = CGGradient(
    colorsSpace: space, colors: [color(0x363c47), color(0x21252b)] as CFArray, locations: [0, 1])!
ctx.drawLinearGradient(
    gradient, start: CGPoint(x: 0, y: body.maxY), end: CGPoint(x: 0, y: body.minY), options: [])

ctx.setStrokeColor(color(0xffffff, 0.06))
ctx.setLineWidth(6)
for fraction in [0.3, 0.5, 0.7] as [CGFloat] {
    let y = body.minY + body.height * fraction
    ctx.move(to: CGPoint(x: body.minX, y: y))
    ctx.addLine(to: CGPoint(x: body.maxX, y: y))
}
ctx.strokePath()

let values: [CGFloat] = [0.30, 0.34, 0.27, 0.42, 0.38, 0.60, 0.50, 0.74, 0.58, 0.66]
let points = values.enumerated().map { index, value in
    CGPoint(
        x: body.minX + body.width * CGFloat(index) / CGFloat(values.count - 1),
        y: body.minY + body.height * value)
}
let line = CGMutablePath()
line.move(to: points[0])
for point in points.dropFirst() { line.addLine(to: point) }

let area = line.mutableCopy()!
area.addLine(to: CGPoint(x: body.maxX, y: body.minY))
area.addLine(to: CGPoint(x: body.minX, y: body.minY))
area.closeSubpath()
ctx.saveGState()
ctx.addPath(area)
ctx.clip()
let fill = CGGradient(
    colorsSpace: space, colors: [color(0x74ade8, 0.45), color(0x74ade8, 0.04)] as CFArray,
    locations: [0, 1])!
ctx.drawLinearGradient(
    fill, start: CGPoint(x: 0, y: body.minY + body.height * 0.74),
    end: CGPoint(x: 0, y: body.minY), options: [])
ctx.restoreGState()

ctx.addPath(line)
ctx.setStrokeColor(color(0x74ade8))
ctx.setLineWidth(36)
ctx.setLineJoin(.round)
ctx.setLineCap(.round)
ctx.strokePath()
ctx.restoreGState()

ctx.addPath(shape)
ctx.setStrokeColor(color(0xffffff, 0.10))
ctx.setLineWidth(4)
ctx.strokePath()

let url = URL(fileURLWithPath: CommandLine.arguments[1])
let destination = CGImageDestinationCreateWithURL(
    url as CFURL, UTType.png.identifier as CFString, 1, nil)!
CGImageDestinationAddImage(destination, ctx.makeImage()!, nil)
CGImageDestinationFinalize(destination)
