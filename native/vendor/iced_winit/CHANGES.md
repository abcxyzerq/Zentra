# Changes to iced_winit 0.14.1

This is the published crate (MIT, see `Cargo.toml`) with one addition: `ON_POINTER` (`src/lib.rs`),
a function the application sets once. `Window::update_mouse` (`src/window.rs`) calls it after each
change of the pointer. Windows has no hand that grabs and no column or row pointer; winit shows its
four-way arrow for them, and the application replaces it here with its own.

To take a newer iced: copy its crate here and add the hook again.
