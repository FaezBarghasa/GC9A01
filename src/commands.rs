//! Hardware register constants for the GC9A01 controller.

/// Software Reset (`0x01`).
pub const SWRESET: u8 = 0x01;
/// Sleep In (`0x10`).
pub const SLPIN: u8 = 0x10;
/// Sleep Out (`0x11`).
pub const SLPOUT: u8 = 0x11;
/// Display Inversion Off (`0x20`).
pub const INVOFF: u8 = 0x20;
/// Display Inversion On (`0x21`).
pub const INVON: u8 = 0x21;
/// Display Off (`0x28`).
pub const DISPOFF: u8 = 0x28;
/// Display On (`0x29`).
pub const DISPON: u8 = 0x29;
/// Column Address Set (`0x2A`).
pub const CASET: u8 = 0x2A;
/// Row Address Set (`0x2B`).
pub const RASET: u8 = 0x2B;
/// Memory Write (`0x2C`).
pub const RAMWR: u8 = 0x2C;
/// Memory Data Access Control (`0x36`).
pub const MADCTL: u8 = 0x36;
/// Interface Pixel Format (`0x3A`).
pub const COLMOD: u8 = 0x3A;

/// 16-bit/pixel (RGB565) format for `COLMOD`.
pub const COLMOD_16BIT: u8 = 0x05;
/// 18-bit/pixel format for `COLMOD`.
pub const COLMOD_18BIT: u8 = 0x06;
