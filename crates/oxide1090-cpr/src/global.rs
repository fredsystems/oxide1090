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

//! The global decodes of `cpr.c`: `decodeCPRairborne` and `decodeCPRsurface`,
//! which resolve a position from an even and an odd message together.

use oxide1090_cparse::c_double_to_i32_trunc;

use crate::arith::{CPR_SCALE, c_int, mod_int};
use crate::types::{CprError, CprKind, CprParity};
use crate::zone::{dlon, n, nl};

/// The two candidate latitudes, one per parity (before any range or quadrant
/// adjustment), and the raw fields as `double`.
struct Candidates {
    rlat0: f64,
    rlat1: f64,
    lon0: f64,
    lon1: f64,
}

/// Computes the latitude index `j` and both candidate latitudes from the raw
/// fields, for zones `dlat0` (even) and `dlat1` (odd) degrees tall.
#[expect(
    clippy::suboptimal_flops,
    reason = "C evaluates these as a separate multiply and add; mul_add would fuse them and change the result bits"
)]
fn candidates(
    (dlat0, dlat1): (f64, f64),
    (even_lat, even_lon): (u32, u32),
    (odd_lat, odd_lon): (u32, u32),
) -> Candidates {
    let lat0 = f64::from(c_int(even_lat));
    let lat1 = f64::from(c_int(odd_lat));
    let lon0 = f64::from(c_int(even_lon));
    let lon1 = f64::from(c_int(odd_lon));

    // Compute the Latitude Index "j"
    let j = c_double_to_i32_trunc(((59.0 * lat0 - 60.0 * lat1) / CPR_SCALE + 0.5).floor());
    let rlat0 = dlat0 * (f64::from(mod_int(j, 60)) + lat0 / CPR_SCALE);
    let rlat1 = dlat1 * (f64::from(mod_int(j, 59)) + lat1 / CPR_SCALE);
    Candidates {
        rlat0,
        rlat1,
        lon0,
        lon1,
    }
}

/// Checks both candidates are in the same latitude zone, then computes the
/// longitude (before renormalisation) from the latest message's parity.
///
/// Returns the latitude and the longitude.
#[expect(
    clippy::suboptimal_flops,
    reason = "C evaluates these as a separate multiply and add; mul_add would fuse them and change the result bits"
)]
fn longitude(c: &Candidates, latest: CprParity, kind: CprKind) -> Result<(f64, f64), CprError> {
    // Check that both are in the same latitude zone, or abort.
    if nl(c.rlat0) != nl(c.rlat1) {
        return Err(CprError::Retry);
    }

    // Compute ni and the Longitude Index "m"
    let (rlat, own_lon) = match latest {
        CprParity::Odd => (c.rlat1, c.lon1),
        CprParity::Even => (c.rlat0, c.lon0),
    };
    let zones = nl(rlat);
    let ni = n(rlat, latest);
    let m = c_double_to_i32_trunc(
        (((c.lon0 * f64::from(zones - 1)) - (c.lon1 * f64::from(zones))) / CPR_SCALE + 0.5).floor(),
    );
    let rlon = dlon(rlat, latest, kind) * (f64::from(mod_int(m, ni)) + own_lon / CPR_SCALE);
    Ok((rlat, rlon))
}

/// Renormalises a longitude to -180..+180 (the last step of both decodes).
#[expect(
    clippy::suboptimal_flops,
    reason = "C evaluates these as a separate multiply and add; mul_add would fuse them and change the result bits"
)]
fn renormalise(rlon: f64) -> f64 {
    rlon - ((rlon + 180.0) / 360.0).floor() * 360.0
}

