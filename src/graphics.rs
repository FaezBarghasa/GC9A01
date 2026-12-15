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

/// Shared clipping + 512-byte big-endian RGB565 chunker used by both sync and async `fill_contiguous`.
pub(crate) struct ClippedChunker<I> {
    area_x0: i32,
    area_y0: i32,
    area_w: i32,
    area_h: i32,
    inter_x0: i32,
    inter_x1: i32,
    inter_y0: i32,
    inter_y1: i32,
    unclipped: bool,
    remaining_unclipped: usize,
    y: i32,
    x: i32,
    colors: I,
}

impl<I: Iterator<Item = Rgb565>> ClippedChunker<I> {
    pub(crate) fn new(area: &Rectangle, intersection: &Rectangle, colors: I) -> Self {
        let unclipped = intersection == area;
        let remaining_unclipped = if unclipped {
            (area.size.width as usize) * (area.size.height as usize)
        } else {
            0
        };
        Self {
            area_x0: area.top_left.x,
            area_y0: area.top_left.y,
            area_w: area.size.width as i32,
            area_h: area.size.height as i32,
            inter_x0: intersection.top_left.x,
            inter_x1: intersection.top_left.x + intersection.size.width as i32,
            inter_y0: intersection.top_left.y,
            inter_y1: intersection.top_left.y + intersection.size.height as i32,
            unclipped,
            remaining_unclipped,
            y: 0,
            x: 0,
            colors,
        }
    }

    pub(crate) fn next_chunk(&mut self, buf: &mut [u8; 512]) -> Option<usize> {
        let mut idx = 0usize;

        if self.unclipped {
            while self.remaining_unclipped > 0 && idx < buf.len() {
                let color = self.colors.next()?;
                let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                buf[idx] = bytes[0];
                buf[idx + 1] = bytes[1];
                idx += 2;
                self.remaining_unclipped -= 1;
            }
            return if idx > 0 { Some(idx) } else { None };
        }

        while self.y < self.area_h {
            let py = self.area_y0 + self.y;
            let row_visible = py >= self.inter_y0 && py < self.inter_y1;

            while self.x < self.area_w {
                let Some(color) = self.colors.next() else {
                    self.y = self.area_h;
                    return if idx > 0 { Some(idx) } else { None };
                };
                let px = self.area_x0 + self.x;
                self.x += 1;

                if row_visible && px >= self.inter_x0 && px < self.inter_x1 {
                    let bytes = crate::color::rgb565_to_bytes(color.into_storage());
                    buf[idx] = bytes[0];
                    buf[idx + 1] = bytes[1];
                    idx += 2;
                    if idx == buf.len() {
                        return Some(idx);
                    }
                }
            }
            self.x = 0;
            self.y += 1;
        }

        if idx > 0 { Some(idx) } else { None }
    }
}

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
    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        self.clear(color)
    }

    #[inline]
    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        self.fill_solid(*area, color)
    }

    /// High-performance bulk pixel transfer for both unclipped and partially clipped rectangles.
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

        let mut buf = [0u8; 512];
        let mut chunker = ClippedChunker::new(area, &intersection, colors.into_iter());
        while let Some(len) = chunker.next_chunk(&mut buf) {
            self.iface.spi.write(&buf[..len]).map_err(Error::Spi)?;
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

        let area = Rectangle::new(Point::new(-5, -5), Size::new(10, 10));
        let colors = (0..100).map(|i| Rgb565::new((i % 32) as u8, 0, 0));

        display.fill_contiguous(&area, colors).unwrap();

        let caset_count = display
            .iface
            .spi
            .cmd_log
            .iter()
            .filter(|(c, _)| *c == crate::commands::CASET)
            .count();
        assert_eq!(caset_count, 1);

        for y in 0..5usize {
            for x in 0..5usize {
                let src_idx = (y + 5) * 10 + (x + 5);
                let expected = Rgb565::new((src_idx % 32) as u8, 0, 0).into_storage();
                assert_eq!(display.iface.spi.gram[y * 240 + x], expected);
            }
        }
    }

    #[test]
    fn test_draw_iter_bounds_and_pixels() {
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

        let pixels = [
            Pixel(Point::new(-1, 0), Rgb565::RED),
            Pixel(Point::new(240, 10), Rgb565::RED),
            Pixel(Point::new(10, 20), Rgb565::GREEN),
            Pixel(Point::new(239, 239), Rgb565::BLUE),
        ];

        display.draw_iter(pixels).unwrap();

        let (spi, _, _, _) = display.release();
        assert_eq!(spi.gram[20 * 240 + 10], Rgb565::GREEN.into_storage());
        assert_eq!(spi.gram[239 * 240 + 239], Rgb565::BLUE.into_storage());
        // Out-of-bounds pixels must not corrupt (0, 0)
        assert_eq!(spi.gram[0], 0);
    }
}
