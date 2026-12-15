//! Adapter implementing `embedded-graphics` `DrawTarget` and `OriginDimensions` traits.

use crate::display::Display;
use crate::error::Error;
use embedded_graphics_core::{
    Pixel,
    draw_target::DrawTarget,
    geometry::{OriginDimensions, Point, Size},
    pixelcolor::{IntoStorage, Rgb565},
    primitives::Rectangle,
};
use embedded_hal::{digital::OutputPin, spi::SpiDevice};

impl<SPI, DC, RST, BL> OriginDimensions for Display<SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: crate::backlight::Backlight,
{
    #[inline]
    fn size(&self) -> Size {
        let (width, height) = self.size();
        Size::new(width as u32, height as u32)
    }
}

impl<SPI, DC, RST, BL> DrawTarget for Display<SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: crate::backlight::Backlight,
{
    type Color = Rgb565;
    type Error = Error<SPI::Error, DC::Error, RST::Error, BL::Error>;

    /// Draws scattered/sparse pixels.
    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        let (width, height) = self.size();
        let display_bounds = Rectangle::new(Point::zero(), Size::new(width as u32, height as u32));

        for Pixel(coord, color) in pixels.into_iter() {
            if display_bounds.contains(coord) {
                let x = coord.x as u16;
                let y = coord.y as u16;

                crate::address_window::set_address_window(
                    &mut self.iface,
                    x,
                    y,
                    x,
                    y,
                    self.config.x_offset,
                    self.config.y_offset,
                )?;

                let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                self.iface.send_data(&bytes)?;
            }
        }
        Ok(())
    }

    #[inline]
    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        self.fill_solid(*area, color)
    }

    /// High-performance bulk pixel transfer for both unclipped and partially clipped rectangles.
    ///
    /// Uses a single `set_address_window` for the clipped intersection and streams all
    /// visible pixels through a 128-byte chunk buffer.
    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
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

        crate::address_window::set_address_window(
            &mut self.iface,
            x0,
            y0,
            x1,
            y1,
            self.config.x_offset,
            self.config.y_offset,
        )?;

        self.iface.dc.set_high().map_err(Error::Dc)?;

        let mut buf = [0u8; 128];
        let mut idx = 0usize;
        let mut colors_iter = colors.into_iter();

        if intersection == *area {
            // Fast path: all pixels in `area` are within bounds.
            let total = (area.size.width as usize) * (area.size.height as usize);
            for color in colors_iter.take(total) {
                let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                buf[idx] = bytes[0];
                buf[idx + 1] = bytes[1];
                idx += 2;
                if idx == buf.len() {
                    self.iface.spi.write(&buf).map_err(Error::Spi)?;
                    idx = 0;
                }
            }
        } else {
            // Clipped path: single address window, skip off-screen pixels while streaming visible ones.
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
                                self.iface.spi.write(&buf).map_err(Error::Spi)?;
                                idx = 0;
                            }
                        }
                    }
                }
            }
        }

        if idx > 0 {
            self.iface.spi.write(&buf[..idx]).map_err(Error::Spi)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::DisplayConfig;
    use crate::interface::test_utils::{GramOracleSpi, MockPin, SharedMockPin};
    use core::cell::Cell;
    use embedded_graphics_core::pixelcolor::RgbColor;

    #[test]
    fn test_fill_contiguous_clipped_uses_single_window() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(
            spi,
            dc,
            MockPin::new(),
            MockPin::new(),
            DisplayConfig::default(),
        );

        // 10x10 rectangle starting at (-5, -5): only 5x5 (25 pixels) are on-screen at (0..5, 0..5).
        let area = Rectangle::new(Point::new(-5, -5), Size::new(10, 10));
        let colors = (0..100).map(|i| Rgb565::new((i % 32) as u8, 0, 0));

        display.fill_contiguous(&area, colors).unwrap();

        // Must have issued CASET, RASET, RAMWR exactly ONCE.
        let caset_count = display
            .iface
            .spi
            .cmd_log
            .iter()
            .filter(|(c, _)| *c == crate::commands::CASET)
            .count();
        assert_eq!(caset_count, 1);

        // Verify visible pixels at (0..5, 0..5) match rows 5..10, cols 5..10 of input.
        for y in 0..5usize {
            for x in 0..5usize {
                let src_idx = (y + 5) * 10 + (x + 5);
                let expected = Rgb565::new((src_idx % 32) as u8, 0, 0).into_storage();
                assert_eq!(display.iface.spi.gram[y * 240 + x], expected);
            }
        }
    }
}
