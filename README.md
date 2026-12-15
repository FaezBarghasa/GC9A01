# GC9A01 Display Driver

A zero-allocation, `no_std`, `embedded-hal` 1.x & `embedded-hal-async` 1.x driver for the **GC9A01** 240×240 round SPI TFT display.

## Features

- **`no_std` & Zero Heap**: Pure `core` implementation suitable for Cortex-M0/M3/M4/M7 and RISC-V.
- **Zero-CS-Churn SPI Batching**: Uses `SpiDevice::transaction` to keep CS asserted across up to 4 KB per transaction (29 transactions for a full 240×240 clear).
- **Circular-First Geometry**: `Display::clear_circle()` uses a compile-time `CIRCLE_SPANS_240` LUT to skip the 12,361 corner pixels occluded by the round bezel (**~21.5% less SPI traffic**).
- **Non-Blocking Async (`--features async`)**: `AsyncDisplay` built on `embedded-hal-async` for Embassy / RTIC v2 DMA pipelines.
- **Dirty-Tile Framebuffer (`--features framebuffer`)**: `TileFramebuffer` (240×240 `Rgb565` + 32-byte `[u32; 8]` dirty bitmask for 15×15 16×16 tiles) with horizontal span coalescing.
- **Decoupled Pin Ergonomics**: `DC`, `RST`, and `BL` pins can have independent error types or use `NoPin` for hardware-tied lines.
- **`defmt` Support (`--features defmt`)**: Structured logging on `Error` and `NoPin`.

## Cargo Features

```toml
[dependencies]
GC9A01 = { version = "0.1", features = ["async", "framebuffer"] }
embedded-hal = "1.0"
embedded-hal-bus = "0.3"
embedded-graphics = "0.8"
```

| Feature | Default | Description |
| :--- | :---: | :--- |
| `async` | Off | Enables `AsyncDisplay` and `TileFramebuffer::flush_async` via `embedded-hal-async`. |
| `framebuffer` | Off | Enables `TileFramebuffer` with 16×16 dirty-tile tracking. |
| `slint` | Off | Enables `SlintLineBuffer` (`slint` 1.19 `software_renderer::LineBufferProvider`). |
| `slint-single-threaded` | Off | Enables `slint` + `slint/unsafe-single-threaded` for single-core `no_std` MCUs. |
| `std` | Off | Enables `slint/std` for host/multi-threaded targets using `slint`. |
| `defmt` | Off | Derives `defmt::Format` for `Error` and `NoPin`. |

## Quick Start (`embedded-hal` 1.0 `SpiDevice`)

```rust,ignore
use GC9A01::{ColorOrder, Display, DisplayConfig, NoPin, Orientation};
use embedded_hal_bus::spi::ExclusiveDevice;
use embedded_graphics::{pixelcolor::Rgb565, prelude::*};

// Wrap your SpiBus + CS pin into an embedded-hal 1.0 SpiDevice:
let spi_device = ExclusiveDevice::new(spi_bus, cs_pin, delay.clone()).unwrap();

let config = DisplayConfig::builder()
    .with_orientation(Orientation::LandscapeRight)
    .with_color_order(ColorOrder::Bgr)
    .with_invert_colors(true)
    .build();

// Use NoPin if RST or BL is tied to VCC / controlled by PWM:
let mut display = Display::new(spi_device, dc, rst, NoPin, config);
display.init(&mut delay).unwrap();
display.clear_circle(Rgb565::BLACK).unwrap();
```

## Running Examples

```sh
# STM32F103 (Blue Pill)
cd example/stm32f103-bluepill
cargo check

# ESP32-C6 (esp-hal 1.3)
cd example/esp32c6
cargo check --release

# Headless embedded-graphics-simulator differential oracle
cargo run --manifest-path example/simulator/Cargo.toml

# QEMU ARM Cortex-M3 bare-metal integration test
cd example/qemu-test && cargo run --release

# Kani formal verification proofs
cargo kani --tests
```
