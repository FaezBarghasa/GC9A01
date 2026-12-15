# GC9A01

A zero-allocation, `no_std`, `embedded-hal` 1.x & `embedded-hal-async` 1.x driver for the **GC9A01** 240×240 round SPI TFT display — formally verified with **Kani**, **QEMU Cortex-M3**, **`proptest`**, and **`embedded-graphics-simulator`**.

## Highlights

- **`no_std` & Zero Heap**: Pure `core` implementation (`#![no_std]`, `#![deny(missing_docs)]`, Rust 2024 Edition, MSRV `1.85`).
- **Zero-CS-Churn SPI Batching**: Uses `SpiDevice::transaction` to keep CS asserted across up to 4 KB per transaction (`29` transactions for a full `240×240` clear vs. `900` single-chunk writes).
- **Circular-First Geometry**: `clear_circle()` and `TileFramebuffer::flush_circle()` use compile-time `CIRCLE_SPANS_240` and `VISIBLE_TILES_240` LUTs to skip the `12,372` corner pixels occluded by the round bezel (`~21.5%` less SPI traffic).
- **`embedded-graphics` 0.8 Integration**: Implements `DrawTarget` and `OriginDimensions` with single-window clipped `fill_contiguous()`, `clear()`, `fill_solid()`, and `draw_iter()`.
- **Non-Blocking Async (`--features async`)**: `AsyncDisplay` with `init`, `clear`, `clear_circle`, `fill_solid`, `fill_contiguous`, `draw_iter_async`, and `TE` V-Sync (`wait_for_te_async`).
- **Lazy Dirty-Tile Framebuffer (`--features framebuffer`)**: `TileFramebuffer` (`15×15` grid of `16×16` tiles, `[u32; 8]` dirty bitmask) with **value-aware lazy dirtying** (unchanged pixels produce `0` SPI bytes), `4`-row `SpiDevice::transaction` strip batching, and `init_in_place` for zero stack staging.
- **Slint 1.19 Software Renderer (`--features slint`)**: `SlintLineBuffer` (monotonic scanline coalescing, `480` B stack) and `SlintTileFramebuffer` (`slint` + `framebuffer` for async/DMA flushing).
- **Decoupled Pin Ergonomics**: `DC`, `RST`, and `BL` pins support independent error types and [`NoPin`](src/backlight.rs) for hardware-tied lines.
- **Hardware Silicon Controls**: Runtime `set_orientation()`, `set_invert_colors()`, `set_idle_mode()`, `set_all_pixels()`, `set_vertical_scroll_definition()`, `set_vertical_scroll_offset()`, and `set_partial_area()`.

## Cargo Features

```toml
[dependencies]
GC9A01 = { version = "1.0", features = ["async", "framebuffer", "slint-single-threaded"] }
embedded-hal = "1.0"
embedded-hal-bus = "0.3"
embedded-graphics = "0.8"
```

| Feature | Default | Description |
| :--- | :---: | :--- |
| `async` | Off | Enables `AsyncDisplay`, `wait_for_te_async`, and `TileFramebuffer::flush_async` / `flush_circle_async`. |
| `framebuffer` | Off | Enables `TileFramebuffer` with `16×16` value-aware lazy dirty-tile tracking. |
| `slint` | Off | Enables `SlintLineBuffer` and `SlintTileFramebuffer` (`slint` 1.19 `LineBufferProvider`). |
| `slint-single-threaded` | Off | Enables `slint` + `slint/unsafe-single-threaded` for single-core `no_std` MCUs. |
| `std` | Off | Enables `slint/std` for host/multi-threaded targets using `slint`. |
| `defmt` | Off | Derives `defmt::Format` for `Error` and `NoPin`. |

## Quick Start (`embedded-hal` 1.0)

```rust,ignore
use GC9A01::{Display, DisplayConfig, NoPin, Orientation};
use embedded_hal_bus::spi::ExclusiveDevice;
use embedded_graphics::{pixelcolor::Rgb565, prelude::*};

let spi_device = ExclusiveDevice::new_no_delay(spi_bus, cs_pin).unwrap();

// Use DisplayConfig::waveshare_128() or DisplayConfig::builder()
let mut display = Display::new(spi_device, dc, rst, NoPin, DisplayConfig::waveshare_128());
display.init(&mut delay).unwrap();
display.clear_circle(Rgb565::BLACK).unwrap();
```

## Examples & Verification Suites

```sh
# STM32F103 (Blue Pill)
cargo check --manifest-path example/stm32f103-bluepill/Cargo.toml --target thumbv7m-none-eabi

# ESP32-C6 (blocking, esp-hal 1.3)
cargo check --manifest-path example/esp32c6/Cargo.toml --target riscv32imac-unknown-none-elf

# ESP32-C6 (async + TileFramebuffer + TE V-Sync)
cargo check --manifest-path example/esp32c6-async/Cargo.toml --target riscv32imac-unknown-none-elf

# Headless embedded-graphics-simulator differential oracle
cargo run --manifest-path example/simulator/Cargo.toml

# QEMU ARM Cortex-M3 bare-metal integration test
cd example/qemu-test && cargo run --release

# Kani formal verification proofs (6 harnesses)
cargo kani --tests
```

See [ARCHITECTURE.md](ARCHITECTURE.md) for internal design details and [CONTRIBUTING.md](CONTRIBUTING.md) for the full verification matrix.

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
