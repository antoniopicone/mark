# Mark's copy of Rune

This is `crates/rune` from <https://github.com/anomalyco/rune> at `bf3f9d4a0459af5071cd352df816b610dda7f3a6`, without its `examples/` and `tests/` folders. The other Rune crates still come from that revision.

## Changes

- `Cargo.toml`: the values and sibling crates that came from Rune's workspace are written out.
- Trackpad scrolling on macOS bounces at the ends, as Safari does: `src/runtime/scroll/bounce.rs`, with calls from `src/runtime/scroll/x.rs`.
- Trackpad scrolling on Linux has inertia, with Chromium's fling curve, and bounces at the ends too: `src/runtime/scroll/kinetic.rs`, with calls from `x.rs`, `bounce.rs`, `../motion/tracks.rs` and `../input/pointer.rs`. The finger travel matches a browser's: `src/window/events.rs`.
- A text span can sit above or below the baseline (`Span::shift`), for superscripts and subscripts: `src/text/span.rs`, `src/text.rs`, `src/text/hash.rs` and `src/text/paragraphs.rs`.
- The app menu's About, Services, Hide, Hide Others, Show All and Quit take the app's labels (`rune::set_labels`) when winit made them too, not only when Rune did: `src/native_menu/default_macos.rs`.
- The display link keeps running while a scroll lasts, so a trackpad scroll draws at every refresh: `src/window/draw.rs` and `src/runtime/scroll/x.rs`.
- wgpu's instance flags read the `WGPU_*` variables, so `WGPU_ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER=1` accepts a non-conformant Vulkan driver: `src/render.rs`.

To move to a new Rune revision, copy the crate again and apply these changes again. Change the revision in `Cargo.toml` here and in `../../Cargo.toml`.
