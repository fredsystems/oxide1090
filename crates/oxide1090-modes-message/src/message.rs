// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb.h, which carries:
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// readsb.h: main program header
//
// Copyright (c) 2019 Michael Wolf <michael@mictronics.de>
//
// This code is based on a detached fork of dump1090-fa.
//
// Copyright (c) 2014-2016 Oliver Jowett <oliver@mutability.co.uk>
//
// This file incorporates work covered by the following copyright and
// license:
//
// Copyright (C) 2012 by Salvatore Sanfilippo <antirez@gmail.com>
//
// All rights reserved. (BSD-style terms, as in readsb.h.)

//! The decoded message itself.

use crate::accuracy::Accuracy;
use crate::altitude::{AirGround, AltitudeUnit};
use crate::commb::CommBFormat;
use crate::cpr::CprType;
use crate::decode_result::DecodeResult;
use crate::emergency::Emergency;
use crate::heading::HeadingType;
use crate::nav::Nav;
use crate::opstatus::OpStatus;
use crate::source::{AddrType, DataSource};

/// The length in bytes of a long Mode S message (`MODES_LONG_MSG_BYTES`, readsb.h:127).
pub const MODES_LONG_MSG_BYTES: usize = 14;

/// Groundspeed, in knots (the anonymous `gs` struct of `struct modesMessage`, readsb.h:1124-1132).
///
/// Reported directly or computed from the east-west and north-south velocity.
/// For surface movement `v0` and `v2` have different interpretations for
/// ADS-B version 0 and 2; both fields are populated. The tracking layer
/// updates `selected`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GroundSpeed {
    /// Version 0 interpretation.
    pub v0: f32,
    /// Version 2 interpretation.
    pub v2: f32,
    /// The interpretation selected by the tracking layer.
    pub selected: f32,
}

