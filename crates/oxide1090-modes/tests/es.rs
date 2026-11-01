// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The extended squitter and Mode A/C decoders through the public API:
//! frames in, decoded `ModesMessage` out.
//!
//! The frames of the first group are the DF17 vectors of
//! `sdre-rust-adsb-parser` (MIT, same author), copied here as literals with
//! the values its tests assert. Each expected value below was confirmed
//! against the C reference's `decode_dump` output for the same frame before
//! being trusted, and where the two disagree C wins and the test says so (the
//! velocity vector's speed and heading, and the polarity of the vertical rate
//! source bit).
//!
//! The second group builds frames with a good CRC around a chosen ME field
//! and checks every type code, subtype, and DF18 control field.
//!
//! `c_decode.rs` compares all of this against `decode_dump` on many more
//! frames; this file is what a reader looks at to see what the decoders do.

use oxide1090_modes::{DecodeAll, DecodeStats, decode_mode_a_message};
use oxide1090_modes_message::{
    AddrType, AirGround, AltitudeUnit, CprType, DataSource, DecodeResult, Emergency, HeadingType,
    ModesMessage, NavAltitudeSource, NavModes, SilType,
};

#[cfg(test)]
mod support {
    use oxide1090_crc::{ErrorCorrection, MessageBits, modes_checksum};
    use oxide1090_modes::{DecodeConfig, DecodeStats, Decoder};
    use oxide1090_modes_message::{ModesMessage, NavModes};

    /// A decoder with readsb's defaults and an empty filter.
    pub(crate) fn decoder() -> Decoder {
        Decoder::new(ErrorCorrection::OneBit, DecodeConfig::default())
    }

    /// Decodes a hex frame with a fresh decoder, as the Beast input path would
    /// present it: zero-padded, `msgbits` from the byte count.
    pub(crate) fn decode_hex(text: &str) -> (ModesMessage, DecodeStats) {
        let bytes: Vec<u8> = text
            .as_bytes()
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        decode_frame(&mut decoder(), &bytes)
    }

    pub(crate) fn decode_frame(decoder: &mut Decoder, bytes: &[u8]) -> (ModesMessage, DecodeStats) {
        let mut msg = [0_u8; 14];
        msg[..bytes.len()].copy_from_slice(bytes);
        let mut mm = ModesMessage {
            msg,
            msgbits: i32::try_from(bytes.len() * 8).unwrap(),
            ..ModesMessage::default()
        };
        let mut stats = DecodeStats::default();
        decoder.decode(&mut mm, &mut stats);
        (mm, stats)
    }

    /// An ME field with each `(first, last, value)` range of bits set, in C's bit
    /// numbering (bit 1 is the top bit of ME).
    pub(crate) fn me(fields: &[(u32, u32, u64)]) -> [u8; 7] {
        let mut value = 0_u64;
        for &(first, last, field) in fields {
            assert!(field < 1 << (last - first + 1), "{field} in {first}-{last}");
            value |= field << (56 - last);
        }
        let [_, me @ ..] = value.to_be_bytes();
        me
    }

    /// A DF17 or DF18 frame with a good CRC: `first` is the first byte (format
    /// and capability or control field).
    pub(crate) fn frame(first: u8, addr: u32, me: [u8; 7]) -> [u8; 14] {
        let [_, a, b, c] = addr.to_be_bytes();
        let mut frame = [0_u8; 14];
        frame[..4].copy_from_slice(&[first, a, b, c]);
        frame[4..11].copy_from_slice(&me);
        let parity = modes_checksum(&frame, MessageBits::Long);
        frame[11..].copy_from_slice(&parity.to_be_bytes()[1..]);
        frame
    }

    /// Decodes a DF17 from `addr`, capability 5 (airborne), carrying `me`.
    pub(crate) fn df17(me: [u8; 7]) -> (ModesMessage, DecodeStats) {
        decode_frame(&mut decoder(), &frame(0x8d, 0x00ab_cdef, me))
    }

    /// Decodes a DF18 with control field `cf` carrying `me`.
    pub(crate) fn df18(cf: u8, me: [u8; 7]) -> (ModesMessage, DecodeStats) {
        decode_frame(&mut decoder(), &frame(0x90 | cf, 0x00ab_cdef, me))
    }

    pub(crate) fn modes(list: &[NavModes]) -> NavModes {
        let mut modes = NavModes::default();
        for &mode in list {
            modes.insert(mode);
        }
        modes
    }

    /// `float` from the exact bit pattern the C harness prints with `%a`.
    pub(crate) fn bits(pattern: u32) -> f32 {
        f32::from_bits(pattern)
    }
}

use support::{bits, decode_frame, decode_hex, decoder, df17, df18, frame, me, modes};

// ---------------------------------------------------------------------------
// sdre-rust-adsb-parser's DF17 vectors.

