#![no_std]
#![allow(non_snake_case)]
#![deny(missing_docs)]

//! A zero-allocation, `no_std` driver for the GC9A01 240x240 round SPI TFT display.
//! Uses `embedded-hal` 1.x, `embedded-graphics-core` 0.4, and optional `embedded-hal-async` & `slint`.

#[cfg(test)]
extern crate std;

pub(crate) mod address_window;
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
pub(crate) mod graphics;
pub(crate) mod init;
pub(crate) mod interface;
pub(crate) mod reset;
/// Slint `software_renderer::LineBufferProvider` adapters (`--features slint`).
#[cfg(feature = "slint")]
pub mod slint_adapter;
/// Tearing-effect (`TE`) V-Sync synchronization helpers.
pub mod tearing;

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
