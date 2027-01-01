#if canImport(UIKit)
import UIKit
import XCTest
@testable import Platine

final class LueurTests: XCTestCase {
    /// La pochette réduite à ses couleurs éclaire le fond : mêmes teintes, sans détail.
    func testSoftened() throws {
        let f = UIGraphicsImageRendererFormat()
        f.scale = 1
        let i = UIGraphicsImageRenderer(size: CGSize(width: 128, height: 128), format: f).image { c in
            UIColor(red: 0.1, green: 0.5, blue: 0.5, alpha: 1).setFill()
            c.fill(CGRect(x: 0, y: 0, width: 128, height: 128))
        }
        // Telle que l'appli la garde : déjà dépliée pour l'écran.
        let soft = try XCTUnwrap(Covers.soften(try XCTUnwrap(i.preparingForDisplay())))
        XCTAssertEqual(soft.size.width * soft.scale, 128, accuracy: 1)
        var p = [UInt8](repeating: 0, count: 4)
        CGContext(data: &p, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
            .draw(try XCTUnwrap(soft.cgImage), in: CGRect(x: 0, y: 0, width: 1, height: 1))
        XCTAssertTrue(p[0] < 60 && p[1] > 90 && p[2] > 90, "\(p)")
    }
}
#endif
