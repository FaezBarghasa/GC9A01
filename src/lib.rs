#![no_std]
#![allow(non_snake_case)]
#![warn(missing_docs)]

//! A highly optimized, no_std driver for the GC9A01 240x240 SPI TFT display.
//! Uses embedded-hal 1.x and embedded-graphics-core 0.4.

#[cfg(test)]
extern crate std;

/// Address window configuration helpers.
pub mod address_window;
/// Backlight control traits and helpers.
pub mod backlight;
/// Color conversion and RGB565 utilities.
pub mod color;
/// Hardware command constants.
pub mod commands;
/// Display configuration and builder types.
pub mod config;
/// Core `GC9A01` display driver implementation.
pub mod display;
/// Driver error types.
pub mod error;
/// `embedded-graphics-core` `DrawTarget` integration.
pub mod graphics;
/// Display initialization sequence.
pub mod init;
/// SPI and GPIO interface abstraction.
pub mod interface;
/// Hardware reset sequence helpers.
pub mod reset;

// Re-export core types for easy access
pub use config::{ColorOrder, DisplayConfig, Orientation};
pub use display::Display;
