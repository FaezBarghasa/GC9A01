//! High-level GC9A01 display driver implementation.

use crate::backlight::Backlight;
use crate::config::{DisplayConfig, Orientation};
use crate::error::{DisplayError, Error};
use crate::interface::SpiInterface;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{IntoStorage, Rgb565};
use embedded_graphics_core::primitives::Rectangle;
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiDevice;

/// High-level blocking driver for the GC9A01 display.
///
/// Decouples `DC`, `RST`, and `BL` pin types so each may originate from a different
/// peripheral or [`crate::backlight::NoPin`].
///
/// # Example
/// ```rust
/// use GC9A01::{Display, DisplayConfig, NoPin, Orientation};
/// use embedded_graphics_core::pixelcolor::{Rgb565, RgbColor};
/// use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
///
/// struct DummySpi;
/// impl ErrorType for DummySpi { type Error = core::convert::Infallible; }
/// impl SpiDevice for DummySpi {
///     fn transaction(&mut self, _: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> { Ok(()) }
/// }
///
/// let mut display = Display::new(DummySpi, NoPin, NoPin, NoPin, DisplayConfig::waveshare_128());
/// display.clear_circle(Rgb565::BLACK).unwrap();
/// display.set_orientation(Orientation::LandscapeRight).unwrap();
/// display.set_idle_mode(true).unwrap();
/// ```
pub struct Display<SPI, DC, RST, BL> {
    pub(crate) iface: SpiInterface<SPI, DC>,
    pub(crate) rst: RST,
    pub(crate) bl: BL,
    pub(crate) config: DisplayConfig,
}

impl<SPI, DC, RST, BL> Display<SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: Backlight,
{
    /// Creates a new display instance.
    pub fn new(spi: SPI, dc: DC, rst: RST, bl: BL, config: DisplayConfig) -> Self {
        Self {
            iface: SpiInterface { spi, dc },
            rst,
            bl,
            config,
        }
    }

    /// Returns the current logical size of the display based on orientation.
    pub fn size(&self) -> (u16, u16) {
        match self.config.orientation {
            Orientation::Portrait | Orientation::PortraitFlipped => {
                (self.config.width, self.config.height)
            }
            Orientation::LandscapeRight | Orientation::LandscapeLeft => {
                (self.config.height, self.config.width)
            }
        }
    }

    /// Initializes the display: hardware reset, vendor init, MADCTL, inversion, `SLPOUT`,
    /// `DISPON`, and finally backlight enable (preventing pre-init GRAM snow).
    pub fn init<D>(&mut self, delay: &mut D) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        D: DelayNs,
    {
        if self.config.width == 0 || self.config.height == 0 {
            return Err(Error::InvalidConfig);
        }

        crate::reset::hardware_reset(
            &mut self.rst,
            delay,
            self.config.reset_duration_ms,
            self.config.reset_after_ms,
        )
        .map_err(Error::Reset)?;

        crate::init::run_vendor_init(&mut self.iface, delay)?;

        let madctl = self.config.orientation.madctl_bits() | self.config.color_order.bgr_bit();
        self.iface
            .send_command_data(crate::commands::MADCTL, &[madctl])?;

        if self.config.invert_colors {
            self.iface.send_command(crate::commands::INVON)?;
        } else {
            self.iface.send_command(crate::commands::INVOFF)?;
        }

        self.iface.send_command(crate::commands::SLPOUT)?;
        delay.delay_ms(self.config.slpout_wait_ms);
        self.iface.send_command(crate::commands::DISPON)?;

        if self.config.backlight_on_after_init {
            self.bl.set_on(true).map_err(Error::Backlight)?;
        }

        Ok(())
    }

    /// Puts the display into sleep mode, turning off the backlight and panel.
    pub fn sleep<D>(&mut self, delay: &mut D) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        D: DelayNs,
    {
        self.bl.set_on(false).map_err(Error::Backlight)?;
        self.iface.send_command(crate::commands::DISPOFF)?;
        self.iface.send_command(crate::commands::SLPIN)?;
        delay.delay_ms(self.config.sleep_wait_ms);
        Ok(())
    }

    /// Wakes the display from sleep mode and turns the panel back on.
    pub fn wake<D>(&mut self, delay: &mut D) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        D: DelayNs,
    {
        self.iface.send_command(crate::commands::SLPOUT)?;
        delay.delay_ms(self.config.slpout_wait_ms);
        self.iface.send_command(crate::commands::DISPON)?;
        if self.config.backlight_on_after_init {
            self.bl.set_on(true).map_err(Error::Backlight)?;
        }
        Ok(())
    }

