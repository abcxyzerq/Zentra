use iced::Color;

/// The theme every surface reads: chart, drawings, trading lines and widgets. The two looks
/// are Quiet dark (default) and Quiet light.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartPalette {
    /// The chart, and fields cut into the chrome.
    pub bg: Color,
    /// The chrome: header, panels, menus, dialogs.
    pub surface: Color,
    pub elevated: Color,
    pub border: Color,
    pub strong: Color,
    pub text: Color,
    pub text_muted: Color,
    pub bright: Color,
    pub accent: Color,
    pub accent_text: Color,
    /// The last price's tag and line, where they do not follow the bar's direction.
    pub last_price: Option<Color>,
    pub selected: Color,
    pub bull: Color,
    pub bear: Color,
    pub up_text: Color,
    pub down_text: Color,
    pub buy_bg: Color,
    pub buy_fg: Color,
    pub sell_bg: Color,
    pub sell_fg: Color,
    /// Ink on an accent or danger fill.
    pub on_fill: Color,
    pub shadow: Color,
    pub grid: Color,
    /// Drawn at [`CROSSHAIR_OPACITY`].
    pub crosshair: Color,
    /// The ground of the trading tags, which keep the theme's look on any chart background.
    pub tag: Color,
    pub volume_up: Color,
    pub volume_down: Color,
    /// The part of the main pane the tallest volume bar takes; 0 hides the bars.
    pub volume_height: f32,
    /// The volume value in the legend.
    pub volume_text: Color,
    /// Demo, replay and other notices.
    pub warning: Color,
    /// Candle parts; transparent is off.
    pub body_up: Color,
    pub body_down: Color,
    pub wick_up: Color,
    pub wick_down: Color,
    pub edge_up: Color,
    pub edge_down: Color,
    pub crosshair_width: f32,
    /// The line between two panes.
    pub separator: Color,
    /// Axis labels, and the indicator legend as a part of the built-in size.
    pub text_size: f32,
    pub indicator_scale: f32,
    /// Pixels taken off or given to each candle's width: 1 is the built-in look.
    pub candle_spacing: f32,
    /// 0 solid, 1 dashed, 2 dotted.
    pub crosshair_style: u8,
    /// The header row's ground and inks.
    pub frame: Color,
    pub frame_text: Color,
    pub frame_muted: Color,
    pub frame_bright: Color,
    /// The order bar's Buy and Sell.
    pub bar_buy: Color,
    pub bar_buy_fg: Color,
    pub bar_sell: Color,
    pub bar_sell_fg: Color,
}

/// Every theme's crosshair, and the ground of the prices and times it marks on the scales.
const CROSSHAIR: Color = rgb(0x9aa0ad);
pub const CROSSHAIR_LABEL: Color = rgb(0x595959);
pub const CROSSHAIR_OPACITY: f32 = 0.4;

const fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl ChartPalette {
    /// Quiet dark.
    pub fn dark() -> Self {
        Self {
            bg: rgb(0x1a1a1a),
            surface: rgb(0x212121),
            elevated: rgb(0x212121),
            border: rgb(0x333333),
            strong: rgb(0x454545),
            text: rgb(0xd6d6d6),
            text_muted: rgb(0x9b9b9b),
            bright: rgb(0xf0f0f0),
            accent: rgb(0x7fa6c6),
            accent_text: rgb(0x9dbdd8),
            last_price: None,
            selected: rgb(0x2b353d),
            bull: rgb(0x6fa893),
            bear: rgb(0xbd625c),
            up_text: rgb(0x86bda9),
            down_text: rgb(0xdd8f88),
            buy_bg: rgb(0x29463d),
            buy_fg: rgb(0xc4e3d8),
            sell_bg: rgb(0x4a2d2b),
            sell_fg: rgb(0xf0c9c5),
            on_fill: rgb(0x1a1a1a),
            shadow: Color::from_rgba8(0, 0, 0, 0.4),
            grid: rgb(0x242424),
            crosshair: CROSSHAIR,
            tag: rgb(0x212121),
            volume_up: Color::from_rgba8(0x08, 0x99, 0x81, 0.5),
            volume_down: Color::from_rgba8(0xf2, 0x36, 0x45, 0.5),
            volume_height: 0.2,
            volume_text: rgb(0x089981),
            warning: rgb(0xf59e0b),
            body_up: rgb(0x6fa893),
            body_down: rgb(0xbd625c),
            wick_up: rgb(0x6fa893),
            wick_down: rgb(0xbd625c),
            edge_up: Color::TRANSPARENT,
            edge_down: Color::TRANSPARENT,
            crosshair_width: 1.0,
            crosshair_style: 1,
            separator: rgb(0x333333),
            text_size: 11.0,
            indicator_scale: 1.0,
            candle_spacing: 1.0,
            frame: rgb(0x212121),
            frame_text: rgb(0xc4c6ce),
            frame_muted: rgb(0xa6a8b2),
            frame_bright: Color::WHITE,
            bar_buy: rgb(0x29463d),
            bar_buy_fg: rgb(0xc4e3d8),
            bar_sell: rgb(0x4a2d2b),
            bar_sell_fg: rgb(0xf0c9c5),
        }
    }

    /// Quiet light.
    pub fn light() -> Self {
        Self {
            bg: rgb(0xffffff),
            surface: rgb(0xf5f5f5),
            elevated: rgb(0xf5f5f5),
            border: rgb(0xdedede),
            strong: rgb(0xc4c4c4),
            text: rgb(0x262626),
            text_muted: rgb(0x666666),
            bright: rgb(0x111111),
            accent: rgb(0x3a719e),
            accent_text: rgb(0x2c5f8a),
            last_price: None,
            selected: rgb(0xe2eaf0),
            bull: rgb(0x4a917d),
            bear: rgb(0xc65f57),
            up_text: rgb(0x28705d),
            down_text: rgb(0xa8423a),
            buy_bg: rgb(0xd9eae4),
            buy_fg: rgb(0x1b5344),
            sell_bg: rgb(0xf5dedb),
            sell_fg: rgb(0x822c26),
            on_fill: rgb(0xffffff),
            shadow: Color::from_rgba8(0, 0, 0, 0.12),
            grid: rgb(0xf1f1f1),
            crosshair: CROSSHAIR,
            tag: rgb(0xf5f5f5),
            volume_up: Color::from_rgba8(0x08, 0x99, 0x81, 0.5),
            volume_down: Color::from_rgba8(0xf2, 0x36, 0x45, 0.5),
            volume_height: 0.2,
            volume_text: rgb(0x089981),
            warning: rgb(0xb45309),
            body_up: rgb(0x4a917d),
            body_down: rgb(0xc65f57),
            wick_up: rgb(0x4a917d),
            wick_down: rgb(0xc65f57),
            edge_up: Color::TRANSPARENT,
            edge_down: Color::TRANSPARENT,
            crosshair_width: 1.0,
            crosshair_style: 1,
            separator: rgb(0xdedede),
            text_size: 11.0,
            indicator_scale: 1.0,
            candle_spacing: 1.0,
            frame: rgb(0xf5f5f5),
            frame_text: rgb(0x5d6672),
            frame_muted: rgb(0x5d6672),
            frame_bright: rgb(0x0d141b),
            bar_buy: rgb(0xd9eae4),
            bar_buy_fg: rgb(0x1b5344),
            bar_sell: rgb(0xf5dedb),
            bar_sell_fg: rgb(0x822c26),
        }
    }
}

impl ChartPalette {
    /// `ink` where it can be read on the chart, else the chart's text colour.
    pub fn readable(&self, ink: Color) -> Color {
        if contrast(ink, self.bg) < 3.0 { self.text } else { ink }
    }

    /// The look a saved theme id names; an unknown one is Quiet dark.
    pub fn of(id: &str) -> Self {
        match id {
            "quiet-light" => Self::light(),
            "pastel" => Self::pastel(),
            "dark" => Self::classic_dark(),
            "light" => Self::classic_light(),
            _ => Self::dark(),
        }
    }

