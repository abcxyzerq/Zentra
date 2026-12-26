#![forbid(unsafe_code)]

//! GPU-accelerated multi-pane `iced` + `wgpu` chart widget powered by `zentra-core`.

mod motion;
pub mod drawings_layer;
pub mod format;
pub mod layout;
mod look;
pub mod marks;
pub mod painters;
pub mod palette;
mod study;
pub mod widget;

pub use drawings_layer::drawing_chart;
mod measure;
pub use measure::{fit, text_width, text_width_bold, text_width_semibold, width_in};
pub use zentra_drawings;

/// The interface fonts; the app loads them at start.
pub const SANS: iced::Font = iced::Font::with_name("Zentra Sans");
/// `SANS` with digits of equal width, as today's app writes every figure.
pub const TABULAR: iced::Font = iced::Font::with_name("Zentra Sans Tabular");
pub const MONO: iced::Font = iced::Font::with_name("Zentra Mono");

/// `font` in a heavier cut.
pub const fn weight(font: iced::Font, weight: iced::font::Weight) -> iced::Font {
    iced::Font { weight, ..font }
}
pub use format::{
    format_axis_time, format_crosshair_time, format_scale_price, local_ms,
    time_ticks, timezone_offset_ms, BarTimes, TimeTick,
};
pub use marks::{Arrow, MarkInput, MarkLine, Marks, Part, TradeMark};
pub use layout::{ChartGeometry, DIVIDER_REACH, HitZone, PRICE_AXIS_WIDTH, TIME_AXIS_HEIGHT};
pub use look::{LOOKS, Style, id_of, split};
pub use palette::{ChartPalette, contrast, ink_on, mix, parse_hex_color, with_alpha};
pub use widget::{VOLUME, crosshair_at,
    ChartInteraction, ChartViewState, CrosshairState, StatusLine, apply_interaction, chart_canvas,
};
pub use motion::{FRAME_MS, Motion, View, view_of};

/// A time as the crosshair names it on this chart.
pub fn time_label(engine: &zentra_core::ChartEngine, time_ms: i64) -> String {
    format::format_crosshair_time(format::local_ms(time_ms, &engine.options.timezone))
}

/// The pixels of the screen to one of ours, as `f32` bits.
static PIXEL_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1.0f32.to_bits());

pub fn set_pixel_scale(scale: f32) {
    PIXEL_SCALE.store(scale.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

pub fn pixel_scale() -> f32 {
    f32::from_bits(PIXEL_SCALE.load(std::sync::atomic::Ordering::Relaxed))
}
