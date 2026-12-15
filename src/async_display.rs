//! Non-blocking async GC9A01 display driver (`embedded-hal-async`).

use crate::backlight::Backlight;
use crate::config::{DisplayConfig, Orientation};
use crate::error::{DisplayError, Error};
use crate::interface::AsyncSpiInterface;
use embedded_graphics_core::geometry::{Point, Size};
use embedded_graphics_core::pixelcolor::{IntoStorage, Rgb565};
use embedded_graphics_core::primitives::Rectangle;
use embedded_hal::digital::OutputPin;
use embedded_hal_async::delay::DelayNs;
use embedded_hal_async::spi::SpiDevice;

/// Non-blocking async driver for the GC9A01 display.
///
/// Designed for Embassy, RTIC v2, and DMA-backed `SpiDevice` implementations.
pub struct AsyncDisplay<SPI, DC, RST, BL> {
    pub(crate) iface: AsyncSpiInterface<SPI, DC>,
    pub(crate) rst: RST,
    pub(crate) bl: BL,
    pub(crate) config: DisplayConfig,
}

impl<SPI, DC, RST, BL> AsyncDisplay<SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: Backlight,
{
    /// Creates a new async display instance.
    pub fn new(spi: SPI, dc: DC, rst: RST, bl: BL, config: DisplayConfig) -> Self {
        Self {
            iface: AsyncSpiInterface { spi, dc },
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

    /// Initializes the display asynchronously.
    pub async fn init<D>(&mut self, delay: &mut D) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        D: DelayNs,
    {
        if self.config.width == 0 || self.config.height == 0 {
            return Err(Error::InvalidConfig);
        }

        crate::reset::hardware_reset_async(
            &mut self.rst,
            delay,
            self.config.reset_duration_ms,
            self.config.reset_after_ms,
        )
        .await
        .map_err(Error::Reset)?;

        crate::init::run_vendor_init_async(&mut self.iface, delay).await?;

        let madctl = self.config.orientation.madctl_bits() | self.config.color_order.bgr_bit();
        self.iface
            .send_command_data(crate::commands::MADCTL, &[madctl])
            .await?;

        if self.config.invert_colors {
            self.iface.send_command(crate::commands::INVON).await?;
        } else {
            self.iface.send_command(crate::commands::INVOFF).await?;
        }

        self.iface.send_command(crate::commands::SLPOUT).await?;
        delay.delay_ms(self.config.slpout_wait_ms).await;
        self.iface.send_command(crate::commands::DISPON).await?;

        if self.config.backlight_on_after_init {
            self.bl.set_on(true).map_err(Error::Backlight)?;
        }

        Ok(())
    }

    /// Puts the display into sleep mode asynchronously.
    pub async fn sleep<D>(&mut self, delay: &mut D) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        D: DelayNs,
    {
        self.bl.set_on(false).map_err(Error::Backlight)?;
        self.iface.send_command(crate::commands::DISPOFF).await?;
        self.iface.send_command(crate::commands::SLPIN).await?;
        delay.delay_ms(self.config.sleep_wait_ms).await;
        Ok(())
    }

    /// Wakes the display from sleep mode asynchronously.
    pub async fn wake<D>(&mut self, delay: &mut D) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        D: DelayNs,
    {
        self.iface.send_command(crate::commands::SLPOUT).await?;
        delay.delay_ms(self.config.slpout_wait_ms).await;
        self.iface.send_command(crate::commands::DISPON).await?;
        if self.config.backlight_on_after_init {
            self.bl.set_on(true).map_err(Error::Backlight)?;
        }
        Ok(())
    }

    /// Updates the display orientation at runtime by writing `MADCTL`.
    pub async fn set_orientation(
        &mut self,
        orientation: Orientation,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.config.orientation = orientation;
        let madctl = orientation.madctl_bits() | self.config.color_order.bgr_bit();
        self.iface
            .send_command_data(crate::commands::MADCTL, &[madctl])
            .await
    }

    /// Enables or disables hardware color inversion at runtime (`INVON` / `INVOFF`).
    pub async fn set_invert_colors(
        &mut self,
        invert: bool,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.config.invert_colors = invert;
        if invert {
            self.iface.send_command(crate::commands::INVON).await
        } else {
            self.iface.send_command(crate::commands::INVOFF).await
        }
    }

    /// Enables or disables 8-color low-power idle mode (`IDMON` / `IDMOFF`).
    pub async fn set_idle_mode(
        &mut self,
        idle: bool,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        if idle {
            self.iface.send_command(crate::commands::IDMON).await
        } else {
            self.iface.send_command(crate::commands::IDMOFF).await
        }
    }

    /// Forces all pixels on (`ALLPON`) or off (`ALLPOFF`) without altering GRAM.
    pub async fn set_all_pixels(&mut self, on: bool) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        if on {
            self.iface.send_command(crate::commands::ALLPON).await
        } else {
            self.iface.send_command(crate::commands::ALLPOFF).await
        }
    }

    /// Defines the hardware vertical scrolling regions (`VSCRDEF`).
    pub async fn set_vertical_scroll_definition(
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
            .await
    }

    /// Sets the hardware vertical scroll start address (`VSCRSADD`).
    pub async fn set_vertical_scroll_offset(
        &mut self,
        offset: u16,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.iface
            .send_command_data(crate::commands::VSCRSADD, &offset.to_be_bytes())
            .await
    }

    /// Activates partial display mode for rows `y0..=y1` (`PTLAR` + `PTLON`).
    pub async fn set_partial_area(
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
            .send_command_data(crate::commands::PTLAR, &[s0, s1, e0, e1])
            .await?;
        self.iface.send_command(crate::commands::PTLON).await
    }

    /// Exits partial display mode (`NORON`).
    pub async fn exit_partial_mode(&mut self) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        self.iface.send_command(crate::commands::NORON).await
    }