#[test]
fn sdre_no_position_8000_feet() {
    // sdre: NoPosition { st: 0, altitude: Some(8000) }, for each of the
    // first two frames; the third is 7975.
    for (text, ca, airground, altitude) in [
        ("8DADC035002D8000000000B16E64", 5, AirGround::Airborne, 8000),
        (
            "8EADC035002D800000000059FDEC",
            6,
            AirGround::Uncertain,
            8000,
        ),
        (
            "8EADC035002D7000000000B02845",
            6,
            AirGround::Uncertain,
            7975,
        ),
    ] {
        let (mm, stats) = decode_hex(text);
        assert_eq!(mm.decode_result, DecodeResult::Accepted, "{text}");
        assert_eq!(stats, DecodeStats::default());
        assert_eq!(mm.addr, 0x00ad_c035);
        assert_eq!(mm.ca, ca);
        assert_eq!(mm.airground, airground);
        assert_eq!(mm.metype, 0);
        assert!(mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, altitude);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::Feet);
        assert!(mm.alt_q_bit);
        // No position, and surveillance status 0.
        assert!(!mm.cpr_valid);
        assert!(mm.alert_valid && mm.spi_valid && !mm.alert && !mm.spi);
        assert!(mm.accuracy.nic_b_valid && !mm.accuracy.nic_b);
    }
}

#[test]
fn sdre_airborne_position() {
    // sdre: Altitude { tc: 11, ss: NoCondition, saf_or_imf: 1, alt:
    // Some(24000), t: false, odd_flag: Even, lat_cpr: 83068, lon_cpr: 51030 }
    let (mm, stats) = decode_hex("8FA4955D597D8288F8C756559A37");
    assert_eq!(mm.decode_result, DecodeResult::Accepted);
    assert_eq!(stats, DecodeStats::default());
    assert_eq!(mm.metype, 11);
    assert_eq!(mm.ca, 7);
    assert!(mm.alert_valid && mm.spi_valid && !mm.alert && !mm.spi);
    assert!(mm.accuracy.nic_b_valid && mm.accuracy.nic_b);
    assert!(mm.baro_alt_valid);
    assert_eq!(mm.baro_alt, 24000);
    assert!(!mm.geom_alt_valid);
    assert!(mm.cpr_valid);
    assert_eq!(mm.cpr_type, CprType::Airborne);
    assert!(!mm.cpr_odd);
    assert_eq!(mm.cpr_lat, 83068);
    assert_eq!(mm.cpr_lon, 51030);
}

#[test]
fn sdre_identification() {
    // sdre: Identification { tc: A, ca: 2, cn: "N525BB" }. C keeps the two
    // padding spaces of the 8-character callsign; sdre trims them.
    let (mm, _) = decode_hex("8DA69B9C223B5CB5082820C97A87");
    assert_eq!(mm.metype, 4);
    assert_eq!(mm.mesub, 2);
    assert_eq!(&mm.callsign[..9], b"N525BB  \0");
    assert!(mm.callsign_valid);
    assert_eq!(mm.category, 0xa2);
    assert!(mm.category_valid);
}

#[test]
fn sdre_aircraft_status() {
    // sdre: AircraftStatus { sub_type: EmergencyPriorityStatus,
    // emergency_state: None, squawk: 25092 }. 25092 is 0x6204: the four
    // octal digits of squawk 6204, which C stores as `squawkHex` and
    // `squawkDec` 6204.
    let (mm, _) = decode_hex("8DAB44A7E10289000000008922C1");
    assert_eq!(mm.metype, 28);
    assert_eq!(mm.mesub, 1);
    assert!(mm.emergency_valid);
    assert_eq!(mm.emergency, Emergency::None);
    assert!(mm.squawk_valid);
    assert_eq!(mm.squawk_hex, 25092);
    assert_eq!(mm.squawk_dec, 6204);
    assert!(!mm.acas_ra_valid);
}

#[test]
fn sdre_target_state_and_status() {
    // sdre: subtype 1, is_fms Autopilot, altitude 28000, qnh 1013.6,
    // heading Valid 257.34375, nacp 10, nicbaro 1, sil 3, mode_validity
    // InvalidMode (so C leaves the mode bits alone, whatever they say).
    let (mm, _) = decode_hex("8DABEBE0EA36C866DD5C082732C5");
    assert_eq!(mm.metype, 29);
    assert_eq!(mm.mesub, 1);
    assert!(mm.nav.mcp_altitude_valid && !mm.nav.fms_altitude_valid);
    assert_eq!(mm.nav.mcp_altitude, 28000);
    assert!(mm.nav.qnh_valid);
    assert_eq!(mm.nav.qnh, 1013.6);
    assert!(mm.nav.heading_valid);
    assert_eq!(mm.nav.heading, 257.343_75);
    assert_eq!(mm.nav.heading_type, HeadingType::MagneticOrTrue);
    assert!(mm.accuracy.nac_p_valid);
    assert_eq!(mm.accuracy.nac_p, 10);
    assert!(mm.accuracy.nic_baro_valid && mm.accuracy.nic_baro);
    assert_eq!(mm.accuracy.sil, 3);
    assert_eq!(mm.accuracy.sil_type, SilType::Unknown);
    assert!(!mm.nav.modes_valid);
    assert_eq!(mm.nav.modes, NavModes::default());
}

