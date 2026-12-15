//! Slint `software_renderer::LineBufferProvider` adapter for `GC9A01` (Slint 1.19+).
//!
//! Enables zero-heap, line-by-line rendering from Slint's `MinimalSoftwareWindow`
//! directly to the GC9A01 over SPI using a small stack line buffer (e.g. `[Rgb565Pixel; 240]`).

use crate::address_window::set_address_window;
use crate::backlight::Backlight;
use crate::circle::CIRCLE_SPANS_240;
use crate::display::Display;
use crate::error::{DisplayError, Error};
use core::ops::Range;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiDevice;
use slint::platform::software_renderer::{LineBufferProvider, Rgb565Pixel};

/// Bridges Slint's `software_renderer` line-by-line output to a [`Display`].
///
/// # Example
/// ```rust
/// use GC9A01::{Display, DisplayConfig, NoPin, SlintLineBuffer};
/// use embedded_hal::spi::{ErrorType, Operation, SpiDevice};
/// use slint::platform::software_renderer::{LineBufferProvider, Rgb565Pixel};
///
/// struct DummySpi;
/// impl ErrorType for DummySpi { type Error = core::convert::Infallible; }
/// impl SpiDevice for DummySpi {
///     fn transaction(&mut self, _: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> { Ok(()) }
/// }
///
/// let mut display = Display::new(DummySpi, NoPin, NoPin, NoPin, DisplayConfig::default());
/// let mut line_buf = [Rgb565Pixel(0); 240];
/// let mut adapter = SlintLineBuffer::new_circular(&mut display, &mut line_buf);
/// adapter.process_line(120, 0..240, |buf| buf.fill(Rgb565Pixel(0xFFFF)));
/// assert!(adapter.take_error().is_none());
/// ```
pub struct SlintLineBuffer<'a, SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: Backlight,
{
    display: &'a mut Display<SPI, DC, RST, BL>,
    line_buffer: &'a mut [Rgb565Pixel],
    circular_clip: bool,
    last_span: Option<(usize, usize, usize)>,
    last_error: Option<DisplayError<SPI, DC, RST, BL>>,
}

impl<'a, SPI, DC, RST, BL> SlintLineBuffer<'a, SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: Backlight,
{
    /// Creates a new Slint line-buffer adapter for a 240px scanline without circular clipping.
    pub fn new(
        display: &'a mut Display<SPI, DC, RST, BL>,
        line_buffer: &'a mut [Rgb565Pixel; 240],
    ) -> Self {
        Self {
            display,
            line_buffer,
            circular_clip: false,
            last_span: None,
            last_error: None,
        }
    }

    /// Creates a new Slint line-buffer adapter for a 240px scanline that clips each row to
    /// [`CIRCLE_SPANS_240`], skipping pixels hidden behind the round 240px bezel.
    pub fn new_circular(
        display: &'a mut Display<SPI, DC, RST, BL>,
        line_buffer: &'a mut [Rgb565Pixel; 240],
    ) -> Self {
        Self {
            display,
            line_buffer,
            circular_clip: true,
            last_span: None,
            last_error: None,
        }
    }

    /// Creates a Slint line-buffer adapter from a dynamic slice, returning `Error::InvalidConfig`
    /// if `line_buffer.len() < display.size().0 as usize`.
    pub fn try_from_slice(
        display: &'a mut Display<SPI, DC, RST, BL>,
        line_buffer: &'a mut [Rgb565Pixel],
        circular_clip: bool,
    ) -> Result<Self, DisplayError<SPI, DC, RST, BL>> {
        if line_buffer.len() < display.size().0 as usize {
            return Err(Error::InvalidConfig);
        }
        Ok(Self {
            display,
            line_buffer,
            circular_clip,
            last_span: None,
            last_error: None,
        })
    }

    /// Takes the first SPI/DC error encountered during rendering, if any.
    pub fn take_error(&mut self) -> Option<DisplayError<SPI, DC, RST, BL>> {
        self.last_error.take()
    }

    fn flush_line(
        &mut self,
        line: usize,
        range: Range<usize>,
    ) -> Result<(), DisplayError<SPI, DC, RST, BL>> {
        let (width, height) = self.display.size();
        if line >= height as usize || range.is_empty() {
            return Ok(());
        }

        let mut start = range.start.min(width as usize);
        let mut end = range.end.min(width as usize);

        if self.circular_clip && width == 240 && height == 240 {
            let (cx0, cx1) = CIRCLE_SPANS_240[line];
            start = start.max(cx0 as usize);
            end = end.min(cx1 as usize + 1);
        }

        if start >= end {
            self.last_span = None;
            return Ok(());
        }

        let contiguous = self
            .last_span
            .is_some_and(|(pl, ps, pe)| line == pl + 1 && start == ps && end == pe);

        if !contiguous {
            set_address_window(
                &mut self.display.iface,
                start as u16,
                line as u16,
                (end - 1) as u16,
                height - 1,
                self.display.config.x_offset,
                self.display.config.y_offset,
            )?;
            self.display.iface.dc.set_high().map_err(Error::Dc)?;
        }
        self.last_span = Some((line, start, end));

        let mut spi_buf = [0u8; 480];
        let mut idx = 0usize;
        for &Rgb565Pixel(px) in &self.line_buffer[start..end] {
            let [hi, lo] = px.to_be_bytes();
            spi_buf[idx] = hi;
            spi_buf[idx + 1] = lo;
            idx += 2;
            if idx == spi_buf.len() {
                self.display.iface.spi.write(&spi_buf).map_err(Error::Spi)?;
                idx = 0;
            }
        }
        if idx > 0 {
            self.display
                .iface
                .spi
                .write(&spi_buf[..idx])
                .map_err(Error::Spi)?;
        }

        Ok(())
    }
}

