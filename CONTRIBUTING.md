# Contributing to GC9A01

## Engineering Rules

- **Strict `no_std`**: Core library code must remain `#![no_std]` with zero heap allocations and zero `.unwrap()` calls in library paths.
- **Documentation**: `#![deny(missing_docs)]` is enforced across all public items.
- **MSRV**: Rust `1.85` (`edition = "2024"`).

## Pre-PR Verification Checklist

Run the full verification suite before opening a PR:

```sh
# 1. Formatting & Clippy
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings

# 2. Host Unit, Property, Embedded-Graphics & Doc Tests
cargo test --no-default-features
cargo test --all-features

# 3. Docs Build
RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps

# 4. Cross-Target no_std Checks
cargo check --lib --features async,framebuffer,defmt,slint-single-threaded --target thumbv7em-none-eabihf
cargo check --lib --features async,framebuffer,defmt,slint-single-threaded --target riscv32imac-unknown-none-elf

# 5. Examples, Simulator & QEMU
cargo check --manifest-path example/stm32f103-bluepill/Cargo.toml --target thumbv7m-none-eabi
cargo check --manifest-path example/esp32c6/Cargo.toml --target riscv32imac-unknown-none-elf
cargo check --manifest-path example/esp32c6-async/Cargo.toml --target riscv32imac-unknown-none-elf
cargo run --manifest-path example/simulator/Cargo.toml
(cd example/qemu-test && cargo run --release)

# 6. Formal Proofs & Packaging
cargo kani --tests
cargo publish --dry-run --allow-dirty
```
