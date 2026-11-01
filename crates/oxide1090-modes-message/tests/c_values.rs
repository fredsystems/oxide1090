// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Every enum's discriminants, `NavModes`' flags, `DecodeResult`, and the AIS
//! charset, against literals transcribed from the readsb sources at the parity
//! commit.

use oxide1090_modes_message::{
    AIS_CHARSET, AddrType, AirGround, AltitudeUnit, CommBFormat, CprType, DataSource, DecodeResult,
    Emergency, HeadingType, NavAltitudeSource, NavModes, SilType, TrackAngle,
};

#[test]
fn data_source_matches_readsb_h_163() {
    // readsb.h:163-178, implicit values counting from SOURCE_INVALID.
    let expected = [
        (DataSource::Invalid, 0),      // SOURCE_INVALID
        (DataSource::Indirect, 1),     // SOURCE_INDIRECT
        (DataSource::ModeAc, 2),       // SOURCE_MODE_AC
        (DataSource::Sbs, 3),          // SOURCE_SBS
        (DataSource::Mlat, 4),         // SOURCE_MLAT
        (DataSource::ModeS, 5),        // SOURCE_MODE_S
        (DataSource::Jaero, 6),        // SOURCE_JAERO
        (DataSource::ModeSChecked, 7), // SOURCE_MODE_S_CHECKED
        (DataSource::Tisb, 8),         // SOURCE_TISB
        (DataSource::Adsr, 9),         // SOURCE_ADSR
        (DataSource::Nt, 10),          // SOURCE_NT
        (DataSource::Adsb, 11),        // SOURCE_ADSB
        (DataSource::Prio, 12),        // SOURCE_PRIO
    ];
    for (variant, value) in expected {
        assert_eq!(variant.as_c(), value, "{variant:?}");
    }
    assert_eq!(DataSource::default().as_c(), 0);
}

#[test]
fn data_source_orders_by_c_value() {
    // C compares sources with `<`: higher value is higher priority.
    let ascending = [
        DataSource::Invalid,
        DataSource::Indirect,
        DataSource::ModeAc,
        DataSource::Sbs,
        DataSource::Mlat,
        DataSource::ModeS,
        DataSource::Jaero,
        DataSource::ModeSChecked,
        DataSource::Tisb,
        DataSource::Adsr,
        DataSource::Nt,
        DataSource::Adsb,
        DataSource::Prio,
    ];
    for pair in ascending.windows(2) {
        assert!(pair[0] < pair[1], "{:?} < {:?}", pair[0], pair[1]);
        assert!(pair[0].as_c() < pair[1].as_c());
    }
}

#[test]
fn addr_type_matches_readsb_h_183() {
    // readsb.h:183-203, explicit values.
    let expected = [
        (AddrType::AdsbIcao, 0),       // ADDR_ADSB_ICAO = 0
        (AddrType::AdsbIcaoNt, 1),     // ADDR_ADSB_ICAO_NT = 1
        (AddrType::AdsrIcao, 2),       // ADDR_ADSR_ICAO = 2
        (AddrType::TisbIcao, 3),       // ADDR_TISB_ICAO = 3
        (AddrType::Jaero, 4),          // ADDR_JAERO = 4
        (AddrType::Mlat, 5),           // ADDR_MLAT = 5
        (AddrType::Other, 6),          // ADDR_OTHER = 6
        (AddrType::ModeS, 7),          // ADDR_MODE_S = 7
        (AddrType::AdsbOther, 8),      // ADDR_ADSB_OTHER = 8
        (AddrType::AdsrOther, 9),      // ADDR_ADSR_OTHER = 9
        (AddrType::TisbTrackfile, 10), // ADDR_TISB_TRACKFILE = 10
        (AddrType::TisbOther, 11),     // ADDR_TISB_OTHER = 11
        (AddrType::ModeA, 12),         // ADDR_MODE_A = 12
        (AddrType::Unknown, 13),       // ADDR_UNKNOWN = 13
    ];
    for (variant, value) in expected {
        assert_eq!(variant.as_c(), value, "{variant:?}");
    }
    assert_eq!(AddrType::default().as_c(), 0);
}

#[test]
fn addr_type_orders_by_c_value() {
    // mode_s.c compares `addrtype >= ADDR_OTHER`.
    assert!(AddrType::Other >= AddrType::Other);
    assert!(AddrType::ModeS >= AddrType::Other);
    assert!(AddrType::Mlat < AddrType::Other);
    assert!(AddrType::Unknown > AddrType::ModeA);
}

#[test]
fn altitude_unit_matches_readsb_h_209() {
    // readsb.h:209-213, implicit values.
    assert_eq!(AltitudeUnit::Feet.as_c(), 0); // UNIT_FEET
    assert_eq!(AltitudeUnit::Meters.as_c(), 1); // UNIT_METERS
    assert_eq!(AltitudeUnit::default().as_c(), 0);
}

