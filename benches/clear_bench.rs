use GC9A01::{Display, DisplayConfig};
use core::convert::Infallible;
use criterion::{Criterion, criterion_group, criterion_main};
use embedded_graphics_core::pixelcolor::{Rgb565, RgbColor};
use embedded_hal::digital::{ErrorType as DigitalErrorType, OutputPin};
use embedded_hal::spi::{ErrorType as SpiErrorType, Operation, SpiDevice};
use std::hint::black_box;

struct NullSpi;

impl SpiErrorType for NullSpi {
    type Error = Infallible;
}

impl SpiDevice<u8> for NullSpi {
    fn transaction(&mut self, _operations: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
        Ok(())
    }
}

struct DummyPin;

impl DigitalErrorType for DummyPin {
    type Error = Infallible;
}

impl OutputPin for DummyPin {
    fn set_low(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn set_high(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

fn bench_clear(c: &mut Criterion) {
    let mut display = Display::new(
        NullSpi,
        DummyPin,
        DummyPin,
        DummyPin,
        DisplayConfig::default(),
    );

    c.bench_function("clear_full_screen_null_sink", |b| {
        b.iter(|| {
            display.clear(black_box(Rgb565::BLACK)).unwrap();
        });
    });
}

criterion_group!(benches, bench_clear);
criterion_main!(benches);