    /// Updates the display orientation at runtime by writing `MADCTL`.
    pub fn set_orientation(
        &mut self,
        orientation: Orientation,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.config.orientation = orientation;
        let madctl = orientation.madctl_bits() | self.config.color_order.bgr_bit();
        self.iface
            .send_command_data(crate::commands::MADCTL, &[madctl])
    }

    /// Enables or disables hardware color inversion at runtime (`INVON` / `INVOFF`).
    pub fn set_invert_colors(
        &mut self,
        invert: bool,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.config.invert_colors = invert;
        if invert {
            self.iface.send_command(crate::commands::INVON)
        } else {
            self.iface.send_command(crate::commands::INVOFF)
        }
    }

    /// Enables or disables 8-color low-power idle mode (`IDMON` / `IDMOFF`).
    pub fn set_idle_mode(&mut self, idle: bool) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        if idle {
            self.iface.send_command(crate::commands::IDMON)
        } else {
            self.iface.send_command(crate::commands::IDMOFF)
        }
    }

    /// Forces all pixels on (`ALLPON`) or off (`ALLPOFF`) without altering GRAM.
    pub fn set_all_pixels(&mut self, on: bool) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        if on {
            self.iface.send_command(crate::commands::ALLPON)
        } else {
            self.iface.send_command(crate::commands::ALLPOFF)
        }
    }

    /// Defines the hardware vertical scrolling regions (`VSCRDEF`).
    pub fn set_vertical_scroll_definition(
        &mut self,
        top_fixed: u16,
        scroll_area: u16,
        bottom_fixed: u16,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let [t0, t1] = top_fixed.to_be_bytes();
        let [s0, s1] = scroll_area.to_be_bytes();
        let [b0, b1] = bottom_fixed.to_be_bytes();
        self.iface
            .send_command_data(crate::commands::VSCRDEF, &[t0, t1, s0, s1, b0, b1])
    }

    /// Sets the hardware vertical scroll start address (`VSCRSADD`).
    pub fn set_vertical_scroll_offset(
        &mut self,
        offset: u16,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.iface
            .send_command_data(crate::commands::VSCRSADD, &offset.to_be_bytes())
    }

    /// Activates partial display mode for rows `y0..=y1` (`PTLAR` + `PTLON`).
    pub fn set_partial_area(
        &mut self,
        y0: u16,
        y1: u16,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        if y0 > y1 {
            return Err(Error::OutOfBounds);
        }
        let [s0, s1] = y0.to_be_bytes();
        let [e0, e1] = y1.to_be_bytes();
        self.iface
            .send_command_data(crate::commands::PTLAR, &[s0, s1, e0, e1])?;
        self.iface.send_command(crate::commands::PTLON)
    }

    /// Exits partial display mode and returns to normal full-screen mode (`NORON`).
    pub fn exit_partial_mode(&mut self) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.iface.send_command(crate::commands::NORON)
    }

    /// Fills the entire display with a single solid color.
    pub fn clear(&mut self, color: Rgb565) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let (width, height) = self.size();
        if width == 0 || height == 0 {
            return Err(Error::InvalidConfig);
        }

        crate::address_window::set_address_window(
            &mut self.iface,
            0,
            0,
            width - 1,
            height - 1,
            self.config.x_offset,
            self.config.y_offset,
        )?;

        let pixel_count = (width as u32) * (height as u32);
        self.iface.fill_pixels(color.into_storage(), pixel_count)
    }

    /// Fills only the visible 240px circular aperture (`CIRCLE_SPANS_240`),
    /// skipping the 12,361 corner pixels occluded by the round bezel (~21.5% fewer bytes).
    ///
    /// Falls back to [`Display::clear`] if the configured dimensions are not `240x240`.
    pub fn clear_circle(&mut self, color: Rgb565) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let (width, height) = self.size();
        if width != 240 || height != 240 {
            return self.clear(color);
        }

        let color_u16 = color.into_storage();
        for (x0, y0, x1, y1, pixel_count) in crate::circle::CircleBandIter::new() {
            crate::address_window::set_address_window(
                &mut self.iface,
                x0,
                y0,
                x1,
                y1,
                self.config.x_offset,
                self.config.y_offset,
            )?;
            self.iface.fill_pixels(color_u16, pixel_count)?;
        }
        Ok(())
    }

    /// Fills a specified rectangular area with a single solid color, clipped to display bounds.
    pub fn fill_solid(
        &mut self,
        area: Rectangle,
        color: Rgb565,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let (width, height) = self.size();
        let display_bounds = Rectangle::new(Point::zero(), Size::new(width as u32, height as u32));

        let intersection = area.intersection(&display_bounds);
        if intersection.is_zero_sized() {
            return Ok(());
        }

        let x0 = intersection.top_left.x as u16;
        let y0 = intersection.top_left.y as u16;
        let x1 = x0 + intersection.size.width as u16 - 1;
        let y1 = y0 + intersection.size.height as u16 - 1;

        crate::address_window::set_address_window(
            &mut self.iface,
            x0,
            y0,
            x1,
            y1,
            self.config.x_offset,
            self.config.y_offset,
        )?;

        let count = intersection.size.width * intersection.size.height;
        self.iface.fill_pixels(color.into_storage(), count)
    }

    /// Releases the underlying SPI and GPIO peripherals.
    pub fn release(self) -> (SPI, DC, RST, BL) {
        (self.iface.spi, self.iface.dc, self.rst, self.bl)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlight::NoPin;
    use crate::interface::test_utils::{GramOracleSpi, MockDelay, MockPin, SharedMockPin};
    use core::cell::Cell;
    use embedded_graphics_core::pixelcolor::RgbColor;

    #[test]
    fn test_init_sequence_no_duplicate_delay_and_backlight_last() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let rst = MockPin::new();
        let bl = MockPin::new();
        let mut delay = MockDelay::new();

        let mut display = Display::new(spi, dc, rst, bl, DisplayConfig::default());
        display.init(&mut delay).unwrap();

        // 10ms reset + 120ms reset_after + 120ms slpout_wait (no duplicate 120ms!)
        assert_eq!(delay.delays_ms, std::vec![10, 120, 120]);
        assert!(display.bl.is_high);
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::DISPON
        );
    }

    #[test]
    fn test_zero_dimension_returns_invalid_config() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let config = DisplayConfig::builder().with_size(0, 240).build();
        let mut display = Display::new(spi, dc, NoPin, NoPin, config);

        assert_eq!(display.clear(Rgb565::BLACK), Err(Error::InvalidConfig));
    }

    #[test]
    fn test_clear_and_clear_circle_oracle() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        display.clear_circle(Rgb565::RED).unwrap();
        let red = Rgb565::RED.into_storage();

        // Corner (0, 0) must remain untouched (0)
        assert_eq!(display.iface.spi.gram[0], 0);
        // Center (120, 120) must be RED
        assert_eq!(display.iface.spi.gram[120 * 240 + 120], red);
    }

    #[test]
    fn test_sleep_and_wake() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut bl = MockPin::new();
        bl.is_high = true;
        let mut delay = MockDelay::new();
        let mut display = Display::new(spi, dc, NoPin, bl, DisplayConfig::default());

        display.sleep(&mut delay).unwrap();
        assert!(!display.bl.is_high);
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::SLPIN
        );

        display.wake(&mut delay).unwrap();
        assert!(display.bl.is_high);
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::DISPON
        );
    }

    #[test]
    fn test_runtime_orientation_and_inversion() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        display
            .set_orientation(Orientation::LandscapeRight)
            .unwrap();
        assert_eq!(display.size(), (240, 240));
        assert_eq!(
            *display.iface.spi.cmd_log.last().unwrap(),
            (crate::commands::MADCTL, std::vec![0x60])
        );

        display.set_invert_colors(true).unwrap();
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::INVON
        );
    }

    #[test]
    fn test_silicon_modes_idle_scroll_partial() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        display.set_idle_mode(true).unwrap();
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::IDMON
        );

        display.set_vertical_scroll_definition(10, 220, 10).unwrap();
        display.set_vertical_scroll_offset(40).unwrap();
        assert_eq!(
            *display.iface.spi.cmd_log.last().unwrap(),
            (crate::commands::VSCRSADD, std::vec![0x00, 0x28])
        );

        display.set_partial_area(20, 100).unwrap();
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::PTLON
        );
        display.exit_partial_mode().unwrap();
        assert_eq!(
            display.iface.spi.cmd_log.last().unwrap().0,
            crate::commands::NORON
        );
    }
}
