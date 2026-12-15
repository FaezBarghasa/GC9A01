//! Vendor-specific initialization sequence execution using compact bytecode.

use crate::error::Error;
use crate::interface::SpiInterface;
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiDevice;

/// Flash-optimized initialization bytecode.
/// Format: `[command, param_count, p1, p2, ... pN]`
/// Special delay opcode: `[0xFF, 0xFF, delay_ms]`.
///
/// Note: `SLPOUT (0x11)`, `MADCTL`, `INVON/INVOFF`, and `DISPON` are issued
/// explicitly by `Display::init()` to avoid duplicate 120ms waits.
const VENDOR_INIT_BYTECODE: &[u8] = &[
    0xEF, 0x00, 0xEB, 0x01, 0x14, 0xFE, 0x00, 0xEF, 0x00, 0xEB, 0x01, 0x14, 0x84, 0x01, 0x40, 0x85,
    0x01, 0xFF, 0x86, 0x01, 0xFF, 0x87, 0x01, 0xFF, 0x88, 0x01, 0x0A, 0x89, 0x01, 0x21, 0x8A, 0x01,
    0x00, 0x8B, 0x01, 0x80, 0x8C, 0x01, 0x01, 0x8D, 0x01, 0x01, 0x8E, 0x01, 0xFF, 0x8F, 0x01, 0xFF,
    0xB6, 0x02, 0x00, 0x00, 0x3A, 0x01, 0x05, 0x90, 0x04, 0x08, 0x08, 0x08, 0x08, 0xBD, 0x01, 0x06,
    0xBC, 0x01, 0x00, 0xFF, 0x03, 0x60, 0x01, 0x04, 0xC3, 0x01, 0x13, 0xC4, 0x01, 0x13, 0xC9, 0x01,
    0x22, 0xBE, 0x01, 0x11, 0xE1, 0x02, 0x10, 0x0E, 0xDF, 0x03, 0x21, 0x0C, 0x02, 0xF0, 0x06, 0x45,
    0x09, 0x08, 0x08, 0x26, 0x2A, 0xF1, 0x06, 0x43, 0x70, 0x72, 0x36, 0x37, 0x6F, 0xF2, 0x06, 0x45,
    0x09, 0x08, 0x08, 0x26, 0x2A, 0xF3, 0x06, 0x43, 0x70, 0x72, 0x36, 0x37, 0x6F, 0xED, 0x02, 0x1B,
    0x0B, 0xAE, 0x01, 0x77, 0xCD, 0x01, 0x63, 0x70, 0x09, 0x07, 0x07, 0x04, 0x0E, 0x0F, 0x09, 0x07,
    0x08, 0x03, 0xE8, 0x01, 0x34, 0x62, 0x0C, 0x18, 0x0D, 0x71, 0xED, 0x70, 0x70, 0x18, 0x0F, 0x71,
    0xEF, 0x70, 0x70, 0x63, 0x0C, 0x18, 0x11, 0x71, 0xF1, 0x70, 0x70, 0x18, 0x13, 0x71, 0xF3, 0x70,
    0x70, 0x64, 0x07, 0x28, 0x29, 0xF1, 0x01, 0xF1, 0x00, 0x07, 0x66, 0x0A, 0x3C, 0x00, 0xCD, 0x67,
    0x45, 0x45, 0x10, 0x00, 0x00, 0x00, 0x67, 0x0A, 0x00, 0x3C, 0x00, 0x00, 0x00, 0x01, 0x54, 0x10,
    0x32, 0x98, 0x74, 0x07, 0x10, 0x85, 0x80, 0x00, 0x00, 0x4E, 0x00, 0x98, 0x02, 0x3E, 0x07, 0x35,
    0x01, 0x00,
];

enum InitStep<'a> {
    Delay(u32),
    Command(u8, &'a [u8]),
}

