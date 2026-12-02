# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Dual `MIT OR Apache-2.0` license files (`LICENSE-MIT`, `LICENSE-APACHE`).
- Complete `Cargo.toml` package metadata for `crates.io` and `docs.rs`.
- GitHub Actions CI and automated release workflow.

## [0.1.0] - 2026-09-27

### Added
- `no_std` `embedded-hal` 1.x SPI driver for GC9A01 240x240 round TFT displays.
- `embedded-graphics-core` 0.4 `DrawTarget` integration with batched pixel writes.
- Hardware reset, backlight control, orientation, and safe inscribed-square helpers.

