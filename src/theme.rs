#![allow(dead_code)]
//! Colours as GDI COLORREFs (0x00BBGGRR). The light tokens are copied from 줍줍's
//! `jupjup/ui/MainWindow.xaml`; the `OVERLAY_*` tokens stay dark for what floats over video.

/// #5B6CFF
pub const ACCENT: u32 = 0xFF6C5B;
/// #4655E6: the accent pressed or hovered
pub const ACCENT_DEEP: u32 = 0xE65546;
pub const WHITE: u32 = 0xFFFFFF;
pub const BLACK: u32 = 0x000000;

// ── light surfaces (everything that is not video) ──
/// #FBFBFF: the shell (줍줍 paints it at 95%; 보들's windows are opaque)
pub const SHELL: u32 = 0xFFFBFB;
/// #FFFFFF: cards and boxes
pub const CARD: u32 = WHITE;
/// #1D1D29: text
pub const INK: u32 = 0x291D1D;
/// #666A7A: secondary text
pub const INK_MUTED: u32 = 0x7A6A66;
/// #9A9DAA: placeholder (and unplayable) text
pub const PLACEHOLDER: u32 = 0xAA9D9A;
/// #80849A: detail text
pub const DETAIL: u32 = 0x9A8480;
/// #3B3F55: plain (icon) button ink
pub const BUTTON_INK: u32 = 0x553F3B;
/// #EEF0FF: hovered row / selection / hovered plain button
pub const HOVER: u32 = 0xFFF0EE;
/// #F4F5FF: keyboard focus
pub const FOCUS: u32 = 0xFFF5F4;
/// #E9E9F3: track (volume background)
pub const TRACK: u32 = 0xF3E9E9;
/// #E3E3EF: progress-bar track, and the dashed `＋ 파일 추가` outline
pub const BAR_TRACK: u32 = 0xEFE3E3;
/// #C0392B: destructive action
pub const DANGER: u32 = 0x2B39C0;
/// The border, #1F000000: black at 12%.
pub const BORDER_ALPHA: u8 = 0x1F;
/// The border composed over SHELL, for places that take one opaque colour (the DWM frame).
pub const BORDER_ON_SHELL: u32 = 0xE0DDDD;
/// The card shadow: black at 10%, 1 DIP down.
pub const SHADOW_ALPHA: u8 = 26;
/// The list panel over video: white at 95%.
pub const PANEL_WHITE_ALPHA: u8 = 242;
/// Corner radii (DIP): cards and boxes, the primary button, plain buttons.
pub const CARD_RADIUS: f32 = 10.;
pub const PRIMARY_RADIUS: f32 = 8.;
pub const BUTTON_RADIUS: f32 = 7.;
/// The placeholder album art's gradient: ACCENT to #3D48B8.
pub const ART_END: u32 = 0xB8483D;

// ── dark overlays over video (transport bar, fullscreen rail and centre button) ──
pub const OVERLAY_BASE: u32 = 0x1C1817;
pub const OVERLAY_TEXT: u32 = 0xF5EEEC;
pub const OVERLAY_MUTED: u32 = 0xBAADA9;
pub const OVERLAY_RAIL: u32 = 0x463C3A;
/// floating control panel: OVERLAY_BASE at 84% alpha
pub const PANEL_ALPHA: u8 = 214;
/// speed chip: ACCENT at 25% with #C7CDFF text
pub const CHIP_ALPHA: u8 = 64;
pub const CHIP_TEXT: u32 = 0xFFCDC7;
/// fullscreen centre button: ACCENT at 85%
pub const CENTER_ALPHA: f32 = 0.85;

#[cfg(test)]
mod tests {
    use super::*;
    /// `#RRGGBB` as a COLORREF.
    fn hex(rgb: u32) -> u32 {
        ((rgb & 0xff) << 16) | (rgb & 0xff00) | (rgb >> 16)
    }
    #[test]
    fn light_tokens_match_jupjup() {
        // the values in 줍줍's MainWindow.xaml
        for (token, rgb) in [
            (ACCENT, 0x5B6CFF),
            (ACCENT_DEEP, 0x4655E6),
            (SHELL, 0xFBFBFF),
            (INK, 0x1D1D29),
            (INK_MUTED, 0x666A7A),
            (PLACEHOLDER, 0x9A9DAA),
            (DETAIL, 0x80849A),
            (BUTTON_INK, 0x3B3F55),
            (HOVER, 0xEEF0FF),
            (FOCUS, 0xF4F5FF),
            (TRACK, 0xE9E9F3),
            (BAR_TRACK, 0xE3E3EF),
            (DANGER, 0xC0392B),
        ] {
            assert_eq!(token, hex(rgb), "#{rgb:06X}");
        }
        // black at 12% over the shell, per channel
        let over = |s: u32| (((SHELL >> s) & 255) * (255 - BORDER_ALPHA as u32) + 127) / 255;
        let composed = over(0) | over(8) << 8 | over(16) << 16;
        for s in [0, 8, 16] {
            let (a, b) = ((composed >> s) & 255, (BORDER_ON_SHELL >> s) & 255);
            assert!(a.abs_diff(b) <= 1, "border channel {s}: {a} vs {b}");
        }
    }
}