#[test]
fn air_ground_matches_readsb_h_221() {
    // readsb.h:221-227, explicit values.
    assert_eq!(AirGround::Invalid.as_c(), 0); // AG_INVALID = 0
    assert_eq!(AirGround::Ground.as_c(), 1); // AG_GROUND = 1
    assert_eq!(AirGround::Airborne.as_c(), 2); // AG_AIRBORNE = 2
    assert_eq!(AirGround::Uncertain.as_c(), 3); // AG_UNCERTAIN = 3
    assert_eq!(AirGround::default().as_c(), 0);
}

#[test]
fn sil_type_matches_readsb_h_229() {
    // readsb.h:229-232, implicit values.
    assert_eq!(SilType::Invalid.as_c(), 0); // SIL_INVALID
    assert_eq!(SilType::Unknown.as_c(), 1); // SIL_UNKNOWN
    assert_eq!(SilType::PerSample.as_c(), 2); // SIL_PER_SAMPLE
    assert_eq!(SilType::PerHour.as_c(), 3); // SIL_PER_HOUR
    assert_eq!(SilType::default().as_c(), 0);
}

#[test]
fn cpr_type_matches_readsb_h_234() {
    // readsb.h:234-237, implicit values.
    assert_eq!(CprType::Invalid.as_c(), 0); // CPR_INVALID
    assert_eq!(CprType::Surface.as_c(), 1); // CPR_SURFACE
    assert_eq!(CprType::Airborne.as_c(), 2); // CPR_AIRBORNE
    assert_eq!(CprType::Coarse.as_c(), 3); // CPR_COARSE
    assert_eq!(CprType::default().as_c(), 0);
}

#[test]
fn heading_type_matches_readsb_h_244() {
    // readsb.h:244-252, implicit values.
    assert_eq!(HeadingType::Invalid.as_c(), 0); // HEADING_INVALID
    assert_eq!(HeadingType::GroundTrack.as_c(), 1); // HEADING_GROUND_TRACK
    assert_eq!(HeadingType::True.as_c(), 2); // HEADING_TRUE
    assert_eq!(HeadingType::Magnetic.as_c(), 3); // HEADING_MAGNETIC
    assert_eq!(HeadingType::MagneticOrTrue.as_c(), 4); // HEADING_MAGNETIC_OR_TRUE
    assert_eq!(HeadingType::TrackOrHeading.as_c(), 5); // HEADING_TRACK_OR_HEADING
    assert_eq!(HeadingType::default().as_c(), 0);
}

#[test]
fn comm_b_format_matches_readsb_h_254() {
    // readsb.h:254-266, implicit values.
    let expected = [
        (CommBFormat::Unknown, 0),                // COMMB_UNKNOWN
        (CommBFormat::Ambiguous, 1),              // COMMB_AMBIGUOUS
        (CommBFormat::EmptyResponse, 2),          // COMMB_EMPTY_RESPONSE
        (CommBFormat::DatalinkCaps, 3),           // COMMB_DATALINK_CAPS
        (CommBFormat::GicbCaps, 4),               // COMMB_GICB_CAPS
        (CommBFormat::AircraftIdent, 5),          // COMMB_AIRCRAFT_IDENT
        (CommBFormat::AcasRa, 6),                 // COMMB_ACAS_RA
        (CommBFormat::VerticalIntent, 7),         // COMMB_VERTICAL_INTENT
        (CommBFormat::TrackTurn, 8),              // COMMB_TRACK_TURN
        (CommBFormat::HeadingSpeed, 9),           // COMMB_HEADING_SPEED
        (CommBFormat::MeteorologicalRoutine, 10), // COMMB_METEOROLOGICAL_ROUTINE
    ];
    for (variant, value) in expected {
        assert_eq!(variant.as_c(), value, "{variant:?}");
    }
    assert_eq!(CommBFormat::default().as_c(), 0);
}

#[test]
fn nav_modes_flags_match_readsb_h_268() {
    // readsb.h:268-276, explicit values.
    assert_eq!(NavModes::AUTOPILOT.bits(), 1); // NAV_MODE_AUTOPILOT = 1
    assert_eq!(NavModes::VNAV.bits(), 2); // NAV_MODE_VNAV = 2
    assert_eq!(NavModes::ALT_HOLD.bits(), 4); // NAV_MODE_ALT_HOLD = 4
    assert_eq!(NavModes::APPROACH.bits(), 8); // NAV_MODE_APPROACH = 8
    assert_eq!(NavModes::LNAV.bits(), 16); // NAV_MODE_LNAV = 16
    assert_eq!(NavModes::TCAS.bits(), 32); // NAV_MODE_TCAS = 32
    assert_eq!(NavModes::default().bits(), 0);
}

