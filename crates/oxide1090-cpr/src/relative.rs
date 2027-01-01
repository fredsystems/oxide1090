// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's cpr.c and cpr.h, which carry:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// cpr.c - Compact Position Reporting decoder and tests
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014,2015 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb's cpr.c.)

//! The local decode of `cpr.c`: `decodeCPRrelative`, which resolves a single
//! message against a reference position.

use oxide1090_conv::floor_f64;

use crate::arith::{CPR_SCALE, c_int, c_integral_int, mod_double};
use crate::types::{CprError, CprKind, CprParity};
use crate::zone::dlon;

/// Decodes one airborne or surface CPR message against a reference position
/// (C's `decodeCPRrelative`), returning `(latitude, longitude)` in degrees.
///
/// The reference must be within half a cell of the true position (about 3
/// degrees of latitude airborne, 0.75 on the surface) or the decode is
/// rejected as ambiguous. `parity` is the message's own parity and `kind`
/// selects the airborne (360 degree) or surface (90 degree) cell size. The
/// fields are as in [`crate::decode_cpr_airborne`].
///
/// This follows 1090-WP29-07-Draft_CPR101: `floor` is applied to
/// `0.5 + fRP - fEP`, not directly to `fRP - fEP`, so `trunc` would be wrong.
///
/// Every comparison with a NaN is false, so as in C a NaN reference position
/// does not trip the checks it would be expected to. A NaN reference longitude
/// is accepted, and its cell index is C's undefined `(int) NaN`, which is
/// target-dependent (see [`oxide1090_cparse::c_double_to_i32_trunc`]): on
/// `x86_64` it decodes to the cell `i32::MIN` zones away, on `aarch64` to
/// cell 0.
/// A NaN reference latitude is rejected. Callers pass real positions.
///
/// # Errors
///
/// [`CprError::Retry`] (C's `-1`, the only code this function returns) if the
/// decoded latitude is outside -90..=90 or more than half a cell from
/// `reflat`, or if the decoded longitude is more than half a cell from
/// `reflon`. The longitude check also fails across the antimeridian (a
/// reference at 179 for a position at -179).
///
/// # Examples
///
/// ```
/// use oxide1090_cpr::{CprKind, CprParity, decode_cpr_relative};
///
/// let (lat, lon) =
///     decode_cpr_relative(52.0, 0.0, 80536, 9432, CprParity::Even, CprKind::Airborne)
///         .expect("within half a cell");
/// assert!((lat - 51.686_646).abs() < 1e-6);
/// assert!((lon - 0.700_156).abs() < 1e-6);
/// ```
pub fn decode_cpr_relative(
    reflat: f64,
    reflon: f64,
    cpr_lat: u32,
    cpr_lon: u32,
    parity: CprParity,
    kind: CprKind,
) -> Result<(f64, f64), CprError> {
    let fractional_lat = f64::from(c_int(cpr_lat)) / CPR_SCALE;
    let fractional_lon = f64::from(c_int(cpr_lon)) / CPR_SCALE;

    let air_dlat = match kind {
        CprKind::Airborne => 360.0,
        CprKind::Surface => 90.0,
    } / match parity {
        CprParity::Even => 60.0,
        CprParity::Odd => 59.0,
    };

    // Compute the Latitude Index "j"
    let j = c_integral_int(
        floor_f64(reflat / air_dlat)
            + floor_f64(0.5 + mod_double(reflat, air_dlat) / air_dlat - fractional_lat),
    );
    let mut rlat = air_dlat * (f64::from(j) + fractional_lat);
    if rlat >= 270.0 {
        rlat -= 360.0;
    }

    // Check to see that the latitude is in range: -90 .. +90
    if rlat < -90.0 || rlat > 90.0 {
        // Time to give up - Latitude error
        return Err(CprError::Retry);
    }

    // Check to see that answer is reasonable - ie no more than 1/2 cell away
    if (rlat - reflat).abs() > (air_dlat / 2.0) {
        // Time to give up - Latitude error
        return Err(CprError::Retry);
    }

    // Compute the Longitude Index "m"
    let air_dlon = dlon(rlat, parity, kind);
    let m = c_integral_int(
        floor_f64(reflon / air_dlon)
            + floor_f64(0.5 + mod_double(reflon, air_dlon) / air_dlon - fractional_lon),
    );
    let rlon = air_dlon * (f64::from(m) + fractional_lon);

    // Check to see that answer is reasonable - ie no more than 1/2 cell away
    // (before wrapping, so a position across the antimeridian is not rejected)
    if (rlon - reflon).abs() > (air_dlon / 2.0) {
        // Time to give up - Longitude error
        return Err(CprError::Retry);
    }

    // Renormalize to -180 .. +180
    #[expect(
        clippy::suboptimal_flops,
        reason = "`mul_add` rounds the multiply and the subtraction once between them, where C multiplies and then subtracts with a rounding each; the result must match C bit for bit"
    )]
    let rlon = rlon - floor_f64((rlon + 180.0) / 360.0) * 360.0;

    Ok((rlat, rlon))
}