#[inline]
fn next_step<SpiE, DcE, RstE, BlE>(
    cursor: &mut usize,
) -> Result<Option<InitStep<'static>>, Error<SpiE, DcE, RstE, BlE>> {
    if *cursor >= VENDOR_INIT_BYTECODE.len() {
        return Ok(None);
    }
    let cmd = VENDOR_INIT_BYTECODE[*cursor];
    if *cursor + 1 >= VENDOR_INIT_BYTECODE.len() {
        return Err(Error::InvalidConfig);
    }
    let num_params = VENDOR_INIT_BYTECODE[*cursor + 1] as usize;
    if cmd == 0xFF && num_params == 0xFF {
        if *cursor + 2 >= VENDOR_INIT_BYTECODE.len() {
            return Err(Error::InvalidConfig);
        }
        let delay_ms = VENDOR_INIT_BYTECODE[*cursor + 2] as u32;
        *cursor += 3;
        return Ok(Some(InitStep::Delay(delay_ms)));
    }
    let start = *cursor + 2;
    let end = start + num_params;
    if end > VENDOR_INIT_BYTECODE.len() {
        return Err(Error::InvalidConfig);
    }
    *cursor = end;
    Ok(Some(InitStep::Command(
        cmd,
        &VENDOR_INIT_BYTECODE[start..end],
    )))
}

/// Interprets the compact bytecode and sends commands to the controller.
pub(crate) fn run_vendor_init<SPI, DC, SpiE, DcE, RstE, BlE, D>(
    iface: &mut SpiInterface<SPI, DC>,
    delay: &mut D,
) -> Result<(), Error<SpiE, DcE, RstE, BlE>>
where
    SPI: SpiDevice<Error = SpiE>,
    DC: OutputPin<Error = DcE>,
    D: DelayNs,
{
    let mut cursor = 0;
    while let Some(step) = next_step(&mut cursor)? {
        match step {
            InitStep::Delay(ms) => delay.delay_ms(ms),
            InitStep::Command(cmd, params) => iface.send_command_data(cmd, params)?,
        }
    }
    Ok(())
}

/// Interprets the compact bytecode asynchronously.
#[cfg(feature = "async")]
pub(crate) async fn run_vendor_init_async<SPI, DC, SpiE, DcE, RstE, BlE, D>(
    iface: &mut crate::interface::AsyncSpiInterface<SPI, DC>,
    delay: &mut D,
) -> Result<(), Error<SpiE, DcE, RstE, BlE>>
where
    SPI: embedded_hal_async::spi::SpiDevice<Error = SpiE>,
    DC: OutputPin<Error = DcE>,
    D: embedded_hal_async::delay::DelayNs,
{
    let mut cursor = 0;
    while let Some(step) = next_step(&mut cursor)? {
        match step {
            InitStep::Delay(ms) => delay.delay_ms(ms).await,
            InitStep::Command(cmd, params) => iface.send_command_data(cmd, params).await?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::interface::test_utils::{GramOracleSpi, MockDelay, SharedMockPin};
    use core::cell::Cell;
    use std::vec;

    #[test]
    fn test_bytecode_parser() {
        let dc_is_high = Cell::new(false);
        let mut spi = GramOracleSpi::new(&dc_is_high);
        let mut dc = SharedMockPin(&dc_is_high);
        let mut delay = MockDelay::new();
        let mut iface = SpiInterface {
            spi: &mut spi,
            dc: &mut dc,
        };
        run_vendor_init::<_, _, _, _, (), (), _>(&mut iface, &mut delay).unwrap();

        assert_eq!(spi.cmd_log[0].0, 0xEF);
        assert_eq!(spi.cmd_log[0].1.len(), 0);
        assert_eq!(spi.cmd_log[1].0, 0xEB);
        assert_eq!(spi.cmd_log[1].1, vec![0x14]);
        // Final vendor command is TEON (0x35)
        assert_eq!(spi.cmd_log.last().unwrap().0, 0x35);
    }
}
