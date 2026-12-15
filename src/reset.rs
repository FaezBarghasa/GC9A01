//! Hardware reset sequences and timing functions (blocking and async).

use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;

/// Executes a blocking hardware reset sequence for the GC9A01.
///
/// 1. Drives the `RST` pin low.
/// 2. Waits for `reset_duration_ms` (default 10ms).
/// 3. Drives the `RST` pin high.
/// 4. Waits for `reset_after_ms` (default 120ms) before sending commands.
pub(crate) fn hardware_reset<RST, D, PinE>(
    rst: &mut RST,
    delay: &mut D,
    reset_duration_ms: u32,
    reset_after_ms: u32,
) -> Result<(), PinE>
where
    RST: OutputPin<Error = PinE>,
    D: DelayNs,
{
    rst.set_low()?;
    delay.delay_ms(reset_duration_ms);
    rst.set_high()?;
    delay.delay_ms(reset_after_ms);
    Ok(())
}

/// Executes an async non-blocking hardware reset sequence for the GC9A01.
#[cfg(feature = "async")]
pub(crate) async fn hardware_reset_async<RST, D, PinE>(
    rst: &mut RST,
    delay: &mut D,
    reset_duration_ms: u32,
    reset_after_ms: u32,
) -> Result<(), PinE>
where
    RST: OutputPin<Error = PinE>,
    D: embedded_hal_async::delay::DelayNs,
{
    rst.set_low()?;
    delay.delay_ms(reset_duration_ms).await;
    rst.set_high()?;
    delay.delay_ms(reset_after_ms).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interface::test_utils::{MockDelay, MockPin};
    use std::vec;

    #[test]
    fn test_hardware_reset_sequence() {
        let mut rst_pin = MockPin { is_high: true };
        let mut delay = MockDelay::new();

        hardware_reset(&mut rst_pin, &mut delay, 10, 120).unwrap();

        assert!(rst_pin.is_high);
        assert_eq!(delay.delays_ms, vec![10, 120]);
    }
}
