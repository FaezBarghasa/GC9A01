//! Tearing-Effect (`TE`) V-Sync synchronization helpers for tear-free animations.

use embedded_hal::digital::InputPin;

/// Blocks until a rising edge is observed on the GC9A01 `TE` (Tearing Effect) pin.
///
/// Requires `TEON (0x35)` to be active (enabled by default in `Display::init`).
pub fn wait_for_te_rising<TE: InputPin>(te: &mut TE) -> Result<(), TE::Error> {
    while te.is_high()? {}
    while te.is_low()? {}
    Ok(())
}

/// Asynchronously waits for the next rising edge on the GC9A01 `TE` pin.
///
/// Ideal for Embassy / RTIC v2 tasks to synchronize frame flushes to the 60 Hz V-blank.
#[cfg(feature = "async")]
pub async fn wait_for_te_async<TE: embedded_hal_async::digital::Wait>(
    te: &mut TE,
) -> Result<(), TE::Error> {
    te.wait_for_rising_edge().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::convert::Infallible;

    struct SequenceInputPin {
        states: &'static [bool],
        idx: usize,
    }

    impl embedded_hal::digital::ErrorType for SequenceInputPin {
        type Error = Infallible;
    }

    impl InputPin for SequenceInputPin {
        fn is_high(&mut self) -> Result<bool, Self::Error> {
            let v = self.states[self.idx.min(self.states.len() - 1)];
            self.idx += 1;
            Ok(v)
        }

        fn is_low(&mut self) -> Result<bool, Self::Error> {
            Ok(!self.is_high()?)
        }
    }

    #[test]
    fn test_wait_for_te_rising_detects_edge() {
        let mut pin = SequenceInputPin {
            states: &[true, false, false, true],
            idx: 0,
        };
        wait_for_te_rising(&mut pin).unwrap();
        assert_eq!(pin.idx, 4);
    }
}
