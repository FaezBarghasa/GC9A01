# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-15

### Added
- **SemVer API Lockdown**: Locked internal modules (`address_window`, `graphics`, `init`, `interface`, `reset`) to `pub(crate)`, enabled `#![deny(missing_docs)]`, set `rust-version = "1.85"`, and added `[package.metadata.docs.rs] all-features = true`.
- **Async Driver (`--features async`)**: `AsyncDisplay` with `init`, `sleep`, `wake`, `clear`, `clear_circle`, `fill_solid`, `fill_contiguous`, `draw_iter_async`, and `tearing::wait_for_te_async`.
- **Lazy Dirty-Tile Framebuffer (`--features framebuffer`)**: `TileFramebuffer` with `16×16` dirty-tile tracking, value-aware lazy dirtying (skips unchanged pixels), `VISIBLE_TILES_240` circular mask (`flush_circle` / `flush_circle_async`), `4`-row `SpiDevice::transaction` strip batching, and `init_in_place`.
- **Slint 1.19 Integration (`--features slint`)**: `SlintLineBuffer` (with monotonic scanline coalescing) and `SlintTileFramebuffer` (`slint` + `framebuffer`).
- **Circular Aperture Geometry**: Compile-time `CIRCLE_SPANS_240` and `VISIBLE_TILES_240` LUTs with `clear_circle()`.
- **Silicon Controls & Presets**: `set_orientation()`, `set_invert_colors()`, `set_idle_mode()`, `set_all_pixels()`, `set_vertical_scroll_definition()`, `set_vertical_scroll_offset()`, `set_partial_area()`, `exit_partial_mode()`, `DisplayConfig::waveshare_128()`, `DisplayConfig::generic_240()`, and `DisplayConfig::validate()`.
- **Decoupled Pin Ergonomics**: `NoPin`, `Backlight` trait, and `Error<SpiE, DcE, RstE, BlE>` / `DisplayError`.
- **Verification & Examples**: `proptest` differential oracle, `tests/embedded_graphics_tests.rs`, `tests/kani_proofs.rs` (6 CBMC harnesses), `example/qemu-test` (`lm3s6965evb`), `example/simulator` (`embedded-graphics-simulator`), `example/esp32c6`, and `example/esp32c6-async`.

### Fixed
- Batched `SpiDevice::transaction()` in `fill_pixels` (`29` CS assertions per full-screen clear vs. `900`).
- Fixed clipped `fill_contiguous()` to use a single `set_address_window` instead of per-pixel windowing.
- Removed duplicate 120ms `SLPOUT` wait in `init()` and moved backlight enable after `DISPON`.
- Updated `example/stm32f103-bluepill` to `stm32f1xx-hal 0.11` and `embedded-hal-bus::spi::ExclusiveDevice`.
- Configured `Cargo.toml` `exclude` rules and `.gitignore` for clean `crates.io` packaging.

## [0.1.0] - 2026-09-27

### Added
- `no_std` `embedded-hal` 1.x SPI driver for GC9A01 240×240 round TFT displays.
- `embedded-graphics-core` 0.4 `DrawTarget` integration with batched pixel writes.
- Hardware reset, backlight control, orientation, and safe inscribed-square helpers.
