// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The lookup from a syndrome to its position in a sorted error table.

use oxide1090_conv::ValueFrom as _;

use crate::error_info::ErrorInfo;

/// Fibonacci hashing multiplier (2^32 / the golden ratio).
const HASH_MULTIPLIER: u32 = 0x9E37_79B1;

/// One slot of a [`SyndromeIndex`]; `syndrome` 0 marks it empty (no table
/// entry has syndrome 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    syndrome: u32,
    index: u32,
}

/// An open-addressing hash from syndrome to position in a sorted table.
///
/// `bsearch` over a sorted table costs one data-dependent step per halving
/// (7 for the 107-entry one-bit table, 12 for the 3,831-entry two-bit one),
/// where this reads one slot in the common case. The slot count is a power
/// of two of at least twice the entries, so there is always an empty slot
/// and probing terminates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SyndromeIndex {
    slots: Vec<Slot>,
    shift: u32,
}

impl SyndromeIndex {
    pub(crate) fn new(table: &[ErrorInfo]) -> Self {
        let size = table.len().saturating_mul(2).next_power_of_two().max(2);
        let mut index = Self {
            slots: vec![
                Slot {
                    syndrome: 0,
                    index: 0
                };
                size
            ],
            shift: 32 - size.trailing_zeros(),
        };
        let mask = size - 1;
        for (position, entry) in table.iter().enumerate() {
            let mut slot = index.home(entry.syndrome);
            while index
                .slots
                .get(slot)
                .is_some_and(|candidate| candidate.syndrome != 0)
            {
                slot = (slot + 1) & mask;
            }
            if let Some(empty) = index.slots.get_mut(slot) {
                *empty = Slot {
                    syndrome: entry.syndrome,
                    index: u32::try_from(position).unwrap_or(u32::MAX),
                };
            }
        }
        index
    }

    /// The slot a syndrome hashes to.
    #[inline]
    fn home(&self, syndrome: u32) -> usize {
        usize::value_from(syndrome.wrapping_mul(HASH_MULTIPLIER) >> self.shift).unwrap_or(0)
    }

    /// The position of `syndrome` in the table this index was built from.
    #[inline]
    pub(crate) fn find(&self, syndrome: u32) -> Option<usize> {
        let mask = self.slots.len().wrapping_sub(1);
        let mut slot = self.home(syndrome);
        loop {
            let candidate = self.slots.get(slot)?;
            if candidate.syndrome == syndrome {
                return usize::value_from(candidate.index).ok();
            }
            if candidate.syndrome == 0 {
                return None;
            }
            slot = (slot + 1) & mask;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SyndromeIndex;
    use crate::tables::{CrcTables, ErrorCorrection};

    fn tables() -> [CrcTables; 2] {
        [
            CrcTables::new(ErrorCorrection::OneBit),
            CrcTables::new(ErrorCorrection::TwoBit),
        ]
    }

    #[test]
    fn every_table_entry_is_found_at_its_position() {
        for tables in tables() {
            for table in [tables.short_table(), tables.long_table()] {
                let index = SyndromeIndex::new(table);
                for (position, entry) in table.iter().enumerate() {
                    assert_eq!(index.find(entry.syndrome), Some(position));
                }
            }
        }
    }

    #[test]
    fn find_agrees_with_a_binary_search_over_every_nearby_syndrome() {
        for tables in tables() {
            for table in [tables.short_table(), tables.long_table()] {
                let index = SyndromeIndex::new(table);
                let mut probes: Vec<u32> = vec![1, 2, 0x00ff_ffff, 0x0100_0000, u32::MAX];
                for entry in table {
                    probes.extend([entry.syndrome - 1, entry.syndrome, entry.syndrome + 1]);
                }
                for syndrome in probes.into_iter().filter(|&s| s != 0) {
                    let expected = table
                        .binary_search_by_key(&syndrome, |entry| entry.syndrome)
                        .ok();
                    assert_eq!(index.find(syndrome), expected);
                }
            }
        }
    }

    #[test]
    fn an_empty_table_finds_nothing() {
        let index = SyndromeIndex::new(&[]);
        for syndrome in [1, 2, 0x00ff_ffff, u32::MAX] {
            assert_eq!(index.find(syndrome), None);
        }
    }
}
