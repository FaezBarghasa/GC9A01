//! Headless `embedded-graphics-simulator` differential oracle for `GC9A01`.
//!
//! Decodes real `GC9A01` SPI `CASET`/`RASET`/`RAMWR` wire bytes into a `SimulatorDisplay<Rgb565>`
//! and verifies pixel-exact equivalence against direct `embedded-graphics` rendering.

use GC9A01::{
    Display, DisplayConfig, NoPin, SlintTileFramebuffer, TileFramebuffer, commands,
};
use core::cell::Cell;
use core::convert::Infallible;
use embedded_graphics::{
    image::{Image, ImageRaw},
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::{Rgb565, raw::BigEndian, raw::RawU16},
    prelude::*,
    primitives::{Circle, Line, PrimitiveStyle, Rectangle, RoundedRectangle, Triangle},
    text::{Alignment, Text},
};
use embedded_graphics_simulator::{OutputSettingsBuilder, SimulatorDisplay};
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType as DigitalErrorType, OutputPin};
use embedded_hal::spi::{ErrorType as SpiErrorType, Operation, SpiDevice};
use slint::platform::software_renderer::{LineBufferProvider, Rgb565Pixel};

struct SimSpi<'a> {
    sim: SimulatorDisplay<Rgb565>,
    dc_high: &'a Cell<bool>,
    current_cmd: Option<u8>,
    caset_buf: Vec<u8>,
    raset_buf: Vec<u8>,
    col_start: u16,
    col_end: u16,
    row_start: u16,
    row_end: u16,
    cur_col: u16,
    cur_row: u16,
    pending_byte: Option<u8>,
}

impl<'a> SimSpi<'a> {
    fn new(dc_high: &'a Cell<bool>) -> Self {
        Self {
            sim: SimulatorDisplay::new(Size::new(240, 240)),
            dc_high,
            current_cmd: None,
            caset_buf: Vec::new(),
            raset_buf: Vec::new(),
            col_start: 0,
            col_end: 239,
            row_start: 0,
            row_end: 239,
            cur_col: 0,
            cur_row: 0,
            pending_byte: None,
        }
    }

    fn process(&mut self, bytes: &[u8]) {
        if !self.dc_high.get() {
            if let Some(&cmd) = bytes.first() {
                self.current_cmd = Some(cmd);
                match cmd {
                    commands::CASET => self.caset_buf.clear(),
                    commands::RASET => self.raset_buf.clear(),
                    commands::RAMWR => {
                        self.cur_col = self.col_start;
                        self.cur_row = self.row_start;
                        self.pending_byte = None;
                    }
                    _ => {}
                }
            }
            return;
        }
        match self.current_cmd {
            Some(commands::CASET) => {
                self.caset_buf.extend_from_slice(bytes);
                if self.caset_buf.len() == 4 {
                    self.col_start = u16::from_be_bytes([self.caset_buf[0], self.caset_buf[1]]);
                    self.col_end = u16::from_be_bytes([self.caset_buf[2], self.caset_buf[3]]);
                }
            }
            Some(commands::RASET) => {
                self.raset_buf.extend_from_slice(bytes);
                if self.raset_buf.len() == 4 {
                    self.row_start = u16::from_be_bytes([self.raset_buf[0], self.raset_buf[1]]);
                    self.row_end = u16::from_be_bytes([self.raset_buf[2], self.raset_buf[3]]);
                }
            }
            Some(commands::RAMWR) => {
                for &b in bytes {
                    if let Some(hi) = self.pending_byte.take() {
                        let color: Rgb565 = RawU16::new(u16::from_be_bytes([hi, b])).into();
                        let _ = Pixel(
                            Point::new(self.cur_col as i32, self.cur_row as i32),
                            color,
                        )
                        .draw(&mut self.sim);

                        self.cur_col += 1;
                        if self.cur_col > self.col_end {
                            self.cur_col = self.col_start;
                            self.cur_row += 1;
                            if self.cur_row > self.row_end {
                                self.cur_row = self.row_start;
                            }
                        }
                    } else {
                        self.pending_byte = Some(b);
                    }
                }
            }
            _ => {}
        }
    }
}

impl<'a> SpiErrorType for SimSpi<'a> {
    type Error = Infallible;
}

