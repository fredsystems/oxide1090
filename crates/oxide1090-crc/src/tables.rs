// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's crc.c and crc.h (`prepareSubtable`, `flagCollisions`, `prepareErrorTable`),
// which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// crc.h: Mode S CRC calculation and error correction.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>

//! The syndrome error-correction tables: which bit errors each syndrome
//! identifies, for 56- and 112-bit messages.

use crate::build::prepare_error_table;
use crate::checksum::{MessageBits, single_bit_syndromes};
use crate::error_info::{ErrorInfo, NO_ERRORS};
use crate::syndrome_index::SyndromeIndex;

/// How many bit errors the tables correct (`Modes.nfix_crc`: 0, 1, or 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCorrection {
    /// No correction: no tables are built (`--no-fix`).
    Off,
    /// Correct single-bit errors (`--fix`, readsb's default).
    OneBit,
    /// Correct one- and two-bit errors, detecting up to four (`--aggressive`).
    TwoBit,
}

impl ErrorCorrection {
    /// The `(max_correct, max_detect)` pair `modesChecksumInit` passes to
    /// `prepareErrorTable`, or `None` when no tables are built.
    ///
    /// One-bit correction has 100% coverage out to four-bit detection, so it
    /// does not flag collisions; two-bit correction detects out to four bits,
    /// which reduces its two-bit coverage to about 65%.
    const fn limits(self) -> Option<(u8, u8)> {
        match self {
            Self::Off => None,
            Self::OneBit => Some((1, 1)),
            Self::TwoBit => Some((2, 4)),
        }
    }
}

/// The immutable syndrome tables for one [`ErrorCorrection`] level.
///
/// Built once, eagerly, by [`CrcTables::new`] (`modesChecksumInit`):
/// building is free for `OneBit` and takes on the order of a tenth of a
/// second for `TwoBit`, so it is done at start-up rather than on the first
/// message. Each table is sorted ascending by syndrome with unique syndromes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrcTables {
    correction: ErrorCorrection,
    short: Vec<ErrorInfo>,
    long: Vec<ErrorInfo>,
    short_index: SyndromeIndex,
    long_index: SyndromeIndex,
}

impl CrcTables {
    /// Builds the 56-bit and 112-bit tables for `correction`; `Off` builds
    /// none.
    #[must_use]
    pub fn new(correction: ErrorCorrection) -> Self {
        let Some((max_correct, max_detect)) = correction.limits() else {
            return Self {
                correction,
                short: Vec::new(),
                long: Vec::new(),
                short_index: SyndromeIndex::new(&[]),
                long_index: SyndromeIndex::new(&[]),
            };
        };

        let syndromes = single_bit_syndromes();
        let short = prepare_error_table(&syndromes, MessageBits::Short, max_correct, max_detect);
        let long = prepare_error_table(&syndromes, MessageBits::Long, max_correct, max_detect);
        Self {
            correction,
            short_index: SyndromeIndex::new(&short),
            long_index: SyndromeIndex::new(&long),
            short,
            long,
        }
    }

    /// The level these tables were built for.
    #[must_use]
    pub const fn correction(&self) -> ErrorCorrection {
        self.correction
    }

    /// A read-only view of the 56-bit table (`bitErrorTable_short`), sorted
    /// by syndrome. Empty for `Off`.
    #[must_use]
    pub fn short_table(&self) -> &[ErrorInfo] {
        &self.short
    }

    /// A read-only view of the 112-bit table (`bitErrorTable_long`), sorted
    /// by syndrome. Empty for `Off`.
    #[must_use]
    pub fn long_table(&self) -> &[ErrorInfo] {
        &self.long
    }

    /// The error-correction descriptor for a syndrome (`modesChecksumDiagnose`).
    ///
    /// Returns [`NO_ERRORS`] for syndrome 0, and `None` when the syndrome is
    /// uncorrectable, ambiguous, detected only, or the tables are `Off`.
    /// Otherwise the entry has `errors` of 1 or 2 and the bit positions to fix.
    #[inline]
    #[must_use]
    pub fn diagnose(&self, syndrome: u32, bits: MessageBits) -> Option<&ErrorInfo> {
        if syndrome == 0 {
            return Some(&NO_ERRORS);
        }

        let (table, index) = match bits {
            MessageBits::Short => (&self.short, &self.short_index),
            MessageBits::Long => (&self.long, &self.long_index),
        };
        index
            .find(syndrome)
            .and_then(|position| table.get(position))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::{CrcTables, ErrorCorrection};
    use crate::checksum::{MessageBits, modes_checksum, single_bit_syndromes};
    use crate::error_info::{NO_ERRORS, fix_bit_errors};

    fn one_bit() -> &'static CrcTables {
        static TABLES: OnceLock<CrcTables> = OnceLock::new();
        TABLES.get_or_init(|| CrcTables::new(ErrorCorrection::OneBit))
    }