    /// The inks of a chart whose background or text colour the user chose. Everything on the chart
    /// reads on that background; menus, dialogs and panels keep the theme's own palette.
    pub fn on_background(mut self, bg: Option<Color>, text: Option<Color>) -> Self {
        let bg = bg.filter(|c| *c != self.bg);
        let text = text.filter(|c| *c != self.text_muted);
        if bg.is_none() && text.is_none() {
            return self;
        }
        self.bg = bg.unwrap_or(self.bg);
        if text.is_none() && (contrast(self.text_muted, self.bg) < 3.0 || contrast(self.text, self.bg) < 4.5) {
            let base = if ink_on(self.bg) == Color::WHITE { Self::dark() } else { Self::light() };
            (self.text, self.text_muted, self.border, self.separator, self.grid) = (base.text, base.text_muted, base.border, base.border, base.grid);
        }
        if let Some(text) = text {
            (self.text, self.text_muted) = (text, text);
        }
        self.bright = ink_on(self.bg);
        self.surface = mix(self.bg, self.bright, 0.05);
        self.elevated = self.surface;
        self
    }

    /// Candle parts in the theme's up and down.
    fn candles(mut self, up: Color, down: Color) -> Self {
        (self.bull, self.body_up, self.wick_up) = (up, up, up);
        (self.bear, self.body_down, self.wick_down) = (down, down, down);
        self
    }

    /// Today's Pastel, from `desktop/shell/theme.ts`.
    pub fn pastel() -> Self {
        let (white, bright, up, down) = (rgb(0xffffff), rgb(0x1d1b28), rgb(0x6fbfa8), rgb(0xe0879d));
        let accent = rgb(0x7173d4);
        let (up_text, down_text) = (mix(bright, up, 0.65), mix(bright, down, 0.70));
        let frame_ink = |a| mix(rgb(0x7c7a86), white, a);
        Self {
            bg: rgb(0xfdfcff),
            surface: white,
            elevated: white,
            border: rgb(0xe4e3ec),
            strong: rgb(0xd6d5df),
            text: rgb(0x3d3b4a),
            text_muted: rgb(0x6c6a7a),
            bright,
            accent,
            accent_text: accent,
            last_price: None,
            selected: mix(white, accent, 0.16),
            up_text,
            down_text,
            buy_bg: up_text,
            buy_fg: white,
            sell_bg: down_text,
            sell_fg: white,
            on_fill: white,
            shadow: Color::from_rgba8(24, 24, 40, 0.14),
            grid: rgb(0xefeff4),
            tag: white,
            separator: rgb(0xe4e3ec),
            frame: rgb(0x7c7a86),
            frame_text: frame_ink(0.82),
            frame_muted: frame_ink(0.82),
            frame_bright: white,
            bar_buy: rgb(0x2962ff),
            bar_buy_fg: white,
            bar_sell: rgb(0xd92f40),
            bar_sell_fg: white,
            ..Self::light()
        }
        .candles(up, down)
    }

    /// Today's Dark: the UI kit's dark tokens with the desktop's black surfaces.
    pub fn classic_dark() -> Self {
        let (black, white, accent) = (rgb(0x000000), rgb(0xffffff), rgb(0x3b82f6));
        let line = rgb(0xe2e8f0);
        let (up, down) = (rgb(0x22c55e), rgb(0xef4444));
        Self {
            bg: rgb(0x0e1116),
            surface: black,
            elevated: black,
            border: mix(black, line, 0.1),
            strong: mix(black, line, 0.2),
            text: rgb(0xe6ebf2),
            text_muted: rgb(0x9aa5b5),
            bright: white,
            accent,
            accent_text: white,
            last_price: None,
            selected: mix(black, accent, 0.16),
            up_text: up,
            down_text: down,
            buy_bg: up,
            buy_fg: white,
            sell_bg: down,
            sell_fg: white,
            on_fill: white,
            grid: mix(rgb(0x0e1116), line, 0.06),
            tag: black,
            separator: mix(black, line, 0.1),
            warning: rgb(0xf59e0b),
            frame: black,
            frame_text: rgb(0xc4c6ce),
            frame_muted: rgb(0xa6a8b2),
            frame_bright: white,
            bar_buy: rgb(0x2962ff),
            bar_buy_fg: white,
            bar_sell: rgb(0xd92f40),
            bar_sell_fg: white,
            ..Self::dark()
        }
        .candles(up, down)
    }