    /// Fills the entire display asynchronously with a single solid color.
    pub async fn clear(&mut self, color: Rgb565) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let (width, height) = self.size();
        if width == 0 || height == 0 {
            return Err(Error::InvalidConfig);
        }

        crate::address_window::set_address_window_async(
            &mut self.iface,
            0,
            0,
            width - 1,
            height - 1,
            self.config.x_offset,
            self.config.y_offset,
        )
        .await?;

        let pixel_count = (width as u32) * (height as u32);
        self.iface
            .fill_pixels(color.into_storage(), pixel_count)
            .await
    }

    /// Fills only the visible 240px circular aperture asynchronously, coalescing identical spans.
    pub async fn clear_circle(
        &mut self,
        color: Rgb565,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let (width, height) = self.size();
        if width != 240 || height != 240 {
            return self.clear(color).await;
        }

        let color_u16 = color.into_storage();
        for (x0, y0, x1, y1, pixel_count) in crate::circle::CircleBandIter::new() {
            crate::address_window::set_address_window_async(
                &mut self.iface,
                x0,
                y0,
                x1,
                y1,
                self.config.x_offset,
                self.config.y_offset,
            )
            .await?;
            self.iface.fill_pixels(color_u16, pixel_count).await?;
        }
        Ok(())
    }

    /// Fills a rectangular area asynchronously with a single solid color.
    pub async fn fill_solid(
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

        crate::address_window::set_address_window_async(
            &mut self.iface,
            x0,
            y0,
            x1,
            y1,
            self.config.x_offset,
            self.config.y_offset,
        )
        .await?;

        let count = intersection.size.width * intersection.size.height;
        self.iface.fill_pixels(color.into_storage(), count).await
    }

    /// Streams a contiguous iterator of `Rgb565` pixels into `area` asynchronously,
    /// clipping to display bounds with a single `set_address_window_async`.
    pub async fn fill_contiguous<I>(
        &mut self,
        area: Rectangle,
        colors: I,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        I: IntoIterator<Item = Rgb565>,
    {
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

        crate::address_window::set_address_window_async(
            &mut self.iface,
            x0,
            y0,
            x1,
            y1,
            self.config.x_offset,
            self.config.y_offset,
        )
        .await?;

        self.iface.dc.set_high().map_err(Error::Dc)?;

        let mut buf = [0u8; 512];
        let mut chunker =
            crate::graphics::ClippedChunker::new(&area, &intersection, colors.into_iter());
        while let Some(len) = chunker.next_chunk(&mut buf) {
            self.iface
                .spi
                .write(&buf[..len])
                .await
                .map_err(Error::Spi)?;
        }

        Ok(())
    }

    /// Streams sparse/scattered pixels asynchronously.
    pub async fn draw_iter_async<I>(
        &mut self,
        pixels: I,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        I: IntoIterator<Item = embedded_graphics_core::Pixel<Rgb565>>,
    {
        let (width, height) = self.size();
        let display_bounds = Rectangle::new(Point::zero(), Size::new(width as u32, height as u32));

        for embedded_graphics_core::Pixel(coord, color) in pixels {
            if display_bounds.contains(coord) {
                let x = coord.x as u16;
                let y = coord.y as u16;
                crate::address_window::set_address_window_async(
                    &mut self.iface,
                    x,
                    y,
                    x,
                    y,
                    self.config.x_offset,
                    self.config.y_offset,
                )
                .await?;
                let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                self.iface.send_data(&bytes).await?;
            }
        }
        Ok(())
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
    use crate::interface::test_utils::{
        GramOracleSpi, MockDelay, MockPin, SharedMockPin, block_on,
    };
    use core::cell::Cell;
    use embedded_graphics_core::pixelcolor::RgbColor;

    #[test]
    fn test_async_init_and_clear_circle() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let bl = MockPin::new();
        let mut delay = MockDelay::new();

        let mut display = AsyncDisplay::new(spi, dc, NoPin, bl, DisplayConfig::default());
        block_on(display.init(&mut delay)).unwrap();
        assert_eq!(delay.delays_ms, std::vec![10, 120, 120]);
        assert!(display.bl.is_high);

        block_on(display.clear_circle(Rgb565::BLUE)).unwrap();
        let (spi, _, _, _) = display.release();
        assert_eq!(spi.gram[0], 0);
        assert_eq!(spi.gram[120 * 240 + 120], Rgb565::BLUE.into_storage());
    }

    #[test]
    fn test_async_fill_contiguous_clipped() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = AsyncDisplay::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        let area = Rectangle::new(Point::new(-2, -2), Size::new(4, 4));
        let colors = (0..16).map(|i| Rgb565::new((i % 32) as u8, 0, 0));
        block_on(display.fill_contiguous(area, colors)).unwrap();

        let (spi, _, _, _) = display.release();
        // Visible 2x2 at (0..2, 0..2) corresponds to src rows 2..4, cols 2..4
        assert_eq!(spi.gram[0], Rgb565::new(10, 0, 0).into_storage());
        assert_eq!(spi.gram[1], Rgb565::new(11, 0, 0).into_storage());
        assert_eq!(spi.gram[240], Rgb565::new(14, 0, 0).into_storage());
        assert_eq!(spi.gram[241], Rgb565::new(15, 0, 0).into_storage());
    }

    #[test]
    fn test_async_draw_iter_bounds() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = AsyncDisplay::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        let pixels = [
            embedded_graphics_core::Pixel(Point::new(-1, 0), Rgb565::RED),
            embedded_graphics_core::Pixel(Point::new(15, 25), Rgb565::GREEN),
        ];
        block_on(display.draw_iter_async(pixels)).unwrap();
        let (spi, _, _, _) = display.release();
        assert_eq!(spi.gram[25 * 240 + 15], Rgb565::GREEN.into_storage());
        assert_eq!(spi.gram[0], 0);
    }
}
