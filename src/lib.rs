#![no_std]
#![allow(non_snake_case)]
#![warn(missing_docs)]

//! A highly optimized, `no_std` driver for the GC9A01 240x240 SPI TFT display.
//! Uses `embedded-hal` 1.x, `embedded-graphics-core` 0.4, and optional `embedded-hal-async`.

#[cfg(test)]
extern crate std;

/// Address window configuration helpers.
pub mod address_window;
/// Non-blocking async `GC9A01` display driver (`--features async`).
#[cfg(feature = "async")]
pub mod async_display;
/// Backlight control traits and [`NoPin`] helper.
pub mod backlight;
/// Compile-time circular bezel aperture geometry.
pub mod circle;
/// Color conversion and RGB565 utilities.
pub mod color;
/// Hardware command constants.
pub mod commands;
/// Display configuration and builder types.
pub mod config;
/// Core `GC9A01` blocking display driver implementation.
pub mod display;
/// Driver error types.
pub mod error;
/// Zero-allocation dirty-tile framebuffer (`--features framebuffer`).
#[cfg(feature = "framebuffer")]
pub mod framebuffer;
/// `embedded-graphics-core` `DrawTarget` integration.
pub mod graphics;
/// Display initialization sequence.
pub mod init;
/// SPI and GPIO interface abstraction.
pub mod interface;
/// Hardware reset sequence helpers.
pub mod reset;
/// Slint `software_renderer::LineBufferProvider` adapter (`--features slint`).
#[cfg(feature = "slint")]
pub mod slint_adapter;

// Re-export core types for easy access
#[cfg(feature = "async")]
pub use async_display::AsyncDisplay;
pub use backlight::{Backlight, NoPin};
pub use config::{ColorOrder, DisplayConfig, Orientation};
pub use display::Display;
pub use error::{DisplayError, Error};
#[cfg(feature = "framebuffer")]
pub use framebuffer::TileFramebuffer;
#[cfg(feature = "slint")]
pub use slint_adapter::SlintLineBuffer;
#[cfg(all(feature = "slint", feature = "framebuffer"))]
pub use slint_adapter::SlintTileFramebuffer;
