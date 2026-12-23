import AppKit
import CoreText
import FormolaModel
import SwiftUI

/// Native appearance pairs keep the compact canvas hierarchy.
/// Quiet text stays at or above 4.5 to 1 on every fill it sits on.
enum Palette {
    static let edge = ink.opacity(0.07)

    /// A label's color from its palette token; unknown tokens read as neutral.
    static func label(_ tone: String) -> Color { labels[tone] ?? labels["neutral"] ?? ink3 }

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

    var rowHeight: CGFloat { compact ? RowHeight.compact : RowHeight.standard }

    func ui(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        systemFace ? .system(size: size, weight: weight) : Typeface.font(Faces.ui, size: size, weight: weight)
    }

    func mono(_ size: CGFloat, _ weight: Font.Weight = .regular) -> Font {
        systemFace ? .system(size: size, weight: weight, design: .monospaced)
            : Typeface.font(Faces.mono, size: size, weight: weight)
    }

    /// How wide one line of interface text draws, for giving a name the room it needs.
    func width(_ text: String, _ size: CGFloat, _ weight: Font.Weight = .regular) -> CGFloat {
        let native = NSFont.systemFont(ofSize: size, weight: Typeface.nsWeight(weight))
        let font = systemFace ? native : Typeface.resolve(Faces.ui, size: size, weight: Typeface.nsWeight(weight)) ?? native
        return ceil(NSAttributedString(string: text, attributes: [.font: font]).size().width)
    }

    /// The wordmark always uses the brand serif; it is identity, not body text.
    func wordmark(_ size: CGFloat) -> Font { Typeface.font(Faces.wordmark, size: size, weight: .regular) }

    /// A change of color or opacity in place.
    func fade(_ milliseconds: Double) -> Animation? {
        reduceMotion ? nil : .easeOut(duration: milliseconds / 1000)
    }

    /// Anything that moves or changes size: a spring that settles without a bounce, and
    /// goes on from where it is when it is sent somewhere else midway.
    func move(_ milliseconds: Double) -> Animation? {
        reduceMotion ? nil : .smooth(duration: milliseconds / 1000)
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
        if let native = resolve(family, size: size, weight: nsWeight(weight)) {
            return Font(native as CTFont)
        }
        return .system(size: size, weight: weight)
    }

    static func resolve(_ family: String, size: CGFloat, weight: NSFont.Weight) -> NSFont? {
        let traits: [NSFontDescriptor.TraitKey: Any] = [.weight: weight.rawValue]
        let descriptor = NSFontDescriptor(fontAttributes: [.family: family, .traits: traits])
        guard let font = NSFont(descriptor: descriptor, size: size), font.familyName == family else { return nil }
        return font
    }

    static func nsWeight(_ weight: Font.Weight) -> NSFont.Weight {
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
