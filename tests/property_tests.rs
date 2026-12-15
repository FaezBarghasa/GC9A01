//! Property-based differential oracle tests for GC9A01.

use GC9A01::{Display, DisplayConfig, NoPin};
use core::cell::Cell;
use core::convert::Infallible;
use embedded_graphics_core::{
    draw_target::DrawTarget,
    geometry::{Point, Size},
    pixelcolor::{IntoStorage, Rgb565},
    primitives::Rectangle,
};
use embedded_hal::digital::{ErrorType as DigitalErrorType, OutputPin};
use embedded_hal::spi::{ErrorType as SpiErrorType, Operation, SpiDevice};
use proptest::prelude::*;

struct OracleSpi<'a> {
    gram: Vec<u16>,
    dc_is_high: &'a Cell<bool>,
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

impl<'a> OracleSpi<'a> {
    fn new(dc_is_high: &'a Cell<bool>) -> Self {
        Self {
            gram: vec![0u16; 240 * 240],
            dc_is_high,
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
        if !self.dc_is_high.get() {
            if let Some(&cmd) = bytes.first() {
                self.current_cmd = Some(cmd);
                match cmd {
                    GC9A01::commands::CASET => self.caset_buf.clear(),
                    GC9A01::commands::RASET => self.raset_buf.clear(),
                    GC9A01::commands::RAMWR => {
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
            Some(GC9A01::commands::CASET) => {
                self.caset_buf.extend_from_slice(bytes);
                if self.caset_buf.len() == 4 {
                    self.col_start = u16::from_be_bytes([self.caset_buf[0], self.caset_buf[1]]);
                    self.col_end = u16::from_be_bytes([self.caset_buf[2], self.caset_buf[3]]);
                }
            }
            Some(GC9A01::commands::RASET) => {
                self.raset_buf.extend_from_slice(bytes);
                if self.raset_buf.len() == 4 {
                    self.row_start = u16::from_be_bytes([self.raset_buf[0], self.raset_buf[1]]);
                    self.row_end = u16::from_be_bytes([self.raset_buf[2], self.raset_buf[3]]);
                }
            }
            Some(GC9A01::commands::RAMWR) => {
                for &b in bytes {
                    if let Some(hi) = self.pending_byte.take() {
                        let c = u16::from_be_bytes([hi, b]);
                        if self.cur_col < 240 && self.cur_row < 240 {
                            self.gram[(self.cur_row as usize) * 240 + (self.cur_col as usize)] = c;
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
                        self.pending_byte = Some(b);
                    }
                }
            }
            _ => {}
        }
    }
}

impl<'a> SpiErrorType for OracleSpi<'a> {
    type Error = Infallible;
}

impl<'a> SpiDevice for OracleSpi<'a> {
    fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        for op in operations {
            if let Operation::Write(b) = op {
                self.process(b);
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

proptest! {
    #[test]
    fn prop_fill_contiguous_matches_reference_oracle(
        x in -60i32..280,
        y in -60i32..280,
        w in 0u32..100,
        h in 0u32..100,
    ) {
        let dc_cell = Cell::new(false);
        let spi = OracleSpi::new(&dc_cell);
        let mut display = Display::new(spi, SharedPin(&dc_cell), NoPin, NoPin, DisplayConfig::default());

        let area = Rectangle::new(Point::new(x, y), Size::new(w, h));
        let total = (w * h) as usize;
        let pixels: Vec<Rgb565> = (0..total)
            .map(|i| Rgb565::new((i % 32) as u8, ((i / 32) % 64) as u8, (i % 31) as u8))
            .collect();

        display.fill_contiguous(&area, pixels.iter().copied()).unwrap();

        let mut expected = vec![0u16; 240 * 240];
        for row in 0..h as i32 {
            for col in 0..w as i32 {
                let px = x + col;
                let py = y + row;
                if (0..240).contains(&px) && (0..240).contains(&py) {
                    let c = pixels[(row as usize) * (w as usize) + (col as usize)].into_storage();
                    expected[(py as usize) * 240 + (px as usize)] = c;
                }
            }
        }

        let (spi, _, _, _) = display.release();
        prop_assert_eq!(&spi.gram, &expected);
    }

    #[test]
    fn prop_fill_solid_matches_reference_oracle(
        x in -60i32..280,
        y in -60i32..280,
        w in 0u32..100,
        h in 0u32..100,
        r in 0u8..32,
        g in 0u8..64,
        b in 0u8..32,
    ) {
        let dc_cell = Cell::new(false);
        let spi = OracleSpi::new(&dc_cell);
        let mut display = Display::new(spi, SharedPin(&dc_cell), NoPin, NoPin, DisplayConfig::default());

        let color = Rgb565::new(r, g, b);
        let area = Rectangle::new(Point::new(x, y), Size::new(w, h));
        display.fill_solid(area, color).unwrap();

        let mut expected = vec![0u16; 240 * 240];
        for py in 0..240i32 {
            for px in 0..240i32 {
                if px >= x && px < x + (w as i32) && py >= y && py < y + (h as i32) {
                    expected[(py as usize) * 240 + (px as usize)] = color.into_storage();
                }
            }
        }

        let (spi, _, _, _) = display.release();
        prop_assert_eq!(&spi.gram, &expected);
    }
}


