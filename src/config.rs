//! Hardware register constants, layout configurations, and display builder patterns.

use embedded_graphics_core::{
    geometry::{Point, Size},
    primitives::Rectangle,
};

/// Hardware orientation settings.
/// Encodes the Memory Access Control (MADCTL) bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    /// Standard upright portrait orientation.
    Portrait,
    /// Rotated 90 degrees clockwise.
    LandscapeRight,
    /// Rotated 180 degrees.
    PortraitFlipped,
    /// Rotated 270 degrees clockwise.
    LandscapeLeft,
}

impl Orientation {
    /// Returns the MADCTL bits corresponding to the orientation.
    pub const fn madctl_bits(&self) -> u8 {
        match self {
            Orientation::Portrait => 0x00,
            Orientation::LandscapeRight => 0x60,
            Orientation::PortraitFlipped => 0xC0,
            Orientation::LandscapeLeft => 0xA0,
        }
    }
}

/// Hardware color arrangement settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorOrder {
    /// Red-Green-Blue subpixel order.
    Rgb,
    /// Blue-Green-Red subpixel order.
    Bgr,
}

impl ColorOrder {
    /// Returns the MADCTL BGR bit (bit 3).
    pub const fn bgr_bit(&self) -> u8 {
        match self {
            ColorOrder::Rgb => 0x00,
            ColorOrder::Bgr => 0x08,
        }
    }
}

/// Static configuration for the display panel hardware and driver initialization.
#[derive(Debug, Clone, Copy)]
pub struct DisplayConfig {
    /// Panel width in pixels.
    pub width: u16,
    /// Panel height in pixels.
    pub height: u16,
    /// Horizontal memory offset in pixels.
    pub x_offset: u16,
    /// Vertical memory offset in pixels.
    pub y_offset: u16,
    /// Display orientation.
    pub orientation: Orientation,
    /// Subpixel color order.
    pub color_order: ColorOrder,
    /// Whether display colors are inverted.
    pub invert_colors: bool,
    /// Whether to turn on the backlight after initialization.
    pub backlight_on_after_init: bool,
    /// Duration to hold the hardware reset pin active (ms).
    pub reset_duration_ms: u32,
    /// Delay after releasing the hardware reset pin (ms).
    pub reset_after_ms: u32,
    /// Delay after issuing `SLPOUT` (ms).
    pub slpout_wait_ms: u32,
    /// Delay after issuing `SLPIN` (ms).
    pub sleep_wait_ms: u32,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            width: 240,
            height: 240,
            x_offset: 0,
            y_offset: 0,
            orientation: Orientation::Portrait,
            color_order: ColorOrder::Rgb,
            invert_colors: false,
            backlight_on_after_init: true,
            reset_duration_ms: 10,
            reset_after_ms: 120,
            slpout_wait_ms: 120,
            sleep_wait_ms: 120,
        }
    }
}

impl DisplayConfig {
    /// Starts a new builder for customizing the display configuration.
    pub fn builder() -> DisplayConfigBuilder {
        DisplayConfigBuilder::new()
    }

    /// Validates that the display dimensions are non-zero.
    pub const fn validate<SpiE, DcE, RstE, BlE>(
        &self,
    ) -> Result<(), crate::error::Error<SpiE, DcE, RstE, BlE>> {
        if self.width == 0 || self.height == 0 {
            return Err(crate::error::Error::InvalidConfig);
        }
        Ok(())
    }

    /// Preset for the Waveshare 1.28" 240x240 round GC9A01 module (`BGR`, color inversion enabled).
    pub fn waveshare_128() -> Self {
        Self {
            color_order: ColorOrder::Bgr,
            invert_colors: true,
            ..Self::default()
        }
    }

    /// Preset for generic 240x240 round GC9A01 breakout boards (`BGR`, color inversion enabled).
    pub fn generic_240() -> Self {
        Self::waveshare_128()
    }

