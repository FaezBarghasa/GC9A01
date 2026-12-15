//! Non-blocking async GC9A01 display driver (`embedded-hal-async`).

use crate::backlight::Backlight;
use crate::config::{DisplayConfig, Orientation};
use crate::error::Error;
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
    pub async fn init<D>(
        &mut self,
        delay: &mut D,
    ) -> Result<(), Error<SPI::Error, DC::Error, RST::Error, BL::Error>>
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
    pub async fn sleep<D>(
        &mut self,
        delay: &mut D,
    ) -> Result<(), Error<SPI::Error, DC::Error, RST::Error, BL::Error>>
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
    pub async fn wake<D>(
        &mut self,
        delay: &mut D,
    ) -> Result<(), Error<SPI::Error, DC::Error, RST::Error, BL::Error>>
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
    pub async fn clear(
        &mut self,
        color: Rgb565,
    ) -> Result<(), Error<SPI::Error, DC::Error, RST::Error, BL::Error>> {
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

    /// Fills only the visible 240px circular aperture asynchronously.
    pub async fn clear_circle(
        &mut self,
        color: Rgb565,
    ) -> Result<(), Error<SPI::Error, DC::Error, RST::Error, BL::Error>> {
        let (width, height) = self.size();
        if width != 240 || height != 240 {
            return self.clear(color).await;
        }

        let color_u16 = color.into_storage();
        for (y, &(x0, x1)) in crate::circle::CIRCLE_SPANS_240.iter().enumerate() {
            let y = y as u16;
            crate::address_window::set_address_window_async(
                &mut self.iface,
                x0 as u16,
                y,
                x1 as u16,
                y,
                self.config.x_offset,
                self.config.y_offset,
            )
            .await?;
            let count = (x1 as u32) - (x0 as u32) + 1;
            self.iface.fill_pixels(color_u16, count).await?;
        }
        Ok(())
    }

    /// Fills a rectangular area asynchronously with a single solid color.
    pub async fn fill_solid(
        &mut self,
        area: Rectangle,
        color: Rgb565,
    ) -> Result<(), Error<SPI::Error, DC::Error, RST::Error, BL::Error>> {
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

    /// Releases the underlying SPI and GPIO peripherals.
    pub fn release(self) -> (SPI, DC, RST, BL) {
        (self.iface.spi, self.iface.dc, self.rst, self.bl)
    }
}
