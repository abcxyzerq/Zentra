//! A saved theme id names a style and its shade together; Settings shows them as two choices.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Quiet,
    Halo,
    Classic,
    Pastel,
}

impl Style {
    /// In the order Settings shows them.
    pub const ALL: [Style; 4] = [Style::Quiet, Style::Halo, Style::Classic, Style::Pastel];
}

/// Every id a workspace may hold.
pub const LOOKS: [&str; 8] = ["quiet-dark", "quiet-light", "halo-dark", "halo-light", "dark", "light", "pastel-dark", "pastel"];

/// The style of a saved id, and whether it is the light one. An unknown id is Quiet dark.
pub fn split(id: &str) -> (Style, bool) {
    match id {
        "quiet-light" => (Style::Quiet, true),
        "halo-dark" => (Style::Halo, false),
        "halo-light" => (Style::Halo, true),
        "dark" => (Style::Classic, false),
        "light" => (Style::Classic, true),
        "pastel-dark" => (Style::Pastel, false),
        "pastel" => (Style::Pastel, true),
        _ => (Style::Quiet, false),
    }
}

pub fn id_of(style: Style, light: bool) -> &'static str {
    match (style, light) {
        (Style::Quiet, false) => "quiet-dark",
        (Style::Quiet, true) => "quiet-light",
        (Style::Halo, false) => "halo-dark",
        (Style::Halo, true) => "halo-light",
        (Style::Classic, false) => "dark",
        (Style::Classic, true) => "light",
        (Style::Pastel, false) => "pastel-dark",
        (Style::Pastel, true) => "pastel",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_splits_and_joins() {
        for id in LOOKS {
            let (style, light) = split(id);
            assert_eq!(id_of(style, light), id);
        }
        assert_eq!(split("pastel"), (Style::Pastel, true));
        assert_eq!(split("dark"), (Style::Classic, false));
        assert_eq!(split("from-the-future"), (Style::Quiet, false));
    }
}