#[test]
fn sdre_operational_status_airborne() {
    // sdre: acas 1, cdti 0, arv 1, ts 1, tc 0; operational mode: no TCAS RA,
    // no ident, single antenna flag, SDA Major (2); version 2; NIC supplement
    // A 0; NACp 10; GVA 2; SIL 3; NIC baro 1; HRD 0 (true north); SIL
    // supplement 0 (per hour).
    let (mm, _) = decode_hex("8DABBD47F8230006004AB87B5E9E");
    assert_eq!(mm.metype, 31);
    assert_eq!(mm.mesub, 0);
    assert!(mm.opstatus.valid);
    assert_eq!(mm.opstatus.version, 2);
    assert!(mm.opstatus.cc_acas && !mm.opstatus.cc_1090_in);
    assert!(mm.opstatus.cc_arv && mm.opstatus.cc_ts);
    assert_eq!(mm.opstatus.cc_tc, 0);
    assert!(!mm.opstatus.cc_uat_in);
    assert!(!mm.opstatus.om_acas_ra && !mm.opstatus.om_ident);
    assert!(mm.opstatus.om_saf);
    assert!(mm.accuracy.sda_valid);
    assert_eq!(mm.accuracy.sda, 2);
    assert!(mm.accuracy.nic_a_valid && !mm.accuracy.nic_a);
    assert_eq!(mm.accuracy.nac_p, 10);
    assert!(mm.accuracy.gva_valid);
    assert_eq!(mm.accuracy.gva, 2);
    assert_eq!(mm.accuracy.sil, 3);
    assert_eq!(mm.accuracy.sil_type, SilType::PerHour);
    assert!(mm.accuracy.nic_baro_valid && mm.accuracy.nic_baro);
    assert_eq!(mm.opstatus.hrd, HeadingType::True);
}

#[test]
fn sdre_operational_status_surface() {
    // sdre: capability class poa 0, es1090 0, b2_low 0, uat_in 0, nac_v 2,
    // nic_supplement_c 0; lw_codes 4; SDA Major; GPS antenna offset 135;
    // version 2; NIC supplement A 0; NACp 10; SIL 3; track_heading 1 (TAH:
    // movement reports the heading); HRD 0 (true north); SIL supplement 0.
    let (mm, _) = decode_hex("8CA231A6F9004402874A38F61073");
    assert_eq!(mm.metype, 31);
    assert_eq!(mm.mesub, 1);
    assert_eq!(mm.airground, AirGround::Ground);
    assert_eq!(mm.opstatus.version, 2);
    assert!(!mm.opstatus.cc_poa && !mm.opstatus.cc_1090_in);
    assert!(!mm.opstatus.cc_b2_low && !mm.opstatus.cc_uat_in);
    assert!(mm.accuracy.nac_v_valid);
    assert_eq!(mm.accuracy.nac_v, 2);
    assert!(mm.accuracy.nic_c_valid && !mm.accuracy.nic_c);
    assert!(mm.opstatus.cc_lw_valid);
    assert_eq!(mm.opstatus.cc_lw, 4);
    assert_eq!(mm.opstatus.cc_antenna_offset, 135);
    assert_eq!(mm.accuracy.sda, 2);
    assert!(!mm.accuracy.nic_a);
    assert_eq!(mm.accuracy.nac_p, 10);
    assert_eq!(mm.accuracy.sil, 3);
    assert_eq!(mm.accuracy.sil_type, SilType::PerHour);
    assert_eq!(mm.opstatus.hrd, HeadingType::True);
    assert_eq!(mm.opstatus.tah, HeadingType::True);
    // A surface message has no GVA and no NIC baro.
    assert!(!mm.accuracy.gva_valid && !mm.accuracy.nic_baro_valid);
}

#[test]
fn sdre_airborne_velocity() {
    // sdre: subtype 1, NACv 1, east 463 / north 110 knots (raw 464 / 111),
    // vertical rate raw 1, GNSS-baro difference 550. sdre computes a heading
    // of 76.724915 and a ground speed of 474.6841; C gets 76.72492 and
    // 474.68463 (it adds 0.5 under the root and rounds in float), and C wins.
    // sdre also calls the vertical rate source GNSS where the bit is set;
    // in C (and the standard) a set bit 36 is the barometric source.
    let (mm, _) = decode_hex("8DC05BCF9909CF0DD00417286F1E");
    assert_eq!(mm.metype, 19);
    assert_eq!(mm.mesub, 1);
    assert!(mm.accuracy.nac_v_valid);
    assert_eq!(mm.accuracy.nac_v, 1);
    assert!(mm.gs_valid);
    assert_eq!(mm.gs.v0, bits(0x43ed_57a2));
    assert_eq!(mm.gs.v2, mm.gs.v0);
    assert_eq!(mm.gs.selected, mm.gs.v0);
    assert!(mm.heading_valid);
    assert_eq!(mm.heading, bits(0x4299_7329));
    assert_eq!(mm.heading_type, HeadingType::GroundTrack);
    assert!(mm.baro_rate_valid && !mm.geom_rate_valid);
    assert_eq!(mm.baro_rate, 0);
    assert!(mm.geom_delta_valid);
    assert_eq!(mm.geom_delta, 550);
}