/// Decodes an airborne position from an even and an odd message (C's
/// `decodeCPRairborne`), returning `(latitude, longitude)` in degrees.
///
/// `latest` is the more recent of the two messages and picks which one's
/// position is returned. The fields are the 17-bit CPR latitude and longitude
/// of each message. C takes them as `int`; a `u32` above `i32::MAX` is passed
/// to C as the negative value it wraps to, and this does the same.
///
/// The algorithm is from
/// <http://www.lll.lu/~edward/edward/adsb/DecodingADSBposition.html>.
///
/// # Errors
///
/// - [`CprError::BadData`] if either candidate latitude is outside -90..=90.
/// - [`CprError::Retry`] if the two candidates are in different latitude
///   zones, so the pair straddles a zone boundary and a later message is
///   needed.
///
/// # Examples
///
/// ```
/// use oxide1090_cpr::{CprParity, decode_cpr_airborne};
///
/// let (lat, lon) = decode_cpr_airborne(80536, 9432, 61720, 9192, CprParity::Odd)
///     .expect("a valid pair");
/// assert!((lat - 51.686_763).abs() < 1e-6);
/// assert!((lon - 0.701_294).abs() < 1e-6);
/// ```
pub fn decode_cpr_airborne(
    even_lat: u32,
    even_lon: u32,
    odd_lat: u32,
    odd_lon: u32,
    latest: CprParity,
) -> Result<(f64, f64), CprError> {
    let mut c = candidates(
        (360.0 / 60.0, 360.0 / 59.0),
        (even_lat, even_lon),
        (odd_lat, odd_lon),
    );

    if c.rlat0 >= 270.0 {
        c.rlat0 -= 360.0;
    }
    if c.rlat1 >= 270.0 {
        c.rlat1 -= 360.0;
    }

    // Check to see that the latitude is in range: -90 .. +90
    if c.rlat0 < -90.0 || c.rlat0 > 90.0 || c.rlat1 < -90.0 || c.rlat1 > 90.0 {
        return Err(CprError::BadData);
    }

    let (rlat, rlon) = longitude(&c, latest, CprKind::Airborne)?;
    Ok((rlat, renormalise(rlon)))
}

/// Picks the quadrant of one candidate surface latitude that is closest to the
/// reference latitude.
///
/// There are only two valid quadrants, -90..0 and 0..90. A candidate more than
/// 45 degrees north of the reference moves 90 degrees south. A candidate of
/// exactly 0 is a special case, because -90, 0, and +90 all encode to zero.
fn surface_quadrant(rlat: f64, reflat: f64) -> f64 {
    if rlat == 0.0 {
        if reflat < -45.0 {
            -90.0
        } else if reflat > 45.0 {
            90.0
        } else {
            rlat
        }
    } else if (rlat - reflat) > 45.0 {
        rlat - 90.0
    } else {
        rlat
    }
}

/// Decodes a surface position from an even and an odd message (C's
/// `decodeCPRsurface`), returning `(latitude, longitude)` in degrees.
///
/// Surface CPR covers only 90 degrees of latitude and longitude, so the
/// quadrant is the one closest to the reference position
/// (`reflat`, `reflon`), which is not necessarily the one containing it. See
/// [`decode_cpr_airborne`] for `latest` and the fields.
///
/// # Errors
///
/// - [`CprError::BadData`] if either candidate latitude is outside -90..=90
///   after quadrant selection (only reachable with fields wider than 17 bits).
/// - [`CprError::Retry`] if the two candidates are in different latitude zones.
///
/// # Examples
///
/// ```
/// use oxide1090_cpr::{CprParity, decode_cpr_surface};
///
/// // The Cambridge (UK) airport apron from readsb's `cprtests.c`.
/// let (lat, lon) =
///     decode_cpr_surface(52.0, 0.0, 105_730, 9259, 29_693, 8997, CprParity::Even)
///         .expect("a valid pair");
/// assert!((lat - 52.209_984).abs() < 1e-6);
/// assert!((lon - 0.176_601).abs() < 1e-6);
/// ```
#[expect(
    clippy::suboptimal_flops,
    reason = "C evaluates these as a separate multiply and add; mul_add would fuse them and change the result bits"
)]
pub fn decode_cpr_surface(
    reflat: f64,
    reflon: f64,
    even_lat: u32,
    even_lon: u32,
    odd_lat: u32,
    odd_lon: u32,
    latest: CprParity,
) -> Result<(f64, f64), CprError> {
    let mut c = candidates(
        (90.0 / 60.0, 90.0 / 59.0),
        (even_lat, even_lon),
        (odd_lat, odd_lon),
    );

    c.rlat0 = surface_quadrant(c.rlat0, reflat);
    c.rlat1 = surface_quadrant(c.rlat1, reflat);

    // Check to see that the latitude is in range: -90 .. +90
    if c.rlat0 < -90.0 || c.rlat0 > 90.0 || c.rlat1 < -90.0 || c.rlat1 > 90.0 {
        return Err(CprError::BadData);
    }

    let (rlat, mut rlon) = longitude(&c, latest, CprKind::Surface)?;

    // Pick the quadrant that's closest to the reference location. Unlike the
    // latitude case, all four quadrants are valid. If reflon is more than 45
    // degrees away, move some multiple of 90 degrees towards it. This might
    // move us outside (-180..+180); the renormalisation fixes that.
    rlon += ((reflon - rlon + 45.0) / 90.0).floor() * 90.0;

    Ok((rlat, renormalise(rlon)))
}