/// A decoded Mode S message (`struct modesMessage`, readsb.h:1001-1258).
///
/// One public field per leaf member of the C struct, in C declaration order,
/// named as the C member in `snake_case` (`IID` is `iid`, `squawkHex` is
/// `squawk_hex`, `mlatEPU` is `mlat_epu`). Nested C structs are nested
/// structs. Types are C-exact: `float` is `f32`, `double` is `f64`, `int` is
/// `i32`, `unsigned` is `u32`, `int8_t` is `i8`, `char` is `u8`.
///
/// Fields are plain data with no invariants of their own; whichever stage
/// owns a field sets it (decode, Comm-B, tracking, or the network input
/// layer), as in C.
///
/// The three pointer members `client`, `aircraft`, and `messageBuffer` are
/// omitted. They are runtime links to the network client, the tracked
/// aircraft, and the message's batch buffer, set by the network and tracking
/// stages that own those objects; no decode function reads or writes them.
///
/// The default value is C's zeroed struct, which is what `netGetMM`
/// produces (`memset(mm, 0, ...)`). That makes `addrtype` the zero
/// enumerator, [`AddrType::AdsbIcao`], not [`AddrType::Unknown`]:
/// `decodeModesMessage` assigns `Unknown` itself once it gets past the
/// all-zero-frame check, so a rejected all-zero frame keeps the zero value.
#[expect(
    clippy::struct_excessive_bools,
    reason = "the bools mirror C bool members of the decoded wire message (layout boundary, oxide1090-state-representation); each is dumped as 0/1 by the C harness"
)]
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModesMessage {
    // Generic fields
    /// Binary message.
    pub msg: [u8; MODES_LONG_MSG_BYTES],
    /// Binary message, as originally received before correction.
    pub verbatim: [u8; MODES_LONG_MSG_BYTES],
    /// RSSI, in the range [0..1], as a fraction of full-scale power.
    pub signal_level: f64,

    /// Timestamp of the message (12MHz clock).
    pub timestamp: i64,
    /// Timestamp of the message (system time).
    pub sys_timestamp: i64,
    /// Receiver id; zero if not transmitted.
    pub receiver_id: u64,
    /// Downlink format number.
    pub msgtype: i32,
    /// Number of bits in message.
    pub msgbits: i32,
    /// Scoring from `scoreModesMessage`, if used.
    pub score: i32,
    /// Number of receivers for MLAT messages.
    pub receiver_count_mlat: i32,
    /// Estimated position uncertainty.
    pub mlat_epu: i32,
    /// Number of bits corrected.
    pub correctedbits: i32,
    /// What `decodeModesMessage` returned.
    pub decode_result: DecodeResult,
    /// Message CRC.
    pub crc: u32,
    /// Address announced.
    pub addr: u32,
    /// Probably the address, good chance to be wrong.
    pub maybe_addr: u32,
    /// Address format / source.
    pub addrtype: AddrType,
    /// If set, this message is from a remote station.
    pub remote: i8,
    /// Signifies this message is coming from basestation input.
    pub sbs_in: i8,
    /// The address is trusted to be the aircraft's.
    pub address_reliable: i8,
    /// SBS message type.
    pub sbs_msg_type: i8,
    /// Forward this message for reduced beast output.
    pub reduce_forward: i8,
    /// From garbage receiver.
    pub garbage: i8,
    /// Associated position is a duplicate.
    pub duplicate: i8,
    /// Duplicate check done.
    pub duplicate_checked: i8,
    /// `speed_check` failed.
    pub pos_bad: i8,
    /// Associated position is old / delayed / misc error.
    pub pos_ignore: i8,
    /// Associated position is old / delayed / misc error.
    pub pos_old: i8,
    /// `pos_receiver_range_exceeded`, set by tracking.
    pub pos_receiver_range_exceeded: i8,
    /// Track reliability adjustment: -1, 0, or +1.
    pub track_unreliable: i8,
    /// Speed reliability adjustment: -1, 0, or +1.
    pub speed_unreliable: i8,
    /// `in_disc_cache`, set by tracking.
    pub in_disc_cache: i8,
    /// `jsonPositionOutputEmit`, set by tracking.
    pub json_position_output_emit: i8,
    /// Characterizes the overall message source.
    pub source: DataSource,

    // Raw data, just extracted directly from the message.
    // The names reflect the field names in Annex 4.
    /// Extracted from CRC of DF11s.
    pub iid: u32,
    /// Raw field `AA`.
    pub aa: u32,
    /// Raw field `AC`.
    pub ac: u32,
    /// Raw field `CA`.
    pub ca: u32,
    /// Raw field `CC`.
    pub cc: u32,
    /// Raw field `CF`.
    pub cf: u32,
    /// Raw field `DR`.
    pub dr: u32,
    /// Raw field `FS`.
    pub fs: u32,
    /// Raw field `ID`.
    pub id: u32,
    /// Raw field `KE`.
    pub ke: u32,
    /// Raw field `ND`.
    pub nd: u32,
    /// Raw field `RI`.
    pub ri: u32,
    /// Raw field `SL`.
    pub sl: u32,
    /// Raw field `UM`.
    pub um: u32,
    /// Raw field `VS`.
    pub vs: u32,
    /// DF17/18 ME type.
    pub metype: u32,
    /// DF17/18 ME subtype.
    pub mesub: u32,

    /// Raw field `MB` (DF20/21).
    pub mb: [u8; 7],
    /// Raw field `MD` (DF24-31).
    pub md: [u8; 10],
    /// Raw field `ME` (DF17/18).
    pub me: [u8; 7],
    /// Raw field `MV` (DF16).
    pub mv: [u8; 7],

    // Decoded data
    /// `baro_alt` is valid.
    pub baro_alt_valid: bool,
    /// `geom_alt` is valid.
    pub geom_alt_valid: bool,
    /// Track is valid.
    pub track_valid: bool,
    /// `track_rate` is valid.
    pub track_rate_valid: bool,
    /// `heading` is valid.
    pub heading_valid: bool,
    /// `roll` is valid.
    pub roll_valid: bool,
    /// Groundspeed is valid.
    pub gs_valid: bool,
    /// `ias` is valid.
    pub ias_valid: bool,
    /// `tas` is valid.
    pub tas_valid: bool,
    /// `mach` is valid.
    pub mach_valid: bool,
    /// `baro_rate` is valid.
    pub baro_rate_valid: bool,
    /// `geom_rate` is valid.
    pub geom_rate_valid: bool,
    /// Squawk is valid.
    pub squawk_valid: bool,
    /// `callsign` is valid.
    pub callsign_valid: bool,
    /// The CPR fields are valid.
    pub cpr_valid: bool,
    /// The CPR frame is odd.
    pub cpr_odd: bool,
    /// The decoded position fields are valid.
    pub cpr_decoded: bool,
    /// The position was decoded relative to a reference.
    pub cpr_relative: bool,
    /// `category` is valid.
    pub category_valid: bool,
    /// `geom_delta` is valid.
    pub geom_delta_valid: bool,
    /// From MLAT.
    pub from_mlat: bool,
    /// From TIS-B.
    pub from_tisb: bool,
    /// `spi` is valid.
    pub spi_valid: bool,
    /// Special position identification.
    pub spi: bool,
    /// `alert` is valid.
    pub alert_valid: bool,
    /// Alert.
    pub alert: bool,
    /// `emergency` is valid.
    pub emergency_valid: bool,
    /// The SBS position is valid.
    pub sbs_pos_valid: bool,
    /// Altitude Q bit.
    pub alt_q_bit: bool,
    /// ACAS RA is valid.
    pub acas_ra_valid: bool,
    /// The geometric altitude was derived.
    pub geom_alt_derived: bool,
    /// Wind is valid.
    pub wind_valid: bool,
    /// `oat` is valid.
    pub oat_valid: bool,
    /// `static_pressure` is valid.
    pub static_pressure_valid: bool,
    /// `turbulence` is valid.
    pub turbulence_valid: bool,
    /// `humidity` is valid.
    pub humidity_valid: bool,
    /// `met_source` is valid.
    pub met_source_valid: bool,

    /// The squawk emergency flag is valid.
    pub squawk_emergency_valid: bool,
    /// The squawk indicates an emergency.
    pub squawk_emergency: bool,

    // valid if baro_alt_valid:
    /// Altitude in either feet or meters.
    pub baro_alt: i32,
    /// The unit used for `baro_alt`.
    pub baro_alt_unit: AltitudeUnit,

    // valid if geom_alt_valid:
    /// Altitude in either feet or meters.
    pub geom_alt: i32,
    /// The unit used for `geom_alt`.
    pub geom_alt_unit: AltitudeUnit,

    // the following fields are valid if the corresponding _valid field is set:
    /// Difference between geometric and baro altitude.
    pub geom_delta: i32,
    /// Ground track or heading, degrees (0-359); reported directly or computed from the east-west and north-south velocity.
    pub heading: f32,
    /// How to interpret `heading`.
    pub heading_type: HeadingType,
    /// Rate of change of track, degrees/second.
    pub track_rate: f32,
    /// Roll, degrees, negative is left roll.
    pub roll: f32,

    /// Groundspeed, kts.
    pub gs: GroundSpeed,
    /// Indicated airspeed, kts.
    pub ias: u32,
    /// True airspeed, kts.
    pub tas: u32,
    /// Mach number.
    pub mach: f64,
    /// Rate of change of barometric altitude, feet/minute.
    pub baro_rate: i32,
    /// Rate of change of geometric (GNSS / INS) altitude, feet/minute.
    pub geom_rate: i32,
    /// 8 chars flight number, NUL-terminated (`char callsign[16]`).
    pub callsign: [u8; 16],
    /// 13 bits identity (squawk), encoded as 4 hex digits.
    pub squawk_hex: u32,
    /// Squawk as a decimal number.
    pub squawk_dec: u32,
    /// A0 - D7 encoded as a single hex byte.
    pub category: u32,
    /// Emergency/priority status.
    pub emergency: Emergency,

    // valid if cpr_valid
    /// The encoding type used (surface, airborne, coarse TIS-B).
    pub cpr_type: CprType,
    /// Non decoded latitude.
    pub cpr_lat: u32,
    /// Non decoded longitude.
    pub cpr_lon: u32,
    /// NUCp/NIC value implied by message type.
    pub cpr_nucp: u32,

    /// Air/ground state.
    pub airground: AirGround,

    // valid if cpr_decoded:
    /// Decoded latitude.
    pub decoded_lat: f64,
    /// Decoded longitude.
    pub decoded_lon: f64,
    /// Decoded NIC.
    pub decoded_nic: u32,
    /// Decoded RC.
    pub decoded_rc: u32,

    /// Set in `speed_check`; zero is invalid.
    pub distance_traveled: f64,
    /// Distance to receiver.
    pub receiver_distance: f64,
    /// Set in `speed_check`; -1 is invalid.
    pub calculated_track: f32,

    // meteorological
    /// Wind speed.
    pub wind_speed: f32,
    /// Wind direction.
    pub wind_direction: f32,
    /// Outside air temperature.
    pub oat: f32,
    /// Static pressure.
    pub static_pressure: i32,
    /// Turbulence.
    pub turbulence: i32,
    /// Humidity.
    pub humidity: f32,
    /// Meteorological source.
    pub met_source: i32,

    /// Inferred format of a Comm-B message.
    pub commb_format: CommBFormat,

    // various integrity/accuracy things
    /// Integrity and accuracy indicators.
    pub accuracy: Accuracy,

    // Operational Status
    /// ADS-B operational status.
    pub opstatus: OpStatus,

    // combined:
    //   Target State & Status (ADS-B V2 only)
    //   Comm-B BDS4,0 Vertical Intent
    /// Navigation targets.
    pub nav: Nav,
}
