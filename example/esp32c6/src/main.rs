//! # GC9A01 ESP32-C6 Example (`esp-hal` 1.x)
//!
//! Demonstrates driving a 240x240 round GC9A01 SPI TFT display on an ESP32-C6
//! using `esp-hal`, `embedded-hal-bus::spi::ExclusiveDevice`, and `clear_circle()`.

#![no_std]
#![no_main]

use GC9A01::{ColorOrder, Display, DisplayConfig, Orientation};
use embedded_graphics::{
    mono_font::{MonoTextStyle, ascii::FONT_10X20},
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle},
    text::{Alignment, Text},
};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_backtrace as _;
use esp_hal::{
    delay::Delay,
    gpio::{Level, Output, OutputConfig},
    main,
    spi::{
        Mode as SpiMode,
        master::{Config as SpiConfig, Spi},
    },
    time::Rate,
};

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default());
    let mut delay = Delay::new();

    // SPI2 pins (adjust to match your board wiring)
    let spi = Spi::new(
        peripherals.SPI2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(40))
            .with_mode(SpiMode::_0),
    )
    .unwrap()
    .with_sck(peripherals.GPIO6)
    .with_mosi(peripherals.GPIO7);

    let cs = Output::new(peripherals.GPIO4, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO3, Level::High, OutputConfig::default());
    let bl = Output::new(peripherals.GPIO2, Level::Low, OutputConfig::default());

    let spi_device = ExclusiveDevice::new_no_delay(spi, cs).unwrap();

    let config = DisplayConfig::builder()
        .with_orientation(Orientation::Portrait)
        .with_color_order(ColorOrder::Bgr)
        .with_invert_colors(true)
        .build();

    let mut display = Display::new(spi_device, dc, rst, bl, config);
    display.init(&mut delay).unwrap();
    display.clear_circle(Rgb565::BLACK).unwrap();

    Circle::new(Point::new(20, 20), 200)
        .into_styled(PrimitiveStyle::with_stroke(Rgb565::CYAN, 4))
        .draw(&mut display)
        .unwrap();

    let text_style = MonoTextStyle::new(&FONT_10X20, Rgb565::WHITE);
    Text::with_alignment(
        "ESP32-C6",
        Point::new(120, 125),
        text_style,
        Alignment::Center,
    )
    .draw(&mut display)
    .unwrap();

    loop {
        delay.delay_millis(1000);
    }
}
