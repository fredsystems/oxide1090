// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A minimal, panic-free byte cursor over a `TZif` buffer.
//!
//! `clippy::indexing_slicing` is denied workspace-wide, so every read
//! here goes through `slice::get` (never `[]` or `&buf[a..b]`), reporting
//! [`TzError::Truncated`] instead of panicking when the buffer runs out.

use crate::error::TzError;

/// A forward-only cursor over a byte buffer, used to parse the `TZif`
/// binary format in `crate::tzif`.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Start a cursor at the beginning of `data`.
    pub(crate) const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// Every byte not yet consumed.
    pub(crate) fn remaining(&self) -> &'a [u8] {
        self.data.get(self.pos..).unwrap_or(&[])
    }

    /// Advance past `count` bytes without returning them.
    pub(crate) fn skip(&mut self, count: usize) -> Result<(), TzError> {
        self.read_bytes(count).map(|_bytes| ())
    }

    /// Read and return the next `count` bytes.
    ///
    /// # Errors
    ///
    /// Returns [`TzError::Truncated`] if fewer than `count` bytes remain.
    pub(crate) fn read_bytes(&mut self, count: usize) -> Result<&'a [u8], TzError> {
        let end = self.pos.checked_add(count).ok_or(TzError::Truncated)?;
        let bytes = self.data.get(self.pos..end).ok_or(TzError::Truncated)?;
        self.pos = end;
        Ok(bytes)
    }

    /// Read a single byte.
    ///
    /// # Errors
    ///
    /// Returns [`TzError::Truncated`] if the buffer is exhausted.
    pub(crate) fn read_u8(&mut self) -> Result<u8, TzError> {
        let byte = *self.data.get(self.pos).ok_or(TzError::Truncated)?;
        self.pos = self.pos.checked_add(1).ok_or(TzError::Truncated)?;
        Ok(byte)
    }

    /// Read a big-endian four-octet unsigned integer.
    ///
    /// # Errors
    ///
    /// Returns [`TzError::Truncated`] if fewer than four bytes remain.
    pub(crate) fn read_u32_be(&mut self) -> Result<u32, TzError> {
        let bytes: [u8; 4] = self
            .read_bytes(4)?
            .try_into()
            .map_err(|_err| TzError::Truncated)?;
        Ok(u32::from_be_bytes(bytes))
    }

    /// Read a big-endian four-octet signed integer.
    ///
    /// # Errors
    ///
    /// Returns [`TzError::Truncated`] if fewer than four bytes remain.
    pub(crate) fn read_i32_be(&mut self) -> Result<i32, TzError> {
        let bytes: [u8; 4] = self
            .read_bytes(4)?
            .try_into()
            .map_err(|_err| TzError::Truncated)?;
        Ok(i32::from_be_bytes(bytes))
    }

    /// Read a big-endian eight-octet signed integer.
    ///
    /// # Errors
    ///
    /// Returns [`TzError::Truncated`] if fewer than eight bytes remain.
    pub(crate) fn read_i64_be(&mut self) -> Result<i64, TzError> {
        let bytes: [u8; 8] = self
            .read_bytes(8)?
            .try_into()
            .map_err(|_err| TzError::Truncated)?;
        Ok(i64::from_be_bytes(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::Reader;
    use crate::error::TzError;

    #[test]
    fn reads_big_endian_integers() {
        let data = [0x00, 0x00, 0x00, 0x2A, 0xFF, 0xFF, 0xFF, 0xFF];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.read_u32_be(), Ok(42));
        assert_eq!(reader.read_i32_be(), Ok(-1));
    }

    #[test]
    fn reads_i64_be() {
        let data: [u8; 8] = (-1_i64).to_be_bytes();
        let mut reader = Reader::new(&data);
        assert_eq!(reader.read_i64_be(), Ok(-1));
    }

    #[test]
    fn read_u8_advances_one_byte_at_a_time() {
        let data = [1, 2, 3];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.read_u8(), Ok(1));
        assert_eq!(reader.read_u8(), Ok(2));
        assert_eq!(reader.read_u8(), Ok(3));
        assert_eq!(reader.read_u8(), Err(TzError::Truncated));
    }

    #[test]
    fn truncated_reads_report_truncated_without_panicking() {
        let data = [1, 2, 3];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.read_u32_be(), Err(TzError::Truncated));
        assert_eq!(reader.read_i64_be(), Err(TzError::Truncated));
        assert_eq!(reader.skip(10), Err(TzError::Truncated));
    }

    #[test]
    fn skip_advances_without_returning_bytes() {
        let data = [1, 2, 3, 4];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.skip(2), Ok(()));
        assert_eq!(reader.read_u8(), Ok(3));
    }

    #[test]
    fn remaining_reflects_the_current_position() {
        let data = [1, 2, 3, 4];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.remaining(), &[1, 2, 3, 4]);
        let _ = reader.read_u8();
        assert_eq!(reader.remaining(), &[2, 3, 4]);
        let _ = reader.skip(3);
        let empty: &[u8] = &[];
        assert_eq!(reader.remaining(), empty);
    }

    #[test]
    fn read_bytes_does_not_overflow_on_a_huge_count() {
        let data = [1, 2, 3];
        let mut reader = Reader::new(&data);
        assert_eq!(reader.read_bytes(usize::MAX), Err(TzError::Truncated));
    }
}