#[test]
fn sdre_frames_without_asserted_values_decode_to_what_c_decodes() {
    // sdre only checks that these decode. The expected values are from
    // `decode_dump`.

    // A second airborne velocity: east/north from 8DA1A3CC9909B814F004127F1107.
    let (mm, _) = decode_hex("8DA1A3CC9909B814F004127F1107");
    assert_eq!(mm.gs.selected, bits(0x43ea_ab2d));
    assert_eq!(mm.heading, bits(0x428a_92d5));
    assert_eq!(mm.geom_delta, 425);

    // A target state and status, MCP altitude 44992, QNH 1013.6, heading 247.5.
    let (mm, _) = decode_hex("8DA0CA2DEA57F866C15C088DEF6F");
    assert_eq!(mm.nav.mcp_altitude, 44992);
    assert_eq!(mm.nav.qnh, 1013.6);
    assert_eq!(mm.nav.heading, 247.5);
    assert_eq!(mm.accuracy.nac_p, 10);

    // An airborne operational status, version 2, like the one above without
    // the capability bits.
    let (mm, _) = decode_hex("8dae54caf8050002004ab867a40e");
    assert_eq!(mm.opstatus.version, 2);
    assert!(!mm.opstatus.cc_acas && !mm.opstatus.om_saf);
    assert!(mm.opstatus.cc_ts);
    assert_eq!(mm.accuracy.sda, 2);

    // sdre's surface position: type 8, movement 1 ("stopped"), heading 64/128
    // of a turn, even, CPR 47867 / 125066. C stores movement 1 as a valid
    // ground speed of zero.
    let (mm, _) = decode_hex("8CAAC4BB401C0175F7E88A134707");
    assert_eq!(mm.metype, 8);
    assert_eq!(mm.airground, AirGround::Ground);
    assert!(mm.gs_valid);
    assert_eq!(mm.gs.v0.to_bits(), 0);
    assert_eq!(mm.gs.v2.to_bits(), 0);
    assert!(mm.heading_valid);
    assert_eq!(mm.heading, 180.0);
    assert_eq!(mm.heading_type, HeadingType::TrackOrHeading);
    assert!(mm.cpr_valid);
    assert_eq!(mm.cpr_type, CprType::Surface);
    assert!(!mm.cpr_odd);
    assert_eq!(mm.cpr_lat, 47867);
    assert_eq!(mm.cpr_lon, 125_066);
}

// ---------------------------------------------------------------------------
// One vector per type code and subtype.

#[test]
fn identification_covers_every_category_and_character() {
    // TC 1 to 4 are categories D, C, B, A; the subtype is the number.
    for (metype, set) in [(1_u64, 0xd0_u32), (2, 0xc0), (3, 0xb0), (4, 0xa0)] {
        for mesub in 0..8_u64 {
            let (mm, _) = df17(me(&[
                (1, 5, metype),
                (6, 8, mesub),
                (9, 56, 0x0c30_c30c_30c3),
            ]));
            assert_eq!(mm.category, set | u32::try_from(mesub).unwrap());
            assert!(mm.category_valid);
            assert_eq!(&mm.callsign[..9], b"CCCCCCCC\0");
            assert!(mm.callsign_valid);
        }
    }

    // All 64 six-bit codes: the valid ones form the callsign, the rest do not.
    for code in 0..64_u64 {
        let all = [(9, 56, code << 42 | 1)];
        let (mm, _) = df17(me(&[(1, 5, 4), (6, 8, 0), all[0]]));
        let character = mm.callsign[0];
        let valid_character = matches!(character, b'A'..=b'Z' | b'-'..=b'9' | b' ' | b'@');
        // The other seven characters are '@' (0) and one 'A'; all valid.
        assert_eq!(mm.callsign_valid, valid_character, "code {code}");
        assert_eq!(mm.callsign[1], b'@');
    }
}

#[test]
fn surface_position_covers_the_movement_scale() {
    for metype in 5..=8_u64 {
        for movement in 0..128_u64 {
            let (mm, _) = df17(me(&[
                (1, 5, metype),
                (6, 12, movement),
                (13, 13, 1),
                (14, 20, movement),
                (22, 22, movement & 1),
                (23, 39, 0x1_2345),
                (40, 56, 0x0_6789),
            ]));
            assert_eq!(mm.airground, AirGround::Ground);
            assert!(mm.cpr_valid);
            assert_eq!(mm.cpr_type, CprType::Surface);
            assert_eq!(mm.gs_valid, (1..125).contains(&movement));
            assert!(mm.heading_valid);
            assert_eq!(mm.cpr_odd, movement & 1 == 1);
            assert_eq!(mm.cpr_lat, 0x1_2345);
            assert_eq!(mm.cpr_lon, 0x0_6789);
        }
    }

    // The tiers of the scale (both versions agree except in the slowest).
    for (movement, v0, v2) in [
        (0, 0.0, 0.0),
        (1, 0.0, 0.0),
        (2, 0.1875, 0.0625),
        (8, 0.9375, 0.927_083_3),
        (9, 1.125, 1.125),
        (13, 2.25, 2.25),
        (39, 15.5, 15.5),
        (94, 71.0, 71.0),
        (109, 102.5, 102.5),
        (123, 172.5, 172.5),
        (124, 180.0, 180.0),
        (125, 0.0, 0.0),
    ] {
        let (mm, _) = df17(me(&[(1, 5, 6), (6, 12, movement), (22, 22, 1)]));
        if movement == 0 || movement >= 125 {
            assert_eq!(mm.gs.v0.to_bits(), 0, "{movement}");
            assert_eq!(mm.gs.v2.to_bits(), 0, "{movement}");
        } else {
            assert_eq!(mm.gs.v0, v0, "{movement}");
            assert!((mm.gs.v2 - v2).abs() < 1e-6, "{movement}: {}", mm.gs.v2);
            assert_eq!(mm.gs.selected, mm.gs.v0);
        }
    }

    // The heading is seven bits of 360/128 degrees.
    for (heading, degrees) in [(0_u64, 0.0), (1, 2.8125), (64, 180.0), (127, 357.1875)] {
        let (mm, _) = df17(me(&[(1, 5, 5), (13, 13, 1), (14, 20, heading)]));
        assert_eq!(mm.heading, degrees);
    }
    let (mm, _) = df17(me(&[(1, 5, 5), (14, 20, 64)]));
    assert!(!mm.heading_valid);
}

