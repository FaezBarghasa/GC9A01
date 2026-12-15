//! Zero-allocation dirty-tile framebuffer for 240x240 GC9A01 displays.
//!
//! Tracks a 15x15 grid of 16x16-pixel tiles using a 32-byte `[u32; 8]` bitmask.
//! Flushing coalesces horizontally adjacent dirty tiles into minimal `CASET`/`RASET`
//! windows and streams packed big-endian RGB565 rows over SPI.

use crate::backlight::Backlight;
use crate::display::Display;
use crate::error::{DisplayError, Error};
use core::convert::Infallible;
use embedded_graphics_core::{
    Pixel,
    draw_target::DrawTarget,
    geometry::{OriginDimensions, Point, Size},
    pixelcolor::{IntoStorage, Rgb565},
    primitives::Rectangle,
};
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::{Operation, SpiDevice};

const WIDTH: usize = 240;
const HEIGHT: usize = 240;
const TILE_SIZE: usize = 16;
const TILES_X: usize = WIDTH / TILE_SIZE; // 15
const TILES_Y: usize = HEIGHT / TILE_SIZE; // 15
const STRIP_ROWS: usize = 4; // 4 * 480B = 1,920B stack staging per batched transaction

/// A 240x240 `Rgb565` framebuffer with 16x16 dirty-tile tracking.
///
/// # Memory Warning
/// This struct is **115,232 bytes (~112.5 KB)** in size. Do **not** construct it on a
/// small embedded task stack (e.g. `let fb = TileFramebuffer::new();` in debug builds).
/// Store it in a `static` (`static mut FB: TileFramebuffer = TileFramebuffer::new();`) or
/// initialize it in-place with [`TileFramebuffer::init_in_place`].
///
/// # Example
/// ```rust
/// use GC9A01::{Display, DisplayConfig, NoPin, TileFramebuffer};
/// use embedded_graphics_core::pixelcolor::{Rgb565, RgbColor};
/// use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
///
/// struct DummySpi;
/// impl ErrorType for DummySpi { type Error = core::convert::Infallible; }
/// impl SpiDevice for DummySpi {
///     fn transaction(&mut self, _: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> { Ok(()) }
/// }
///
/// let mut slot = core::mem::MaybeUninit::<TileFramebuffer>::uninit();
/// let fb = TileFramebuffer::init_in_place(&mut slot);
/// fb.mark_all_clean();
/// fb.set_pixel(120, 120, Rgb565::RED);
/// let mut display = Display::new(DummySpi, NoPin, NoPin, NoPin, DisplayConfig::default());
/// fb.flush_circle(&mut display).unwrap();
/// ```
pub struct TileFramebuffer {
    pixels: [u16; WIDTH * HEIGHT],
    dirty: [u32; 8], // 256 bits >= 225 tiles (15 * 15)
}

impl Default for TileFramebuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TileFramebuffer {
    /// Creates a new zero-initialized (black) framebuffer with all tiles marked dirty.
    pub const fn new() -> Self {
        Self {
            pixels: [0u16; WIDTH * HEIGHT],
            dirty: [u32::MAX; 8],
        }
    }

