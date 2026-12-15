//! Backlight control traits and no-op pin helpers.

use core::convert::Infallible;
use embedded_hal::digital::{ErrorType, OutputPin};

/// A zero-sized dummy `OutputPin` for hardware-tied `RST` or `BL` lines.
///
/// Pass `NoPin` to [`crate::Display::new`] when the backlight is hardwired to VCC
/// or controlled externally (e.g. via a dedicated PWM timer).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "defmt", derive(defmt::Format))]
pub struct NoPin;

impl ErrorType for NoPin {
    type Error = Infallible;
}

impl OutputPin for NoPin {
    #[inline]
    fn set_low(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    #[inline]
    fn set_high(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Abstraction for display backlight control.
pub trait Backlight {
    /// Error type returned by backlight operations.
    type Error;

    /// Turns the backlight on (`true`) or off (`false`).
    fn set_on(&mut self, on: bool) -> Result<(), Self::Error>;
}

impl<P: OutputPin> Backlight for P {
    type Error = P::Error;

    #[inline]
    fn set_on(&mut self, on: bool) -> Result<(), Self::Error> {
        if on { self.set_high() } else { self.set_low() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::test_utils::MockPin;

    #[test]
    fn test_set_backlight_on_off() {
        let mut pin = MockPin::new();
        pin.set_on(true).unwrap();
        assert!(pin.is_high);
        pin.set_on(false).unwrap();
        assert!(!pin.is_high);
    }

    #[test]
    fn test_no_pin_is_infallible() {
        let mut no_pin = NoPin;
        no_pin.set_on(true).unwrap();
        no_pin.set_on(false).unwrap();
    }
}
