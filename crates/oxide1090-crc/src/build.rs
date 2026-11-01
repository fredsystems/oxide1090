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

//! Construction of the syndrome tables: the port of `prepareSubtable`,
//! `flagCollisions`, and `prepareErrorTable`.

use crate::checksum::MessageBits;
use crate::error_info::{ErrorInfo, MAX_BIT_ERRORS};

/// The first bits of a message are its 5-bit downlink format; errors are
/// never introduced there.
const DF_BITS: usize = 5;

/// One bit that may be in error, and the syndrome that bit alone produces in
/// the message being built (C's `single_bit_syndrome[i + offset]`).
type Candidate = (i8, u32);

/// The bits eligible for errors in a message of length `bits`, in ascending
/// bit order: bit `DF_BITS` up to the end of the message.
///
/// C indexes the 112-bit syndrome table at `i + 112 - bits`, so a short
/// message uses the tail of that table. Passing the candidates as a slice,
/// consumed from the front, replaces C's `startbit` / `endbit` pair.
fn candidates(syndromes: &[u32; 112], bits: MessageBits) -> Vec<Candidate> {
    let offset = 112 - bits.bytes() * 8;
    (0..i8::MAX)
        .zip(syndromes.iter().skip(offset).copied())
        .skip(DF_BITS)
        .collect()
}

/// Recursively appends error syndromes to `table` (`prepareSubtable`).
///
/// Entries are appended depth-first: each candidate bit in ascending order,
/// immediately followed by every entry extending it with a later bit.
///
/// - `candidates`: the bits still available to introduce errors into;
/// - `base`: the entry to start from (the previous level's entry);
/// - `error_bit`: how many error bits `base` already has;
/// - `max_errors`: the maximum total error bits to set.
fn prepare_subtable(
    table: &mut Vec<ErrorInfo>,
    candidates: &[Candidate],
    base: ErrorInfo,
    error_bit: u8,
    max_errors: u8,
) {
    if error_bit >= max_errors {
        return;
    }

    let mut rest = candidates;
    while let Some((&(bit, syndrome), tail)) = rest.split_first() {
        let mut entry = base;
        entry.syndrome ^= syndrome;
        entry.errors = error_bit + 1;
        if let Some(slot) = entry.bit.get_mut(usize::from(error_bit)) {
            *slot = bit;
        }
        table.push(entry);
        prepare_subtable(table, tail, entry, error_bit + 1, max_errors);
        rest = tail;
    }
}

/// Flags every table entry whose syndrome is also produced by a pattern of
/// `first_error..=last_error` error bits (`flagCollisions`), returning how
/// many entries it newly flagged.
///
/// C marks an entry by setting its `errors` to `-1`; here `flagged` runs
/// parallel to `table`. `error_bit` is the number of error bits in
/// `base_syndrome` plus the bit about to be added.
fn flag_collisions(
    table: &[ErrorInfo],
    flagged: &mut [bool],
    candidates: &[Candidate],
    base_syndrome: u32,
    error_bit: u8,
    first_error: u8,
    last_error: u8,
) -> usize {
    if error_bit > last_error {
        return 0;
    }

    let mut count = 0;
    let mut rest = candidates;
    while let Some((&(_, single), tail)) = rest.split_first() {
        let syndrome = base_syndrome ^ single;

        if error_bit >= first_error
            && let Ok(index) = table.binary_search_by_key(&syndrome, |entry| entry.syndrome)
            && let Some(flag) = flagged.get_mut(index)
            && !*flag
        {
            *flag = true;
            count += 1;
        }

        count += flag_collisions(
            table,
            flagged,
            tail,
            syndrome,
            error_bit + 1,
            first_error,
            last_error,
        );
        rest = tail;
    }
    count
}

/// Builds the error table for messages of length `bits` that corrects up to
/// `max_correct` bit errors while detecting (and so excluding) patterns of up
/// to `max_detect` (`prepareErrorTable`).
///
/// The result is sorted ascending by syndrome with every syndrome unique.
pub(crate) fn prepare_error_table(
    syndromes: &[u32; 112],
    bits: MessageBits,
    max_correct: u8,
    max_detect: u8,
) -> Vec<ErrorInfo> {
    if max_correct == 0 {
        return Vec::new();
    }

    let candidates = candidates(syndromes, bits);
    let base = ErrorInfo {
        syndrome: 0,
        errors: 0,
        bit: [-1; MAX_BIT_ERRORS],
    };

    let mut table = Vec::new();
    prepare_subtable(&mut table, &candidates, base, 0, max_correct);

    // C uses a non-stable `qsort`; that is immaterial, because every
    // syndrome that occurs more than once is dropped below.
    table.sort_unstable_by_key(|entry| entry.syndrome);

    // Ambiguous cases, where more than one error pattern produces a syndrome:
    // skip every entry of an equal-syndrome run, keeping only singletons.
    let mut table: Vec<ErrorInfo> = table
        .chunk_by(|a, b| a.syndrome == b.syndrome)
        .filter_map(|run| match run {
            [only] => Some(*only),
            _ => None,
        })
        .collect();

    // Flag collisions we want to detect but not correct.
    if max_detect > max_correct {
        let mut flagged = vec![false; table.len()];
        let count = flag_collisions(
            &table,
            &mut flagged,
            &candidates,
            0,
            1,
            max_correct + 1,
            max_detect,
        );
        if count > 0 {
            table = table
                .into_iter()
                .zip(flagged)
                .filter_map(|(entry, flag)| (!flag).then_some(entry))
                .collect();
        }
    }

    table
}
