// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Parser for POSIX `TZ` strings: `std offset [dst [offset]
//! [,start[/time],end[/time]]]`, as used both for a `TZ` value with no
//! backing `TZif` file and for a `TZif` footer (RFC 8536 §3.3).
//!
//! Parsing runs over a `Peekable<Chars>` (iterator-based, never indexed),
//! consistent with `clippy::indexing_slicing` being denied; `crate::tzif`
//! uses a byte cursor instead because it parses a binary format where
//! indices into a separate designations block are unavoidable.
//!
//! ## The offset sign convention
//!
//! A POSIX `TZ` offset is written as *hours west of UT* when unsigned
//! (`EST5EDT` means EST is UTC-5): the literal signed value as written
//! (treating an absent sign as positive) is the negation of the UT
//! offset this crate stores (`utc_offset_seconds`, "seconds to add to
//! UT", matching `TZif`'s `utoff` and `struct tm`'s `tm_gmtoff`). This
//! module always negates the parsed literal once, at the point each
//! offset is stored.
//!
//! ## The default DST rule
//!
//! When a `dst` name/offset is given with no `,start,end` rule at all,
//! glibc historically looked for `/usr/share/zoneinfo/posixrules`
//! (`time/tzset.c`'s `__tzfile_default`); that file was removed from
//! tzdata distributions some years ago, so in practice glibc falls
//! through to `__tzset_parse_tz`'s hardcoded default, which its own
//! comment attributes to current U.S. law (the Energy Policy Act of
//! 2005): `M3.2.0` (second Sunday in March) to `M11.1.0` (first Sunday
//! in November), both at the default time of 02:00:00 local. This module
//! applies that same default.

use std::iter::Peekable;
use std::str::Chars;

use oxide1090_conv::ConvUtil as _;

use crate::civil;
use crate::error::TzError;

/// A parsed POSIX `TZ` string: standard time, and optionally daylight
/// saving time with the rule that switches between them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PosixRule {
    pub(crate) std_name: String,
    pub(crate) std_offset_seconds: i32,
    pub(crate) dst: Option<DstRule>,
}

/// The daylight-saving half of a [`PosixRule`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DstRule {
    pub(crate) name: String,
    pub(crate) offset_seconds: i32,
    pub(crate) start: TransitionRule,
    pub(crate) end: TransitionRule,
}

/// When, within a year, a standard <-> daylight transition occurs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TransitionRule {
    date: TransitionDate,
    /// Seconds after local midnight (may be negative or exceed 24h,
    /// per the `TZif` version 3 extension to POSIX).
    time_seconds: i64,
}

/// The date half of a [`TransitionRule`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum TransitionDate {
    /// `Jn`: day `n` (`1..=365`) of the year, never counting
    /// February 29 (so day 60 is always March 1).
    JulianNoLeap(i64),
    /// `n`: day `n` (`0..=365`) of the year, counting February 29 in
    /// leap years.
    DayOfYear(i64),
    /// `Mm.w.d`: weekday `d` (`0` = Sunday) of week `w` (`1..=5`, `5`
    /// meaning "last") of month `m` (`1..=12`).
    MonthWeekDay { month: i64, week: i64, day: i64 },
}

impl PosixRule {
    /// The UT offset and abbreviation in effect at `unix_seconds`.
    pub(crate) fn resolve(&self, unix_seconds: i64) -> (i32, &str) {
        let Some(dst) = &self.dst else {
            return (self.std_offset_seconds, self.std_name.as_str());
        };

        // glibc picks the rule year from the instant's *UTC* calendar
        // year (see `__tz_convert`, which computes `__tz_compute` from
        // the UTC-only `struct tm`), not its local year; matched here
        // for byte-exact agreement at year boundaries.
        let (year, _month, _day) = civil::civil_from_days(unix_seconds.div_euclid(86_400));
        let start = dst.start.instant_for_year(year, self.std_offset_seconds);
        let end = dst.end.instant_for_year(year, dst.offset_seconds);

        let is_dst = if start > end {
            // Southern-hemisphere style: DST wraps across the new year.
            unix_seconds < end || unix_seconds >= start
        } else {
            unix_seconds >= start && unix_seconds < end
        };

        if is_dst {
            (dst.offset_seconds, dst.name.as_str())
        } else {
            (self.std_offset_seconds, self.std_name.as_str())
        }
    }
}

