// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Debug categories mirroring readsb's `--debug` letters
//! (`parse_opt`'s `OptDebug` case in `readsb.c` at the parity commit,
//! which toggles the `Modes.debug_*` fields declared in `readsb.h`).
//!
//! readsb has no `MODES_DEBUG_*` preprocessor constants at the parity
//! commit: each `--debug` letter sets one `int8_t Modes.debug_*` struct
//! field directly. Each [`Category`] variant is named after that field
//! (dropping the `debug_` prefix and converting to `PascalCase`), which is
//! the closest equivalent this reference actually has to a named constant.
//! The `--debug v` letter sets `Modes.verbose`, not a `debug_*` field, so
//! it has no [`Category`] counterpart -- `oxide1090-log`'s verbosity is
//! controlled by [`crate::Level`] instead.
//!
//! readsb's `--devel` option also flips several `debug_*` fields
//! (`debug_serial`, `debug_flush`, `debug_provoke_segfault`,
//! `debug_lastStatus`, `debug_gps`, `debug_planefinder`, `debug_zstd`) via
//! its own comma-separated token grammar, not single letters. Wiring that
//! grammar is out of scope here (a later task); [`Category::DevelDebug`]
//! reserves one bit so that task can gate its output through this crate
//! without adding a new bitmask field.

/// One readsb `--debug` category, or the reserved `--devel` debug group.
///
/// Each variant owns one bit of the debug-category bitmask (see
/// [`Category::bit`]); [`crate::init`] / [`crate::enable_category`] enable
/// them, and [`crate::debug_cat`] emits only when the named category's bit
/// is set, regardless of the active [`crate::Level`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// `n`: `Modes.debug_net`.
    Net,
    /// `N`: `Modes.debug_nextra`.
    Nextra,
    /// `P`: `Modes.debug_cpr`.
    Cpr,
    /// `R`: `Modes.debug_receiver`.
    Receiver,
    /// `S`: `Modes.debug_speed_check`.
    SpeedCheck,
    /// `G`: `Modes.debug_garbage`.
    Garbage,
    /// `t`: `Modes.debug_traceAlloc`.
    TraceAlloc,
    /// `T`: `Modes.debug_traceCount`.
    TraceCount,
    /// `K`: `Modes.debug_sampleCounter`.
    SampleCounter,
    /// `O`: `Modes.debug_rough_receiver_location`.
    RoughReceiverLocation,
    /// `U`: `Modes.debug_dbJson`.
    DbJson,
    /// `A`: `Modes.debug_ACAS`.
    Acas,
    /// `a`: `Modes.debug_api`.
    Api,
    /// `C`: `Modes.debug_recent`.
    Recent,
    /// `s`: `Modes.debug_squawk`.
    Squawk,
    /// `p`: `Modes.debug_ping`.
    Ping,
    /// `c`: `Modes.debug_callsign`.
    Callsign,
    /// `g`: `Modes.debug_nogps`.
    NoGps,
    /// `u`: `Modes.debug_uuid`.
    Uuid,
    /// `b`: `Modes.debug_bogus`. (readsb also sets `Modes.decode_all` for
    /// this letter; that side effect belongs to the CLI-wiring task, not
    /// this crate.)
    Bogus,
    /// `m`: `Modes.debug_maxRange`.
    MaxRange,
    /// `r`: `Modes.debug_removeStaleDuration`.
    RemoveStaleDuration,
    /// `X`: `Modes.debug_receiverRangeLimit`.
    ReceiverRangeLimit,
    /// `Y`: `Modes.debug_yeet`.
    Yeet,
    /// `7`: `Modes.debug_7700`.
    Flight7700,
    /// `D`: `Modes.debug_send_uuid`.
    SendUuid,
    /// `d`: `Modes.debug_no_discard`.
    NoDiscard,
    /// `y`: `Modes.debug_position_timing`.
    PositionTiming,
    /// Reserved group bit for `--devel` debug toggles (not wired yet; see
    /// the module documentation).
    DevelDebug,
}

