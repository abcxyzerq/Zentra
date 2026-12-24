# Changes to cryoglyph 0.1.0

This is the published crate (see `Cargo.toml` for its licence) without its examples and benches,
and with one change: `legible` in `src/shader.wgsl` corrects the coverage of a letter's edge for
the brightness of its ink, as browsers do. Without it light text on a dark ground looks thin and
dim. It expects colours in sRGB (`ColorMode::Web`), which Zentra uses.

To take a newer iced: copy its crate here and make this change again.