    fn two_bit() -> &'static CrcTables {
        static TABLES: OnceLock<CrcTables> = OnceLock::new();
        TABLES.get_or_init(|| CrcTables::new(ErrorCorrection::TwoBit))
    }

    /// A small deterministic generator, so the frames are fixed from run to
    /// run.
    struct Lcg(u64);

    impl Lcg {
        fn next_byte(&mut self) -> u8 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            u8::try_from(self.0 >> 56).unwrap()
        }
    }

    /// A frame of `bits` whose syndrome is 0: random data with the parity
    /// field set to the CRC of the rest.
    fn valid_frame(rng: &mut Lcg, bits: MessageBits) -> [u8; 14] {
        let mut msg = [0_u8; 14];
        let n = bits.bytes();
        for byte in &mut msg[..n - 3] {
            *byte = rng.next_byte();
        }
        let crc = modes_checksum(&msg, bits);
        let [_, a, b, c] = crc.to_be_bytes();
        msg[n - 3..n].copy_from_slice(&[a, b, c]);
        assert_eq!(modes_checksum(&msg, bits), 0);
        msg
    }

    fn flip(msg: &mut [u8; 14], bit: usize) {
        msg[bit / 8] ^= 0x80 >> (bit % 8);
    }

    fn frames(bits: MessageBits) -> Vec<[u8; 14]> {
        let mut rng = Lcg(0x5eed);
        let mut frames = Vec::new();
        if bits == MessageBits::Long {
            frames.push([
                0x8d, 0x48, 0x40, 0xd6, 0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0, 0x57, 0x60, 0x98,
            ]);
        }
        frames.extend((0..6).map(|_| valid_frame(&mut rng, bits)));
        frames
    }

    #[test]
    fn table_sizes() {
        let off = CrcTables::new(ErrorCorrection::Off);
        assert_eq!(off.short_table(), []);
        assert_eq!(off.long_table(), []);
        assert_eq!(off.correction(), ErrorCorrection::Off);

        assert_eq!(one_bit().short_table().len(), 51);
        assert_eq!(one_bit().long_table().len(), 107);
        assert_eq!(two_bit().short_table().len(), 1326);
        assert_eq!(two_bit().long_table().len(), 3831);
        assert_eq!(two_bit().correction(), ErrorCorrection::TwoBit);
    }

    #[test]
    fn tables_are_strictly_sorted_by_syndrome() {
        for tables in [one_bit(), two_bit()] {
            for table in [tables.short_table(), tables.long_table()] {
                assert!(table.windows(2).all(|w| w[0].syndrome < w[1].syndrome));
                assert!(table.iter().all(|entry| entry.syndrome != 0));
            }
        }
    }

    #[test]
    fn one_bit_entries_are_the_single_bit_syndromes() {
        let syndromes = single_bit_syndromes();
        for (bits, table) in [
            (MessageBits::Short, one_bit().short_table()),
            (MessageBits::Long, one_bit().long_table()),
        ] {
            let offset = 112 - bits.bytes() * 8;
            for entry in table {
                assert_eq!(entry.errors, 1);
                assert_eq!(entry.bit[1], -1);
                let bit = usize::try_from(entry.bit[0]).unwrap();
                assert!(bit >= 5);
                assert_eq!(entry.syndrome, syndromes[bit + offset]);
            }
        }
    }

    #[test]
    fn two_bit_tables_contain_the_one_bit_tables() {
        for (small, big) in [
            (one_bit().short_table(), two_bit().short_table()),
            (one_bit().long_table(), two_bit().long_table()),
        ] {
            let ones: Vec<_> = big.iter().filter(|entry| entry.errors == 1).collect();
            assert_eq!(ones.len(), small.len());
            assert!(ones.iter().zip(small).all(|(a, b)| *a == b));
        }
        assert_eq!(
            two_bit()
                .long_table()
                .iter()
                .filter(|entry| entry.errors == 2)
                .count(),
            3724
        );
        assert_eq!(
            two_bit()
                .short_table()
                .iter()
                .filter(|entry| entry.errors == 2)
                .count(),
            1275
        );
    }

    #[test]
    fn zero_syndrome_is_no_errors_in_every_mode() {
        for correction in [
            ErrorCorrection::Off,
            ErrorCorrection::OneBit,
            ErrorCorrection::TwoBit,
        ] {
            let tables = CrcTables::new(correction);
            for bits in [MessageBits::Short, MessageBits::Long] {
                assert_eq!(tables.diagnose(0, bits), Some(&NO_ERRORS));
            }
        }
    }

    #[test]
    fn off_diagnoses_nothing_but_zero() {
        let off = CrcTables::new(ErrorCorrection::Off);
        for bits in [MessageBits::Short, MessageBits::Long] {
            assert_eq!(off.diagnose(1, bits), None);
            assert_eq!(off.diagnose(0x0080_0000, bits), None);
        }
        let mut msg = valid_frame(&mut Lcg(7), MessageBits::Long);
        flip(&mut msg, 40);
        let syndrome = modes_checksum(&msg, MessageBits::Long);
        assert_eq!(off.diagnose(syndrome, MessageBits::Long), None);
    }

    #[test]
    fn absent_syndrome_is_none() {
        // No single-bit or two-bit error in a 112-bit message gives this.
        let syndrome = 0x00ff_ffff;
        assert!(
            one_bit()
                .long_table()
                .iter()
                .all(|e| e.syndrome != syndrome)
        );
        assert_eq!(one_bit().diagnose(syndrome, MessageBits::Long), None);
    }

    #[test]
    fn every_single_bit_error_is_diagnosed_and_fixed() {
        for tables in [one_bit(), two_bit()] {
            for bits in [MessageBits::Short, MessageBits::Long] {
                for original in frames(bits) {
                    for bit in 5..usize::try_from(bits.bits()).unwrap() {
                        let mut msg = original;
                        flip(&mut msg, bit);
                        let syndrome = modes_checksum(&msg, bits);
                        assert_ne!(syndrome, 0);

                        let info = tables
                            .diagnose(syndrome, bits)
                            .unwrap_or_else(|| panic!("bit {bit} of {bits:?} not diagnosed"));
                        assert_eq!(info.errors, 1);
                        assert_eq!(usize::try_from(info.bit[0]).unwrap(), bit);
                        assert_eq!(info.bit[1], -1);

                        fix_bit_errors(&mut msg, info);
                        assert_eq!(msg, original);
                        assert_eq!(modes_checksum(&msg, bits), 0);
                    }
                }
            }
        }
    }

    #[test]
    fn errors_in_the_df_field_are_not_in_the_tables() {
        for bits in [MessageBits::Short, MessageBits::Long] {
            let original = frames(bits)[1];
            for bit in 0..5 {
                let mut msg = original;
                flip(&mut msg, bit);
                let syndrome = modes_checksum(&msg, bits);
                let found = one_bit().diagnose(syndrome, bits);
                assert!(found.is_none_or(|info| info.bit[0] != i8::try_from(bit).unwrap()));
            }
        }
    }

    #[test]
    fn two_bit_errors_are_corrected_exactly_when_the_table_has_them() {
        let bits = MessageBits::Long;
        let original = frames(bits)[0];
        let mut corrected = 0;
        for first in 5..112 {
            for second in first + 1..112 {
                let mut msg = original;
                flip(&mut msg, first);
                flip(&mut msg, second);
                let syndrome = modes_checksum(&msg, bits);
                assert_ne!(syndrome, 0);
                if let Some(info) = two_bit().diagnose(syndrome, bits) {
                    assert_eq!(info.errors, 2);
                    assert_eq!(
                        info.bit,
                        [i8::try_from(first).unwrap(), i8::try_from(second).unwrap()]
                    );
                    fix_bit_errors(&mut msg, info);
                    assert_eq!(msg, original);
                    corrected += 1;
                }
            }
        }
        assert_eq!(corrected, 3724);
        assert_eq!(
            one_bit().diagnose(
                single_bit_syndromes()[40] ^ single_bit_syndromes()[41],
                bits
            ),
            None
        );
    }
}
