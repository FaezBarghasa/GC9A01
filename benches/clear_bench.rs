use GC9A01::{Display, DisplayConfig, NoPin};
use core::convert::Infallible;
use criterion::{Criterion, criterion_group, criterion_main};
use embedded_graphics_core::{
    draw_target::DrawTarget,
    geometry::{Point, Size},
    pixelcolor::{Rgb565, RgbColor},
    primitives::Rectangle,
};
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

fn bench_clear(c: &mut Criterion) {
    let mut display = Display::new(NullSpi, NoPin, NoPin, NoPin, DisplayConfig::default());

    c.bench_function("clear_full_screen_240x240", |b| {
        b.iter(|| {
            display.clear(black_box(Rgb565::BLACK)).unwrap();
        });
    });

    c.bench_function("clear_circle_240x240", |b| {
        b.iter(|| {
            display.clear_circle(black_box(Rgb565::BLACK)).unwrap();
        });
    });

    let clipped_area = Rectangle::new(Point::new(-10, -10), Size::new(64, 64));
    let pixels = [Rgb565::RED; 64 * 64];
    c.bench_function("fill_contiguous_clipped_64x64", |b| {
        b.iter(|| {
            display
                .fill_contiguous(&clipped_area, black_box(pixels.iter().copied()))
                .unwrap();
        });
    });
}

criterion_group!(benches, bench_clear);
criterion_main!(benches);