impl<'a> SpiDevice for SimSpi<'a> {
    fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        for op in ops {
            if let Operation::Write(bytes) = op {
                self.process(bytes);
            }
        }
        Ok(())
    }
}

struct CellPin<'a>(&'a Cell<bool>);
impl<'a> DigitalErrorType for CellPin<'a> {
    type Error = Infallible;
}
impl<'a> OutputPin for CellPin<'a> {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        self.0.set(false);
        Ok(())
    }
    fn set_high(&mut self) -> Result<(), Self::Error> {
        self.0.set(true);
        Ok(())
    }
}

struct NoopDelay;
impl DelayNs for NoopDelay {
    fn delay_ns(&mut self, _ns: u32) {}
}

fn draw_scene<D: DrawTarget<Color = Rgb565>>(target: &mut D)
where
    D::Error: core::fmt::Debug,
{
    Circle::new(Point::new(20, 20), 200)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::CYAN, 3))
        .draw(target)
        .unwrap();

    // Clipped off-screen rectangle
    Rectangle::new(Point::new(-10, 100), Size::new(40, 40))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(target)
        .unwrap();

    Line::new(Point::new(20, 20), Point::new(220, 220))
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::WHITE, 2))
        .draw(target)
        .unwrap();

    Triangle::new(Point::new(120, 35), Point::new(80, 85), Point::new(160, 85))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::GREEN))
        .draw(target)
        .unwrap();

    RoundedRectangle::with_equal_corners(
        Rectangle::new(Point::new(70, 150), Size::new(100, 30)),
        Size::new(8, 8),
    )
    .into_styled(PrimitiveStyle::with_stroke(Rgb565::MAGENTA, 2))
    .draw(target)
    .unwrap();

    let img_bytes: [u8; 6 * 6 * 2] = core::array::from_fn(|i| if i % 2 == 0 { 0x07 } else { 0xE0 });
    let raw: ImageRaw<'_, Rgb565, BigEndian> = ImageRaw::new(&img_bytes, 6);
    Image::new(&raw, Point::new(237, 117)).draw(target).unwrap();

    let style = MonoTextStyle::new(&FONT_10X20, Rgb565::YELLOW);
    Text::with_alignment("GC9A01 1.0", Point::new(120, 125), style, Alignment::Center)
        .draw(target)
        .unwrap();
}

fn main() {
    let dc_high = Cell::new(false);
    let mut display = Display::new(
        SimSpi::new(&dc_high),
        CellPin(&dc_high),
        NoPin,
        NoPin,
        DisplayConfig::waveshare_128(),
    );
    let mut delay = NoopDelay;
    display.init(&mut delay).unwrap();
    display.clear(Rgb565::BLACK).unwrap();
    draw_scene(&mut display);

    let mut oracle = SimulatorDisplay::<Rgb565>::new(Size::new(240, 240));
    oracle.clear(Rgb565::BLACK).unwrap();
    draw_scene(&mut oracle);

    let (sim_spi, _, _, _) = display.release();
    let settings = OutputSettingsBuilder::new().build();
    let actual_img = sim_spi.sim.to_rgb_output_image(&settings);
    let expected_img = oracle.to_rgb_output_image(&settings);
    assert_eq!(
        actual_img.as_image_buffer().as_raw(),
        expected_img.as_image_buffer().as_raw(),
        "GC9A01 SPI wire output diverged from SimulatorDisplay reference!"
    );

    // Also verify SlintTileFramebuffer -> TileFramebuffer -> flush_circle -> SimulatorDisplay
    let mut slot = core::mem::MaybeUninit::<TileFramebuffer>::uninit();
    let fb = TileFramebuffer::init_in_place(&mut slot);
    fb.mark_all_clean();
    let mut slint_fb = SlintTileFramebuffer::new(fb);
    slint_fb.process_line(120, 40..200, |buf| buf.fill(Rgb565Pixel(0x07E0)));

    let mut display2 = Display::new(
        SimSpi::new(&dc_high),
        CellPin(&dc_high),
        NoPin,
        NoPin,
        DisplayConfig::default(),
    );
    fb.flush_circle(&mut display2).unwrap();
    let (sim_spi2, _, _, _) = display2.release();
    assert_eq!(sim_spi2.sim.get_pixel(Point::new(120, 120)), Rgb565::GREEN);

    println!("GC9A01 embedded-graphics-simulator differential verification PASSED!");
}
