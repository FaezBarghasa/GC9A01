//! # GC9A01 Async ESP32-C6 Example (`AsyncDisplay` + `TileFramebuffer` + `TE` V-Sync)

#![no_std]
#![no_main]

use GC9A01::{
    AsyncDisplay, DisplayConfig, TileFramebuffer,
    tearing::wait_for_te_async,
};
use core::mem::MaybeUninit;
use embedded_graphics::{
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Circle, PrimitiveStyle},
};
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_hal::{
    delay::Delay,
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
    main,
    spi::{
        Mode as SpiMode,
        master::{Config as SpiConfig, Spi},
    },
    time::Rate,
    timer::{OneShotTimer, systimer::SystemTimer},
};
use panic_halt as _;

static mut FRAMEBUFFER: MaybeUninit<TileFramebuffer> = MaybeUninit::uninit();

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default());
    let delay = Delay::new();
    let mut async_delay =
        OneShotTimer::new(SystemTimer::new(peripherals.SYSTIMER).alarm0).into_async();

    let spi = Spi::new(
        peripherals.SPI2,
        SpiConfig::default()
            .with_frequency(Rate::from_mhz(40))
            .with_mode(SpiMode::_0),
    )
    .unwrap()
    .with_sck(peripherals.GPIO6)
    .with_mosi(peripherals.GPIO7)
    .into_async();

    let cs = Output::new(peripherals.GPIO4, Level::High, OutputConfig::default());
    let dc = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());
    let rst = Output::new(peripherals.GPIO3, Level::High, OutputConfig::default());
    let bl = Output::new(peripherals.GPIO2, Level::Low, OutputConfig::default());
    let mut te = Input::new(peripherals.GPIO1, InputConfig::default().with_pull(Pull::Down));

    let spi_device = ExclusiveDevice::new_no_delay(spi, cs).unwrap();
    let mut display = AsyncDisplay::new(spi_device, dc, rst, bl, DisplayConfig::waveshare_128());

    // SAFETY: Single-core main owns `FRAMEBUFFER` exclusively.
    #[allow(static_mut_refs)]
    let fb = TileFramebuffer::init_in_place(unsafe { &mut FRAMEBUFFER });

    embassy_futures::block_on(async {
        display.init(&mut async_delay).await.unwrap();
        display.clear_circle(Rgb565::BLACK).await.unwrap();
        fb.mark_all_clean();

        Circle::new(Point::new(20, 20), 200)
            .into_styled(PrimitiveStyle::with_stroke(Rgb565::CYAN, 4))
            .draw(fb)
            .unwrap();

        let _ = wait_for_te_async(&mut te).await;
        fb.flush_circle_async(&mut display).await.unwrap();
    });

    loop {
        delay.delay_millis(1000);
    }
}