    /// Initializes a `TileFramebuffer` in-place inside a `MaybeUninit` slot without
    /// staging 115.2 KB on the stack (safe even in unoptimized debug builds).
    pub fn init_in_place(slot: &mut core::mem::MaybeUninit<Self>) -> &mut Self {
        let ptr = slot.as_mut_ptr();
        // SAFETY: `TileFramebuffer` consists solely of `[u16; 57_600]` and `[u32; 8]`,
        // which are valid when zero-initialized, and `ptr` is valid and aligned for `Self`.
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            core::ptr::addr_of_mut!((*ptr).dirty).write([u32::MAX; 8]);
            &mut *ptr
        }
    }

    /// Marks all tiles clean without modifying pixel data.
    pub fn mark_all_clean(&mut self) {
        self.dirty = [0u32; 8];
    }

    /// Marks all tiles dirty so the next flush redraws the entire screen.
    pub fn mark_all_dirty(&mut self) {
        self.dirty = [u32::MAX; 8];
    }

    #[inline]
    fn mark_tile_dirty(&mut self, tx: usize, ty: usize) {
        let idx = ty * TILES_X + tx;
        self.dirty[idx / 32] |= 1u32 << (idx % 32);
    }

    #[cfg(test)]
    #[inline]
    fn is_tile_dirty(&self, tx: usize, ty: usize) -> bool {
        let idx = ty * TILES_X + tx;
        (self.dirty[idx / 32] & (1u32 << (idx % 32))) != 0
    }

    /// Sets a single pixel and marks its 16x16 tile dirty only if the color changed.
    /// Ignores out-of-bounds coordinates.
    #[inline]
    pub fn set_pixel(&mut self, x: usize, y: usize, color: Rgb565) {
        if x < WIDTH && y < HEIGHT {
            let idx = y * WIDTH + x;
            let raw = color.into_storage();
            if self.pixels[idx] != raw {
                self.pixels[idx] = raw;
                self.mark_tile_dirty(x / TILE_SIZE, y / TILE_SIZE);
            }
        }
    }

    /// Returns the raw pixel slice (`240 * 240` `u16` values in native endianness).
    pub fn as_slice(&self) -> &[u16] {
        &self.pixels
    }

    #[inline]
    fn pack_row_be(&self, row: usize, x0: usize, span_px: usize, out: &mut [u8; WIDTH * 2]) {
        let src_start = row * WIDTH + x0;
        for i in 0..span_px {
            let [hi, lo] = self.pixels[src_start + i].to_be_bytes();
            out[i * 2] = hi;
            out[i * 2 + 1] = lo;
        }
    }

    fn dirty_spans(&self, mask: [u32; 8]) -> DirtySpanIter<'_> {
        DirtySpanIter {
            fb: self,
            mask,
            tx: 0,
            ty: 0,
        }
    }

    #[inline]
    fn is_masked_dirty(&self, mask: &[u32; 8], tx: usize, ty: usize) -> bool {
        let idx = ty * TILES_X + tx;
        ((self.dirty[idx / 32] & mask[idx / 32]) & (1u32 << (idx % 32))) != 0
    }

    /// Flushes all dirty tiles to a blocking [`Display`], coalescing horizontal tile runs.
    pub fn flush<SPI, DC, RST, BL>(
        &mut self,
        display: &mut Display<SPI, DC, RST, BL>,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        SPI: SpiDevice,
        DC: OutputPin,
        RST: OutputPin,
        BL: Backlight,
    {
        self.flush_masked(display, [u32::MAX; 8])
    }

    /// Flushes only dirty tiles that intersect the 240px circular aperture ([`crate::circle::VISIBLE_TILES_240`]).
    pub fn flush_circle<SPI, DC, RST, BL>(
        &mut self,
        display: &mut Display<SPI, DC, RST, BL>,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        SPI: SpiDevice,
        DC: OutputPin,
        RST: OutputPin,
        BL: Backlight,
    {
        self.flush_masked(display, crate::circle::VISIBLE_TILES_240)
    }

    fn flush_masked<SPI, DC, RST, BL>(
        &mut self,
        display: &mut Display<SPI, DC, RST, BL>,
        mask: [u32; 8],
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        SPI: SpiDevice,
        DC: OutputPin,
        RST: OutputPin,
        BL: Backlight,
    {
        let mut row_bufs = [[0u8; WIDTH * 2]; STRIP_ROWS];

        for (x0, y0, x1, y1) in self.dirty_spans(mask) {
            let span_px = (x1 - x0 + 1) as usize;
            let row_bytes = span_px * 2;
            crate::address_window::set_address_window(
                &mut display.iface,
                x0,
                y0,
                x1,
                y1,
                display.config.x_offset,
                display.config.y_offset,
            )?;

            display.iface.dc.set_high().map_err(Error::Dc)?;
            let mut row = y0 as usize;
            let y_end = y1 as usize;
            while row <= y_end {
                let batch = (y_end - row + 1).min(STRIP_ROWS);
                for (i, buf) in row_bufs[..batch].iter_mut().enumerate() {
                    self.pack_row_be(row + i, x0 as usize, span_px, buf);
                }
                let mut ops = [const { Operation::Write(&[]) }; STRIP_ROWS];
                for i in 0..batch {
                    ops[i] = Operation::Write(&row_bufs[i][..row_bytes]);
                }
                display
                    .iface
                    .spi
                    .transaction(&mut ops[..batch])
                    .map_err(Error::Spi)?;
                row += batch;
            }
        }

        for i in 0..8 {
            self.dirty[i] &= !mask[i];
        }
        Ok(())
    }

    /// Flushes all dirty tiles to an [`crate::AsyncDisplay`] asynchronously.
    #[cfg(feature = "async")]
    pub async fn flush_async<SPI, DC, RST, BL>(
        &mut self,
        display: &mut crate::AsyncDisplay<SPI, DC, RST, BL>,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        SPI: embedded_hal_async::spi::SpiDevice,
        DC: OutputPin,
        RST: OutputPin,
        BL: Backlight,
    {
        self.flush_masked_async(display, [u32::MAX; 8]).await
    }

    /// Flushes only dirty tiles intersecting the circular aperture asynchronously.
    #[cfg(feature = "async")]
    pub async fn flush_circle_async<SPI, DC, RST, BL>(
        &mut self,
        display: &mut crate::AsyncDisplay<SPI, DC, RST, BL>,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        SPI: embedded_hal_async::spi::SpiDevice,
        DC: OutputPin,
        RST: OutputPin,
        BL: Backlight,
    {
        self.flush_masked_async(display, crate::circle::VISIBLE_TILES_240)
            .await
    }

    #[cfg(feature = "async")]
    async fn flush_masked_async<SPI, DC, RST, BL>(
        &mut self,
        display: &mut crate::AsyncDisplay<SPI, DC, RST, BL>,
        mask: [u32; 8],
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>>
    where
        SPI: embedded_hal_async::spi::SpiDevice,
        DC: OutputPin,
        RST: OutputPin,
        BL: Backlight,
    {
        let mut row_bufs = [[0u8; WIDTH * 2]; STRIP_ROWS];

        for (x0, y0, x1, y1) in self.dirty_spans(mask) {
            let span_px = (x1 - x0 + 1) as usize;
            let row_bytes = span_px * 2;
            crate::address_window::set_address_window_async(
                &mut display.iface,
                x0,
                y0,
                x1,
                y1,
                display.config.x_offset,
                display.config.y_offset,
            )
            .await?;

            display.iface.dc.set_high().map_err(Error::Dc)?;
            let mut row = y0 as usize;
            let y_end = y1 as usize;
            while row <= y_end {
                let batch = (y_end - row + 1).min(STRIP_ROWS);
                for (i, buf) in row_bufs[..batch].iter_mut().enumerate() {
                    self.pack_row_be(row + i, x0 as usize, span_px, buf);
                }
                let mut ops = [const { Operation::Write(&[]) }; STRIP_ROWS];
                for i in 0..batch {
                    ops[i] = Operation::Write(&row_bufs[i][..row_bytes]);
                }
                display
                    .iface
                    .spi
                    .transaction(&mut ops[..batch])
                    .await
                    .map_err(Error::Spi)?;
                row += batch;
            }
        }

        for i in 0..8 {
            self.dirty[i] &= !mask[i];
        }
        Ok(())
    }
}

struct DirtySpanIter<'a> {
    fb: &'a TileFramebuffer,
    mask: [u32; 8],
    tx: usize,
    ty: usize,
}

impl Iterator for DirtySpanIter<'_> {
    type Item = (u16, u16, u16, u16);

    fn next(&mut self) -> Option<Self::Item> {
        while self.ty < TILES_Y {
            while self.tx < TILES_X {
                if !self.fb.is_masked_dirty(&self.mask, self.tx, self.ty) {
                    self.tx += 1;
                    continue;
                }
                let start_tx = self.tx;
                while self.tx < TILES_X && self.fb.is_masked_dirty(&self.mask, self.tx, self.ty) {
                    self.tx += 1;
                }
                let end_tx = self.tx - 1;
                let x0 = (start_tx * TILE_SIZE) as u16;
                let y0 = (self.ty * TILE_SIZE) as u16;
                let x1 = ((end_tx + 1) * TILE_SIZE - 1) as u16;
                let y1 = ((self.ty + 1) * TILE_SIZE - 1) as u16;
                return Some((x0, y0, x1, y1));
            }
            self.tx = 0;
            self.ty += 1;
        }
        None
    }
}

impl OriginDimensions for TileFramebuffer {
    #[inline]
    fn size(&self) -> Size {
        Size::new(WIDTH as u32, HEIGHT as u32)
    }
}

impl DrawTarget for TileFramebuffer {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(pt, color) in pixels {
            if pt.x >= 0 && pt.y >= 0 && pt.x < WIDTH as i32 && pt.y < HEIGHT as i32 {
                self.set_pixel(pt.x as usize, pt.y as usize, color);
            }
        }
        Ok(())
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        let raw = color.into_storage();
        for ty in 0..TILES_Y {
            for tx in 0..TILES_X {
                let mut changed = false;
                let x0 = tx * TILE_SIZE;
                let y0 = ty * TILE_SIZE;
                for y in y0..(y0 + TILE_SIZE) {
                    let row = &mut self.pixels[y * WIDTH + x0..y * WIDTH + x0 + TILE_SIZE];
                    for px in row.iter_mut() {
                        if *px != raw {
                            *px = raw;
                            changed = true;
                        }
                    }
                }
                if changed {
                    self.mark_tile_dirty(tx, ty);
                }
            }
        }
        Ok(())
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        let bounds = Rectangle::new(Point::zero(), self.size());
        let inter = area.intersection(&bounds);
        if inter.is_zero_sized() {
            return Ok(());
        }
        let raw = color.into_storage();
        let x0 = inter.top_left.x as usize;
        let y0 = inter.top_left.y as usize;
        let w = inter.size.width as usize;
        let h = inter.size.height as usize;

        for y in y0..(y0 + h) {
            for x in x0..(x0 + w) {
                let idx = y * WIDTH + x;
                if self.pixels[idx] != raw {
                    self.pixels[idx] = raw;
                    self.mark_tile_dirty(x / TILE_SIZE, y / TILE_SIZE);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlight::NoPin;
    use crate::config::DisplayConfig;
    use crate::interface::test_utils::{GramOracleSpi, SharedMockPin};
    use core::cell::Cell;
    use embedded_graphics_core::pixelcolor::RgbColor;

    #[test]
    fn test_dirty_tile_flush_only_sends_dirty_region() {
        let mut fb = TileFramebuffer::new();
        fb.mark_all_clean();
        fb.set_pixel(20, 35, Rgb565::GREEN);

        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        fb.flush(&mut display).unwrap();

        // Only 1 CASET for the single dirty 16x16 tile (256 pixels = 512 bytes)
        let caset_count = display
            .iface
            .spi
            .cmd_log
            .iter()
            .filter(|(c, _)| *c == crate::commands::CASET)
            .count();
        assert_eq!(caset_count, 1);
        assert_eq!(
            display.iface.spi.gram[35 * 240 + 20],
            Rgb565::GREEN.into_storage()
        );
    }

    #[test]
    fn test_init_in_place() {
        let mut slot = core::mem::MaybeUninit::<TileFramebuffer>::uninit();
        let fb = TileFramebuffer::init_in_place(&mut slot);
        assert_eq!(fb.as_slice()[0], 0);
        assert_eq!(fb.as_slice()[WIDTH * HEIGHT - 1], 0);
        assert!(fb.is_tile_dirty(0, 0));
        assert!(fb.is_tile_dirty(TILES_X - 1, TILES_Y - 1));
    }

    #[cfg(feature = "async")]
    #[test]
    fn test_dirty_tile_flush_async() {
        let mut fb = TileFramebuffer::new();
        fb.mark_all_clean();
        fb.set_pixel(100, 100, Rgb565::RED);

        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = crate::AsyncDisplay::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        crate::interface::test_utils::block_on(fb.flush_async(&mut display)).unwrap();
        let (spi, _, _, _) = display.release();
        assert_eq!(spi.gram[100 * 240 + 100], Rgb565::RED.into_storage());
    }

    #[test]
    fn test_lazy_update_skips_unchanged_pixels() {
        let mut slot = core::mem::MaybeUninit::<TileFramebuffer>::uninit();
        let fb = TileFramebuffer::init_in_place(&mut slot);
        fb.mark_all_clean();

        // Setting pixel/rect to BLACK (already 0) must not mark any tile dirty
        fb.set_pixel(120, 120, Rgb565::BLACK);
        fb.fill_solid(
            &Rectangle::new(Point::new(10, 10), Size::new(32, 32)),
            Rgb565::BLACK,
        )
        .unwrap();

        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        fb.flush(&mut display).unwrap();
        let (spi, _, _, _) = display.release();
        assert_eq!(spi.transaction_count, 0);
    }

    #[test]
    fn test_flush_circle_skips_corner_tiles() {
        let mut slot = core::mem::MaybeUninit::<TileFramebuffer>::uninit();
        let fb = TileFramebuffer::init_in_place(&mut slot);
        fb.mark_all_clean();

        // Corner pixel (0, 0) is completely outside circular aperture
        fb.set_pixel(0, 0, Rgb565::RED);

        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        fb.flush_circle(&mut display).unwrap();
        let (spi, _, _, _) = display.release();
        assert_eq!(spi.transaction_count, 0);
    }

    #[cfg(feature = "async")]
    #[test]
    fn test_dirty_tile_flush_circle_async() {
        let mut slot = core::mem::MaybeUninit::<TileFramebuffer>::uninit();
        let fb = TileFramebuffer::init_in_place(&mut slot);
        fb.mark_all_clean();
        fb.set_pixel(0, 0, Rgb565::RED); // corner skipped
        fb.set_pixel(120, 120, Rgb565::BLUE); // center flushed

        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = crate::AsyncDisplay::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        crate::interface::test_utils::block_on(fb.flush_circle_async(&mut display)).unwrap();
        let (spi, _, _, _) = display.release();
        assert_eq!(spi.gram[0], 0);
        assert_eq!(spi.gram[120 * 240 + 120], Rgb565::BLUE.into_storage());
    }
}
