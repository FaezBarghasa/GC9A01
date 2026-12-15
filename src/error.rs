//! Unified error types mapping SPI transactions and decoupled GPIO pin failures.

use core::convert::Infallible;
use core::fmt::{self, Debug, Display};

/// Represents all possible errors that can occur during display operation.
///
/// Separate generic error parameters allow `DC`, `RST`, and `BL` pins to come
/// from different hardware sources (e.g. MCU GPIO vs. I2C GPIO expander vs. [`crate::backlight::NoPin`]).
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub enum Error<SpiE, DcE, RstE = Infallible, BlE = Infallible> {
    /// An error occurred during an SPI transaction.
    Spi(SpiE),

    /// An error occurred while toggling the Data/Command (`DC`) pin.
    Dc(DcE),

    /// An error occurred while toggling the Reset (`RST`) pin.
    Reset(RstE),

    /// An error occurred while controlling the Backlight (`BL`) pin.
    Backlight(BlE),

    /// The provided configuration parameters are invalid (e.g. zero display dimensions).
    InvalidConfig,

    /// A specified window or drawing area is out of the bounds of the display resolution.
    OutOfBounds,
}

impl<SpiE: Display, DcE: Display, RstE: Display, BlE: Display> Display
    for Error<SpiE, DcE, RstE, BlE>
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Spi(err) => write!(f, "SPI Communication Error: {err}"),
            Error::Dc(err) => write!(f, "DC Pin Error: {err}"),
            Error::Reset(err) => write!(f, "Reset Pin Error: {err}"),
            Error::Backlight(err) => write!(f, "Backlight Error: {err}"),
            Error::InvalidConfig => write!(f, "Invalid Display Configuration"),
            Error::OutOfBounds => write!(f, "Drawing coordinates or window out of bounds"),
        }
    }
}

/// Convenience alias for `Error` parameterized by peripheral types instead of error types.
pub type DisplayError<SPI, DC, RST, BL> = Error<
    <SPI as embedded_hal::spi::ErrorType>::Error,
    <DC as embedded_hal::digital::ErrorType>::Error,
    <RST as embedded_hal::digital::ErrorType>::Error,
    <BL as crate::backlight::Backlight>::Error,
>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_wrapping() {
        let spi_err: Error<u8, u16, u32, u64> = Error::Spi(42);
        let dc_err: Error<u8, u16, u32, u64> = Error::Dc(100);
        let rst_err: Error<u8, u16, u32, u64> = Error::Reset(200);
        let bl_err: Error<u8, u16, u32, u64> = Error::Backlight(300);

        assert_eq!(spi_err, Error::Spi(42));
        assert_eq!(dc_err, Error::Dc(100));
        assert_eq!(rst_err, Error::Reset(200));
        assert_eq!(bl_err, Error::Backlight(300));
        assert_eq!(Error::<u8, u16>::OutOfBounds, Error::OutOfBounds);
    }
}
