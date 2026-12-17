//! Small pieces the screens share: the design's icons, segmented controls and switches.

use rune::{Color, El, Icon, Shadow, TextStyle, Tx, el, icon, row, text};

use crate::app::App;
use crate::theme::{self, Pal, mono, sans};

macro_rules! svg {
    ($name:ident, $view:expr, $body:expr) => {
        pub static $name: Icon = Icon { name: stringify!($name), view: $view, body: $body };
    };
}

svg!(SIDEBAR_LEFT, 16.0, r#"<rect x="2" y="3" width="12" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M6 3v10" fill="none" stroke="currentColor" stroke-width="1.3"/>"#);
svg!(SIDEBAR_RIGHT, 16.0, r#"<rect x="2" y="3" width="12" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M10 3v10" fill="none" stroke="currentColor" stroke-width="1.3"/>"#);
svg!(CLOSE, 8.0, r#"<path d="M1 1l6 6M7 1L1 7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
svg!(CLOSE_THIN, 8.0, r#"<path d="M1 1l6 6M7 1L1 7" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#);
svg!(PLUS, 12.0, r#"<path d="M6 1.5v9M1.5 6h9" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
svg!(CHEVRON_RIGHT, 8.0, r#"<path d="M2.5 1l3 3-3 3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(FOLDER, 16.0, r#"<path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.6l1.5 1.6h4.9A1.5 1.5 0 0 1 14 6.1v5.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#);
svg!(FOLDER_OPEN, 16.0, r#"<path d="M2 11.5v-7A1.5 1.5 0 0 1 3.5 3h2.6l1.5 1.6h3.9A1.5 1.5 0 0 1 13 6.1V7" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/><path d="M2.3 12.3l1.5-4.1A1.5 1.5 0 0 1 5.2 7.2h8.2a.9.9 0 0 1 .85 1.2l-1.3 3.6a1.5 1.5 0 0 1-1.4 1H3.4a1.2 1.2 0 0 1-1.1-.7z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/>"#);
svg!(PIN, 16.0, r#"<path d="M5.5 2.5h5M6.5 2.5v3.9L4.5 9h7l-2-2.6V2.5M8 9v4.5" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(FOLDER_PLUS, 16.0, r#"<path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.6l1.5 1.6h4.9A1.5 1.5 0 0 1 14 6.1v5.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round"/><path d="M8 7v4M6 9h4" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#);
// A broom: vault cleanup (empty & duplicate notes).
svg!(BROOM, 16.0, r#"<path d="M12.8 2.2L7.7 7.3M5.4 6.7l3.9 3.9M5.4 6.7L2.3 11.2l2.5 2.5 4.5-3.1M4.3 12.1l1.6-1.6M6.3 13.4l1.3-1.3" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(GEAR, 16.0, r#"<circle cx="8" cy="8" r="2.2" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M8 1.8v1.5M8 12.7v1.5M1.8 8h1.5M12.7 8h1.5M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M12.4 3.6l-1.1 1.1M4.7 11.3l-1.1 1.1" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="8" cy="8" r="5.1" fill="none" stroke="currentColor" stroke-width="1.3"/>"#);
svg!(SEARCH, 16.0, r#"<circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M10.5 10.5L14 14" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>"#);
svg!(EYE, 16.0, r#"<path d="M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8s-2.4 4.5-6.5 4.5S1.5 8 1.5 8z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><circle cx="8" cy="8" r="2" fill="none" stroke="currentColor" stroke-width="1.3"/>"#);
// The formatting toolbar.
svg!(BOLD, 16.0, r#"<path d="M4.8 2.8h3.9a2.6 2.6 0 0 1 0 5.2H4.8zM4.8 8h4.6a2.6 2.6 0 0 1 0 5.2H4.8z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/>"#);
svg!(ITALIC, 16.0, r#"<path d="M7 2.8h5.2M3.8 13.2H9M9.6 2.8L6.4 13.2" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
svg!(STRIKE, 16.0, r#"<path d="M2.8 8h10.4M11 4.4c-.5-.9-1.6-1.6-3-1.6-1.8 0-3 1-3 2.3 0 .9.5 1.5 1.4 1.9M5 11.6c.5.9 1.6 1.6 3 1.6 1.8 0 3.1-1 3.1-2.4 0-.5-.1-.9-.4-1.2" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
svg!(HEADING, 16.0, r#"<path d="M4 3v10M12 3v10M4 8h8" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/>"#);
svg!(LINK, 16.0, r#"<path d="M6.9 9.1a2.6 2.6 0 0 0 3.7 0l2.1-2.1a2.6 2.6 0 0 0-3.7-3.7l-.7.7M9.1 6.9a2.6 2.6 0 0 0-3.7 0L3.3 9a2.6 2.6 0 0 0 3.7 3.7l.7-.7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
svg!(WIKI, 16.0, r#"<path d="M4.6 3H2.6v10h2M7.2 3H5.4v10h1.8M8.8 3h1.8v10H8.8M11.4 3h2v10h-2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(BULLETS, 16.0, r#"<circle cx="3.2" cy="4" r="1" fill="currentColor"/><circle cx="3.2" cy="8" r="1" fill="currentColor"/><circle cx="3.2" cy="12" r="1" fill="currentColor"/><path d="M6.2 4h7.6M6.2 8h7.6M6.2 12h7.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
svg!(NUMBERS, 16.0, r#"<path d="M2.5 2.9l1-.6v3.4M2.2 7.5c.2-.5.6-.8 1.1-.8.6 0 1 .4 1 .9 0 .8-2.1 1.5-2.1 2.4h2.2M6.6 4h7.2M6.6 8h7.2M6.6 12h7.2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(TASK, 16.0, r#"<rect x="2.6" y="2.6" width="10.8" height="10.8" rx="2.4" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M5.3 8.2l1.9 1.9 3.6-4" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(QUOTE, 16.0, r#"<path d="M3.2 3v10M6.4 4.6h7M6.4 8h7M6.4 11.4h4.6" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
// A padlock: lock a note with a password.
svg!(LOCK, 16.0, r#"<rect x="3.4" y="7" width="9.2" height="6.6" rx="1.6" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M5.4 7V5.2a2.6 2.6 0 0 1 5.2 0V7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
// A picture with a hill and a sun: insert an image.
svg!(IMAGE, 16.0, r#"<rect x="2" y="3" width="12" height="10" rx="2" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="10.5" cy="6.2" r="1.2" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M2.6 11.6l3.6-3.7 2.6 2.6 1.6-1.5 3 2.8" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" stroke-linecap="round"/>"#);
// A microphone: dictation.
svg!(MIC, 16.0, r#"<rect x="5.75" y="1.75" width="4.5" height="8" rx="2.25" fill="none" stroke="currentColor" stroke-width="1.3"/><path d="M3.25 7.5a4.75 4.75 0 0 0 9.5 0M8 12.25v2" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#);
// Four corners of a frame: focus mode.
// A target: the focus mode's icon.
svg!(FOCUS, 16.0, r#"<circle cx="8" cy="8" r="6" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="8" cy="8" r="3.3" fill="none" stroke="currentColor" stroke-width="1.3"/><circle cx="8" cy="8" r="1.1" fill="currentColor"/>"#);
svg!(CODE, 16.0, r#"<path d="M5.5 4.5L2 8l3.5 3.5M10.5 4.5L14 8l-3.5 3.5" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/>"#);
svg!(MATH, 16.0, r#"<path d="M12.2 3.2H4.2l4.2 4.8-4.2 4.8h8" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round"/>"#);
// The app icon: dark teal squircle with an orange dot and cream American Typewriter ".md".
svg!(MARK, 100.0, r##"<rect width="100" height="100" rx="23" fill="#063744"/><circle cx="16.38" cy="59.83" r="4.00" fill="#c74a16"/><path fill="#fcf5e2" fill-rule="evenodd" d="M32.67,44.06L32.67,45.91Q35.69,42.28 39.41,42.28Q42.52,42.28 44.53,45.31Q46.55,43.57 47.99,42.93Q49.42,42.28 51.32,42.28Q55.15,42.28 57.05,44.82Q58.34,46.56 58.34,50.39L58.34,56.57Q58.34,58.63 59.11,58.63Q59.35,58.63 59.75,58.51Q59.95,58.43 60.36,58.43Q62.13,58.43 62.13,60.53Q62.13,61.78 61.49,62.54Q60.84,63.31 59.79,63.31Q59.67,63.31 58.62,63.19L57.73,63.07Q57.09,62.99 56.04,62.99Q54.75,62.99 53.54,63.15Q52.32,63.31 51.84,63.31Q50.87,63.31 50.25,62.56Q49.62,61.82 49.62,60.69Q49.62,58.83 51.11,58.55Q51.88,58.43 52.02,58.10Q52.16,57.78 52.16,56.33L52.16,52.17Q52.16,49.59 51.62,48.64Q51.07,47.69 49.54,47.69Q46.11,47.69 46.11,52.57L46.11,56.33Q46.11,57.70 46.23,58.06Q46.35,58.43 46.88,58.55Q48.13,58.83 48.13,60.57Q48.13,63.31 45.87,63.31Q45.42,63.31 44.61,63.19Q43.28,62.99 42.84,62.99Q42.35,62.99 41.41,63.15Q40.46,63.31 39.97,63.31Q37.99,63.31 37.99,60.77Q37.99,58.95 39.25,58.63Q39.93,58.47 39.97,57.66Q40.01,56.57 40.01,56.33L40.01,51.77Q40.01,49.46 39.47,48.58Q38.92,47.69 37.51,47.69Q33.96,47.69 33.96,52.57L33.96,57.46Q33.96,58.10 34.12,58.28Q34.28,58.47 34.93,58.59Q36.50,58.87 36.50,60.69Q36.50,63.31 34.28,63.31Q33.60,63.31 32.24,63.15Q30.89,62.99 30.20,62.99Q29.28,62.99 28.31,63.11Q26.69,63.31 26.25,63.31Q25.12,63.31 24.45,62.56Q23.79,61.82 23.79,60.65Q23.79,58.35 25.72,58.35Q26.05,58.35 26.45,58.49Q26.85,58.63 27.06,58.63Q27.74,58.63 27.74,56.37L27.74,49.83Q27.74,47.53 27.06,47.53Q26.89,47.53 26.43,47.67Q25.97,47.81 25.72,47.81Q23.79,47.81 23.79,45.55Q23.79,44.38 24.45,43.61Q25.12,42.85 26.21,42.85Q26.45,42.85 27.54,43.05Q28.19,43.17 28.75,43.17Q29.24,43.17 30.18,43.01Q31.13,42.85 31.62,42.85Q32.67,42.85 32.67,44.06ZM71.78,42.56Q74.85,42.56 77.43,44.94L77.43,42.04Q77.43,40.58 76.42,40.58Q76.18,40.58 75.45,40.67Q74.93,40.83 74.40,40.83Q73.64,40.83 73.11,40.18Q72.59,39.54 72.59,38.57Q72.59,35.98 75.33,35.98Q76.22,35.98 76.62,36.02Q78.24,36.18 78.80,36.18Q79.33,36.18 80.34,36.10Q81.35,36.02 81.83,36.02Q82.84,36.02 83.22,36.49Q83.61,36.95 83.61,38.20L83.61,56.57Q83.61,58.63 84.37,58.63Q84.62,58.63 84.98,58.51Q85.22,58.43 85.63,58.43Q87.36,58.43 87.36,60.48Q87.36,61.74 86.76,62.52Q86.15,63.31 85.14,63.31L84.90,63.31L83.49,63.07Q83.00,62.99 82.11,62.99Q81.06,62.99 80.38,63.07Q79.37,63.19 79.29,63.19Q78.04,63.19 78.04,61.74L78.04,60.24Q75.94,63.83 71.74,63.83Q68.03,63.83 65.62,60.79Q63.22,57.74 63.22,53.10Q63.22,48.38 65.58,45.47Q67.95,42.56 71.78,42.56ZM73.19,47.65Q71.70,47.65 70.75,49.06Q69.80,50.47 69.68,52.90Q69.68,52.90 69.68,53.42Q69.68,55.88 70.63,57.30Q71.58,58.71 73.19,58.71Q74.97,58.71 76.08,57.17Q77.19,55.64 77.19,53.10Q77.19,50.64 76.10,49.14Q75.01,47.65 73.19,47.65Z"/>"##);
svg!(MARK_ON_INK, 100.0, r##"<rect x="1" y="1" width="98" height="98" rx="22" fill="#063744" stroke="#1a5867" stroke-width="2"/><circle cx="16.38" cy="59.83" r="4.00" fill="#d4551f"/><path fill="#fcf5e2" fill-rule="evenodd" d="M32.67,44.06L32.67,45.91Q35.69,42.28 39.41,42.28Q42.52,42.28 44.53,45.31Q46.55,43.57 47.99,42.93Q49.42,42.28 51.32,42.28Q55.15,42.28 57.05,44.82Q58.34,46.56 58.34,50.39L58.34,56.57Q58.34,58.63 59.11,58.63Q59.35,58.63 59.75,58.51Q59.95,58.43 60.36,58.43Q62.13,58.43 62.13,60.53Q62.13,61.78 61.49,62.54Q60.84,63.31 59.79,63.31Q59.67,63.31 58.62,63.19L57.73,63.07Q57.09,62.99 56.04,62.99Q54.75,62.99 53.54,63.15Q52.32,63.31 51.84,63.31Q50.87,63.31 50.25,62.56Q49.62,61.82 49.62,60.69Q49.62,58.83 51.11,58.55Q51.88,58.43 52.02,58.10Q52.16,57.78 52.16,56.33L52.16,52.17Q52.16,49.59 51.62,48.64Q51.07,47.69 49.54,47.69Q46.11,47.69 46.11,52.57L46.11,56.33Q46.11,57.70 46.23,58.06Q46.35,58.43 46.88,58.55Q48.13,58.83 48.13,60.57Q48.13,63.31 45.87,63.31Q45.42,63.31 44.61,63.19Q43.28,62.99 42.84,62.99Q42.35,62.99 41.41,63.15Q40.46,63.31 39.97,63.31Q37.99,63.31 37.99,60.77Q37.99,58.95 39.25,58.63Q39.93,58.47 39.97,57.66Q40.01,56.57 40.01,56.33L40.01,51.77Q40.01,49.46 39.47,48.58Q38.92,47.69 37.51,47.69Q33.96,47.69 33.96,52.57L33.96,57.46Q33.96,58.10 34.12,58.28Q34.28,58.47 34.93,58.59Q36.50,58.87 36.50,60.69Q36.50,63.31 34.28,63.31Q33.60,63.31 32.24,63.15Q30.89,62.99 30.20,62.99Q29.28,62.99 28.31,63.11Q26.69,63.31 26.25,63.31Q25.12,63.31 24.45,62.56Q23.79,61.82 23.79,60.65Q23.79,58.35 25.72,58.35Q26.05,58.35 26.45,58.49Q26.85,58.63 27.06,58.63Q27.74,58.63 27.74,56.37L27.74,49.83Q27.74,47.53 27.06,47.53Q26.89,47.53 26.43,47.67Q25.97,47.81 25.72,47.81Q23.79,47.81 23.79,45.55Q23.79,44.38 24.45,43.61Q25.12,42.85 26.21,42.85Q26.45,42.85 27.54,43.05Q28.19,43.17 28.75,43.17Q29.24,43.17 30.18,43.01Q31.13,42.85 31.62,42.85Q32.67,42.85 32.67,44.06ZM71.78,42.56Q74.85,42.56 77.43,44.94L77.43,42.04Q77.43,40.58 76.42,40.58Q76.18,40.58 75.45,40.67Q74.93,40.83 74.40,40.83Q73.64,40.83 73.11,40.18Q72.59,39.54 72.59,38.57Q72.59,35.98 75.33,35.98Q76.22,35.98 76.62,36.02Q78.24,36.18 78.80,36.18Q79.33,36.18 80.34,36.10Q81.35,36.02 81.83,36.02Q82.84,36.02 83.22,36.49Q83.61,36.95 83.61,38.20L83.61,56.57Q83.61,58.63 84.37,58.63Q84.62,58.63 84.98,58.51Q85.22,58.43 85.63,58.43Q87.36,58.43 87.36,60.48Q87.36,61.74 86.76,62.52Q86.15,63.31 85.14,63.31L84.90,63.31L83.49,63.07Q83.00,62.99 82.11,62.99Q81.06,62.99 80.38,63.07Q79.37,63.19 79.29,63.19Q78.04,63.19 78.04,61.74L78.04,60.24Q75.94,63.83 71.74,63.83Q68.03,63.83 65.62,60.79Q63.22,57.74 63.22,53.10Q63.22,48.38 65.58,45.47Q67.95,42.56 71.78,42.56ZM73.19,47.65Q71.70,47.65 70.75,49.06Q69.80,50.47 69.68,52.90Q69.68,52.90 69.68,53.42Q69.68,55.88 70.63,57.30Q71.58,58.71 73.19,58.71Q74.97,58.71 76.08,57.17Q77.19,55.64 77.19,53.10Q77.19,50.64 76.10,49.14Q75.01,47.65 73.19,47.65Z"/>"##);
svg!(CHECK, 10.0, r##"<path d="M1.5 5.2l2.4 2.4L8.5 2.6" fill="none" stroke="#ffffff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"##);

/// A one-line text. Monospaced text gets its exact CSS width (0.6 em a character), because
/// Rune rounds text boxes up to device pixels and those fractions add up along a row.
pub fn label(s: impl Into<String>, style: TextStyle, c: Color) -> El {
    let s: String = s.into();
    let mono = matches!(style.family, rune::Family::Named("IBM Plex Mono" | "Courier Prime" | "Spline Sans Mono"));
    let n = s.chars().count();
    let ascii = in_mono_face(&s);
    let e = text(s).font(style).color(c);
    // Only ASCII is sure to come from the mono face; arrows fall back to other fonts.
    if mono && n > 0 && ascii { e.w(n as f32 * 0.6 * style.size) } else { e }
}

/// Whether every character is in the mono face, so it is exactly 0.6 em wide.
fn in_mono_face(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii() || "↑↓←→↵·…“”‘’".contains(c))
}

/// A label with padding inside its exact width (`extra` adds borders that take room).
pub fn padded(s: impl Into<String>, style: TextStyle, c: Color, px: f32, py: f32, extra: f32) -> El {
    let s: String = s.into();
    let mono = matches!(style.family, rune::Family::Named("IBM Plex Mono" | "Courier Prime" | "Spline Sans Mono"));
    let n = s.chars().count();
    let ascii = in_mono_face(&s);
    let e = text(s).font(style).color(c).px(px).py(py);
    if mono && n > 0 && ascii { e.w(n as f32 * 0.6 * style.size + 2.0 * px + extra) } else { e }
}

/// A square icon button: 28 by 28, radius 6, muted, ink on hover.
pub fn icon_button(p: &Pal, key: &str, glyph: &'static Icon, size: f32, help: &str) -> El {
    row()
        .key(key)
        .size(28.0, 28.0)
        .center()
        .radius(6.0)
        .hover(p.hover)
        .hover_group()
        .label(help)
        .help(help)
        .child(icon(glyph, size).color(p.mute).group_color(p.ink))
}

fn seg_shadow(on: bool) -> Vec<Shadow> {
    if on { theme::seg_shadows().to_vec() } else { Vec::new() }
}

/// One button of a segmented control.
pub struct Seg {
    pub label: String,
    pub on: bool,
    pub run: Box<dyn Fn(&mut App, &mut Tx)>,
}

pub fn seg(label: impl Into<String>, on: bool, run: impl Fn(&mut App, &mut Tx) + 'static) -> Seg {
    Seg { label: label.into(), on, run: Box::new(run) }
}

/// The design's segmented control: a tinted track with raised buttons.
pub fn segmented(p: &Pal, key: &str, segs: Vec<Seg>, h: f32, pad_x: f32, radius: f32, style: TextStyle, track: Color, track_radius: f32) -> El {
    let mut r = row().key(key).gap(2.0).padding(2.0).radius(track_radius).fill(track).role("radiogroup");
    for (i, sg) in segs.into_iter().enumerate() {
        let on = sg.on;
        let run = sg.run;
        let mut b = row()
            .key(format!("{key}-{i}"))
            .h(h)
            .px(pad_x)
            .center()
            .radius(radius)
            .fill(if on { p.bg } else { Color::TRANSPARENT })
            .role("radio")
            .checked(on)
            .label(sg.label.clone())
            .on_press_tx(move |s: &mut App, tx| run(s, tx))
            .child(label(sg.label, style, if on { p.ink } else { p.mute }));
        for sh in seg_shadow(on) {
            b = b.box_shadow(sh);
        }
        r = r.child(b);
    }
    r
}

/// The settings segmented control: 26 tall, 12.5 px Instrument Sans, on the side colour.
pub fn settings_seg(p: &Pal, key: &str, segs: Vec<Seg>) -> El {
    segmented(p, key, segs, 26.0, 12.0, 6.0, sans(12.5, 400.0), p.side, 8.0)
}

/// The settings segmented control in mono (MCP transport).
pub fn settings_seg_mono(p: &Pal, key: &str, segs: Vec<Seg>) -> El {
    segmented(p, key, segs, 26.0, 12.0, 6.0, mono(12.0, 400.0), p.side, 8.0)
}

/// A 36 by 20 switch.
pub fn switch(p: &Pal, key: &str, on: bool, label_text: &str, run: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    el().key(key)
        .size(36.0, 20.0)
        .radius(10.0)
        .fill(if on { p.button } else { p.mark })
        .role("switch")
        .checked(on)
        .label(label_text)
        .on_press_tx(move |s: &mut App, tx| run(s, tx))
        .child(el().key("knob").size(16.0, 16.0).radius(8.0).fill(Color::WHITE).box_shadow(theme::knob_shadow()).absolute(if on { 18.0 } else { 2.0 }, 2.0))
}

/// A bordered button such as "Switch folder…" or "Restore".
pub fn outline_button(p: &Pal, key: &str, text_: &str, h: f32, run: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    row()
        .key(key)
        .h(h)
        .px(12.0)
        .center()
        .radius(7.0)
        .border(1.0, p.line)
        .border_layout()
        .hover(p.hover)
        .role("button")
        .label(text_)
        .on_press_tx(move |s: &mut App, tx| run(s, tx))
        .child(label(text_, sans(12.5, 400.0), p.ink))
}

/// The solid purple button.
pub fn primary_button(p: &Pal, key: &str, text_: &str, h: f32, px: f32, size: f32, run: impl Fn(&mut App, &mut Tx) + 'static) -> El {
    row()
        .key(key)
        .h(h)
        .px(px)
        .center()
        .radius(8.0)
        .fill(p.button)
        .hover(p.button_hover)
        .role("button")
        .label(text_)
        .on_press_tx(move |s: &mut App, tx| run(s, tx))
        .child(label(text_, sans(size, 500.0), p.on_acc))
}

/// The design's window dots. On Linux they are the window's close, minimize and maximize
/// buttons. macOS draws its own traffic lights in the same place, so there they leave room.
pub fn dots(p: &Pal) -> El {
    if cfg!(target_os = "macos") {
        return el().key("dots").size(52.0, 12.0);
    }
    // Windows draws its own buttons at the other end of the title bar. On Linux the window
    // manager closes and places the window, and `Ctrl+Q` quits.
    if cfg!(any(target_os = "windows", target_os = "linux")) {
        return el().key("dots");
    }
    let dot = |key: &str, help: &str, run: fn(&mut App, &mut Tx)| {
        el().key(key).size(12.0, 12.0).radius(6.0).fill(p.mark).label(help).help(help).role("button").on_press_tx(move |s: &mut App, tx| run(s, tx))
    };
    row()
        .key("dots")
        .gap(8.0)
        .center_y()
        .child(dot("win-close", "Close", |s, tx| {
            s.flush_all();
            tx.close_window();
        }))
        .child(dot("win-min", "Minimize", |_, tx| tx.minimize()))
        .child(dot("win-max", "Maximize", |_, tx| tx.toggle_maximized()))
}
