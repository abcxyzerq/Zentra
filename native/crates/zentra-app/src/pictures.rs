//! The pictures on the indicators' cards, taken by `indicator_pictures_test.rs`, and Halo's smoke.

use std::collections::HashMap;
use std::sync::OnceLock;

use iced::widget::image::Handle;

const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/pictures.rs"));

/// The indicator on a dark or a light chart.
pub fn indicator(id: &str, light: bool) -> Option<Handle> {
    // Made once: the renderer knows a picture by its handle.
    static HANDLES: OnceLock<HashMap<&str, Handle>> = OnceLock::new();
    let all = HANDLES.get_or_init(|| FILES.iter().map(|(name, bytes)| (*name, Handle::from_bytes(*bytes))).collect());
    all.get(format!("{id}-{}", if light { "light" } else { "dark" }).as_str()).cloned()
}

/// `#glow` of `reference/mockups/halo.html` alone, photographed at 1600 x 1000 in each shade, then
/// made grey, taken to 1280 x 800 and its grain halved to keep the files small.
const SMOKE: [&[u8]; 2] = [include_bytes!("../assets/smoke/dark.png"), include_bytes!("../assets/smoke/light.png")];

pub fn smoke(light: bool) -> Handle {
    static HANDLES: OnceLock<[Handle; 2]> = OnceLock::new();
    HANDLES.get_or_init(|| SMOKE.map(Handle::from_bytes))[usize::from(light)].clone()
}

#[cfg(test)]
mod tests {
    use iced::Color;
    use zentra_chart::{ChartPalette, contrast, mix};

    use super::*;

    #[test]
    fn candles_and_words_stay_readable_on_the_worst_of_the_smoke() {
        for light in [false, true] {
            let p = if light { ChartPalette::halo_light() } else { ChartPalette::halo_dark() };
            let mut reader = png::Decoder::new(SMOKE[usize::from(light)]).read_info().unwrap();
            let mut grey = vec![0; reader.output_buffer_size()];
            reader.next_frame(&mut grey).unwrap();
            assert_eq!(reader.info().color_type, png::ColorType::Grayscale);
            // The candles are lighter than the dark ground and darker than the light one.
            let worst = if light { grey.iter().min() } else { grey.iter().max() }.copied().unwrap();
            // The header and the order bar lie on the bare smoke.
            for ink in [p.text_muted, p.frame_muted] {
                let c = contrast(ink, Color::from_rgb8(worst, worst, worst));
                assert!(c >= 4.5, "muted on the bare smoke: {c:.2}");
            }
            let veil = crate::theme::veil(p);
            let under = mix(Color::from_rgb8(worst, worst, worst), veil, veil.a);
            for (name, ink, least) in [("up", p.bull, 3.0), ("down", p.bear, 3.0), ("muted", p.text_muted, 4.5), ("gain", p.up_text, 4.5), ("loss", p.down_text, 4.5)] {
                let c = contrast(ink, under);
                assert!(c >= least, "{name} on {under:?}: {c:.2}");
            }
        }
    }
}
