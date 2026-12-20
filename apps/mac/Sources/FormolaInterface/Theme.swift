import AppKit
import CoreText
import FormolaModel
import SwiftUI

/// Native appearance pairs keep the compact canvas hierarchy.
/// Quiet text stays at or above 4.5 to 1 on every fill it sits on.
enum Palette {
    static let floor = Color(dark: 0x000000, light: 0xffffff)
    static let panel = Color(dark: 0x0a0a0a, light: 0xf7f7f7)
    static let raised = Color(dark: 0x141414, light: 0xececec)
    static let line = Color(dark: 0x1a1a1a, light: 0xdedede)
    static let line2 = Color(dark: 0x242424, light: 0xd0d0d0)
    static let line3 = Color(dark: 0x333333, light: 0xb8b8b8)
    static let ink = Color(dark: 0xf2f2f2, light: 0x171717)
    static let ink2 = Color(dark: 0xa3a3a3, light: 0x434343)
    static let ink3 = Color(dark: 0x909090, light: 0x595959)
    static let edge = ink.opacity(0.07)
    static let progress = Color(dark: 0xf5a524, light: 0x804800)
    static let review = Color(dark: 0x60a5fa, light: 0x175394)
    static let done = Color(dark: 0x22c55e, light: 0x146636)
    static let todo = Color(dark: 0xa3a3a3, light: 0x434343)
    /// The canvas uses #5c5c5c; lifted so the dashed outline keeps 3 to 1 on raised rows.
    static let backlog = Color(dark: 0x7a7a7a, light: 0x626262)
    static let signal = Color(dark: 0xff4d2e, light: 0xb32615)
    static let agent = Color(dark: 0xa5b4fc, light: 0x494998)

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
    init(dark: UInt32, light: UInt32) {
        self.init(nsColor: NSColor(name: nil) { appearance in
            let hex = appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? dark : light
            return NSColor(srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
                           green: CGFloat((hex >> 8) & 0xff) / 255,
                           blue: CGFloat(hex & 0xff) / 255, alpha: 1)
        })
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
                    LinearGradient(colors: [Palette.ink.opacity(0.10), .clear], startPoint: .leading, endPoint: .trailing)
                        .frame(height: 1).padding(.horizontal, radius).mask(
                            LinearGradient(colors: [.clear, .white, .clear], startPoint: .leading, endPoint: .trailing))
                }
        )
    }
}
