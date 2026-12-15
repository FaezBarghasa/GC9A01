//! Comprehensive `embedded-graphics` 0.8 `DrawTarget` & `OriginDimensions` integration tests.

use GC9A01::{Display, DisplayConfig, NoPin, Orientation, commands};
use core::cell::Cell;
use core::convert::Infallible;
use embedded_graphics::{
    image::{Image, ImageRaw},
    mono_font::{MonoTextStyle, ascii::FONT_6X10, ascii::FONT_10X20},
    pixelcolor::{Rgb565, raw::BigEndian, raw::RawU16},
    prelude::*,
    primitives::{
        Arc, Circle, Ellipse, Line, Polyline, PrimitiveStyle, Rectangle, RoundedRectangle, Sector,
        Triangle,
    },
    text::{Alignment, Text},
};
use embedded_hal::digital::{ErrorType as DigitalErrorType, OutputPin};
use embedded_hal::spi::{ErrorType as SpiErrorType, Operation, SpiDevice};

struct GramSpi<'a> {
    gram: Vec<u16>,
    width: usize,
    height: usize,
    dc_high: &'a Cell<bool>,
    current_cmd: Option<u8>,
    caset: Vec<u8>,
    raset: Vec<u8>,
    col_start: u16,
    col_end: u16,
    row_start: u16,
    row_end: u16,
    cur_col: u16,
    cur_row: u16,
    pending: Option<u8>,
}

impl<'a> GramSpi<'a> {
    fn new(width: usize, height: usize, dc_high: &'a Cell<bool>) -> Self {
        Self {
            gram: vec![0u16; width * height],
            width,
            height,
            dc_high,
            current_cmd: None,
            caset: Vec::new(),
            raset: Vec::new(),
            col_start: 0,
            col_end: (width - 1) as u16,
            row_start: 0,
            row_end: (height - 1) as u16,
            cur_col: 0,
            cur_row: 0,
            pending: None,
        }
    }

    fn process(&mut self, bytes: &[u8]) {
        if !self.dc_high.get() {
            if let Some(&cmd) = bytes.first() {
                self.current_cmd = Some(cmd);
                match cmd {
                    commands::CASET => self.caset.clear(),
                    commands::RASET => self.raset.clear(),
                    commands::RAMWR => {
                        self.cur_col = self.col_start;
                        self.cur_row = self.row_start;
                        self.pending = None;
                    }
                    _ => {}
                }
            }
            return;
        }
        match self.current_cmd {
            Some(commands::CASET) => {
                self.caset.extend_from_slice(bytes);
                if self.caset.len() == 4 {
                    self.col_start = u16::from_be_bytes([self.caset[0], self.caset[1]]);
                    self.col_end = u16::from_be_bytes([self.caset[2], self.caset[3]]);
                }
            }
            Some(commands::RASET) => {
                self.raset.extend_from_slice(bytes);
                if self.raset.len() == 4 {
                    self.row_start = u16::from_be_bytes([self.raset[0], self.raset[1]]);
                    self.row_end = u16::from_be_bytes([self.raset[2], self.raset[3]]);
                }
            }
            Some(commands::RAMWR) => {
                for &b in bytes {
                    if let Some(hi) = self.pending.take() {
                        let c = u16::from_be_bytes([hi, b]);
                        if (self.cur_col as usize) < self.width
                            && (self.cur_row as usize) < self.height
                        {
                            self.gram
                                [(self.cur_row as usize) * self.width + (self.cur_col as usize)] =
                                c;
                        }
                        self.cur_col += 1;
                        if self.cur_col > self.col_end {
                            self.cur_col = self.col_start;
                            self.cur_row += 1;
                            if self.cur_row > self.row_end {
                                self.cur_row = self.row_start;
                            }
                        }
                    } else {
                        self.pending = Some(b);
                    }
                }
            }
            _ => {}
        }
    }
}

impl<'a> SpiErrorType for GramSpi<'a> {
    type Error = Infallible;
}
impl<'a> SpiDevice for GramSpi<'a> {
    fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        for op in ops {
            if let Operation::Write(bytes) = op {
                self.process(bytes);
            }
        }
        Ok(())
    }
}

struct SharedPin<'a>(&'a Cell<bool>);
impl<'a> DigitalErrorType for SharedPin<'a> {
    type Error = Infallible;
}
impl<'a> OutputPin for SharedPin<'a> {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.0.set(false);
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.0.set(true);
        Ok(())
    }
}

#[derive(Default)]
struct BufferTarget {
    pixels: Vec<u16>,
    width: usize,
    height: usize,
}

impl BufferTarget {
    fn new(width: usize, height: usize) -> Self {
        Self {
            pixels: vec![0u16; width * height],
            width,
            height,
        }
    }
}

impl OriginDimensions for BufferTarget {
    fn size(&self) -> Size {
        Size::new(self.width as u32, self.height as u32)
    }
}

