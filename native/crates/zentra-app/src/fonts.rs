//! The bundled fonts.

use std::borrow::Cow;

const SANS: &[u8] = include_bytes!("../assets/fonts/ZentraSans.ttf");
const TABULAR: &[u8] = include_bytes!("../assets/fonts/ZentraSansTabular.ttf");

/// `font` as one face of `weight`. A variable font is one face of one weight to the text engine,
/// which then takes another family for bold text; a copy per weight makes it use this one, with
/// the weight axis set to match. The engine spaces the letters by the plain table of widths, so
/// the copy's table holds those of its weight.
fn at_weight(font: &[u8], weight: u16) -> Option<Vec<u8>> {
    use skrifa::instance::Size;
    use skrifa::{FontRef, GlyphId, MetadataProvider};

    let tables = u16::from_be_bytes([*font.get(4)?, *font.get(5)?]);
    let table = |tag: &[u8]| {
        let record = (0..usize::from(tables)).map(|i| 12 + 16 * i).find(|&r| font.get(r..r + 4) == Some(tag))?;
        Some(u32::from_be_bytes(font.get(record + 8..record + 12)?.try_into().ok()?) as usize)
    };
    let mut out = font.to_vec();
    let class = table(b"OS/2")? + 4;
    out.get_mut(class..class + 2)?.copy_from_slice(&weight.to_be_bytes());

    let face = FontRef::new(font).ok()?;
    let place = face.axes().location([("wght", f32::from(weight))]);
    let metrics = face.glyph_metrics(Size::unscaled(), &place);
    let count = table(b"hhea")? + 34;
    let count = u16::from_be_bytes(font.get(count..count + 2)?.try_into().ok()?);
    let widths = table(b"hmtx")?;
    for glyph in 0..count {
        let at = widths + 4 * usize::from(glyph);
        let wide = metrics.advance_width(GlyphId::from(glyph))?.round() as u16;
        out.get_mut(at..at + 2)?.copy_from_slice(&wide.to_be_bytes());
    }
    Some(out)
}

pub fn all() -> Vec<Cow<'static, [u8]>> {
    let mut fonts = vec![
        Cow::Borrowed(SANS),
        Cow::Borrowed(TABULAR),
        Cow::Borrowed(include_bytes!("../assets/fonts/ZentraMono-400.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/ZentraMono-500.ttf").as_slice()),
    ];
    fonts.extend([SANS, TABULAR].into_iter().flat_map(|face| [500, 600, 700].into_iter().filter_map(|w| at_weight(face, w))).map(Cow::Owned));
    fonts
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_copy_per_weight_of_the_variable_font() {
        let fonts = super::all();
        assert_eq!(fonts.len(), 10);
        let (sans, tabular) = fonts[4..].split_at(3);
        assert!(sans.iter().all(|f| f.len() == super::SANS.len() && f.as_ref() != super::SANS));
        assert!(tabular.iter().all(|f| f.len() == super::TABULAR.len() && f.as_ref() != super::TABULAR));
    }

    #[test]
    fn a_bolder_copy_spaces_its_letters_wider() {
        use skrifa::MetadataProvider;
        let wide = |font: &[u8]| {
            let face = skrifa::FontRef::new(font).unwrap();
            let glyph = face.charmap().map('n').unwrap();
            face.glyph_metrics(skrifa::instance::Size::unscaled(), skrifa::instance::LocationRef::default()).advance_width(glyph).unwrap()
        };
        let semibold = super::at_weight(super::SANS, 600).unwrap();
        assert!(wide(&semibold) > wide(super::SANS) * 1.01);
    }
}