#[test]
fn airborne_positions_by_type_code() {
    // Barometric altitude types, and the geometric altitude types 20 to 22.
    for metype in [0_u64, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 20, 21, 22] {
        let (mm, stats) = df17(me(&[
            (1, 5, metype),
            (9, 20, 0xc38),
            (22, 22, 1),
            (23, 39, 0x1_5555),
            (40, 56, 0x0_aaaa),
        ]));
        let geometric = (20..=22).contains(&metype);
        assert_eq!(stats.cpr_filtered, 0);
        assert_eq!(mm.baro_alt_valid, !geometric, "type {metype}");
        assert_eq!(mm.geom_alt_valid, geometric, "type {metype}");
        let altitude = if geometric { mm.geom_alt } else { mm.baro_alt };
        assert_eq!(altitude, 38000);
        assert!(mm.alt_q_bit);
        assert_eq!(mm.cpr_valid, metype != 0);
        if metype == 0 {
            assert_eq!((mm.cpr_lat, mm.cpr_lon), (0, 0));
        } else {
            assert_eq!(mm.cpr_type, CprType::Airborne);
            assert!(mm.cpr_odd);
            assert_eq!((mm.cpr_lat, mm.cpr_lon), (0x1_5555, 0xaaaa));
        }
    }
}

#[test]
fn the_cpr_filter_counts_through_the_decoder() {
    let zero_pattern = me(&[(1, 5, 15), (23, 39, 0x1_a000)]);
    let mut decoder = decoder();
    let mut stats = DecodeStats::default();
    for expected in 1..=3_u64 {
        let mut mm = ModesMessage {
            msg: frame(0x8d, 0x00ab_cdef, zero_pattern),
            msgbits: 112,
            ..ModesMessage::default()
        };
        decoder.decode(&mut mm, &mut stats);
        assert_eq!(stats.cpr_filtered, expected);
        assert!(!mm.cpr_valid);
        assert_eq!(mm.cpr_type, CprType::Invalid);
    }
    // A type 14 with the same bits is a real position.
    let mut mm = ModesMessage {
        msg: frame(0x8d, 0x00ab_cdef, me(&[(1, 5, 14), (23, 39, 0x1_a000)])),
        msgbits: 112,
        ..ModesMessage::default()
    };
    decoder.decode(&mut mm, &mut stats);
    assert_eq!(stats.cpr_filtered, 3);
    assert!(mm.cpr_valid);
}

#[test]
fn airborne_position_surveillance_status_and_altitude_encodings() {
    for (status, alert, spi_valid, spi) in [
        (0, false, true, false),
        (1, true, false, false),
        (2, true, false, false),
        (3, false, true, true),
    ] {
        let (mm, _) = df17(me(&[(1, 5, 11), (6, 7, status), (9, 20, 0xc38)]));
        assert!(mm.alert_valid);
        assert_eq!((mm.alert, mm.spi_valid, mm.spi), (alert, spi_valid, spi));
    }

    // Gillham encoding (Q bit clear): 0x080 is -1200 ft, 0x400 is invalid.
    let (mm, _) = df17(me(&[(1, 5, 11), (9, 20, 0x080)]));
    assert!(mm.baro_alt_valid);
    assert_eq!(mm.baro_alt, -1200);
    assert!(!mm.alt_q_bit);
    let (mm, _) = df17(me(&[(1, 5, 11), (9, 20, 0x400)]));
    assert!(!mm.baro_alt_valid);
    // A zero altitude field is "no altitude".
    let (mm, _) = df17(me(&[(1, 5, 11), (9, 20, 0)]));
    assert!(!mm.baro_alt_valid);
}