impl TransitionRule {
    /// The UTC instant `self` occurs at in `year`, given the UT offset
    /// in effect immediately before the transition (POSIX: the time
    /// field is read "in the local time currently in effect").
    fn instant_for_year(&self, year: i64, offset_in_effect_seconds: i32) -> i64 {
        let date_days = match self.date {
            TransitionDate::JulianNoLeap(n) => {
                let base = civil::days_from_civil(year, 1, 1);
                let leap_adjust = i64::from(n >= 60 && civil::is_leap_year(year));
                base + (n - 1) + leap_adjust
            }
            TransitionDate::DayOfYear(n) => civil::days_from_civil(year, 1, 1) + n,
            TransitionDate::MonthWeekDay { month, week, day } => {
                nth_weekday_on_or_after(year, month, week, day)
            }
        };
        date_days * 86_400 + self.time_seconds - i64::from(offset_in_effect_seconds)
    }
}

/// The day-of-month (0-based day-count since the 1st) of the first
/// `target_dow` weekday in `month` of `year`, matching glibc's
/// `compute_change` loop for `Mm.w.d` rules.
const fn nth_weekday_on_or_after(year: i64, month: i64, week: i64, target_dow: i64) -> i64 {
    let first_of_month = civil::days_from_civil(year, month, 1);
    let first_dow = civil::weekday_from_days(first_of_month);
    let mut offset = (target_dow - first_dow).rem_euclid(7);
    let days_in_month = civil::days_in_month(year, month);
    let mut occurrence = 1;
    while occurrence < week {
        if offset + 7 >= days_in_month {
            break;
        }
        offset += 7;
        occurrence += 1;
    }
    first_of_month + offset
}

fn parse_name(chars: &mut Peekable<Chars<'_>>) -> Result<String, TzError> {
    if chars.peek() == Some(&'<') {
        chars.next();
        let mut name = String::new();
        loop {
            match chars.next() {
                Some('>') => break,
                Some(c) => name.push(c),
                None => {
                    return Err(TzError::InvalidPosixTz {
                        reason: "unterminated quoted abbreviation",
                    });
                }
            }
        }
        if name.is_empty() {
            return Err(TzError::InvalidPosixTz {
                reason: "empty quoted abbreviation",
            });
        }
        return Ok(name);
    }

    let mut name = String::new();
    while let Some(&c) = chars.peek() {
        if c.is_ascii_alphabetic() {
            name.push(c);
            chars.next();
        } else {
            break;
        }
    }
    if name.chars().count() < 3 {
        return Err(TzError::InvalidPosixTz {
            reason: "unquoted abbreviation shorter than 3 characters",
        });
    }
    Ok(name)
}

/// Accumulates consecutive ASCII digits into an `i64`, guarding against
/// overflow from an absurdly long digit run with checked arithmetic
/// (never a bare `*`/`+` that could wrap or panic).
fn parse_decimal(chars: &mut Peekable<Chars<'_>>) -> Result<i64, TzError> {
    let mut value: i64 = 0;
    let mut saw_digit = false;
    while let Some(&c) = chars.peek() {
        let Some(digit) = c.to_digit(10) else { break };
        saw_digit = true;
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(i64::from(digit)))
            .ok_or(TzError::InvalidPosixTz {
                reason: "numeric field overflowed",
            })?;
        chars.next();
    }
    if !saw_digit {
        return Err(TzError::InvalidPosixTz {
            reason: "expected a decimal digit",
        });
    }
    Ok(value)
}

/// Parses `[+|-]hh[:mm[:ss]]` as a literal signed magnitude in seconds
/// (the POSIX offset sign convention, if any, is applied by the
/// caller). Returns `Ok(None)` if there is no digit to parse at all
/// (used to detect an omitted DST offset or an omitted `/time`).
fn parse_signed_hms(chars: &mut Peekable<Chars<'_>>) -> Result<Option<i64>, TzError> {
    let negative = match chars.peek() {
        Some(&'-') => {
            chars.next();
            true
        }
        Some(&'+') => {
            chars.next();
            false
        }
        _ => false,
    };

    if !matches!(chars.peek(), Some(c) if c.is_ascii_digit()) {
        return Ok(None);
    }

    let hours = parse_decimal(chars)?;
    let mut minutes = 0_i64;
    let mut seconds = 0_i64;
    if chars.peek() == Some(&':') {
        chars.next();
        minutes = parse_decimal(chars)?;
        if chars.peek() == Some(&':') {
            chars.next();
            seconds = parse_decimal(chars)?;
        }
    }

    let magnitude = hours
        .checked_mul(3600)
        .and_then(|h| minutes.checked_mul(60).map(|m| (h, m)))
        .and_then(|(h, m)| h.checked_add(m))
        .and_then(|hm| hm.checked_add(seconds))
        .ok_or(TzError::InvalidPosixTz {
            reason: "offset magnitude overflowed",
        })?;

    Ok(Some(if negative { -magnitude } else { magnitude }))
}

