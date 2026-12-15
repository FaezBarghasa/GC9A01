# GC9A01 Architecture

## Module Overview

```mermaid
flowchart TD
    App["Application / embedded-graphics / Slint 1.19"] --> D["Display (blocking)"]
    App --> AD["AsyncDisplay (--features async)"]
    App --> FB["TileFramebuffer (--features framebuffer)"]
    App --> SL["SlintLineBuffer / SlintTileFramebuffer (--features slint)"]

    SL --> D
    SL --> FB
    FB --> D
    FB --> AD

    D --> IF["SpiInterface (pub(crate))"]
    AD --> AIF["AsyncSpiInterface (pub(crate))"]
    IF --> HAL["embedded-hal 1.0 SpiDevice"]
    AIF --> AHAL["embedded-hal-async 1.0 SpiDevice"]
```

## Key Design Decisions

### 1. Zero-CS-Churn Batched SPI Transport
- `SpiInterface::fill_pixels` and `AsyncSpiInterface::fill_pixels` pack a `128`-byte (`64`-pixel) big-endian RGB565 stack buffer and batch up to `32` `Operation::Write` slices (`4,096` bytes) into a single `SpiDevice::transaction` call.
- A full `240×240` (`115,200` B) screen clear completes in **29** CS assertions instead of **900**.

### 2. Circular-First Aperture Geometry (`src/circle.rs`)
- `CIRCLE_SPANS_240: [(u8, u8); 240]` is computed at compile time in pure integer arithmetic (`(2x - 239)² + (2y - 239)² <= 240²`).
- `CircleBandIter` merges consecutive rows with identical `(x0, x1)` bounds (such as the 20-row middle band `y = 110..=129`), eliminating redundant `CASET`/`RASET`/`RAMWR` headers.
- `VISIBLE_TILES_240: [u32; 8]` precomputes which `16×16` tiles intersect the circle so `TileFramebuffer::flush_circle` skips completely occluded corner tiles.

### 3. Value-Aware Lazy Dirtying (`src/framebuffer.rs`)
- `TileFramebuffer` stores `[u16; 57_600]` (`~112.5` KB) and a `32`-byte `[u32; 8]` dirty bitmask (`15×15 = 225` tiles).
- `set_pixel`, `clear`, and `fill_solid` compare against the existing pixel value before marking a tile dirty, turning unchanged redraws into **0-byte SPI no-ops**.
- `flush_masked` and `flush_masked_async` coalesce horizontally adjacent dirty tiles and batch up to `4` rows per `SpiDevice::transaction`.
- Use `TileFramebuffer::init_in_place(&mut MaybeUninit<Self>)` on `static` storage to avoid staging `112.5` KB on an embedded stack.

### 4. Verification Pyramid
1. **Unit & Property Tests**: `39` unit tests + `2` `proptest` differential oracles + `2` `embedded-graphics` integration suites + `3` live doctests.
2. **Formal Bounded Model Checking**: `6` Kani (`CBMC`) harnesses in `tests/kani_proofs.rs`.
3. **Pixel-Exact Visual Oracle**: `example/simulator` decodes real SPI wire bytes into `SimulatorDisplay<Rgb565>` and asserts exact RGB equivalence.
4. **Bare-Metal Hardware Emulation**: `example/qemu-test` runs `Display` and `AsyncDisplay` on `qemu-system-arm` (`cortex-m3`, `lm3s6965evb`).