#[test]
fn airborne_velocity_subtypes() {
    // Subtype 1 (subsonic) and 2 (supersonic), four compass points: the raw
    // components are one more than the speed, and 4 times coarser for 2.
    for (sub, raw) in [(1_u64, 101_u64), (2, 101)] {
        for (ew_sign, ns_sign, track) in [
            (0_u64, 0_u64, 45.0_f32),
            (0, 1, 135.0),
            (1, 1, 225.0),
            (1, 0, 315.0),
        ] {
            let (mm, _) = df17(me(&[
                (1, 5, 19),
                (6, 8, sub),
                (14, 14, ew_sign),
                (15, 24, raw),
                (25, 25, ns_sign),
                (26, 35, raw),
            ]));
            assert!(mm.gs_valid);
            let sum = if sub == 1 { 20_000.5_f32 } else { 320_000.5 };
            assert_eq!(mm.gs.selected, sum.sqrt());
            // The exact bits of the track are compared with C in c_decode.rs.
            assert!(
                (mm.heading - track).abs() < 1e-4,
                "{} vs {track}",
                mm.heading
            );
            assert_eq!(mm.heading_type, HeadingType::GroundTrack);
        }
    }

    // Subtypes 3 and 4: heading and airspeed.
    for (sub, scale) in [(3_u64, 1_u32), (4, 4)] {
        let (mm, _) = df17(me(&[
            (1, 5, 19),
            (6, 8, sub),
            (14, 14, 1),
            (15, 24, 256),
            (25, 25, 0),
            (26, 35, 201),
        ]));
        assert!(mm.heading_valid);
        assert_eq!(mm.heading, 90.0);
        assert_eq!(mm.heading_type, HeadingType::MagneticOrTrue);
        assert!(mm.ias_valid && !mm.tas_valid);
        assert_eq!(mm.ias, 200 * scale);
        assert!(!mm.gs_valid);

        let (mm, _) = df17(me(&[(1, 5, 19), (6, 8, sub), (25, 25, 1), (26, 35, 201)]));
        assert!(mm.tas_valid && !mm.ias_valid);
        assert_eq!(mm.tas, 200 * scale);
        assert!(!mm.heading_valid);
    }

    // Other subtypes stop before NACv.
    for sub in [0_u64, 5, 6, 7] {
        let (mm, _) = df17(me(&[
            (1, 5, 19),
            (6, 8, sub),
            (11, 13, 7),
            (15, 24, 5),
            (26, 35, 5),
        ]));
        assert_eq!(u64::from(mm.mesub), sub);
        assert!(!mm.accuracy.nac_v_valid && !mm.gs_valid);
    }

    // Vertical rate, source, and the GNSS-baro difference.
    let (mm, _) = df17(me(&[
        (1, 5, 19),
        (6, 8, 1),
        (36, 36, 0),
        (37, 37, 1),
        (38, 46, 11),
        (49, 49, 0),
        (50, 56, 5),
    ]));
    assert!(mm.geom_rate_valid && !mm.baro_rate_valid);
    assert_eq!(mm.geom_rate, -640);
    assert_eq!(mm.geom_delta, 100);
    let (mm, _) = df17(me(&[
        (1, 5, 19),
        (6, 8, 1),
        (36, 36, 1),
        (38, 46, 511),
        (49, 49, 1),
        (50, 56, 127),
    ]));
    assert!(mm.baro_rate_valid && !mm.geom_rate_valid);
    assert_eq!(mm.baro_rate, 510 * 64);
    assert_eq!(mm.geom_delta, -126 * 25);
}

#[test]
fn test_message_squawk() {
    let (mm, _) = df17(me(&[(1, 5, 23), (6, 8, 7), (9, 21, 0x1800)]));
    assert_eq!(mm.mesub, 7);
    assert!(mm.squawk_valid);
    assert_eq!(mm.squawk_hex, 0x1010);
    assert_eq!(mm.squawk_dec, 1010);
    for sub in 0..7_u64 {
        let (mm, _) = df17(me(&[(1, 5, 23), (6, 8, sub), (9, 21, 0x1800)]));
        assert_eq!(u64::from(mm.mesub), sub);
        assert!(!mm.squawk_valid);
    }
}

#[test]
fn aircraft_status_subtypes() {
    for (emergency, expected) in [
        (0, Emergency::None),
        (1, Emergency::General),
        (2, Emergency::Lifeguard),
        (3, Emergency::MinFuel),
        (4, Emergency::Nordo),
        (5, Emergency::Unlawful),
        (6, Emergency::Downed),
        (7, Emergency::Reserved),
    ] {
        let (mm, _) = df17(me(&[
            (1, 5, 28),
            (6, 8, 1),
            (9, 11, emergency),
            (12, 24, 0x0289),
        ]));
        assert!(mm.emergency_valid);
        assert_eq!(mm.emergency, expected);
        assert_eq!(mm.squawk_hex, 0x6204);
    }
    let (mm, _) = df17(me(&[(1, 5, 28), (6, 8, 2)]));
    assert!(mm.acas_ra_valid && !mm.emergency_valid);
    for sub in [0_u64, 3, 4, 5, 6, 7] {
        let (mm, _) = df17(me(&[(1, 5, 28), (6, 8, sub), (9, 11, 3)]));
        assert!(!mm.emergency_valid && !mm.acas_ra_valid, "subtype {sub}");
    }
}

#[test]
fn target_state_version_1_and_2() {
    // Version 1, every field.
    let (mm, _) = df17(me(&[
        (1, 5, 29),
        (6, 7, 0),
        (8, 9, 3),
        (14, 15, 2),
        (16, 25, 500),
        (26, 27, 3),
        (28, 36, 359),
        (37, 37, 0),
        (38, 39, 1),
        (40, 43, 8),
        (44, 44, 1),
        (45, 46, 1),
        (52, 53, 2),
        (54, 56, 6),
    ]));
    assert_eq!(mm.nav.altitude_source, NavAltitudeSource::Fms);
    assert!(mm.nav.fms_altitude_valid && !mm.nav.mcp_altitude_valid);
    assert_eq!(mm.nav.fms_altitude, 49000);
    assert_eq!(mm.nav.heading, 359.0);
    assert_eq!(mm.nav.heading_type, HeadingType::MagneticOrTrue);
    assert!(mm.nav.modes_valid);
    assert_eq!(
        mm.nav.modes,
        modes(&[NavModes::VNAV, NavModes::LNAV, NavModes::TCAS])
    );
    assert_eq!(mm.accuracy.nac_p, 8);
    assert_eq!(mm.emergency, Emergency::Downed);
    assert!(mm.emergency_valid);

    // Version 2, every field.
    let (mm, _) = df17(me(&[
        (1, 5, 29),
        (6, 7, 1),
        (9, 9, 1),
        (10, 20, 1500),
        (21, 29, 511),
        (30, 30, 1),
        (31, 39, 384),
        (40, 43, 7),
        (44, 44, 1),
        (45, 46, 2),
        (47, 47, 1),
        (48, 54, 0x7f),
    ]));
    assert!(mm.nav.fms_altitude_valid && !mm.nav.mcp_altitude_valid);
    assert_eq!(mm.nav.fms_altitude, 1499 * 32);
    assert_eq!(mm.nav.qnh, 1208.0);
    assert_eq!(mm.nav.heading, 270.0);
    assert_eq!(
        mm.nav.modes,
        modes(&[
            NavModes::AUTOPILOT,
            NavModes::VNAV,
            NavModes::ALT_HOLD,
            NavModes::APPROACH,
            NavModes::TCAS,
            NavModes::LNAV,
        ])
    );
    assert_eq!(mm.accuracy.sil, 2);
    assert!(!mm.emergency_valid);
}