impl DrawTarget for BufferTarget {
    type Color = Rgb565;
    type Error = Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(pt, c) in pixels {
            if pt.x >= 0
                && pt.y >= 0
                && (pt.x as usize) < self.width
                && (pt.y as usize) < self.height
            {
                self.pixels[(pt.y as usize) * self.width + (pt.x as usize)] = c.into_storage();
            }
        }
        Ok(())
    }
}

fn render_all_primitives<D: DrawTarget<Color = Rgb565>>(target: &mut D, safe_area: Rectangle)
where
    D::Error: core::fmt::Debug,
{
    target.clear(Rgb565::BLACK).unwrap();

    // Primitives
    Line::new(Point::new(10, 10), Point::new(230, 230))
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 2))
        .draw(target)
        .unwrap();

    Triangle::new(
        Point::new(120, 20),
        Point::new(40, 100),
        Point::new(200, 100),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::GREEN))
    .draw(target)
    .unwrap();

    Circle::new(Point::new(50, 50), 140)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::CYAN, 3))
        .draw(target)
        .unwrap();

    Ellipse::new(Point::new(70, 90), Size::new(100, 50))
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::MAGENTA, 2))
        .draw(target)
        .unwrap();

    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(60, 140), Size::new(120, 40)),
        Size::new(10, 10),
    )
    .into_styled(PrimitiveStyle::with_fill(Rgb565::BLUE))
    .draw(target)
    .unwrap();

    Arc::new(Point::new(30, 30), 180, 0.0.deg(), 120.0.deg())
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::YELLOW, 4))
        .draw(target)
        .unwrap();

    Sector::new(Point::new(90, 90), 60, 45.0.deg(), 90.0.deg())
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(target)
        .unwrap();

    let pts = [
        Point::new(10, 200),
        Point::new(60, 220),
        Point::new(120, 195),
    ];
    Polyline::new(&pts)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::CSS_ORANGE, 2))
        .draw(target)
        .unwrap();

    // ImageRaw (clipped on top-left and bottom-right)
    let raw_bytes: [u8; 8 * 8 * 2] = core::array::from_fn(|i| {
        if i % 2 == 0 { 0xF8 } else { 0x00 } // Red in BigEndian RGB565
    });
    let raw_img: ImageRaw<'_, Rgb565, BigEndian> = ImageRaw::new(&raw_bytes, 8);
    Image::new(&raw_img, Point::new(-3, -3))
        .draw(target)
        .unwrap();
    Image::new(&raw_img, Point::new(236, 236))
        .draw(target)
        .unwrap();

    // Text
    Text::with_alignment(
        "GC9A01",
        Point::new(120, 120),
        MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE),
        Alignment::Center,
    )
    .draw(target)
    .unwrap();

    // Clipped DrawTargetExt inside safe inscribed square
    let mut clipped = target.clipped(&safe_area);
    Rectangle::new(Point::new(0, 0), Size::new(240, 240))
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::CSS_LIME, 2))
        .draw(&mut clipped)
        .unwrap();
    Text::new(
        "SAFE",
        safe_area.top_left + Point::new(8, 16),
        MonoTextStyle::new(&FONT_6X10, Rgb565::BLACK),
    )
    .draw(&mut clipped)
    .unwrap();
}

#[test]
fn test_embedded_graphics_full_primitive_equivalence() {
    let dc_high = Cell::new(false);
    let config = DisplayConfig::default();
    let safe_area = config.safe_inscribed_square();

    let mut display = Display::new(
        GramSpi::new(240, 240, &dc_high),
        SharedPin(&dc_high),
        NoPin,
        NoPin,
        config,
    );
    render_all_primitives(&mut display, safe_area);

    let mut oracle = BufferTarget::new(240, 240);
    render_all_primitives(&mut oracle, safe_area);

    let (spi, _, _, _) = display.release();
    assert_eq!(spi.gram, oracle.pixels);
}

#[test]
fn test_embedded_graphics_orientations_and_bounding_box() {
    let dc_high = Cell::new(false);
    let cfg = DisplayConfig::builder().with_size(128, 160).build();
    let mut display = Display::new(
        GramSpi::new(160, 160, &dc_high),
        SharedPin(&dc_high),
        NoPin,
        NoPin,
        cfg,
    );

    assert_eq!(display.bounding_box().size, Size::new(128, 160));
    display
        .set_orientation(Orientation::LandscapeRight)
        .unwrap();
    assert_eq!(display.bounding_box().size, Size::new(160, 128));

    // Pixel at (159, 127) must be valid in LandscapeRight
    Pixel(Point::new(159, 127), Rgb565::from(RawU16::new(0x1234)))
        .draw(&mut display)
        .unwrap();
    let (spi, _, _, _) = display.release();
    assert_eq!(spi.gram[127 * 160 + 159], 0x1234);
}
