#![no_std]
#![no_main]

use GC9A01::{AsyncDisplay, Display, DisplayConfig, NoPin, Orientation};
use core::cell::Cell;
use core::convert::Infallible;
use core::future::Future;
use core::pin::pin;
use core::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
use cortex_m_rt::entry;
use cortex_m_semihosting::{debug, hprintln};
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle, Rectangle},
};
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::{ErrorType as DigitalErrorType, OutputPin};
use embedded_hal::spi::{ErrorType as SpiErrorType, Operation, SpiDevice};
use panic_semihosting as _;

struct CountingSpi<'a> {
    dc_high: &'a Cell<bool>,
    cmd_bytes: usize,
    data_bytes: usize,
    transactions: usize,
}

impl<'a> CountingSpi<'a> {
    const fn new(dc_high: &'a Cell<bool>) -> Self {
        Self {
            dc_high,
            cmd_bytes: 0,
            data_bytes: 0,
            transactions: 0,
        }
    }
}

impl<'a> SpiErrorType for CountingSpi<'a> {
    type Error = Infallible;
}

impl<'a> SpiDevice for CountingSpi<'a> {
    fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        self.transactions += 1;
        for op in ops {
            if let Operation::Write(bytes) = op {
                if self.dc_high.get() {
                    self.data_bytes += bytes.len();
                } else {
                    self.cmd_bytes += bytes.len();
                }
            }
        }
        Ok(())
    }
}

impl<'a> embedded_hal_async::spi::SpiDevice for CountingSpi<'a> {
    async fn transaction(&mut self, ops: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        SpiDevice::transaction(self, ops)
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

struct NoopDelay {
    total_ms: u32,
}
impl DelayNs for NoopDelay {
    fn delay_ns(&mut self, _ns: u32) {}
    fn delay_ms(&mut self, ms: u32) {
        self.total_ms += ms;
    }
}
impl embedded_hal_async::delay::DelayNs for NoopDelay {
    async fn delay_ns(&mut self, _ns: u32) {}
    async fn delay_ms(&mut self, ms: u32) {
        self.total_ms += ms;
    }
}

fn block_on<F: Future>(fut: F) -> F::Output {
    fn noop(_: *const ()) {}
    fn clone(p: *const ()) -> RawWaker {
        RawWaker::new(p, &VTABLE)
    }
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = pin!(fut);
    match fut.as_mut().poll(&mut cx) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("unexpected Poll::Pending"),
    }
}

#[entry]
fn main() -> ! {
    hprintln!("GC9A01 QEMU Cortex-M3 bare-metal verification starting...");

    let dc_high = Cell::new(false);
    let spi = CountingSpi::new(&dc_high);
    let mut delay = NoopDelay { total_ms: 0 };

    // 1. Blocking Display test
    let mut display = Display::new(
        spi,
        CellPin(&dc_high),
        NoPin,
        NoPin,
        DisplayConfig::waveshare_128(),
    );
    display.init(&mut delay).unwrap();
    assert_eq!(delay.total_ms, 250); // 10 + 120 + 120

    display.clear_circle(Rgb565::BLACK).unwrap();
    Circle::new(Point::new(20, 20), 200)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::CYAN, 3))
        .draw(&mut display)
        .unwrap();
    Rectangle::new(Point::new(-5, 100), Size::new(30, 30))
        .into_styled(PrimitiveStyle::with_fill(Rgb565::RED))
        .draw(&mut display)
        .unwrap();
    display.set_orientation(Orientation::LandscapeRight).unwrap();
    display.set_idle_mode(true).unwrap();

    let (spi, _, _, _) = display.release();
    assert!(spi.cmd_bytes > 0 && spi.data_bytes > 90_000);
    hprintln!(
        "Blocking Display OK: {} tx, {} cmd bytes, {} data bytes",
        spi.transactions,
        spi.cmd_bytes,
        spi.data_bytes
    );

    // 2. AsyncDisplay test
    let async_spi = CountingSpi::new(&dc_high);
    let mut async_display = AsyncDisplay::new(
        async_spi,
        CellPin(&dc_high),
        NoPin,
        NoPin,
        DisplayConfig::default(),
    );
    block_on(async_display.init(&mut delay)).unwrap();
    block_on(async_display.clear_circle(Rgb565::BLUE)).unwrap();
    let (async_spi, _, _, _) = async_display.release();
    assert!(async_spi.data_bytes > 90_000);
    hprintln!(
        "AsyncDisplay OK: {} tx, {} data bytes",
        async_spi.transactions,
        async_spi.data_bytes
    );

    hprintln!("GC9A01 QEMU bare-metal tests PASSED!");
    debug::exit(debug::EXIT_SUCCESS);
    loop {}
}