#[test]
fn operational_status_versions() {
    for (version, sub) in (0..3_u64).flat_map(|version| (0..2_u64).map(move |sub| (version, sub))) {
        let (mm, _) = df17(me(&[
            (1, 5, 31),
            (6, 8, sub),
            (11, 12, 3),
            (41, 43, version),
            (45, 48, 9),
        ]));
        assert!(mm.opstatus.valid);
        assert_eq!(u64::from(mm.opstatus.version), version);
        // Versions 1 and 2 have NIC A and NACp; version 0 has neither.
        assert_eq!(mm.accuracy.nic_a_valid, version > 0, "v{version} sub {sub}");
        assert_eq!(mm.accuracy.nac_p_valid, version > 0);
        if version > 0 {
            assert_eq!(mm.accuracy.nac_p, 9);
        }
    }
    // Version 0 reads its two capability bits only for an airborne message.
    let (mm, _) = df17(me(&[(1, 5, 31), (6, 8, 0), (12, 12, 0), (13, 13, 1)]));
    assert!(mm.opstatus.cc_acas && mm.opstatus.cc_cdti);
    let (mm, _) = df17(me(&[(1, 5, 31), (6, 8, 1), (12, 12, 0), (13, 13, 1)]));
    assert!(!mm.opstatus.cc_acas && !mm.opstatus.cc_cdti);
    // Subtypes 2 to 7 and type codes 24 to 27 and 30 decode nothing more.
    for sub in 2..8_u64 {
        let (mm, _) = df17(me(&[(1, 5, 31), (6, 8, sub), (41, 43, 2)]));
        assert!(!mm.opstatus.valid);
    }
    for metype in [24_u64, 25, 26, 27, 30] {
        let (mm, _) = df17(me(&[(1, 5, metype), (6, 56, 0x2_aaaa_aaaa_aaaa)]));
        assert_eq!(u64::from(mm.metype), metype);
        assert_eq!(mm.mesub, 0);
        assert!(!mm.opstatus.valid && !mm.category_valid && !mm.cpr_valid);
    }
}

// ---------------------------------------------------------------------------
// DF18 control fields.

#[test]
fn df18_control_fields() {
    let addr = 0x00ab_cdef;
    let non_icao = 0x0100_0000;
    // (CF, address type, source, address, decoded)
    for (cf, addrtype, source, address, decoded) in [
        (0, AddrType::AdsbIcaoNt, DataSource::Nt, addr, true),
        (
            1,
            AddrType::AdsbOther,
            DataSource::Adsb,
            addr | non_icao,
            true,
        ),
        (2, AddrType::TisbIcao, DataSource::Tisb, addr, true),
        (3, AddrType::TisbIcao, DataSource::Tisb, addr, false),
        (
            4,
            AddrType::Unknown,
            DataSource::Adsb,
            addr | non_icao,
            false,
        ),
        (
            5,
            AddrType::TisbOther,
            DataSource::Tisb,
            addr | non_icao,
            true,
        ),
        (6, AddrType::AdsrIcao, DataSource::Adsr, addr, true),
        (
            7,
            AddrType::Unknown,
            DataSource::Adsb,
            addr | non_icao,
            false,
        ),
    ] {
        let (mm, _) = df18(cf, me(&[(1, 5, 4), (6, 8, 3)]));
        assert_eq!(mm.cf, u32::from(cf));
        assert_eq!(mm.addrtype, addrtype, "CF {cf}");
        assert_eq!(mm.addr, address, "CF {cf}");
        assert_eq!(mm.metype, 4);
        assert_eq!(mm.category_valid, decoded, "CF {cf}");
        assert_eq!(mm.mesub, if decoded { 3 } else { 0 });
        // CF 1, 4 and 7 leave the source as the CRC stage set it.
        assert_eq!(mm.source, source, "CF {cf}");
    }
}

