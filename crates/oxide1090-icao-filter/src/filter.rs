// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's icao_filter.c and icao_filter.h, which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// icao_filter.c: hashtable for ICAO addresses
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>
//
// This file is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// any later version.
//
// This file is distributed in the hope that it will be useful, but
// WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the GNU
// General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.

//! The two-generation ICAO address filter: tables, probing, growth, and expiry.

use oxide1090_conv::ConvUtil;
use oxide1090_log::{error, warn};

use crate::hash::addr_hash;

/// Marks an unused bucket (`EMPTY`). It is also a legal ICAO address value
/// (see [`IcaoFilter::add`] and [`IcaoFilter::test`]).
const EMPTY: u32 = 0xFFFF_FFFF;

/// Smallest table: `2^8` buckets (`MINBITS`).
const MIN_BITS: u32 = 8;

/// Largest table: `2^20` buckets (`MAXBITS`).
const MAX_BITS: u32 = 20;

/// Bucket counts above this log a notice when the table is resized to them.
const RESIZE_NOTICE_BUCKETS: u32 = 256_000;

/// Whether an address is in the filter. Returned by [`IcaoFilter::test`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Membership {
    /// The address is in the active or the previous generation.
    Present,
    /// The address is in neither generation.
    Absent,
}

/// Which of the two tables [`IcaoFilter::add`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Active {
    A,
    B,
}

/// The two-generation ICAO address filter (`icaoFilterInit` and friends).
///
/// The reference keeps this state in file-level static variables; here it is one
/// value, owned by the decode thread. See the crate documentation for the
/// generation semantics.
#[derive(Debug, Clone)]
pub struct IcaoFilter {
    bits: u32,
    buckets: u32,
    table_a: Vec<u32>,
    table_b: Vec<u32>,
    active: Active,
    /// Buckets written since the active table was last reset. Not the number
    /// of distinct addresses: see [`IcaoFilter::add`] for the one value that
    /// counts without being stored.
    occupied: u32,
}

impl Default for IcaoFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl IcaoFilter {
    /// An empty filter of `2^8` buckets per table with table A active
    /// (`icaoFilterInit`).
    #[must_use]
    pub fn new() -> Self {
        let (buckets, table_a, table_b) = fresh_tables(MIN_BITS);
        Self {
            bits: MIN_BITS,
            buckets,
            table_a,
            table_b,
            active: Active::A,
            occupied: 0,
        }
    }

    /// Adds `addr` to the active generation (`icaoFilterAdd`).
    ///
    /// Adding an address already in the active table changes nothing, even if
    /// it is also in the previous generation. When more than a third of the
    /// buckets are then occupied and the table is below `2^20` buckets, both
    /// tables are replaced by ones twice the size holding only the active
    /// generation's addresses: the previous generation is lost.
    ///
    /// `0xFFFF_FFFF` is the empty-bucket marker, so as in the reference it
    /// cannot be stored: adding it writes nothing, but still counts toward
    /// the occupancy that drives growth (and the growth that follows resets
    /// that count to the real number of stored addresses).
    ///
    /// If every bucket of the active table is taken (reachable only at
    /// `2^20` buckets, where growth stops) the address is dropped with an
    /// error log line, as in the reference.
    pub fn add(&mut self, addr: u32) {
        let start = addr_hash(addr, self.bits);
        let mask = self.buckets.wrapping_sub(1);
        let table = match self.active {
            Active::A => &mut self.table_a,
            Active::B => &mut self.table_b,
        };
        match insert(table, start, mask, addr) {
            Insert::Stored => self.occupied = self.occupied.saturating_add(1),
            Insert::Present => {}
            Insert::Full => {
                error!("ICAO hash table full, this shouldn't happen");
                return;
            }
        }

        if self.occupied > self.buckets / 3 && self.bits < MAX_BITS {
            self.resize(self.bits.saturating_add(1));
        }
    }

    /// Whether `addr` is in the active or the previous generation
    /// (`icaoFilterTest`); table A is checked first, then B.
    ///
    /// `0xFFFF_FFFF` always reports [`Membership::Present`]: the probe stops
    /// at the first empty bucket, whose marker equals that address. This is
    /// the reference's behaviour, kept so the two agree.
    #[must_use]
    pub fn test(&self, addr: u32) -> Membership {
        let start = addr_hash(addr, self.bits);
        let mask = self.buckets.wrapping_sub(1);
        if holds(&self.table_a, start, mask, addr) || holds(&self.table_b, start, mask, addr) {
            Membership::Present
        } else {
            Membership::Absent
        }
    }