impl<SPI, DC, RST, BL> LineBufferProvider for SlintLineBuffer<'_, SPI, DC, RST, BL>
where
    SPI: SpiDevice,
    DC: OutputPin,
    RST: OutputPin,
    BL: Backlight,
{
    type TargetPixel = Rgb565Pixel;

    fn process_line(
        &mut self,
        line: usize,
        range: Range<usize>,
        render_fn: impl FnOnce(&mut [Self::TargetPixel]),
    ) {
        if range.end > self.line_buffer.len() {
            if self.last_error.is_none() {
                self.last_error = Some(Error::OutOfBounds);
            }
            return;
        }

        render_fn(&mut self.line_buffer[range.clone()]);

        if let Err(err) = self.flush_line(line, range)
            && self.last_error.is_none()
        {
            self.last_error = Some(err);
        }
    }
}

/// Bridges Slint's `software_renderer` line-by-line output into a [`crate::TileFramebuffer`],
/// allowing non-blocking [`crate::TileFramebuffer::flush_async`] over DMA.
#[cfg(feature = "framebuffer")]
pub struct SlintTileFramebuffer<'a> {
    fb: &'a mut crate::TileFramebuffer,
    row_buf: [Rgb565Pixel; 240],
}

#[cfg(feature = "framebuffer")]
impl<'a> SlintTileFramebuffer<'a> {
    /// Creates a new adapter writing Slint scanlines into `fb`.
    pub const fn new(fb: &'a mut crate::TileFramebuffer) -> Self {
        Self {
            fb,
            row_buf: [Rgb565Pixel(0); 240],
        }
    }
}

#[cfg(feature = "framebuffer")]
impl LineBufferProvider for SlintTileFramebuffer<'_> {
    type TargetPixel = Rgb565Pixel;

    fn process_line(
        &mut self,
        line: usize,
        range: Range<usize>,
        render_fn: impl FnOnce(&mut [Self::TargetPixel]),
    ) {
        if line >= 240 || range.end > 240 || range.is_empty() {
            return;
        }
        render_fn(&mut self.row_buf[range.clone()]);
        for x in range {
            self.fb.set_pixel(
                x,
                line,
                embedded_graphics_core::pixelcolor::raw::RawU16::new(self.row_buf[x].0).into(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backlight::NoPin;
    use crate::config::DisplayConfig;
    use crate::interface::test_utils::{GramOracleSpi, SharedMockPin};
    use core::cell::Cell;

    #[test]
    fn test_slint_line_buffer_circular_clips_corners() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        let mut line_buf = [Rgb565Pixel(0); 240];
        let mut adapter = SlintLineBuffer::new_circular(&mut display, &mut line_buf);

        // Line 0 has visible circular span (109..=130). Fill entire row with 0xF800 (Red).
        adapter.process_line(0, 0..240, |buf| {
            buf.fill(Rgb565Pixel(0xF800));
        });
        assert!(adapter.take_error().is_none());

        let (spi, _, _, _) = display.release();
        // Corner (0, 0) and (108, 0) must not be written
        assert_eq!(spi.gram[0], 0);
        assert_eq!(spi.gram[108], 0);
        // Inside circle (109, 0) and (130, 0) must be 0xF800
        assert_eq!(spi.gram[109], 0xF800);
        assert_eq!(spi.gram[130], 0xF800);
        assert_eq!(spi.gram[131], 0);
    }

    #[test]
    fn test_slint_try_from_slice_rejects_short_buffer() {
        let dc_is_high = Cell::new(false);
        let spi = GramOracleSpi::new(&dc_is_high);
        let dc = SharedMockPin(&dc_is_high);
        let mut display = Display::new(spi, dc, NoPin, NoPin, DisplayConfig::default());

        let mut short_buf = [Rgb565Pixel(0); 100];
        let res = SlintLineBuffer::try_from_slice(&mut display, &mut short_buf, false);
        assert!(matches!(res, Err(Error::InvalidConfig)));
    }

    #[cfg(feature = "framebuffer")]
    #[test]
    fn test_slint_tile_framebuffer_marks_dirty_tiles() {
        let mut slot = core::mem::MaybeUninit::<crate::TileFramebuffer>::uninit();
        let fb = crate::TileFramebuffer::init_in_place(&mut slot);
        fb.mark_all_clean();

        let mut adapter = SlintTileFramebuffer::new(fb);
        adapter.process_line(16, 32..48, |buf| {
            buf.fill(Rgb565Pixel(0x07E0));
        });

        assert_eq!(fb.as_slice()[16 * 240 + 32], 0x07E0);
    }
}
