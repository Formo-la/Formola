import AppKit
import CoreText
import FormolaModel
import SwiftUI

/// The approved canvas tokens: pure black floor, flat panels, lit top edges.
/// Quiet text stays at or above 4.5 to 1 on every fill it sits on.
enum Palette {
    static let floor = Color(hex: 0x000000)
    static let panel = Color(hex: 0x0a0a0a)
    static let raised = Color(hex: 0x141414)
    static let line = Color(hex: 0x1a1a1a)
    static let line2 = Color(hex: 0x242424)
    static let line3 = Color(hex: 0x333333)
    static let ink = Color(hex: 0xf2f2f2)
    static let ink2 = Color(hex: 0xa3a3a3)
    static let ink3 = Color(hex: 0x909090)
    static let edge = Color.white.opacity(0.07)
    static let progress = Color(hex: 0xf5a524)
    static let review = Color(hex: 0x60a5fa)
    static let done = Color(hex: 0x22c55e)
    static let todo = Color(hex: 0xa3a3a3)
    /// The canvas uses #5c5c5c; lifted so the dashed outline keeps 3 to 1 on raised rows.
    static let backlog = Color(hex: 0x7a7a7a)
    static let signal = Color(hex: 0xff4d2e)
    static let agent = Color(hex: 0xa5b4fc)

    static func status(_ status: IssueStatus?) -> Color {
        switch status {
        case .progress: progress
        case .review: review
        case .done: done
        case .todo: todo
        case .backlog, .canceled, nil: backlog
        }
    }
}

extension Color {
    init(hex: UInt32) {
        self.init(.sRGB, red: Double((hex >> 16) & 0xff) / 255, green: Double((hex >> 8) & 0xff) / 255,
                  blue: Double(hex & 0xff) / 255, opacity: 1)
    }
}

/// Device appearance resolved once for the views: density, face and motion.
struct Look {
    var compact = false
    var systemFace = false
    var reduceMotion = false

    var rowHeight: CGFloat { compact ? 28 : 32 }

    func ui(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        systemFace ? .system(size: size, weight: weight) : Typeface.font("Inter", size: size, weight: weight)
    }

    func mono(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        systemFace ? .system(size: size, weight: weight, design: .monospaced)
            : Typeface.font("Geist Mono", size: size, weight: weight)
    }

    /// The wordmark always uses the brand serif; it is identity, not body text.
    func wordmark(_ size: CGFloat) -> Font { Typeface.font("Instrument Serif", size: size, weight: .regular) }

    func animation(_ milliseconds: Double) -> Animation? {
        reduceMotion ? nil : .easeOut(duration: milliseconds / 1000)
    }
}

private struct LookKey: EnvironmentKey {
    static let defaultValue = Look()
}

extension EnvironmentValues {
    var look: Look {
        get { self[LookKey.self] }
        set { self[LookKey.self] = newValue }
    }
}

/// Registers the bundled faces once and builds weighted fonts from their axes.
enum Typeface {
    /// An app bundle carries the fonts in Contents/Resources/Fonts. `swift run` and tests use
    /// the package resource bundle, which is only touched outside an app bundle because its
    /// generated accessor stops the process when the bundle is missing.
    @MainActor static func register() {
        let urls = Bundle.main.bundleURL.pathExtension == "app"
            ? Bundle.main.urls(forResourcesWithExtension: "ttf", subdirectory: "Fonts")
            : Bundle.module.urls(forResourcesWithExtension: "ttf", subdirectory: "Fonts")
        for url in urls ?? [] { CTFontManagerRegisterFontsForURL(url as CFURL, .process, nil) }
    }

    static func font(_ family: String, size: CGFloat, weight: Font.Weight) -> Font {
        let traits: [NSFontDescriptor.TraitKey: Any] = [.weight: nsWeight(weight).rawValue]
        let descriptor = NSFontDescriptor(fontAttributes: [.family: family, .traits: traits])
        guard let font = NSFont(descriptor: descriptor, size: size), font.familyName == family else {
            return .system(size: size, weight: weight)
        }
        return Font(font as CTFont)
    }

    private static func nsWeight(_ weight: Font.Weight) -> NSFont.Weight {
        switch weight {
        case .medium: .medium
        case .semibold: .semibold
        case .bold: .bold
        case .light: .light
        default: .regular
        }
    }
}

extension View {
    /// A flat panel with the lit top edge and a hairline ring.
    func slab(_ fill: Color = Palette.panel, radius: CGFloat = 12) -> some View {
        background(
            RoundedRectangle(cornerRadius: radius, style: .continuous).fill(fill)
                .overlay(RoundedRectangle(cornerRadius: radius, style: .continuous).strokeBorder(Palette.edge, lineWidth: 1))
                .overlay(alignment: .top) {
                    LinearGradient(colors: [Color.white.opacity(0.10), .clear], startPoint: .leading, endPoint: .trailing)
                        .frame(height: 1).padding(.horizontal, radius).mask(
                            LinearGradient(colors: [.clear, .white, .clear], startPoint: .leading, endPoint: .trailing))
                }
        )
    }
}