    /// Ages the filter by one generation (`icaoFilterExpire`); call it
    /// periodically.
    ///
    /// If fewer than a ninth of the buckets were occupied and the table is
    /// above `2^8` buckets it first shrinks by one bit, keeping only the
    /// active generation. Then the previous generation is discarded and the
    /// active one becomes the previous.
    pub fn expire(&mut self) {
        if self.occupied < self.buckets / 9 && self.bits > MIN_BITS {
            self.resize(self.bits.saturating_sub(1));
        }
        self.occupied = 0;
        match self.active {
            Active::A => {
                self.table_b.fill(EMPTY);
                self.active = Active::B;
            }
            Active::B => {
                self.table_a.fill(EMPTY);
                self.active = Active::A;
            }
        }
    }

    /// Replaces both tables with empty ones of `2^bits` buckets and re-adds
    /// the old active table's addresses, in bucket order, to the new table A
    /// (`icaoFilterResize`).
    fn resize(&mut self, bits: u32) {
        let old_active = match self.active {
            Active::A => std::mem::take(&mut self.table_a),
            Active::B => std::mem::take(&mut self.table_b),
        };

        let (buckets, table_a, table_b) = fresh_tables(bits);
        self.bits = bits;
        self.buckets = buckets;
        self.table_a = table_a;
        self.table_b = table_b;

        if buckets > RESIZE_NOTICE_BUCKETS {
            warn!("icao_filter: changing size to {buckets}!");
        }

        // C re-adds through `icaoFilterAdd`, but the old table holds distinct
        // addresses and fewer of them than the new table's growth threshold
        // (growth fires just past a third of the old size, a shrink under a
        // ninth), so those adds can neither find a duplicate, fill the table,
        // nor trigger another resize: the probe alone reproduces them.
        let mut occupied = 0_u32;
        let mask = buckets.wrapping_sub(1);
        for addr in old_active {
            if addr != EMPTY {
                let start = addr_hash(addr, bits);
                if place(&mut self.table_a, start, mask, addr) {
                    occupied = occupied.saturating_add(1);
                }
            }
        }
        self.occupied = occupied;
        self.active = Active::A;
    }
}

/// `2^bits` and two tables of that many empty buckets.
fn fresh_tables(bits: u32) -> (u32, Vec<u32>, Vec<u32>) {
    let buckets = 1_u32.checked_shl(bits).unwrap_or(0);
    let len = index(buckets);
    (buckets, vec![EMPTY; len], vec![EMPTY; len])
}

/// `u32` -> `usize`, saturating. Slots are masked to the table length and
/// the table length fits `u32`, so saturation never happens; it only keeps
/// the helper total.
#[inline]
fn index(value: u32) -> usize {
    value.value_as::<usize>().unwrap_or(usize::MAX)
}

/// The linear-probe walk shared by `add` and `test`: from `start`, the first
/// bucket that is empty or already holds `addr`, or `None` if the walk comes
/// back to `start` without finding either (a full table that lacks `addr`).
#[inline]
fn probe(table: &[u32], start: u32, mask: u32, addr: u32) -> Option<u32> {
    let mut slot = start;
    loop {
        let bucket = *table.get(index(slot))?;
        if bucket == EMPTY || bucket == addr {
            return Some(slot);
        }
        slot = slot.wrapping_add(1) & mask;
        if slot == start {
            return None;
        }
    }
}

/// What [`insert`] did.
enum Insert {
    /// An empty bucket took the address.
    Stored,
    /// The address was already in the table.
    Present,
    /// Every bucket holds another address.
    Full,
}

/// [`probe`] and the write in one walk: stores `addr` in the first empty
/// bucket from `start`, unless a bucket already holds it.
fn insert(table: &mut [u32], start: u32, mask: u32, addr: u32) -> Insert {
    let mut slot = start;
    loop {
        let Some(bucket) = table.get_mut(index(slot)) else {
            return Insert::Full;
        };
        if *bucket == EMPTY {
            *bucket = addr;
            return Insert::Stored;
        }
        if *bucket == addr {
            return Insert::Present;
        }
        slot = slot.wrapping_add(1) & mask;
        if slot == start {
            return Insert::Full;
        }
    }
}

