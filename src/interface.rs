//! Low-level SPI transport layer handling Data/Command (DC) pin logic and batched byte streaming.

use crate::error::Error;
use embedded_hal::digital::OutputPin;
use embedded_hal::spi::{Operation, SpiDevice};

/// Maximum number of 128-byte chunks batched into a single `SpiDevice::transaction` call.
/// 32 * 128 = 4,096 bytes per CS assertion (~512B stack).
const BATCH_OPS: usize = 32;

/// Low-level blocking SPI transport layer.
pub(crate) struct SpiInterface<SPI, DC> {
    pub(crate) spi: SPI,
    pub(crate) dc: DC,
}

impl<SPI, DC> SpiInterface<SPI, DC> {
    #[allow(dead_code)]
    pub(crate) fn new(spi: SPI, dc: DC) -> Self {
        Self { spi, dc }
    }
}

impl<SPI, DC, SpiE, DcE> SpiInterface<SPI, DC>
where
    SPI: SpiDevice<Error = SpiE>,
    DC: OutputPin<Error = DcE>,
{
    /// Selects Command mode and writes a single byte over SPI.
    #[inline]
    pub(crate) fn send_command<RstE, BlE>(
        &mut self,
        command: u8,
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        self.dc.set_low().map_err(Error::Dc)?;
        self.spi.write(&[command]).map_err(Error::Spi)?;
        Ok(())
    }

    /// Selects Data mode and streams a slice of bytes over SPI.
    #[inline]
    pub(crate) fn send_data<RstE, BlE>(
        &mut self,
        data: &[u8],
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        if data.is_empty() {
            return Ok(());
        }
        self.dc.set_high().map_err(Error::Dc)?;
        self.spi.write(data).map_err(Error::Spi)?;
        Ok(())
    }

    /// Sends a command followed by its associated data payload.
    #[inline]
    pub(crate) fn send_command_data<RstE, BlE>(
        &mut self,
        command: u8,
        data: &[u8],
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        self.send_command(command)?;
        if !data.is_empty() {
            self.send_data(data)?;
        }
        Ok(())
    }

    /// High-performance bulk pixel fill using `SpiDevice::transaction` batching.
    /// Keeps CS asserted across up to 4,096 bytes (2,048 pixels) per transaction.
    pub(crate) fn fill_pixels<RstE, BlE>(
        &mut self,
        color: u16,
        mut count: u32,
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        if count == 0 {
            return Ok(());
        }

        let mut buf = [0u8; 128];
        crate::color::pack_rgb565_fill(color, &mut buf);

        self.dc.set_high().map_err(Error::Dc)?;

        while count > 0 {
            let mut ops: [Operation<'_, u8>; BATCH_OPS] =
                [const { Operation::Write(&[]) }; BATCH_OPS];
            let mut op_count = 0;

            while count > 0 && op_count < BATCH_OPS {
                let pixels_this_chunk = count.min(64);
                let bytes_this_chunk = (pixels_this_chunk * 2) as usize;
                ops[op_count] = Operation::Write(&buf[..bytes_this_chunk]);
                op_count += 1;
                count -= pixels_this_chunk;
            }

            self.spi
                .transaction(&mut ops[..op_count])
                .map_err(Error::Spi)?;
        }

        Ok(())
    }
}

/// Low-level non-blocking async SPI transport layer.
#[cfg(feature = "async")]
pub(crate) struct AsyncSpiInterface<SPI, DC> {
    pub(crate) spi: SPI,
    pub(crate) dc: DC,
}

#[cfg(feature = "async")]
impl<SPI, DC, SpiE, DcE> AsyncSpiInterface<SPI, DC>
where
    SPI: embedded_hal_async::spi::SpiDevice<Error = SpiE>,
    DC: OutputPin<Error = DcE>,
{
    #[inline]
    pub(crate) async fn send_command<RstE, BlE>(
        &mut self,
        command: u8,
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        self.dc.set_low().map_err(Error::Dc)?;
        self.spi.write(&[command]).await.map_err(Error::Spi)?;
        Ok(())
    }

    #[inline]
    pub(crate) async fn send_data<RstE, BlE>(
        &mut self,
        data: &[u8],
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        if data.is_empty() {
            return Ok(());
        }
        self.dc.set_high().map_err(Error::Dc)?;
        self.spi.write(data).await.map_err(Error::Spi)?;
        Ok(())
    }

    #[inline]
    pub(crate) async fn send_command_data<RstE, BlE>(
        &mut self,
        command: u8,
        data: &[u8],
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        self.send_command(command).await?;
        if !data.is_empty() {
            self.send_data(data).await?;
        }
        Ok(())
    }

    pub(crate) async fn fill_pixels<RstE, BlE>(
        &mut self,
        color: u16,
        mut count: u32,
    ) -> Result<(), Error<SpiE, DcE, RstE, BlE>> {
        if count == 0 {
            return Ok(());
        }

        let mut buf = [0u8; 128];
        crate::color::pack_rgb565_fill(color, &mut buf);

        self.dc.set_high().map_err(Error::Dc)?;

        while count > 0 {
            let mut ops: [Operation<'_, u8>; BATCH_OPS] =
                [const { Operation::Write(&[]) }; BATCH_OPS];
            let mut op_count = 0;

            while count > 0 && op_count < BATCH_OPS {
                let pixels_this_chunk = count.min(64);
                let bytes_this_chunk = (pixels_this_chunk * 2) as usize;
                ops[op_count] = Operation::Write(&buf[..bytes_this_chunk]);
                op_count += 1;
                count -= pixels_this_chunk;
            }

            self.spi
                .transaction(&mut ops[..op_count])
                .await
                .map_err(Error::Spi)?;
        }

        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod test_utils {
    extern crate std;

    use core::cell::Cell;
    use core::convert::Infallible;
    use embedded_hal::delay::DelayNs;
    use embedded_hal::digital::OutputPin;
    use embedded_hal::spi::{Operation, SpiDevice};
    use std::vec::Vec;

    pub struct MockSpi {
        pub written: Vec<u8>,
        pub transaction_count: usize,
    }

    impl MockSpi {
        pub fn new() -> Self {
            Self {
                written: Vec::new(),
                transaction_count: 0,
            }
        }
        pub fn written_bytes(&self) -> &[u8] {
            &self.written
        }
    }

    impl embedded_hal::spi::ErrorType for MockSpi {
        type Error = Infallible;
    }

    impl SpiDevice for MockSpi {
        fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
            self.transaction_count += 1;
            for op in operations {
                if let Operation::Write(bytes) = op {
                    self.written.extend_from_slice(bytes);
                }
            }
            Ok(())
        }

        fn write(&mut self, words: &[u8]) -> Result<(), Self::Error> {
            self.transaction_count += 1;
            self.written.extend_from_slice(words);
            Ok(())
        }
    }

    pub struct MockPin {
        pub is_high: bool,
    }

    impl MockPin {
        pub fn new() -> Self {
            Self { is_high: false }
        }
    }

    impl embedded_hal::digital::ErrorType for MockPin {
        type Error = Infallible;
    }

    impl OutputPin for MockPin {
        fn set_low(&mut self) -> Result<(), Self::Error> {
            self.is_high = false;
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Self::Error> {
            self.is_high = true;
            Ok(())
        }
    }

    pub struct MockDelay {
        pub delays_ms: Vec<u32>,
    }

    impl MockDelay {
        pub fn new() -> Self {
            Self {
                delays_ms: Vec::new(),
            }
        }
    }

    impl DelayNs for MockDelay {
        fn delay_ns(&mut self, _ns: u32) {}
        fn delay_ms(&mut self, ms: u32) {
            self.delays_ms.push(ms);
        }
    }

    /// Reference oracle SPI device that simulates a 240x240 GRAM and tracks every DC/SPI command.
    pub struct GramOracleSpi<'a> {
        pub gram: Vec<u16>,
        pub dc_is_high: &'a Cell<bool>,
        pub cmd_log: Vec<(u8, Vec<u8>)>,
        pub transaction_count: usize,
        current_cmd: Option<u8>,
        col_start: u16,
        col_end: u16,
        row_start: u16,
        row_end: u16,
        cur_col: u16,
        cur_row: u16,
        pending_byte: Option<u8>,
    }

    impl<'a> GramOracleSpi<'a> {
        pub fn new(dc_is_high: &'a Cell<bool>) -> Self {
            Self {
                gram: std::vec![0u16; 240 * 240],
                dc_is_high,
                cmd_log: Vec::new(),
                transaction_count: 0,
                current_cmd: None,
                col_start: 0,
                col_end: 239,
                row_start: 0,
                row_end: 239,
                cur_col: 0,
                cur_row: 0,
                pending_byte: None,
            }
        }

        fn process_bytes(&mut self, bytes: &[u8]) {
            if !self.dc_is_high.get() {
                if let Some(&cmd) = bytes.first() {
                    self.current_cmd = Some(cmd);
                    self.cmd_log.push((cmd, Vec::new()));
                    if cmd == crate::commands::RAMWR {
                        self.cur_col = self.col_start;
                        self.cur_row = self.row_start;
                        self.pending_byte = None;
                    }
                }
                return;
            }

            if let Some(cmd) = self.current_cmd {
                if cmd == crate::commands::RAMWR {
                    for &b in bytes {
                        if let Some(hi) = self.pending_byte.take() {
                            let color = u16::from_be_bytes([hi, b]);
                            if self.cur_col < 240 && self.cur_row < 240 {
                                self.gram
                                    [(self.cur_row as usize) * 240 + (self.cur_col as usize)] =
                                    color;
                            }
                            self.cur_col += 1;
                            if self.cur_col > self.col_end {
                                self.cur_col = self.col_start;
                                self.cur_row += 1;
                                if self.cur_row > self.row_end {
                                    self.cur_row = self.row_start;
                                }
                            }
                        } else {
                            self.pending_byte = Some(b);
                        }
                    }
                } else if let Some(entry) = self.cmd_log.last_mut() {
                    entry.1.extend_from_slice(bytes);
                    if cmd == crate::commands::CASET && entry.1.len() == 4 {
                        self.col_start = u16::from_be_bytes([entry.1[0], entry.1[1]]);
                        self.col_end = u16::from_be_bytes([entry.1[2], entry.1[3]]);
                    } else if cmd == crate::commands::RASET && entry.1.len() == 4 {
                        self.row_start = u16::from_be_bytes([entry.1[0], entry.1[1]]);
                        self.row_end = u16::from_be_bytes([entry.1[2], entry.1[3]]);
                    }
                }
            }
        }
    }

    impl<'a> embedded_hal::spi::ErrorType for GramOracleSpi<'a> {
        type Error = Infallible;
    }

    impl<'a> SpiDevice for GramOracleSpi<'a> {
        fn transaction(&mut self, operations: &mut [Operation<'_, u8>]) -> Result<(), Self::Error> {
            self.transaction_count += 1;
            for op in operations {
                if let Operation::Write(bytes) = op {
                    self.process_bytes(bytes);
                }
            }
            Ok(())
        }
    }

    pub struct SharedMockPin<'a>(pub &'a Cell<bool>);

    impl<'a> embedded_hal::digital::ErrorType for SharedMockPin<'a> {
        type Error = Infallible;
    }

    impl<'a> OutputPin for SharedMockPin<'a> {
        fn set_low(&mut self) -> Result<(), Self::Error> {
            self.0.set(false);
            Ok(())
        }
        fn set_high(&mut self) -> Result<(), Self::Error> {
            self.0.set(true);
            Ok(())
        }
    }

    #[cfg(feature = "async")]
    pub fn block_on<F: core::future::Future>(fut: F) -> F::Output {
        use core::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
        fn noop(_: *const ()) {}
        fn clone(p: *const ()) -> RawWaker {
            RawWaker::new(p, &VTABLE)
        }
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        let waker = unsafe { Waker::from_raw(RawWaker::new(core::ptr::null(), &VTABLE)) };
        let mut cx = Context::from_waker(&waker);
        let mut fut = core::pin::pin!(fut);
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => v,
            Poll::Pending => panic!("async mock returned Poll::Pending"),
        }
    }

    #[cfg(feature = "async")]
    impl<'a> embedded_hal_async::spi::SpiDevice for GramOracleSpi<'a> {
        async fn transaction(
            &mut self,
            operations: &mut [Operation<'_, u8>],
        ) -> Result<(), Self::Error> {
            embedded_hal::spi::SpiDevice::transaction(self, operations)
        }
    }

    #[cfg(feature = "async")]
    impl embedded_hal_async::delay::DelayNs for MockDelay {
        async fn delay_ns(&mut self, _ns: u32) {}
        async fn delay_ms(&mut self, ms: u32) {
            self.delays_ms.push(ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_utils::*;
    use super::*;
    use std::vec;

    #[test]
    fn test_send_command_drives_dc_low() {
        let mut spi = MockSpi::new();
        let mut dc = MockPin { is_high: true };
        let mut iface = SpiInterface::new(&mut spi, &mut dc);

        iface.send_command::<(), ()>(0x3A).unwrap();

        assert!(!dc.is_high);
        assert_eq!(spi.written, vec![0x3A]);
    }

    #[test]
    fn test_send_data_drives_dc_high() {
        let mut spi = MockSpi::new();
        let mut dc = MockPin::new();
        let mut iface = SpiInterface::new(&mut spi, &mut dc);

        iface.send_data::<(), ()>(&[0x11, 0x22]).unwrap();

        assert!(dc.is_high);
        assert_eq!(spi.written, vec![0x11, 0x22]);
    }

    #[test]
    fn test_fill_pixels_batching_single_transaction() {
        let mut spi = MockSpi::new();
        let mut dc = MockPin::new();
        let mut iface = SpiInterface::new(&mut spi, &mut dc);

        // 100 pixels = 200 bytes -> fits in 1 batched transaction!
        iface.fill_pixels::<(), ()>(0xFFFF, 100).unwrap();

        assert!(dc.is_high);
        assert_eq!(spi.transaction_count, 1);
        assert_eq!(spi.written.len(), 200);
        assert!(spi.written.iter().all(|&b| b == 0xFF));
    }

    #[test]
    fn test_fill_pixels_full_screen_cs_reduction() {
        let mut spi = MockSpi::new();
        let mut dc = MockPin::new();
        let mut iface = SpiInterface::new(&mut spi, &mut dc);

        // 240x240 = 57,600 pixels = 115,200 bytes.
        // At 4,096 bytes/transaction, should take ceil(115200 / 4096) = 29 transactions (down from 900).
        iface.fill_pixels::<(), ()>(0x1234, 240 * 240).unwrap();

        assert_eq!(spi.transaction_count, 29);
        assert_eq!(spi.written.len(), 115_200);
    }
}
