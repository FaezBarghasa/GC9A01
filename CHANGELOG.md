# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0] - 2026-12-15

### Added
- Non-blocking `AsyncDisplay` (`--features async`) powered by `embedded-hal-async 1.0`.
- `TileFramebuffer` (`--features framebuffer`) with 16x16 dirty-tile tracking, horizontal span coalescing, `flush_async`, and `init_in_place`.
- Slint `1.19` `software_renderer::LineBufferProvider` adapters (`SlintLineBuffer`, `SlintTileFramebuffer`) behind `--features slint` / `slint-single-threaded`.
- Compile-time `CIRCLE_SPANS_240` LUT and `clear_circle()` (~21.5% less SPI traffic on round 240x240 panels).
- `NoPin` and `Backlight` trait decoupling `DC`, `RST`, and `BL` error types.
- Runtime `set_orientation()` and `set_invert_colors()` on `Display` and `AsyncDisplay`.
- `defmt::Format` support (`--features defmt`), `proptest` differential oracle suite, and `example/esp32c6` (`esp-hal` 1.3).

### Fixed
- Batched `SpiDevice::transaction()` in `fill_pixels` (29 CS assertions per full-screen clear vs. 900).
- Fixed clipped `fill_contiguous()` to use a single `set_address_window` instead of per-pixel windowing.
- Removed duplicate 120ms `SLPOUT` wait in `init()` and moved backlight enable after `DISPON`.
- Fixed `example/stm32f103-bluepill` for `stm32f1xx-hal 0.11` and `embedded-hal-bus::spi::ExclusiveDevice`.
- Set `rust-version = "1.85"` MSRV.

## [0.1.0] - 2026-09-27

### Added
- `no_std` `embedded-hal` 1.x SPI driver for GC9A01 240x240 round TFT displays.
- `embedded-graphics-core` 0.4 `DrawTarget` integration with batched pixel writes.
- Hardware reset, backlight control, orientation, and safe inscribed-square helpers.
