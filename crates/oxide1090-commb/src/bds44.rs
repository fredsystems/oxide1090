// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's comm_b.c, which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// comm_b.c: Comm-B message decoding
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2017 FlightAware, LLC
// Copyright (c) 2017 Oliver Jowett <oliver@mutability.co.uk>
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

//! BDS 4,4: meteorological routine air report.

use oxide1090_modes_message::{CommBFormat, ModesMessage};

use crate::convert::{float_from, int_from, narrow};
use crate::field::{Mb, bit, bits};
use crate::store::Store;

/// Wind speed and direction, present when the wind status bit is set.
struct Wind {
    /// Knots.
    speed: i32,
    /// Degrees (a `float` in C).
    direction: f32,
}

/// What a BDS 4,4 payload carries. Temperature is always present; the other
/// groups follow their status bit.
struct MeteorologicalReport {
    /// Figure of merit / source, 0 to 6.
    source: i32,
    /// Wind, if its status bit is set.
    wind: Option<Wind>,
    /// Static air temperature, degrees Celsius (a `float` in C).
    temperature: f32,
    /// Static pressure, hectopascals, if its status bit is set.
    static_pressure: Option<i32>,
    /// Turbulence, 0 to 3, if its status bit is set.
    turbulence: Option<i32>,
    /// Humidity, percent (a `float` in C), if its status bit is set.
    humidity: Option<f32>,
}

/// `decodeBDS44`: scores plausibility of the optional groups, rejecting (0) a
/// source above 6 and any value out of range.
pub(crate) fn decode(mm: &mut ModesMessage, storing: Store) -> i32 {
    let Some((report, score)) = evaluate(mm.mb) else {
        return 0;
    };

    if storing.is_yes() {
        store_report(mm, &report);
    }

    score
}

/// The scoring half of C's `decodeBDS44`; `None` is C's `return 0`.
///
/// Comparisons C writes against a `float` and an `int` or `double` constant
/// are exact in `f32`, since every constant is exactly representable.
fn evaluate(mb: Mb) -> Option<(MeteorologicalReport, i32)> {
    let source = bits::<1, 4>(mb);
    let met_source = int_from(source);
    let mut score = 0;
    if (0..=6).contains(&met_source) {
        score += 4;
    } else {
        return None;
    }

    let (wind, wind_score) = wind(bit::<5>(mb), bits::<6, 14>(mb), bits::<15, 23>(mb))?;
    let (temperature, temperature_score) = temperature(bit::<24>(mb), bits::<25, 34>(mb))?;
    let (static_pressure, pressure_score) =
        optional_level(bit::<35>(mb), bits::<36, 46>(mb), 2048, 11)?;
    let (turbulence, turbulence_score) = optional_level(bit::<47>(mb), bits::<48, 49>(mb), 3, 2)?;
    let (humidity, humidity_score) = humidity(bit::<50>(mb), bits::<51, 56>(mb))?;
    score += wind_score + temperature_score + pressure_score + turbulence_score + humidity_score;

    Some((
        MeteorologicalReport {
            source: met_source,
            wind,
            temperature,
            static_pressure,
            turbulence,
            humidity,
        },
        score,
    ))
}

/// The wind group: present with its status bit, otherwise both raw fields
/// must be zero.
fn wind(valid: bool, speed_raw: u32, direction_raw: u32) -> Option<(Option<Wind>, i32)> {
    if valid {
        let speed = int_from(speed_raw);
        if !(0..=511).contains(&speed) {
            return None;
        }
        // `wind_direction_raw * (180.0f / 256)` is a float multiplication.
        let direction = float_from(direction_raw) * (180.0_f32 / 256.0);
        if !(0.0..=360.0).contains(&direction) {
            return None;
        }
        Some((Some(Wind { speed, direction }), 9 + 9))
    } else if speed_raw == 0 && direction_raw == 0 {
        Some((None, 2))
    } else {
        None
    }
}