/// Negates a literal POSIX offset into a stored UT offset (see this
/// module's docs), checking both the negation and the narrowing to
/// `i32` so a contrived, extremely large offset string reports an error
/// instead of overflowing or panicking.
fn literal_to_utc_offset(literal: i64, reason: &'static str) -> Result<i32, TzError> {
    literal
        .checked_neg()
        .ok_or(TzError::InvalidPosixTz { reason })?
        .value_as::<i32>()
        .map_err(|_err| TzError::InvalidPosixTz { reason })
}

fn parse_transition_rule(chars: &mut Peekable<Chars<'_>>) -> Result<TransitionRule, TzError> {
    let date = match chars.peek() {
        Some(&'J') => {
            chars.next();
            let n = parse_decimal(chars)?;
            if !(1..=365).contains(&n) {
                return Err(TzError::InvalidPosixTz {
                    reason: "Jn rule out of range",
                });
            }
            TransitionDate::JulianNoLeap(n)
        }
        Some(&'M') => {
            chars.next();
            let month = parse_decimal(chars)?;
            expect_char(chars, '.')?;
            let week = parse_decimal(chars)?;
            expect_char(chars, '.')?;
            let day = parse_decimal(chars)?;
            if !(1..=12).contains(&month) || !(1..=5).contains(&week) || !(0..=6).contains(&day) {
                return Err(TzError::InvalidPosixTz {
                    reason: "Mm.w.d rule field out of range",
                });
            }
            TransitionDate::MonthWeekDay { month, week, day }
        }
        Some(c) if c.is_ascii_digit() => {
            let n = parse_decimal(chars)?;
            if !(0..=365).contains(&n) {
                return Err(TzError::InvalidPosixTz {
                    reason: "n rule out of range",
                });
            }
            TransitionDate::DayOfYear(n)
        }
        _ => {
            return Err(TzError::InvalidPosixTz {
                reason: "expected 'J', 'M', or a digit to start a rule",
            });
        }
    };

    let time_seconds = if chars.peek() == Some(&'/') {
        chars.next();
        parse_signed_hms(chars)?.ok_or(TzError::InvalidPosixTz {
            reason: "expected a time after '/'",
        })?
    } else {
        2 * 3600 // default 02:00:00
    };

    Ok(TransitionRule { date, time_seconds })
}

fn expect_char(chars: &mut Peekable<Chars<'_>>, expected: char) -> Result<(), TzError> {
    if chars.next() == Some(expected) {
        Ok(())
    } else {
        Err(TzError::InvalidPosixTz {
            reason: "malformed Mm.w.d rule",
        })
    }
}

/// The glibc/POSIX default DST rule, applied when a `dst` designation is
/// given with no `,start,end` rule at all (see this module's docs).
const fn default_dst_start() -> TransitionRule {
    TransitionRule {
        date: TransitionDate::MonthWeekDay {
            month: 3,
            week: 2,
            day: 0,
        },
        time_seconds: 2 * 3600,
    }
}

const fn default_dst_end() -> TransitionRule {
    TransitionRule {
        date: TransitionDate::MonthWeekDay {
            month: 11,
            week: 1,
            day: 0,
        },
        time_seconds: 2 * 3600,
    }
}

