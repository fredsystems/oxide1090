// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeESAirborneVelocity`), which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// mode_s.c: Mode S message decoding.
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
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
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in mode_s.c.)

//! Airborne velocity (type code 19, subtypes 1 to 4).
//!
//! Subtypes 1 and 2 report the ground speed as east-west and north-south
//! components, subtype 2 being the supersonic form with four-times coarser
//! steps; subtypes 3 and 4 report a heading and an airspeed. The ground speed
//! and track of the first pair are computed with `float` operations exactly
//! as C does, down to the narrowing points:
//!
//! - `sqrtf((ns_vel * ns_vel) + (ew_vel * ew_vel) + 0.5)` adds `0.5` to an
//!   `int`, which makes the sum a `double`, and then passes it as the `float`
//!   argument of `sqrtf`, so the `double` is rounded to `float` first. For the
//!   supersonic form the sum can exceed 2^24, so that rounding is observable.
//! - `atan2f(ew_vel, ns_vel) * 180.0f / (float) M_PI` converts the two `int`s
//!   to `float`, then multiplies and divides in `float`. `atan2f` is the
//!   platform libm's, the one the C reference links.

use oxide1090_modes_message::{HeadingType, ModesMessage};

use super::convert::{int_from, int_to_float, narrow};
use super::imf::{ImfCheck, set_imf};
use super::me::{Me, bits, flag};

/// `(float) M_PI`: the double `M_PI` rounded to the nearest `float`.
const PI_F32: f32 = std::f32::consts::PI;

/// `decodeESAirborneVelocity`.
pub(super) fn decode_airborne_velocity(mm: &mut ModesMessage, me: Me, check_imf: ImfCheck) {
    // 1-5: ME type
    // 6-8: ME subtype
    mm.mesub = bits::<6, 8>(me);

    if !(1..=4).contains(&mm.mesub) {
        return;
    }

    // 9: IMF or Intent Change
    if check_imf == ImfCheck::Check && flag::<9>(me) {
        set_imf(mm);
    }

    // 10: reserved

    // 11-13: NACv (NUCr in v0, maps directly to NACv in v2)
    mm.accuracy.nac_v_valid = true;
    mm.accuracy.nac_v = bits::<11, 13>(me);

    // 14-35: speed/velocity depending on subtype
    match mm.mesub {
        1 | 2 => decode_ground_speed(mm, me),
        3 | 4 => decode_heading_and_airspeed(mm, me),
        _ => {}
    }

    decode_vertical_rate(mm, me);

    // 47-48: reserved

    // 49: baro/geom delta sign
    // 50-56: baro/geom delta magnitude
    let raw_delta = bits::<50, 56>(me);
    if raw_delta != 0 {
        mm.geom_delta_valid = true;
        mm.geom_delta = int_from(raw_delta - 1) * if flag::<49>(me) { -25 } else { 25 };
    }
}

/// Subtypes 1 and 2: ground speed and track from the two velocity components.
fn decode_ground_speed(mm: &mut ModesMessage, me: Me) {
    // 14:    E/W direction
    // 15-24: E/W speed
    // 25:    N/S direction
    // 26-35: N/S speed
    let ew_raw = bits::<15, 24>(me);
    let ns_raw = bits::<26, 35>(me);

    if ew_raw != 0 && ns_raw != 0 {
        let scale = if mm.mesub == 2 { 4 } else { 1 };
        let ew_vel = int_from(ew_raw - 1) * if flag::<14>(me) { -1 } else { 1 } * scale;
        let ns_vel = int_from(ns_raw - 1) * if flag::<25>(me) { -1 } else { 1 } * scale;

        // Compute velocity and angle from the two speed components
        let speed = narrow(f64::from((ns_vel * ns_vel) + (ew_vel * ew_vel)) + 0.5).sqrt();
        mm.gs.v0 = speed;
        mm.gs.v2 = speed;
        mm.gs.selected = speed;
        mm.gs_valid = true;

        if mm.gs.selected > 0.0 {
            mm.heading = ground_track(ew_vel, ns_vel);
            mm.heading_type = HeadingType::GroundTrack;
            mm.heading_valid = true;
        }
    }
}

/// The track, in degrees on a 0-360 scale, of the velocity components.
#[expect(
    clippy::suboptimal_flops,
    reason = "`to_degrees` multiplies by a precomputed 180/pi, which rounds differently from C's multiply by 180.0f and divide by (float) M_PI; the result must match C bit for bit"
)]
fn ground_track(ew_vel: i32, ns_vel: i32) -> f32 {
    let mut ground_track = int_to_float(ew_vel).atan2(int_to_float(ns_vel)) * 180.0 / PI_F32;
    // We don't want negative values but a 0-360 scale
    if ground_track < 0.0 {
        ground_track += 360.0;
    }
    ground_track
}

