//! Address window configuration helpers (blocking and async).

use crate::commands;
use crate::error::Error;
use crate::interface::SpiInterface;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::SpiDevice;

#[inline]
pub(crate) fn encode_window(
    x0: u16,
    y0: u16,
    x1: u16,
    y1: u16,
    x_offset: u16,
    y_offset: u16,
) -> Option<([u8; 4], [u8; 4])> {
    if x0 > x1 || y0 > y1 {
        return None;
    }
    let ax0 = x0.checked_add(x_offset)?;
    let ax1 = x1.checked_add(x_offset)?;
    let ay0 = y0.checked_add(y_offset)?;
    let ay1 = y1.checked_add(y_offset)?;

    let caset = [
        (ax0 >> 8) as u8,
        (ax0 & 0xFF) as u8,
        (ax1 >> 8) as u8,
        (ax1 & 0xFF) as u8,
    ];
    let raset = [
        (ay0 >> 8) as u8,
        (ay0 & 0xFF) as u8,
        (ay1 >> 8) as u8,
        (ay1 & 0xFF) as u8,
    ];
    Some((caset, raset))
}

/// Sets the rectangular address window for subsequent pixel data writes.
pub(crate) fn set_address_window<SPI, DC, RstE, BlE>(
    iface: &mut SpiInterface<SPI, DC>,
    x0: u16,
    y0: u16,
    x1: u16,
    y1: u16,
    x_offset: u16,
    y_offset: u16,
) -> Result<(), Error<SPI::Error, DC::Error, RstE, BlE>>
where
    SPI: SpiDevice,
    DC: OutputPin,
{
    let (caset, raset) = encode_window(x0, y0, x1, y1, x_offset, y_offset)
        .ok_or(Error::OutOfBounds)?;

    iface.send_command_data(commands::CASET, &caset)?;
    iface.send_command_data(commands::RASET, &raset)?;
    iface.send_command(commands::RAMWR)?;

    Ok(())
}

/// Sets the rectangular address window asynchronously.
#[cfg(feature = "async")]
pub(crate) async fn set_address_window_async<SPI, DC, RstE, BlE>(
    iface: &mut crate::interface::AsyncSpiInterface<SPI, DC>,
    x0: u16,
    y0: u16,
    x1: u16,
    y1: u16,
    x_offset: u16,
    y_offset: u16,
) -> Result<(), Error<SPI::Error, DC::Error, RstE, BlE>>
where
    SPI: embedded_hal_async::spi::SpiDevice,
    DC: OutputPin,
{
    let (caset, raset) = encode_window(x0, y0, x1, y1, x_offset, y_offset)
        .ok_or(Error::OutOfBounds)?;

    iface.send_command_data(commands::CASET, &caset).await?;
    iface.send_command_data(commands::RASET, &raset).await?;
    iface.send_command(commands::RAMWR).await?;

    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use crate::interface::SpiInterface;
    use crate::interface::test_utils::{MockPin, MockSpi};

    #[test]
    fn set_address_window_sends_correct_caset_bytes() {
        let spi = MockSpi::new();
        let dc = MockPin::new();
        let mut iface = SpiInterface::new(spi, dc);

        set_address_window::<_, _, (), ()>(&mut iface, 10, 20, 50, 80, 0, 0).unwrap();

        let written = iface.spi.written_bytes();
        assert!(
            written
                .windows(5)
                .any(|w| w == [0x2A, 0x00, 0x0A, 0x00, 0x32])
        );
    }

    #[test]
    fn set_address_window_applies_x_offset() {
        let spi = MockSpi::new();
        let dc = MockPin::new();
        let mut iface = SpiInterface::new(spi, dc);

        set_address_window::<_, _, (), ()>(&mut iface, 5, 0, 10, 0, 2, 0).unwrap();

        let written = iface.spi.written_bytes();
        assert!(
            written
                .windows(5)
                .any(|w| w == [0x2A, 0x00, 0x07, 0x00, 0x0C])
        );
    }

    #[test]
    fn set_address_window_sends_ramwr_last() {
        let spi = MockSpi::new();
        let dc = MockPin::new();
        let mut iface = SpiInterface::new(spi, dc);

        set_address_window::<_, _, (), ()>(&mut iface, 0, 0, 10, 10, 0, 0).unwrap();
        let written = iface.spi.written_bytes();
        assert_eq!(*written.last().unwrap(), 0x2C);
    }

    #[test]
    fn set_address_window_zero_origin_no_offset() {
        let spi = MockSpi::new();
        let dc = MockPin::new();
        let mut iface = SpiInterface::new(spi, dc);

        set_address_window::<_, _, (), ()>(&mut iface, 0, 0, 239, 239, 0, 0).unwrap();
        let written = iface.spi.written_bytes();
        assert!(
            written
                .windows(5)
                .any(|w| w == [0x2A, 0x00, 0x00, 0x00, 0xEF])
        );
        assert!(
            written
                .windows(5)
                .any(|w| w == [0x2B, 0x00, 0x00, 0x00, 0xEF])
        );
    }

    #[test]
    fn set_address_window_invalid_bounds() {
        let spi = MockSpi::new();
        let dc = MockPin::new();
        let mut iface = SpiInterface::new(spi, dc);

        let result = set_address_window::<_, _, (), ()>(&mut iface, 50, 20, 10, 80, 0, 0);
        assert_eq!(result.unwrap_err(), Error::OutOfBounds);
    }
}
