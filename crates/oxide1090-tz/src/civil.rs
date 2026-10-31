// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Proleptic Gregorian calendar <-> days-since-epoch conversion.
//!
//! [`days_from_civil`] / [`civil_from_days`] are Howard Hinnant's
//! public-domain algorithm
//! (<http://howardhinnant.github.io/date_algorithms.html>), ported to run
//! entirely in `i64`. The reference C++ implementation uses `unsigned`
//! for the intermediate `yoe` / `doy` / `doe` / `mp` values purely to
//! document that they are always non-negative and small; every one of
//! those values fits comfortably in `i64` (the largest, `doe`, maxes out
//! at 146,096), so keeping everything in one signed type sidesteps every
//! narrowing conversion in this module -- there is nothing here for
//! `oxide1090-conv` to check.

/// Days since the Unix epoch (1970-01-01) for the proleptic Gregorian
/// civil date `year`-`month`-`day`. `month` is `1..=12`.
///
/// Out-of-range `month` or `day` values are not rejected: the algorithm
/// is well-defined (if not meaningful) for any input, matching the
/// reference implementation. Callers that need validation check before
/// calling.
#[must_use]
pub const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let year_of_era = y - era * 400; // [0, 399]
    let month_index = if month > 2 { month - 3 } else { month + 9 }; // [0, 11]
    let day_of_year = (153 * month_index + 2) / 5 + day - 1; // [0, 365]
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year; // [0, 146096]
    era * 146_097 + day_of_era - 719_468
}

/// The inverse of [`days_from_civil`]: the proleptic Gregorian
/// `(year, month, day)` for the given count of days since the Unix
/// epoch. `month` is `1..=12`, `day` is `1..=31`.
#[must_use]
pub const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097; // [0, 146096]
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // [0, 399]
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // [0, 365]
    let month_index = (5 * day_of_year + 2) / 153; // [0, 11]
    let day = day_of_year - (153 * month_index + 2) / 5 + 1; // [1, 31]
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    }; // [1, 12]
    let year = if month <= 2 {
        year_of_era + era * 400 + 1
    } else {
        year_of_era + era * 400
    };
    (year, month, day)
}

/// `true` if `year` is a leap year in the proleptic Gregorian calendar.
#[must_use]
pub(crate) const fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The number of days in `month` (`1..=12`) of `year`. Returns `30` for
/// an out-of-range `month`; callers validate the POSIX rule fields
/// (`1..=12`) before this is ever reached.
#[must_use]
pub(crate) const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

/// Day of week for the given count of days since the Unix epoch: `0` =
/// Sunday .. `6` = Saturday. 1970-01-01 was a Thursday (weekday `4`).
#[must_use]
pub(crate) const fn weekday_from_days(days: i64) -> i64 {
    (days.rem_euclid(7) + 4).rem_euclid(7)
}

#[cfg(test)]
mod tests {
    use super::{civil_from_days, days_from_civil, days_in_month, is_leap_year, weekday_from_days};

    #[test]
    fn epoch_round_trips() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(0), (1970, 1, 1));
    }

    #[test]
    fn known_dates_round_trip() {
        let cases: &[(i64, i64, i64, i64)] = &[
            (1970, 1, 1, 0),
            (1969, 12, 31, -1),
            (2000, 2, 29, 11_016),  // leap day, divisible by 400
            (1900, 2, 28, -25_509), // 1900 is NOT a leap year
            (2023, 3, 26, 19_442),
            (2038, 1, 19, 24_855), // the 32-bit TZif rollover date
            (1, 1, 1, -719_162),
            (9999, 12, 31, 2_932_896),
        ];
        for &(year, month, day, expected_days) in cases {
            assert_eq!(
                days_from_civil(year, month, day),
                expected_days,
                "days_from_civil({year}, {month}, {day})"
            );
            assert_eq!(
                civil_from_days(expected_days),
                (year, month, day),
                "civil_from_days({expected_days})"
            );
        }
    }

    #[test]
    fn round_trips_across_a_wide_range_of_days() {
        for days in (-800_000..800_000).step_by(997) {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days, "days = {days}");
        }
    }

    #[test]
    fn leap_year_rule_matches_the_gregorian_calendar() {
        assert!(is_leap_year(2000)); // divisible by 400
        assert!(!is_leap_year(1900)); // divisible by 100, not 400
        assert!(is_leap_year(2024)); // divisible by 4, not 100
        assert!(!is_leap_year(2023));
    }

    #[test]
    fn days_in_month_handles_february() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2023, 2), 28);
        assert_eq!(days_in_month(2023, 1), 31);
        assert_eq!(days_in_month(2023, 4), 30);
    }

    #[test]
    fn weekday_matches_known_days() {
        // 1970-01-01 was a Thursday.
        assert_eq!(weekday_from_days(0), 4);
        // 1970-01-04 was a Sunday.
        assert_eq!(weekday_from_days(3), 0);
        // One day before the epoch (1969-12-31) was a Wednesday.
        assert_eq!(weekday_from_days(-1), 3);
    }
}