/// Stores `addr`, known to be absent, in the first empty bucket from
/// `start`; `false` only if there is none.
fn place(table: &mut [u32], start: u32, mask: u32, addr: u32) -> bool {
    let mut slot = start;
    loop {
        let Some(bucket) = table.get_mut(index(slot)) else {
            return false;
        };
        if *bucket == EMPTY {
            *bucket = addr;
            return true;
        }
        slot = slot.wrapping_add(1) & mask;
        if slot == start {
            return false;
        }
    }
}

/// Whether the probe for `addr` ends on a bucket that equals `addr`.
#[inline]
fn holds(table: &[u32], start: u32, mask: u32, addr: u32) -> bool {
    probe(table, start, mask, addr)
        .and_then(|slot| table.get(index(slot)))
        .is_some_and(|bucket| *bucket == addr)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::{EMPTY, IcaoFilter, Insert, MAX_BITS, MIN_BITS, Membership, insert, place, probe};
    use crate::hash::addr_hash;

    const PRESENT: Membership = Membership::Present;
    const ABSENT: Membership = Membership::Absent;

    /// Addresses `base, base + 1, ...` (never `0xFFFF_FFFF`).
    fn addrs(base: u32, count: u32) -> impl Iterator<Item = u32> {
        (0..count).map(move |i| base + i)
    }

    #[test]
    fn new_filter_is_empty_at_the_minimum_size() {
        let filter = IcaoFilter::new();
        assert_eq!(filter.bits, MIN_BITS);
        assert_eq!(filter.buckets, 256);
        assert_eq!(filter.table_a.len(), 256);
        assert_eq!(filter.table_b.len(), 256);
        assert_eq!(filter.occupied, 0);
        assert_eq!(filter.test(0x00ab_cdef), ABSENT);
        assert_eq!(filter.test(0), ABSENT);
        assert!(filter.table_a.iter().all(|&b| b == EMPTY));
    }

    #[test]
    fn added_address_is_present_and_a_neighbour_is_not() {
        let mut filter = IcaoFilter::new();
        filter.add(0x00ab_cdef);
        assert_eq!(filter.test(0x00ab_cdef), PRESENT);
        assert_eq!(filter.test(0x00ab_cdee), ABSENT);
        assert_eq!(filter.occupied, 1);
    }

    #[test]
    fn adding_twice_counts_once() {
        let mut filter = IcaoFilter::new();
        filter.add(0x0048_40d6);
        filter.add(0x0048_40d6);
        assert_eq!(filter.occupied, 1);
    }

    #[test]
    fn address_zero_is_a_normal_address() {
        let mut filter = IcaoFilter::new();
        assert_eq!(filter.test(0), ABSENT);
        filter.add(0);
        assert_eq!(filter.test(0), PRESENT);
        assert_eq!(filter.occupied, 1);
    }

    #[test]
    fn colliding_addresses_probe_linearly() {
        // Find two distinct addresses with the same first-probe slot.
        let mut seen = std::collections::HashMap::new();
        let (first, second) = (0_u32..)
            .find_map(|addr| {
                seen.insert(addr_hash(addr, MIN_BITS), addr)
                    .map(|earlier| (earlier, addr))
            })
            .unwrap();
        let slot = usize::try_from(addr_hash(first, MIN_BITS)).unwrap();

        let mut filter = IcaoFilter::new();
        filter.add(first);
        filter.add(second);
        assert_eq!(filter.table_a[slot], first);
        assert_eq!(filter.table_a[(slot + 1) % 256], second);
        assert_eq!(filter.test(first), PRESENT);
        assert_eq!(filter.test(second), PRESENT);
    }

    #[test]
    fn probe_wraps_around_the_end_of_the_table() {
        let table = [1, 2, 3, 4];
        // Full table: a missing address walks the whole ring and gives up.
        assert_eq!(probe(&table, 2, 3, 9), None);
        // A present one is found after wrapping past the end.
        assert_eq!(probe(&table, 3, 3, 2), Some(1));
        // The first empty bucket ends the walk, wrapping included.
        let table = [EMPTY, 2, 3, 4];
        assert_eq!(probe(&table, 3, 3, 9), Some(0));
    }

    #[test]
    fn insert_stores_in_the_first_empty_bucket_and_reports_what_it_did() {
        let mut table = [1, EMPTY, EMPTY, 4];
        assert!(matches!(insert(&mut table, 3, 3, 9), Insert::Stored));
        assert_eq!(table, [1, 9, EMPTY, 4]);
        assert!(matches!(insert(&mut table, 3, 3, 9), Insert::Present));
        assert_eq!(table, [1, 9, EMPTY, 4]);
        let mut full = [1, 2, 3, 4];
        assert!(matches!(insert(&mut full, 2, 3, 9), Insert::Full));
        assert_eq!(full, [1, 2, 3, 4]);
    }

    #[test]
    fn place_wraps_to_the_first_empty_bucket_and_fails_on_a_full_table() {
        let mut table = [EMPTY, 2, 3, 4];
        assert!(place(&mut table, 2, 3, 9));
        assert_eq!(table, [9, 2, 3, 4]);
        assert!(!place(&mut table, 2, 3, 8));
        assert_eq!(table, [9, 2, 3, 4]);
    }

    #[test]
    fn grows_on_the_86th_distinct_add() {
        // 256 buckets: grow when occupied > 256 / 3 = 85.
        let mut filter = IcaoFilter::new();
        for addr in addrs(0x0040_0000, 85) {
            filter.add(addr);
        }
        assert_eq!(filter.bits, 8);
        assert_eq!(filter.occupied, 85);

        filter.add(0x0040_0000 + 85);
        assert_eq!(filter.bits, 9);
        assert_eq!(filter.buckets, 512);
        assert_eq!(filter.table_a.len(), 512);
        assert_eq!(filter.table_b.len(), 512);
        assert_eq!(filter.occupied, 86);
        for addr in addrs(0x0040_0000, 86) {
            assert_eq!(filter.test(addr), PRESENT);
        }
    }

    #[test]
    fn repeated_adds_do_not_grow_the_table() {
        let mut filter = IcaoFilter::new();
        for _ in 0..1000 {
            filter.add(0x00ab_cdef);
        }
        assert_eq!(filter.bits, 8);
    }

    #[test]
    fn grown_table_is_laid_out_as_a_fresh_insert_would() {
        let mut filter = IcaoFilter::new();
        for addr in addrs(0x00a0_0000, 86) {
            filter.add(addr);
        }
        assert_eq!(filter.bits, 9);
        let stored: HashSet<u32> = filter
            .table_a
            .iter()
            .copied()
            .filter(|&b| b != EMPTY)
            .collect();
        assert_eq!(stored, addrs(0x00a0_0000, 86).collect());
        for &addr in &stored {
            // Reachable from its hash slot without crossing an empty bucket.
            let start = addr_hash(addr, 9);
            let found = probe(&filter.table_a, start, 511, addr).unwrap();
            assert_eq!(filter.table_a[usize::try_from(found).unwrap()], addr);
        }
    }

    #[test]
    fn grow_stops_at_the_maximum_size() {
        let mut filter = IcaoFilter::new();
        for addr in addrs(0x0010_0000, 200_000) {
            filter.add(addr);
        }
        assert_eq!(filter.bits, MAX_BITS);
        assert_eq!(filter.buckets, 1 << 20);
        for addr in addrs(0x0010_0000, 200_000) {
            assert_eq!(filter.test(addr), PRESENT);
        }
        assert_eq!(filter.test(0x0010_0000 + 200_000), ABSENT);
    }

    #[test]
    fn shrinks_at_expire_when_under_a_ninth_occupied() {
        // 512 buckets: shrink when occupied < 512 / 9 = 56.
        let mut filter = IcaoFilter::new();
        for addr in addrs(0x0040_0000, 86) {
            filter.add(addr);
        }
        assert_eq!(filter.bits, 9);
        filter.expire(); // 86 occupied: no shrink.
        assert_eq!(filter.bits, 9);
        assert_eq!(filter.occupied, 0);

        for addr in addrs(0x0050_0000, 56) {
            filter.add(addr);
        }
        filter.expire(); // 56 occupied: not under 56, no shrink.
        assert_eq!(filter.bits, 9);

        for addr in addrs(0x0060_0000, 55) {
            filter.add(addr);
        }
        filter.expire(); // 55 occupied: shrink.
        assert_eq!(filter.bits, 8);
        assert_eq!(filter.buckets, 256);
        assert_eq!(filter.table_a.len(), 256);
        assert_eq!(filter.table_b.len(), 256);
    }

    #[test]
    fn shrink_keeps_the_generation_that_was_active_and_drops_the_older() {
        let mut filter = IcaoFilter::new();
        for addr in addrs(0x0040_0000, 86) {
            filter.add(addr);
        }
        filter.expire(); // The 86 become the previous generation, at 9 bits.
        filter.add(0x0070_0001);
        filter.expire(); // 1 occupied: shrink to 8 bits, keep 0x70_0001 only.
        assert_eq!(filter.bits, 8);
        assert_eq!(filter.test(0x0070_0001), PRESENT);
        assert_eq!(filter.test(0x0040_0000), ABSENT);

        filter.expire();
        assert_eq!(filter.test(0x0070_0001), ABSENT);
    }

    #[test]
    fn never_shrinks_below_the_minimum_size() {
        let mut filter = IcaoFilter::new();
        for _ in 0..5 {
            filter.expire();
        }
        assert_eq!(filter.bits, MIN_BITS);
    }

    #[test]
    fn address_lives_for_two_expire_calls() {
        let mut filter = IcaoFilter::new();
        filter.add(0x00ab_cdef);
        assert_eq!(filter.test(0x00ab_cdef), PRESENT);
        filter.expire();
        assert_eq!(filter.test(0x00ab_cdef), PRESENT);
        filter.expire();
        assert_eq!(filter.test(0x00ab_cdef), ABSENT);
    }

    #[test]
    fn re_adding_after_one_expire_extends_the_lifetime() {
        let mut filter = IcaoFilter::new();
        filter.add(0x00ab_cdef);
        filter.expire();
        filter.add(0x00ab_cdef);
        assert_eq!(filter.occupied, 1);
        filter.expire();
        assert_eq!(filter.test(0x00ab_cdef), PRESENT);
        filter.expire();
        assert_eq!(filter.test(0x00ab_cdef), ABSENT);
    }

    #[test]
    fn expire_alternates_the_active_table() {
        let mut filter = IcaoFilter::new();
        filter.add(0x0000_0001);
        assert!(filter.table_a.contains(&1));
        filter.expire();
        filter.add(0x0000_0002);
        assert!(filter.table_a.contains(&1));
        assert!(filter.table_b.contains(&2));
        filter.expire();
        assert!(!filter.table_a.contains(&1));
        assert!(filter.table_b.contains(&2));
    }

    #[test]
    fn a_resize_drops_the_inactive_generation() {
        let mut filter = IcaoFilter::new();
        filter.add(0x00ab_cdef);
        filter.expire();
        assert_eq!(filter.test(0x00ab_cdef), PRESENT);

        for addr in addrs(0x0040_0000, 86) {
            filter.add(addr);
        }
        assert_eq!(filter.bits, 9);
        assert_eq!(filter.test(0x00ab_cdef), ABSENT);
        assert_eq!(filter.test(0x0040_0000), PRESENT);
    }

    #[test]
    fn highest_address_always_tests_present() {
        let mut filter = IcaoFilter::new();
        assert_eq!(filter.test(EMPTY), PRESENT);
        filter.expire();
        assert_eq!(filter.test(EMPTY), PRESENT);
    }

    #[test]
    fn adding_the_highest_address_stores_nothing_but_counts() {
        let mut filter = IcaoFilter::new();
        filter.add(EMPTY);
        filter.add(EMPTY);
        assert_eq!(filter.occupied, 2);
        assert!(filter.table_a.iter().all(|&b| b == EMPTY));
    }

    #[test]
    fn phantom_count_of_the_highest_address_triggers_growth() {
        let mut filter = IcaoFilter::new();
        filter.add(0x00ab_cdef);
        for _ in 0..85 {
            filter.add(EMPTY);
        }
        assert_eq!(filter.bits, 9);
        // The resize reset the count to the one stored address.
        assert_eq!(filter.occupied, 1);
        assert_eq!(filter.test(0x00ab_cdef), PRESENT);
    }

    #[test]
    fn addresses_next_to_the_highest_behave_normally() {
        let mut filter = IcaoFilter::new();
        assert_eq!(filter.test(0xFFFF_FFFE), ABSENT);
        assert_eq!(filter.test(0xFFFF_FFFD), ABSENT);
        filter.add(0xFFFF_FFFE);
        assert_eq!(filter.test(0xFFFF_FFFE), PRESENT);
        assert_eq!(filter.test(0xFFFF_FFFD), ABSENT);
        assert_eq!(filter.occupied, 1);
        filter.add(0xFFFF_FFFD);
        assert_eq!(filter.test(0xFFFF_FFFD), PRESENT);
        assert_eq!(filter.occupied, 2);
        filter.expire();
        filter.expire();
        assert_eq!(filter.test(0xFFFF_FFFE), ABSENT);
    }

    #[test]
    fn addresses_next_to_the_highest_survive_a_resize() {
        let mut filter = IcaoFilter::new();
        for addr in 0xFFFF_FFA0..=0xFFFF_FFFE {
            filter.add(addr);
        }
        assert_eq!(filter.bits, 9);
        for addr in 0xFFFF_FFA0..=0xFFFF_FFFE {
            assert_eq!(filter.test(addr), PRESENT);
        }
    }

    /// The C semantics without tables: a set per generation plus the
    /// reference's occupancy counter and size, tracking only what the
    /// thresholds read.
    #[derive(Default)]
    struct Model {
        active: HashSet<u32>,
        previous: HashSet<u32>,
        bits: u32,
        occupied: u32,
    }

    impl Model {
        fn new() -> Self {
            Self {
                bits: MIN_BITS,
                ..Self::default()
            }
        }

        fn add(&mut self, addr: u32) {
            if addr == EMPTY || self.active.insert(addr) {
                self.occupied += 1;
            }
            if self.occupied > (1 << self.bits) / 3 && self.bits < MAX_BITS {
                self.resize(self.bits + 1);
            }
        }

        fn resize(&mut self, bits: u32) {
            self.bits = bits;
            self.previous.clear();
            self.occupied = u32::try_from(self.active.len()).unwrap();
        }

        fn expire(&mut self) {
            if self.occupied < (1 << self.bits) / 9 && self.bits > MIN_BITS {
                self.resize(self.bits - 1);
            }
            self.occupied = 0;
            self.previous = std::mem::take(&mut self.active);
        }

        fn test(&self, addr: u32) -> Membership {
            if addr == EMPTY || self.active.contains(&addr) || self.previous.contains(&addr) {
                PRESENT
            } else {
                ABSENT
            }
        }
    }

    struct XorShift(u64);

    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, limit: u32) -> u32 {
            u32::try_from(self.next() % u64::from(limit)).unwrap()
        }
    }

    #[test]
    fn matches_the_two_generation_model_over_random_operations() {
        // Phases alternate dense bursts (growth), sparse stretches (shrink),
        // and a narrow address range (duplicates), with the ends of the
        // address space mixed in.
        let mut rng = XorShift(0x9e37_79b9_7f4a_7c15);
        let mut filter = IcaoFilter::new();
        let mut model = Model::new();
        let mut max_bits = MIN_BITS;
        let mut shrank = false;

        for phase in 0..60_u32 {
            let (range, add_count, expire_count) = match phase % 3 {
                0 => (1 << 24, 400, 1),
                1 => (1 << 24, 10, 3),
                _ => (200, 150, 1),
            };
            for _ in 0..add_count {
                let addr = match rng.below(50) {
                    0 => EMPTY,
                    1 => EMPTY - 1 - rng.below(4),
                    _ => rng.below(range),
                };
                filter.add(addr);
                model.add(addr);
                assert_eq!(filter.bits, model.bits);
                assert_eq!(filter.occupied, model.occupied);
                max_bits = max_bits.max(filter.bits);

                let probe_addr = if rng.below(2) == 0 {
                    addr
                } else {
                    rng.below(range)
                };
                assert_eq!(filter.test(probe_addr), model.test(probe_addr));
            }
            for _ in 0..expire_count {
                let before = filter.bits;
                filter.expire();
                model.expire();
                shrank |= filter.bits < before;
                assert_eq!(filter.bits, model.bits);
                assert_eq!(filter.occupied, 0);
            }
            for _ in 0..300 {
                let addr = rng.below(range);
                assert_eq!(filter.test(addr), model.test(addr));
            }
            for &addr in model.active.iter().chain(&model.previous) {
                assert_eq!(filter.test(addr), PRESENT);
            }
        }
        assert!(max_bits > MIN_BITS, "the run never grew the table");
        assert!(shrank, "the run never shrank the table");
    }
}