/// Parses a POSIX `TZ` string: `std offset [dst [offset]
/// [,start[/time],end[/time]]]`.
///
/// # Errors
///
/// Returns [`TzError::InvalidPosixTz`] if `s` does not match that
/// grammar.
pub(crate) fn parse(s: &str) -> Result<PosixRule, TzError> {
    let mut chars = s.chars().peekable();

    let std_name = parse_name(&mut chars)?;
    let std_literal = parse_signed_hms(&mut chars)?.ok_or(TzError::InvalidPosixTz {
        reason: "missing standard-time offset",
    })?;
    let std_offset_seconds =
        literal_to_utc_offset(std_literal, "standard-time offset out of range")?;

    if chars.peek().is_none() {
        return Ok(PosixRule {
            std_name,
            std_offset_seconds,
            dst: None,
        });
    }

    let dst_name = parse_name(&mut chars)?;
    let dst_literal = parse_signed_hms(&mut chars)?;
    let dst_offset_seconds = match dst_literal {
        Some(literal) => literal_to_utc_offset(literal, "daylight-time offset out of range")?,
        None => std_offset_seconds
            .checked_add(3600)
            .ok_or(TzError::InvalidPosixTz {
                reason: "daylight-time default offset overflowed",
            })?,
    };

    let rest: String = chars.clone().collect();
    let (start, end) = if rest.is_empty() || rest == "," {
        // Consume whatever is left (nothing, or a single trailing comma)
        // so the "no trailing characters" check below does not see it.
        for _ in chars.by_ref() {}
        (default_dst_start(), default_dst_end())
    } else {
        if chars.next() != Some(',') {
            return Err(TzError::InvalidPosixTz {
                reason: "expected ',' before the start rule",
            });
        }
        let start = parse_transition_rule(&mut chars)?;
        if chars.next() != Some(',') {
            return Err(TzError::InvalidPosixTz {
                reason: "expected ',' before the end rule",
            });
        }
        let end = parse_transition_rule(&mut chars)?;
        (start, end)
    };

    if chars.next().is_some() {
        return Err(TzError::InvalidPosixTz {
            reason: "trailing characters after the end rule",
        });
    }

    Ok(PosixRule {
        std_name,
        std_offset_seconds,
        dst: Some(DstRule {
            name: dst_name,
            offset_seconds: dst_offset_seconds,
            start,
            end,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::parse;
    use crate::error::TzError;

    #[test]
    fn std_only_zone_has_no_dst() {
        let rule = parse("UTC0").expect("valid");
        assert_eq!(rule.std_name, "UTC");
        assert_eq!(rule.std_offset_seconds, 0);
        assert!(rule.dst.is_none());
        assert_eq!(rule.resolve(0), (0, "UTC"));
    }

    #[test]
    fn west_of_utc_offsets_are_negated() {
        // EST5EDT: EST is UTC-5, EDT (default +1h) is UTC-4.
        let rule = parse("EST5EDT").expect("valid");
        assert_eq!(rule.std_name, "EST");
        assert_eq!(rule.std_offset_seconds, -18_000);
        let dst = rule.dst.expect("has dst");
        assert_eq!(dst.name, "EDT");
        assert_eq!(dst.offset_seconds, -14_400);
    }

    #[test]
    fn east_of_utc_offsets_are_negated_the_other_way() {
        // CET-1CEST: CET is UTC+1, CEST is UTC+2.
        let rule = parse("CET-1CEST").expect("valid");
        assert_eq!(rule.std_offset_seconds, 3600);
        let dst = rule.dst.expect("has dst");
        assert_eq!(dst.offset_seconds, 7200);
    }

    #[test]
    fn quoted_abbreviations_allow_digits_and_signs() {
        let rule = parse("<-03>3<-02>,M3.5.0/-2,M10.5.0/-1").expect("valid, RFC 8536 example");
        assert_eq!(rule.std_name, "-03");
        assert_eq!(rule.std_offset_seconds, -10_800);
        let dst = rule.dst.expect("has dst");
        assert_eq!(dst.name, "-02");
        assert_eq!(dst.offset_seconds, -7_200);
    }

    #[test]
    fn missing_rule_after_dst_uses_the_glibc_default() {
        let with_default = parse("EST5EDT").expect("valid");
        let with_explicit =
            parse("EST5EDT,M3.2.0/2,M11.1.0/2").expect("valid, spelled-out default");
        // 2023-07-01 is deep in DST; defaults must put both in DST.
        let instant = 1_688_169_600_i64; // 2023-07-01T00:00:00Z
        assert_eq!(
            with_default.resolve(instant),
            with_explicit.resolve(instant)
        );
    }

    #[test]
    fn trailing_comma_with_nothing_after_also_uses_the_default() {
        let rule = parse("EST5EDT,").expect("valid");
        assert!(rule.dst.is_some());
    }

    #[test]
    fn jn_rule_never_counts_february_29() {
        let rule = parse("XXX0YYY,J60,J365").expect("valid");
        // Day 60 (Jn never counts Feb 29) is March 1st in both a leap
        // and a non-leap year.
        let dst = rule.dst.expect("has dst");
        let leap_year_instant = dst.start.instant_for_year(2024, 0);
        let non_leap_year_instant = dst.start.instant_for_year(2023, 0);
        assert_eq!(
            crate::civil::civil_from_days(leap_year_instant.div_euclid(86_400)),
            (2024, 3, 1)
        );
        assert_eq!(
            crate::civil::civil_from_days(non_leap_year_instant.div_euclid(86_400)),
            (2023, 3, 1)
        );
    }

    #[test]
    fn day_of_year_rule_counts_february_29() {
        let rule = parse("XXX0YYY,59,365").expect("valid");
        let dst = rule.dst.expect("has dst");
        // Day 59 (0-based) is Feb 29 in a leap year, Mar 1 otherwise.
        let leap = dst.start.instant_for_year(2024, 0);
        let non_leap = dst.start.instant_for_year(2023, 0);
        assert_eq!(
            crate::civil::civil_from_days(leap.div_euclid(86_400)),
            (2024, 2, 29)
        );
        assert_eq!(
            crate::civil::civil_from_days(non_leap.div_euclid(86_400)),
            (2023, 3, 1)
        );
    }

    #[test]
    fn mwd_rule_matches_known_eu_dst_transitions() {
        // Europe/Berlin's footer, verified against the system's own
        // tzdata via `zdump -v` during development (see the crate's
        // test fixtures): 2023 spring-forward at 2023-03-26T01:00:00Z.
        let rule = parse("CET-1CEST,M3.5.0,M10.5.0/3").expect("valid");
        assert_eq!(rule.resolve(1_679_792_399), (3600, "CET"));
        assert_eq!(rule.resolve(1_679_792_400), (7200, "CEST"));
        assert_eq!(rule.resolve(1_698_541_199), (7200, "CEST"));
        assert_eq!(rule.resolve(1_698_541_200), (3600, "CET"));
    }

    #[test]
    fn southern_hemisphere_dst_wraps_the_new_year() {
        // Australia/Lord_Howe's footer-equivalent: DST (Oct-Apr) wraps
        // across January 1st, exercising the `start > end` branch.
        let rule = parse("<+1030>-10:30<+11>-11,M10.1.0/2,M4.1.0/3").expect("valid");
        // Well inside DST, in January (after the new year).
        let january = crate::civil::days_from_civil(2024, 1, 15) * 86_400;
        assert_eq!(rule.resolve(january).1, "+11");
    }

    #[test]
    fn missing_standard_offset_is_rejected() {
        assert_eq!(
            parse("XXX"),
            Err(TzError::InvalidPosixTz {
                reason: "missing standard-time offset"
            })
        );
    }

    #[test]
    fn unquoted_name_shorter_than_three_is_rejected() {
        assert!(matches!(parse("XY0"), Err(TzError::InvalidPosixTz { .. })));
    }

    #[test]
    fn unterminated_quote_is_rejected() {
        assert!(matches!(
            parse("<ABC0"),
            Err(TzError::InvalidPosixTz { .. })
        ));
    }

    #[test]
    fn malformed_mwd_rule_is_rejected() {
        assert!(matches!(
            parse("XXX0YYY,M3.5,M10.5.0"),
            Err(TzError::InvalidPosixTz { .. })
        ));
    }

    #[test]
    fn out_of_range_mwd_fields_are_rejected() {
        assert!(matches!(
            parse("XXX0YYY,M13.1.0,M10.5.0"),
            Err(TzError::InvalidPosixTz { .. })
        ));
    }

    #[test]
    fn trailing_garbage_is_rejected() {
        assert!(matches!(
            parse("XXX0YYY,M3.2.0,M11.1.0#"),
            Err(TzError::InvalidPosixTz { .. })
        ));
    }

    #[test]
    fn overflowing_offset_is_rejected() {
        assert!(matches!(
            parse("XXX99999999999999999999"),
            Err(TzError::InvalidPosixTz { .. })
        ));
    }
}