/// The static air temperature, always present: `(raw - pow(2, 10)) * 0.25`
/// with the sign bit set, `raw * 0.25` without. Both compute in double, then
/// narrow to the float; `pow(2, 10)` is the constant 1024.
fn temperature(sign: bool, raw: u32) -> Option<(f32, i32)> {
    let temperature = if sign {
        narrow((f64::from(raw) - 1024.0) * 0.25)
    } else {
        narrow(f64::from(raw) * 0.25)
    };
    (-128.0..=128.0)
        .contains(&temperature)
        .then_some((temperature, 10))
}

/// An optional integer group (static pressure, turbulence): present with its
/// status bit and within `0..=max` for `points`, otherwise its raw field must
/// be zero for 1 point.
fn optional_level(valid: bool, raw: u32, max: i32, points: i32) -> Option<(Option<i32>, i32)> {
    if valid {
        let level = int_from(raw);
        (0..=max).contains(&level).then_some((Some(level), points))
    } else if raw == 0 {
        Some((None, 1))
    } else {
        None
    }
}

/// The humidity group: `humidity_raw * (100.0f / 64)` is a float
/// multiplication.
fn humidity(valid: bool, raw: u32) -> Option<(Option<f32>, i32)> {
    if valid {
        let percent = float_from(raw) * (100.0_f32 / 64.0);
        (0.0..=100.0)
            .contains(&percent)
            .then_some((Some(percent), 6))
    } else if raw == 0 {
        Some((None, 1))
    } else {
        None
    }
}

/// The `store` half of C's `decodeBDS44`.
fn store_report(mm: &mut ModesMessage, report: &MeteorologicalReport) {
    mm.commb_format = CommBFormat::MeteorologicalRoutine;
    mm.met_source_valid = true;
    mm.met_source = report.source;

    // C stores the wind unless both speed and direction are zero. The
    // direction was range-checked to [0, 360], so "not zero" is "above zero".
    if let Some(wind) = &report.wind
        && (wind.speed != 0 || wind.direction > 0.0)
    {
        mm.wind_valid = true;
        mm.wind_speed = float_from_int(wind.speed);
        mm.wind_direction = wind.direction;
    }

    mm.oat_valid = true;
    mm.oat = report.temperature;

    if let Some(pressure) = report.static_pressure {
        mm.static_pressure_valid = true;
        mm.static_pressure = pressure;
    }

    if let Some(level) = report.turbulence {
        mm.turbulence_valid = true;
        mm.turbulence = level;
    }

    if let Some(percent) = report.humidity {
        mm.humidity_valid = true;
        mm.humidity = percent;
    }
}

