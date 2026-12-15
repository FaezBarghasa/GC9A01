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
        delay.delay_ms(120).await;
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
        let spans = &crate::circle::CIRCLE_SPANS_240;
        let mut y = 0usize;
        while y < 240 {
            let (x0, x1) = spans[y];
            let y_start = y;
            while y + 1 < 240 && spans[y + 1] == (x0, x1) {
                y += 1;
            }
            let y_end = y;
            crate::address_window::set_address_window_async(
                &mut self.iface,
                x0 as u16,
                y_start as u16,
                x1 as u16,
                y_end as u16,
                self.config.x_offset,
                self.config.y_offset,
            )
            .await?;
            let row_px = (x1 as u32) - (x0 as u32) + 1;
            let total_px = row_px * ((y_end - y_start + 1) as u32);
            self.iface.fill_pixels(color_u16, total_px).await?;
            y += 1;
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
        let mut idx = 0usize;
        let mut colors_iter = colors.into_iter();

        if intersection == area {
            let total = (area.size.width as usize) * (area.size.height as usize);
            for color in colors_iter.take(total) {
                let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                buf[idx] = bytes[0];
                buf[idx + 1] = bytes[1];
                idx += 2;
                if idx == buf.len() {
                    self.iface.spi.write(&buf).await.map_err(Error::Spi)?;
                    idx = 0;
                }
            }
        } else {
            let area_x0 = area.top_left.x;
            let area_y0 = area.top_left.y;
            let w = area.size.width as i32;
            let h = area.size.height as i32;

            'outer: for y in 0..h {
                let py = area_y0 + y;
                let row_visible = py >= intersection.top_left.y
                    && py < intersection.top_left.y + intersection.size.height as i32;

                for x in 0..w {
                    let Some(color) = colors_iter.next() else {
                        break 'outer;
                    };
                    if row_visible {
                        let px = area_x0 + x;
                        if px >= intersection.top_left.x
                            && px < intersection.top_left.x + intersection.size.width as i32
                        {
                            let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                            buf[idx] = bytes[0];
                            buf[idx + 1] = bytes[1];
                            idx += 2;
                            if idx == buf.len() {
                                self.iface.spi.write(&buf).await.map_err(Error::Spi)?;
                                idx = 0;
                            }
                        }
                    }
                }
            }
        }

        if idx > 0 {
            self.iface
                .spi
                .write(&buf[..idx])
                .await
                .map_err(Error::Spi)?;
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
        block_on(display.fill_contiguous(&area, colors)).unwrap();

        let (spi, _, _, _) = display.release();
        // Visible 2x2 at (0..2, 0..2) corresponds to src rows 2..4, cols 2..4
        assert_eq!(spi.gram[0], Rgb565::new(10, 0, 0).into_storage());
        assert_eq!(spi.gram[1], Rgb565::new(11, 0, 0).into_storage());
        assert_eq!(spi.gram[240], Rgb565::new(14, 0, 0).into_storage());
        assert_eq!(spi.gram[241], Rgb565::new(15, 0, 0).into_storage());
    }
}
