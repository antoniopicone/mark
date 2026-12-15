import SwiftUI

/// Mark's warm editorial palette matching the macOS desktop app.
enum MarkTheme {
    static func bg(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0x1F1D1A) : Color(hex: 0xFAF8F4)
    }
    static func side(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0x181715) : Color(hex: 0xF3EFE8)
    }
    static func ink(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0xE9E3D8) : Color(hex: 0x221F1A)
    }
    static func ink2(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0xBDB5A7) : Color(hex: 0x565047)
    }
    static func mute(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0x948C7F) : Color(hex: 0x8A8175)
    }
    static func line(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0x322E28) : Color(hex: 0xE5DFD3)
    }
    static func accent(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0xB597E8) : Color(hex: 0x7D52BD)
    }
    static func soft(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0x2F2839) : Color(hex: 0xEFE8FA)
    }
    static func codeBg(_ scheme: ColorScheme) -> Color {
        scheme == .dark ? Color(hex: 0x27241F) : Color(hex: 0xF1ECE3)
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }
}