/// A C `int` wind speed (0 to 511) assigned to the message's `float`.
fn float_from_int(value: i32) -> f32 {
    narrow(f64::from(value))
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{CommBFormat, ModesMessage};

    use super::decode;
    use crate::field::{Mb, put};
    use crate::store::Store;

    fn message(mb: Mb) -> ModesMessage {
        ModesMessage {
            mb,
            ..ModesMessage::default()
        }
    }

    #[test]
    fn minimal_payload_scores_the_absent_groups() {
        // Source 0, nothing else: 4 (source) + 2 (no wind) + 10 (0 deg C)
        // + 1 (no pressure) + 1 (no turbulence) + 1 (no humidity).
        let mut mm = message([0; 7]);
        assert_eq!(decode(&mut mm, Store::No), 19);
        assert_eq!(decode(&mut mm, Store::Yes), 19);
        assert_eq!(mm.commb_format, CommBFormat::MeteorologicalRoutine);
        assert!(mm.met_source_valid);
        assert!(mm.oat_valid);
        assert!(!mm.wind_valid && !mm.static_pressure_valid);
        assert!(!mm.turbulence_valid && !mm.humidity_valid);
    }

    #[test]
    fn source_above_six_rejects() {
        let mut mb = [0; 7];
        put(&mut mb, 1, 4, 7);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        put(&mut mb, 1, 4, 6);
        assert_eq!(decode(&mut message(mb), Store::No), 19);
    }

    #[test]
    fn wind_is_scored_and_stored_in_float() {
        let mut mb = [0; 7];
        put(&mut mb, 5, 5, 1);
        put(&mut mb, 6, 14, 85);
        put(&mut mb, 15, 23, 256);
        let mut mm = message(mb);
        // 19 - 2 (no wind) + 9 + 9.
        assert_eq!(decode(&mut mm, Store::Yes), 35);
        assert!(mm.wind_valid);
        assert_eq!(mm.wind_speed.to_bits(), 85.0_f32.to_bits());
        assert_eq!(mm.wind_direction.to_bits(), 180.0_f32.to_bits());
    }

    #[test]
    fn zero_wind_is_scored_but_not_stored() {
        let mut mb = [0; 7];
        put(&mut mb, 5, 5, 1);
        let mut mm = message(mb);
        assert_eq!(decode(&mut mm, Store::Yes), 35);
        assert!(!mm.wind_valid);
        assert_eq!(mm.wind_speed.to_bits(), 0);
    }

    #[test]
    fn wind_raw_without_its_status_bit_rejects() {
        let mut mb = [0; 7];
        put(&mut mb, 6, 14, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        let mut mb = [0; 7];
        put(&mut mb, 15, 23, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
    }

    #[test]
    fn wind_direction_above_360_rejects() {
        // raw 511 is 359.3 degrees: always in range, since raw is nine bits.
        let mut mb = [0; 7];
        put(&mut mb, 5, 5, 1);
        put(&mut mb, 15, 23, 511);
        assert_eq!(decode(&mut message(mb), Store::No), 35);
    }

    #[test]
    fn temperature_is_signed_by_adding_the_ten_bit_offset() {
        let mut mb = [0; 7];
        put(&mut mb, 25, 34, 80);
        let mut mm = message(mb);
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.oat.to_bits(), 20.0_f32.to_bits());
        // Sign set, raw 1000: (1000 - 1024) * 0.25 = -6.
        put(&mut mb, 24, 24, 1);
        put(&mut mb, 25, 34, 1000);
        let mut mm = message(mb);
        assert!(decode(&mut mm, Store::Yes) > 0);
        assert_eq!(mm.oat.to_bits(), (-6.0_f32).to_bits());
    }

    #[test]
    fn temperature_out_of_range_rejects() {
        // 1023 * 0.25 = 255.75 > 128.
        let mut mb = [0; 7];
        put(&mut mb, 25, 34, 1023);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        // Sign set, raw 0: -256.
        let mut mb = [0; 7];
        put(&mut mb, 24, 24, 1);
        assert_eq!(decode(&mut message(mb), Store::No), 0);
        // 128 degrees is accepted: raw 512.
        let mut mb = [0; 7];
        put(&mut mb, 25, 34, 512);
        assert!(decode(&mut message(mb), Store::No) > 0);
        // Sign set, raw 512: -128 is accepted.
        put(&mut mb, 24, 24, 1);
        assert!(decode(&mut message(mb), Store::No) > 0);
    }

    #[test]
    fn pressure_turbulence_and_humidity_follow_their_status_bits() {
        let mut mb = [0; 7];
        put(&mut mb, 35, 35, 1);
        put(&mut mb, 36, 46, 1013);
        put(&mut mb, 47, 47, 1);
        put(&mut mb, 48, 49, 2);
        put(&mut mb, 50, 50, 1);
        put(&mut mb, 51, 56, 32);
        let mut mm = message(mb);
        // 4 + 2 + 10 + 11 + 2 + 6.
        assert_eq!(decode(&mut mm, Store::Yes), 35);
        assert!(mm.static_pressure_valid);
        assert_eq!(mm.static_pressure, 1013);
        assert!(mm.turbulence_valid);
        assert_eq!(mm.turbulence, 2);
        assert!(mm.humidity_valid);
        assert_eq!(mm.humidity.to_bits(), 50.0_f32.to_bits());
    }

    #[test]
    fn raw_values_without_status_bits_reject() {
        for (first, last) in [(36, 46), (48, 49), (51, 56)] {
            let mut mb = [0; 7];
            put(&mut mb, first, last, 1);
            assert_eq!(
                decode(&mut message(mb), Store::No),
                0,
                "bits {first}-{last}"
            );
        }
    }

    #[test]
    fn pressure_above_2048_rejects() {
        let mut mb = [0; 7];
        put(&mut mb, 35, 35, 1);
        put(&mut mb, 36, 46, 2047);
        assert!(decode(&mut message(mb), Store::No) > 0);
    }
}