    /// Today's Light: the UI kit's light tokens on a white chart.
    pub fn classic_light() -> Self {
        let (white, ink, accent) = (rgb(0xffffff), rgb(0x0f172a), rgb(0x2563eb));
        let (up, down) = (rgb(0x16a34a), rgb(0xdc2626));
        Self {
            bg: white,
            surface: white,
            elevated: white,
            border: mix(white, ink, 0.12),
            strong: mix(white, ink, 0.24),
            text: ink,
            text_muted: rgb(0x475569),
            bright: ink,
            accent,
            accent_text: accent,
            last_price: None,
            selected: mix(white, accent, 0.12),
            up_text: up,
            down_text: down,
            buy_bg: up,
            buy_fg: white,
            sell_bg: down,
            sell_fg: white,
            on_fill: white,
            grid: mix(white, ink, 0.06),
            tag: white,
            separator: mix(white, ink, 0.12),
            warning: rgb(0xd97706),
            frame: white,
            frame_text: rgb(0x5d6672),
            frame_muted: rgb(0x5d6672),
            frame_bright: rgb(0x0d141b),
            bar_buy: rgb(0x2962ff),
            bar_buy_fg: white,
            bar_sell: rgb(0xd92f40),
            bar_sell_fg: white,
            ..Self::light()
        }
        .candles(up, down)
    }
}

impl Default for ChartPalette {
    fn default() -> Self {
        Self::dark()
    }
}

/// Parses a hex color string (`#RGB`, `#RRGGBB`, or `#RRGGBBAA`), returning `fallback` on failure.
pub fn parse_hex_color(hex: &str, fallback: Color) -> Color {
    let s = hex.trim().strip_prefix('#').unwrap_or(hex.trim());
    let bytes = s.as_bytes();
    match bytes.len() {
        3 => {
            let (Some(r), Some(g), Some(b)) = (
                hex_nibble(bytes[0]),
                hex_nibble(bytes[1]),
                hex_nibble(bytes[2]),
            ) else {
                return fallback;
            };
            Color::from_rgb8(r * 17, g * 17, b * 17)
        }
        6 => {
            let (Some(r), Some(g), Some(b)) = (
                hex_byte(bytes[0], bytes[1]),
                hex_byte(bytes[2], bytes[3]),
                hex_byte(bytes[4], bytes[5]),
            ) else {
                return fallback;
            };
            Color::from_rgb8(r, g, b)
        }
        8 => {
            let (Some(r), Some(g), Some(b), Some(a)) = (
                hex_byte(bytes[0], bytes[1]),
                hex_byte(bytes[2], bytes[3]),
                hex_byte(bytes[4], bytes[5]),
                hex_byte(bytes[6], bytes[7]),
            ) else {
                return fallback;
            };
            Color::from_rgba8(r, g, b, f32::from(a) / 255.0)
        }
        _ => fallback,
    }
}

#[inline]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

/// Relative luminance of an opaque colour.
pub(crate) fn luminance(c: Color) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
}

/// Contrast ratio of two colours, 1 to 21.
pub fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Black or white text for a filled label. White up to a mid tone: a saturated green or red
/// carries it better than black.
pub fn ink_on(fill: Color) -> Color {
    if luminance(fill) >= 0.4 { Color::BLACK } else { Color::WHITE }
}

/// `b` laid over `a` with strength `t`.
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let at = |a: f32, b: f32| a + (b - a) * t;
    Color::from_rgb(at(a.r, b.r), at(a.g, b.g), at(a.b, b.b))
}

/// Returns a copy of `color` with its alpha channel multiplied by `factor`.
#[inline]
pub fn with_alpha(color: Color, alpha: f32) -> Color {
    Color {
        a: alpha.clamp(0.0, 1.0),
        ..color
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_formats() {
        let fb = Color::BLACK;

        let c3 = parse_hex_color("#f0a", fb);
        assert!((c3.r - 1.0).abs() < 1e-3);
        assert!(c3.g.abs() < 1e-3);
        assert!((c3.b - (170.0 / 255.0)).abs() < 1e-3);

        let c6 = parse_hex_color("#26a69a", fb);
        assert!((c6.r - (0x26 as f32 / 255.0)).abs() < 1e-3);
        assert!((c6.g - (0xa6 as f32 / 255.0)).abs() < 1e-3);
        assert!((c6.b - (0x9a as f32 / 255.0)).abs() < 1e-3);

        let c8 = parse_hex_color("3b82f680", fb);
        assert!((c8.a - (128.0 / 255.0)).abs() < 1e-2);

        assert_eq!(parse_hex_color("not-a-color", fb), fb);
        assert_eq!(parse_hex_color("#1234", fb), fb);
    }
}