/// Subtypes 3 and 4: heading and airspeed.
fn decode_heading_and_airspeed(mm: &mut ModesMessage, me: Me) {
    // 14:    heading status
    // 15-24: heading
    if flag::<14>(me) {
        mm.heading_valid = true;
        mm.heading = narrow(f64::from(bits::<15, 24>(me)) * 360.0 / 1024.0);
        mm.heading_type = HeadingType::MagneticOrTrue;
    }

    // 25: airspeed type
    // 26-35: airspeed
    let airspeed = bits::<26, 35>(me);
    if airspeed != 0 {
        let speed = (airspeed - 1) * if mm.mesub == 4 { 4 } else { 1 };
        if flag::<25>(me) {
            mm.tas_valid = true;
            mm.tas = speed;
        } else {
            mm.ias_valid = true;
            mm.ias = speed;
        }
    }
}

/// The vertical rate and its source.
fn decode_vertical_rate(mm: &mut ModesMessage, me: Me) {
    // 36: vert rate source
    // 37: vert rate sign
    // 38-46: vert rate magnitude
    let vert_rate = bits::<38, 46>(me);
    let vert_rate_is_baro = flag::<36>(me);
    if vert_rate != 0 {
        let rate = int_from(vert_rate - 1) * if flag::<37>(me) { -64 } else { 64 };
        if vert_rate_is_baro {
            mm.baro_rate = rate;
            mm.baro_rate_valid = true;
        } else {
            mm.geom_rate = rate;
            mm.geom_rate_valid = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_modes_message::{AddrType, HeadingType, ModesMessage};

    use super::{PI_F32, decode_airborne_velocity};
    use crate::es::convert::narrow;
    use crate::es::imf::ImfCheck;

    fn decode(me: [u8; 7], check_imf: ImfCheck) -> ModesMessage {
        let mut mm = ModesMessage {
            metype: 19,
            addr: 0x00c0_5bcf,
            addrtype: AddrType::AdsrIcao,
            ..ModesMessage::default()
        };
        decode_airborne_velocity(&mut mm, me, check_imf);
        mm
    }

    /// An airborne velocity ME from its fields, bit by bit.
    #[expect(
        clippy::too_many_arguments,
        reason = "test helper over the wire fields"
    )]
    fn me_of(
        sub: u64,
        imf: u64,
        nac_v: u64,
        a_sign: u64,
        a: u64,
        b_sign: u64,
        b: u64,
        vr_baro: u64,
        vr_sign: u64,
        vr: u64,
        delta_sign: u64,
        delta: u64,
    ) -> [u8; 7] {
        let mut value = 19_u64 << 51;
        value |= sub << 48;
        value |= imf << 47;
        value |= nac_v << 43;
        value |= a_sign << 42;
        value |= a << 32;
        value |= b_sign << 31;
        value |= b << 21;
        value |= vr_baro << 20;
        value |= vr_sign << 19;
        value |= vr << 10;
        value |= delta_sign << 7;
        value |= delta;
        let [_, me @ ..] = value.to_be_bytes();
        me
    }

    #[test]
    fn the_float_pi_is_the_nearest_float_to_the_double_pi() {
        // `(float) M_PI` in C: the glibc double literal, rounded to float.
        assert_eq!(PI_F32.to_bits(), narrow(std::f64::consts::PI).to_bits());
        assert_eq!(PI_F32.to_bits(), 0x4049_0fdb);
    }

    #[test]
    fn subtypes_outside_one_to_four_stop_before_anything_else() {
        for sub in [0, 5, 6, 7] {
            let mm = decode(me_of(sub, 1, 3, 0, 5, 0, 5, 1, 0, 9, 0, 5), ImfCheck::Check);
            assert_eq!(mm.mesub, u32::try_from(sub).unwrap());
            let mut expected = ModesMessage {
                metype: 19,
                addr: 0x00c0_5bcf,
                addrtype: AddrType::AdsrIcao,
                ..ModesMessage::default()
            };
            expected.mesub = mm.mesub;
            assert_eq!(mm, expected);
        }
    }

    #[test]
    fn subtype_one_is_ground_speed_and_track() {
        // sdre-rust-adsb-parser's 8DC05BCF9909CF0DD00417286F1E: ew 463 east,
        // ns 110 north (raw values are one more).
        let mm = decode([0x99, 0x09, 0xcf, 0x0d, 0xd0, 0x04, 0x17], ImfCheck::Skip);
        assert_eq!(mm.mesub, 1);
        assert!(mm.accuracy.nac_v_valid);
        assert_eq!(mm.accuracy.nac_v, 1);
        assert!(mm.gs_valid);
        assert_eq!(mm.gs.v0.to_bits(), 0x43ed_57a2);
        assert_eq!(mm.gs.v2, mm.gs.v0);
        assert_eq!(mm.gs.selected, mm.gs.v0);
        assert!(mm.heading_valid);
        assert_eq!(mm.heading_type, HeadingType::GroundTrack);
        assert_eq!(mm.heading.to_bits(), 0x4299_7329);
        // Bit 36 set is the barometric source (sdre-rust-adsb-parser reads
        // the bit the other way round; C and the standard agree with this).
        assert!(mm.baro_rate_valid);
        assert_eq!(mm.baro_rate, 0);
        assert!(!mm.geom_rate_valid);
        assert!(mm.geom_delta_valid);
        assert_eq!(mm.geom_delta, 550);
    }

    #[test]
    fn the_compass_points() {
        // (ew sign, ew raw, ns sign, ns raw) -> track
        for (ew_sign, ew, ns_sign, ns, track) in [
            (0, 1, 0, 11, 0.0),
            (0, 11, 0, 1, 90.0),
            (0, 1, 1, 11, 180.0),
            (1, 11, 0, 1, 270.0),
        ] {
            let mm = decode(
                me_of(1, 0, 0, ew_sign, ew, ns_sign, ns, 0, 0, 0, 0, 0),
                ImfCheck::Skip,
            );
            assert_eq!(mm.heading, track, "ew {ew_sign}/{ew}, ns {ns_sign}/{ns}");
            assert_eq!(mm.gs.selected, narrow(100.5).sqrt());
        }
    }

    #[test]
    fn a_zero_component_gives_no_ground_speed() {
        for (ew, ns) in [(0, 5), (5, 0), (0, 0)] {
            let mm = decode(me_of(1, 0, 0, 0, ew, 0, ns, 0, 0, 0, 0, 0), ImfCheck::Skip);
            assert!(!mm.gs_valid);
            assert!(!mm.heading_valid);
        }
    }

    #[test]
    fn a_stopped_aircraft_has_a_speed_but_no_track() {
        let mm = decode(me_of(1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0), ImfCheck::Skip);
        assert!(mm.gs_valid);
        assert_eq!(mm.gs.selected, 0.5_f32.sqrt());
        // sqrtf(0.5) > 0, so the track is computed: atan2f(0, 0) is 0.
        assert!(mm.heading_valid);
        assert_eq!(mm.heading, 0.0);
    }

    #[test]
    fn supersonic_components_are_four_times_coarser() {
        let subsonic = decode(
            me_of(1, 0, 0, 0, 101, 0, 201, 0, 0, 0, 0, 0),
            ImfCheck::Skip,
        );
        let supersonic = decode(
            me_of(2, 0, 0, 0, 101, 0, 201, 0, 0, 0, 0, 0),
            ImfCheck::Skip,
        );
        assert_eq!(supersonic.heading, subsonic.heading);
        assert_eq!(subsonic.gs.selected, narrow(50_000.5).sqrt());
        assert_eq!(supersonic.gs.selected, narrow(800_000.5).sqrt());
    }

    #[test]
    fn a_sum_past_two_to_the_24th_is_rounded_before_the_root() {
        // Supersonic, both components 4 * 1022 = 4088: the sum is 33_423_488.5,
        // past 2^24, and the double is rounded to float before sqrtf.
        let mm = decode(
            me_of(2, 0, 0, 0, 1023, 0, 1023, 0, 0, 0, 0, 0),
            ImfCheck::Skip,
        );
        let sum = 33_423_488.5;
        assert_eq!(mm.gs.selected.to_bits(), narrow(sum).sqrt().to_bits());
    }

    #[test]
    fn subtypes_three_and_four_are_heading_and_airspeed() {
        // Heading status set, heading 512/1024 of a turn, IAS (type bit 0).
        let mm = decode(
            me_of(3, 0, 2, 1, 512, 1, 301, 1, 1, 33, 1, 4),
            ImfCheck::Skip,
        );
        assert_eq!(mm.mesub, 3);
        assert!(mm.heading_valid);
        assert_eq!(mm.heading, 180.0);
        assert_eq!(mm.heading_type, HeadingType::MagneticOrTrue);
        assert!(!mm.ias_valid);
        assert!(mm.tas_valid);
        assert_eq!(mm.tas, 300);
        assert!(mm.baro_rate_valid);
        assert_eq!(mm.baro_rate, -64 * 32);
        assert!(mm.geom_delta_valid);
        assert_eq!(mm.geom_delta, -75);
    }

    #[test]
    fn subtype_four_airspeed_is_four_times_coarser_and_ias_is_the_other_type() {
        let mm = decode(me_of(4, 0, 0, 0, 0, 0, 301, 0, 0, 0, 0, 0), ImfCheck::Skip);
        assert!(!mm.heading_valid);
        assert!(mm.ias_valid);
        assert_eq!(mm.ias, 1200);
        assert!(!mm.tas_valid);
    }

    #[test]
    fn the_imf_bit_is_read_only_when_asked() {
        let me = me_of(1, 1, 0, 0, 5, 0, 5, 0, 0, 0, 0, 0);
        assert_eq!(decode(me, ImfCheck::Skip).addr, 0x00c0_5bcf);
        let checked = decode(me, ImfCheck::Check);
        assert_eq!(checked.addr, 0x01c0_5bcf);
        assert_eq!(checked.addrtype, AddrType::AdsrOther);
    }
}
