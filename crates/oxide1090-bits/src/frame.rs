// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.h (`modesMessageLenByType`, and the `msg + 4`
// ME/MB-field convention used throughout mode_s.c), which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2017 FlightAware, LLC
// Copyright (c) 2017 Oliver Jowett <oliver@mutability.co.uk>

//! Fixed layout facts about a Mode S frame: message length by downlink
//! format, and the position of the ME / MB field.

/// Length in bits of a short Mode S message.
const SHORT_MSG_BITS: u32 = 56;
/// Length in bits of a long Mode S message.
const LONG_MSG_BITS: u32 = 112;

/// The message length in bits for a downlink format (`modesMessageLenByType`).
///
/// All known DFs of 16 or greater are long and all known DFs of 15 or less
/// are short, so the most significant bit of the 5-bit DF gives the length.
#[must_use]
pub const fn modes_message_len_by_type(df: u32) -> u32 {
    if (df & 0x10) != 0 {
        LONG_MSG_BITS
    } else {
        SHORT_MSG_BITS
    }
}

/// The 56-bit ME (extended squitter) field of a long frame: bytes 4..11,
/// which C addresses as `msg + 4`.
#[inline]
#[must_use]
pub const fn me_field(msg: &[u8; 14]) -> &[u8; 7] {
    let [_, _, _, _, rest @ ..] = msg;
    let [me @ .., _, _, _] = rest;
    me
}

/// The 56-bit MB (Comm-B) field of a DF20/DF21 frame: the same bytes as
/// [`me_field`], under the name those downlink formats use.
#[inline]
#[must_use]
pub const fn mb_field(msg: &[u8; 14]) -> &[u8; 7] {
    me_field(msg)
}

#[cfg(test)]
mod tests {
    use super::{mb_field, me_field, modes_message_len_by_type};

    #[test]
    fn me_and_mb_are_bytes_4_to_11() {
        let msg: [u8; 14] = [
            0x00, 0x01, 0x02, 0x03, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x0A, 0x0B, 0x0C,
        ];
        assert_eq!(me_field(&msg), &[0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16]);
        assert_eq!(mb_field(&msg), me_field(&msg));
    }

    #[test]
    fn me_field_borrows_from_the_message() {
        let msg: [u8; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
        assert!(core::ptr::eq(me_field(&msg).as_ptr(), msg[4..].as_ptr()));
    }

    #[test]
    fn length_by_type_is_decided_by_the_top_df_bit() {
        for df in 0..32 {
            let expected = if df >= 16 { 112 } else { 56 };
            assert_eq!(modes_message_len_by_type(df), expected, "DF{df}");
        }
    }
}
