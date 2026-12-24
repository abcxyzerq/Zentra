# Changes to iced_wgpu 0.14.0

This is the published crate (MIT, see `Cargo.toml`) with these changes:

- **One pass a frame.** The original drew each layer of triangles into a sample buffer as large as
  the window, then resolved and copied all of it: once per layer, 33 times a frame with four charts.
  Here quads, images, text and triangles are drawn into one multisampled target that is resolved
  once (`src/lib.rs`, `render`). `src/triangle/msaa.rs` is gone.
- Quads reach one pixel past their edge instead of a half (`src/shader/quad/*.wgsl`), so that every
  sample of an edge pixel is covered and the shader alone decides its softness.
- Snapped quads round halves up, not to the even pixel, and never vanish (same shaders). A line of one
  pixel at x.5 used to disappear.
- **Two frames may wait for the screen** instead of one (`src/window/compositor.rs`). With one, a
  frame started after a refresh rarely made the next one.
- A custom primitive must draw in the shared pass (`Primitive::draw`); `Primitive::render` is refused.

To take a newer iced: copy its crate here and make these changes again, or drop `[patch.crates-io]`
in `native/Cargo.toml` to go back to the published one.