#[test]
fn nav_modes_insert_and_contains() {
    let mut modes = NavModes::default();
    assert!(!modes.contains(NavModes::VNAV));

    modes.insert(NavModes::VNAV);
    modes.insert(NavModes::TCAS);
    assert_eq!(modes.bits(), 2 | 32);
    assert!(modes.contains(NavModes::VNAV));
    assert!(modes.contains(NavModes::TCAS));
    assert!(!modes.contains(NavModes::LNAV));
    assert!(modes.contains(NavModes(2 | 32)));
    assert!(!modes.contains(NavModes(2 | 16)));

    // Inserting a flag twice is `|=`, not a toggle.
    modes.insert(NavModes::VNAV);
    assert_eq!(modes.bits(), 2 | 32);

    // Every flag at once still fits the u8.
    for flag in [
        NavModes::AUTOPILOT,
        NavModes::VNAV,
        NavModes::ALT_HOLD,
        NavModes::APPROACH,
        NavModes::LNAV,
        NavModes::TCAS,
    ] {
        modes.insert(flag);
    }
    assert_eq!(modes.bits(), 63);
}

#[test]
fn emergency_matches_readsb_h_280() {
    // readsb.h:280-290, explicit values.
    assert_eq!(Emergency::None.as_c(), 0); // EMERGENCY_NONE = 0
    assert_eq!(Emergency::General.as_c(), 1); // EMERGENCY_GENERAL = 1
    assert_eq!(Emergency::Lifeguard.as_c(), 2); // EMERGENCY_LIFEGUARD = 2
    assert_eq!(Emergency::MinFuel.as_c(), 3); // EMERGENCY_MINFUEL = 3
    assert_eq!(Emergency::Nordo.as_c(), 4); // EMERGENCY_NORDO = 4
    assert_eq!(Emergency::Unlawful.as_c(), 5); // EMERGENCY_UNLAWFUL = 5
    assert_eq!(Emergency::Downed.as_c(), 6); // EMERGENCY_DOWNED = 6
    assert_eq!(Emergency::Reserved.as_c(), 7); // EMERGENCY_RESERVED = 7
    assert_eq!(Emergency::default().as_c(), 0);
}

#[test]
fn nav_altitude_source_matches_readsb_h_292() {
    // readsb.h:292-298, implicit values.
    assert_eq!(NavAltitudeSource::Invalid.as_c(), 0); // NAV_ALT_INVALID
    assert_eq!(NavAltitudeSource::Unknown.as_c(), 1); // NAV_ALT_UNKNOWN
    assert_eq!(NavAltitudeSource::Aircraft.as_c(), 2); // NAV_ALT_AIRCRAFT
    assert_eq!(NavAltitudeSource::Mcp.as_c(), 3); // NAV_ALT_MCP
    assert_eq!(NavAltitudeSource::Fms.as_c(), 4); // NAV_ALT_FMS
    assert_eq!(NavAltitudeSource::default().as_c(), 0);
}

#[test]
fn track_angle_matches_readsb_h_1209() {
    // readsb.h:1209-1212, the anonymous enum of `opstatus.track_angle`, implicit values.
    assert_eq!(TrackAngle::Heading.as_c(), 0); // ANGLE_HEADING
    assert_eq!(TrackAngle::Track.as_c(), 1); // ANGLE_TRACK
    assert_eq!(TrackAngle::default().as_c(), 0);
}

#[test]
fn decode_result_matches_mode_s_c_430() {
    // mode_s.c:430-432 (the comment above `decode_return`) and the
    // `decode_return(...)` calls at mode_s.c:453-595.
    assert_eq!(DecodeResult::Accepted.as_c(), 0); //  0: all OK
    assert_eq!(DecodeResult::UnknownAddress.as_c(), -1); // -1: could not validate the CRC against a known ICAO
    assert_eq!(DecodeResult::Bad.as_c(), -2); // -2: bad message or unrepairable CRC error
    assert_eq!(DecodeResult::default().as_c(), 0); // mode_s.c:449, `mm->decodeResult = 0`
}

#[test]
fn ais_charset_is_the_c_string() {
    // ais_charset.c:26, char ais_charset[65] =
    //   "@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_ !\"#$%&'()*+,-./0123456789:;<=>?";
    let c_string = "@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_ !\"#$%&'()*+,-./0123456789:;<=>?";
    assert_eq!(AIS_CHARSET.as_slice(), c_string.as_bytes());
    assert_eq!(AIS_CHARSET.len(), 64);
}

#[test]
fn ais_charset_is_the_six_bit_ascii_layout() {
    // Codes 0-31 are ASCII 0x40-0x5f, codes 32-63 are ASCII 0x20-0x3f.
    for (code, &byte) in AIS_CHARSET.iter().enumerate() {
        let code = u8::try_from(code).unwrap();
        let expected = if code < 32 { 0x40 + code } else { code };
        assert_eq!(byte, expected, "code {code}");
    }
}