impl Category {
    /// Maps a `--debug` letter to its [`Category`], or `None` for a
    /// letter readsb does not recognise (readsb's `OptDebug` handler
    /// reports `"Unknown debugging flag: %c\n"` for those and otherwise
    /// ignores them) or for `'v'` (sets `Modes.verbose`, not a category).
    #[must_use]
    pub const fn from_debug_letter(letter: char) -> Option<Self> {
        match letter {
            'n' => Some(Self::Net),
            'N' => Some(Self::Nextra),
            'P' => Some(Self::Cpr),
            'R' => Some(Self::Receiver),
            'S' => Some(Self::SpeedCheck),
            'G' => Some(Self::Garbage),
            't' => Some(Self::TraceAlloc),
            'T' => Some(Self::TraceCount),
            'K' => Some(Self::SampleCounter),
            'O' => Some(Self::RoughReceiverLocation),
            'U' => Some(Self::DbJson),
            'A' => Some(Self::Acas),
            'a' => Some(Self::Api),
            'C' => Some(Self::Recent),
            's' => Some(Self::Squawk),
            'p' => Some(Self::Ping),
            'c' => Some(Self::Callsign),
            'g' => Some(Self::NoGps),
            'u' => Some(Self::Uuid),
            'b' => Some(Self::Bogus),
            'm' => Some(Self::MaxRange),
            'r' => Some(Self::RemoveStaleDuration),
            'X' => Some(Self::ReceiverRangeLimit),
            'Y' => Some(Self::Yeet),
            '7' => Some(Self::Flight7700),
            'D' => Some(Self::SendUuid),
            'd' => Some(Self::NoDiscard),
            'y' => Some(Self::PositionTiming),
            _ => None,
        }
    }

    /// This category's bit in the `u64` category bitmask. Explicit
    /// literals rather than a shift on the enum discriminant, so no `as`
    /// cast is needed (`as_conversions` is denied workspace-wide).
    #[must_use]
    pub(crate) const fn bit(self) -> u64 {
        match self {
            Self::Net => 1,
            Self::Nextra => 1 << 1,
            Self::Cpr => 1 << 2,
            Self::Receiver => 1 << 3,
            Self::SpeedCheck => 1 << 4,
            Self::Garbage => 1 << 5,
            Self::TraceAlloc => 1 << 6,
            Self::TraceCount => 1 << 7,
            Self::SampleCounter => 1 << 8,
            Self::RoughReceiverLocation => 1 << 9,
            Self::DbJson => 1 << 10,
            Self::Acas => 1 << 11,
            Self::Api => 1 << 12,
            Self::Recent => 1 << 13,
            Self::Squawk => 1 << 14,
            Self::Ping => 1 << 15,
            Self::Callsign => 1 << 16,
            Self::NoGps => 1 << 17,
            Self::Uuid => 1 << 18,
            Self::Bogus => 1 << 19,
            Self::MaxRange => 1 << 20,
            Self::RemoveStaleDuration => 1 << 21,
            Self::ReceiverRangeLimit => 1 << 22,
            Self::Yeet => 1 << 23,
            Self::Flight7700 => 1 << 24,
            Self::SendUuid => 1 << 25,
            Self::NoDiscard => 1 << 26,
            Self::PositionTiming => 1 << 27,
            Self::DevelDebug => 1 << 28,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Category;

    const ALL: &[Category] = &[
        Category::Net,
        Category::Nextra,
        Category::Cpr,
        Category::Receiver,
        Category::SpeedCheck,
        Category::Garbage,
        Category::TraceAlloc,
        Category::TraceCount,
        Category::SampleCounter,
        Category::RoughReceiverLocation,
        Category::DbJson,
        Category::Acas,
        Category::Api,
        Category::Recent,
        Category::Squawk,
        Category::Ping,
        Category::Callsign,
        Category::NoGps,
        Category::Uuid,
        Category::Bogus,
        Category::MaxRange,
        Category::RemoveStaleDuration,
        Category::ReceiverRangeLimit,
        Category::Yeet,
        Category::Flight7700,
        Category::SendUuid,
        Category::NoDiscard,
        Category::PositionTiming,
        Category::DevelDebug,
    ];

    const LETTERS: &[char] = &[
        'n', 'N', 'P', 'R', 'S', 'G', 't', 'T', 'K', 'O', 'U', 'A', 'a', 'C', 's', 'p', 'c', 'g',
        'u', 'b', 'm', 'r', 'X', 'Y', '7', 'D', 'd', 'y',
    ];

    #[test]
    fn every_readsb_debug_letter_maps_to_a_category() {
        for &letter in LETTERS {
            assert!(
                Category::from_debug_letter(letter).is_some(),
                "letter {letter:?} should map to a category"
            );
        }
    }

    #[test]
    fn verbose_letter_and_unknown_letters_map_to_none() {
        assert_eq!(Category::from_debug_letter('v'), None);
        assert_eq!(Category::from_debug_letter('z'), None);
        assert_eq!(Category::from_debug_letter('!'), None);
    }

    #[test]
    fn every_category_bit_is_unique_and_fits_in_u64() {
        let mut seen = 0_u64;
        for &category in ALL {
            let bit = category.bit();
            assert_eq!(
                bit & seen,
                0,
                "{category:?} bit collides with an earlier one"
            );
            assert_eq!(bit.count_ones(), 1, "{category:?} bit is not a single bit");
            seen |= bit;
        }
    }

    #[test]
    fn devel_debug_has_no_debug_letter() {
        for &letter in LETTERS {
            assert_ne!(
                Category::from_debug_letter(letter),
                Some(Category::DevelDebug)
            );
        }
    }
}