#[test]
fn the_imf_bit_marks_a_non_icao_address_in_tisb_and_adsr() {
    let addr = 0x00ab_cdef;
    // Airborne velocity (IMF at bit 9), surface position (bit 21), airborne
    // position (bit 8), aircraft status (bit 56), target state (bit 51), and
    // operational status (bit 56).
    let messages = [
        me(&[(1, 5, 19), (6, 8, 1), (9, 9, 1)]),
        me(&[(1, 5, 6), (21, 21, 1)]),
        me(&[(1, 5, 11), (8, 8, 1), (9, 20, 0xc38)]),
        me(&[(1, 5, 28), (6, 8, 1), (56, 56, 1)]),
        me(&[(1, 5, 29), (6, 7, 1), (51, 51, 1)]),
        me(&[(1, 5, 31), (6, 8, 0), (56, 56, 1)]),
    ];
    for message in messages {
        // Coarse TIS-B (CF 3) reads bit 1 instead; those are below.
        for (cf, expected) in [(2, AddrType::TisbTrackfile), (6, AddrType::AdsrOther)] {
            let (mm, _) = df18(cf, message);
            assert_eq!(mm.addr, addr | 0x0100_0000, "CF {cf} type {}", mm.metype);
            assert_eq!(mm.addrtype, expected);
        }
        // ADS-B from a non-transponder and DF17 do not read it.
        for decoded in [df18(0, message).0, df17(message).0] {
            assert_eq!(decoded.addr, addr, "type {}", decoded.metype);
        }
    }

    // Without the bit nothing changes.
    let (mm, _) = df18(2, me(&[(1, 5, 6), (21, 21, 0)]));
    assert_eq!((mm.addr, mm.addrtype), (addr, AddrType::TisbIcao));

    // Coarse TIS-B takes the first ME bit, the top bit of the type code.
    let (mm, _) = df18(3, me(&[(1, 5, 16)]));
    assert_eq!(
        (mm.addr, mm.addrtype),
        (addr | 0x0100_0000, AddrType::TisbTrackfile)
    );
    let (mm, _) = df18(3, me(&[(1, 5, 15)]));
    assert_eq!((mm.addr, mm.addrtype), (addr, AddrType::TisbIcao));
}

#[test]
fn df18_type_codes_run_the_same_decoders_as_df17() {
    for cf in [0_u8, 1, 2, 5, 6] {
        let (mm, _) = df18(cf, me(&[(1, 5, 11), (9, 20, 0xc38), (23, 39, 7)]));
        assert!(mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, 38000);
        assert_eq!(mm.cpr_lat, 7);
    }
}

// ---------------------------------------------------------------------------
// Mode A/C.

#[test]
fn mode_a_messages() {
    let decode = |mode_a: u32| {
        let mut mm = ModesMessage::default();
        decode_mode_a_message(&mut mm, mode_a);
        mm
    };

    let mm = decode(0x1200);
    assert_eq!(mm.source, DataSource::ModeAc);
    assert_eq!(mm.addrtype, AddrType::ModeA);
    assert_eq!(mm.msgtype, 77);
    assert_eq!(mm.msgbits, 16);
    assert_eq!(&mm.msg[..2], &[0x12, 0x00]);
    assert_eq!(&mm.verbatim[..2], &[0x12, 0x00]);
    assert_eq!(mm.addr, 0x0100_1200);
    assert_eq!((mm.squawk_hex, mm.squawk_dec), (0x1200, 1200));
    assert!(mm.squawk_valid && mm.spi_valid && !mm.spi);

    // The ident bit sets SPI, is dropped from the address, and suppresses
    // the altitude.
    let mm = decode(0x1280);
    assert!(mm.spi);
    assert_eq!(mm.addr, 0x0100_1200);
    assert!(!mm.baro_alt_valid);

    // Every altitude is a whole number of hundreds of feet.
    let mut valid = 0;
    for mode_a in 0..0x1_0000_u32 {
        let mm = decode(mode_a);
        assert_eq!(mm.squawk_hex, mode_a & 0x7777);
        if mm.baro_alt_valid {
            valid += 1;
            assert_eq!(mm.baro_alt % 100, 0);
            assert!(!mm.spi);
            assert_eq!(mm.baro_alt_unit, AltitudeUnit::Feet);
        }
    }
    // The valid Mode C codes are a small part of the 65536 values;
    // c_decode.rs compares every one with C.
    assert!(valid > 0);
}

// ---------------------------------------------------------------------------
// Decoder::config_mut.

#[test]
fn config_changes_between_frames_keep_the_icao_filter() {
    let mut decoder = decoder();
    decoder.icao_filter_mut().add(0x00ab_cdef);

    // A DF17 with a bad CRC stops at the rejection without decode_all...
    let mut bad = [0_u8; 14];
    bad[0] = 0x8d;
    bad[1] = 0xff;
    bad[4] = 0x20;
    let (mm, _) = decode_frame(&mut decoder, &bad);
    assert_eq!(mm.decode_result, DecodeResult::Bad);
    assert_eq!(mm.metype, 0);

    // ...and is decoded as far as it goes with it.
    decoder.config_mut().decode_all = DecodeAll::Enabled;
    assert_eq!(decoder.config().decode_all, DecodeAll::Enabled);
    let (mm, _) = decode_frame(&mut decoder, &bad);
    assert_eq!(mm.decode_result, DecodeResult::Bad);
    assert_eq!(mm.metype, 4);

    // The filter still has its entry after the change.
    decoder.config_mut().decode_all = DecodeAll::Disabled;
    let (mm, _) = decode_frame(&mut decoder, &frame(0x8d, 0x00ab_cdef, me(&[(1, 5, 4)])));
    assert_eq!(mm.decode_result, DecodeResult::Accepted);
    assert_eq!(
        decoder.icao_filter_mut().test(0x00ab_cdef),
        oxide1090_icao_filter::Membership::Present
    );
}