    /// Calculates the largest perfectly inscribed 1:1 square that fits inside the
    /// display area, centering it. This is crucial for round 240x240 displays to
    /// ensure UI elements aren't clipped by the physical bezel.
    pub fn safe_inscribed_square(&self) -> Rectangle {
        // Find the limiting dimension
        let min_dim = core::cmp::min(self.width, self.height) as u32;

        // Multiply by approximation of 1/sqrt(2) = ~0.707 to get the inscribed square side.
        // Doing it purely in integer math: (diameter * 707) / 1000
        let side = (min_dim * 707) / 1000;

        let x_offset = (self.width as u32 - side) / 2;
        let y_offset = (self.height as u32 - side) / 2;

        Rectangle::new(
            Point::new(x_offset as i32, y_offset as i32),
            Size::new(side, side),
        )
    }
}

/// Builder pattern for `DisplayConfig`.
pub struct DisplayConfigBuilder {
    config: DisplayConfig,
}

impl Default for DisplayConfigBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl DisplayConfigBuilder {
    /// Creates a new `DisplayConfigBuilder` with default settings.
    pub fn new() -> Self {
        Self {
            config: DisplayConfig::default(),
        }
    }

    /// Sets the panel dimensions in pixels.
    pub fn with_size(mut self, width: u16, height: u16) -> Self {
        self.config.width = width;
        self.config.height = height;
        self
    }

    /// Sets the horizontal and vertical memory offsets.
    pub fn with_offsets(mut self, x: u16, y: u16) -> Self {
        self.config.x_offset = x;
        self.config.y_offset = y;
        self
    }

    /// Sets the display orientation.
    pub fn with_orientation(mut self, orientation: Orientation) -> Self {
        self.config.orientation = orientation;
        self
    }

    /// Sets the subpixel color order.
    pub fn with_color_order(mut self, color_order: ColorOrder) -> Self {
        self.config.color_order = color_order;
        self
    }

    /// Enables or disables color inversion.
    pub fn with_invert_colors(mut self, invert: bool) -> Self {
        self.config.invert_colors = invert;
        self
    }

    /// Builds the `DisplayConfig`.
    pub fn build(self) -> DisplayConfig {
        self.config
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_madctl_bit_calculation() {
        assert_eq!(Orientation::Portrait.madctl_bits(), 0x00);
        assert_eq!(Orientation::LandscapeRight.madctl_bits(), 0x60);
        assert_eq!(Orientation::PortraitFlipped.madctl_bits(), 0xC0);
        assert_eq!(Orientation::LandscapeLeft.madctl_bits(), 0xA0);

        assert_eq!(ColorOrder::Rgb.bgr_bit(), 0x00);
        assert_eq!(ColorOrder::Bgr.bgr_bit(), 0x08);
    }

    #[test]
    fn test_builder_overrides() {
        let config = DisplayConfig::builder()
            .with_size(128, 160)
            .with_invert_colors(true)
            .build();

        assert_eq!(config.width, 128);
        assert_eq!(config.height, 160);
        assert!(config.invert_colors);
    }

    #[test]
    fn test_safe_inscribed_square() {
        let config = DisplayConfig::default(); // 240x240
        let safe_area = config.safe_inscribed_square();

        // 240 / sqrt(2) ≈ 169.7 -> 169
        assert_eq!(safe_area.size.width, 169);
        assert_eq!(safe_area.size.height, 169);

        // (240 - 169) / 2 = 35
        assert_eq!(safe_area.top_left.x, 35);
        assert_eq!(safe_area.top_left.y, 35);
    }

    #[test]
    fn test_config_validate() {
        assert!(
            DisplayConfig::default()
                .validate::<(), (), (), ()>()
                .is_ok()
        );
        let zero = DisplayConfig::builder().with_size(0, 240).build();
        assert_eq!(
            zero.validate::<(), (), (), ()>(),
            Err(crate::error::Error::InvalidConfig)
        );
    }
}
