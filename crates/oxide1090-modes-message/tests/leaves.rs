// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `ModesMessage` has every leaf of `struct modesMessage`, with the C-exact
//! type, and its default is C's zeroed struct.
//!
//! The leaf list is checked two ways: each entry reads the Rust field into a
//! binding of the expected type (a compile-time check that the field exists
//! with that type), and the names are compared with the dump list in
//! `harness/decode_dump.c`, so a leaf added to or removed from the C harness
//! fails this test.

use oxide1090_modes_message::{
    AddrType, AirGround, AltitudeUnit, CommBFormat, CprType, DataSource, DecodeResult, Emergency,
    HeadingType, ModesMessage, NavAltitudeSource, NavModes, SilType, TrackAngle,
};

/// The harness source, for the authoritative C leaf list.
const DECODE_DUMP_C: &str = include_str!("../../../harness/decode_dump.c");

/// Whether a value is C's zero for its type.
trait IsZero {
    fn is_zero(&self) -> bool;
}

macro_rules! zero_by_eq {
    ($($ty:ty => $zero:expr),+ $(,)?) => {
        $(impl IsZero for $ty {
            fn is_zero(&self) -> bool {
                *self == $zero
            }
        })+
    };
}

zero_by_eq!(bool => false, i8 => 0, u8 => 0, i32 => 0, u32 => 0, i64 => 0, u64 => 0);

impl IsZero for f32 {
    fn is_zero(&self) -> bool {
        self.to_bits() == 0
    }
}

impl IsZero for f64 {
    fn is_zero(&self) -> bool {
        self.to_bits() == 0
    }
}

impl<const N: usize> IsZero for [u8; N] {
    fn is_zero(&self) -> bool {
        self.iter().all(|&byte| byte == 0)
    }
}

impl IsZero for NavModes {
    fn is_zero(&self) -> bool {
        self.bits() == 0
    }
}

macro_rules! zero_by_c_value {
    ($($ty:ty),+ $(,)?) => {
        $(impl IsZero for $ty {
            fn is_zero(&self) -> bool {
                self.as_c() == 0
            }
        })+
    };
}

zero_by_c_value!(
    AddrType,
    AirGround,
    AltitudeUnit,
    CommBFormat,
    CprType,
    DataSource,
    DecodeResult,
    Emergency,
    HeadingType,
    NavAltitudeSource,
    SilType,
    TrackAngle,
);

/// Reads each listed field into a binding of its C-exact type, and returns the
/// C names in order, each with whether the field holds C's zero.
macro_rules! leaves {
    ($message:ident; $($name:literal => $ty:ty = $($field:ident).+;)+) => {{
        let mut leaves: Vec<(&'static str, bool)> = Vec::new();
        $({
            let value: $ty = $message.$($field).+;
            leaves.push(($name, IsZero::is_zero(&value)));
        })+
        leaves
    }};
}

/// The transport and addressing leaves, as `(C name, is C zero)`.
fn transport_leaves(m: &ModesMessage) -> Vec<(&'static str, bool)> {
    leaves! { m;
        "msg" => [u8; 14] = msg;
        "verbatim" => [u8; 14] = verbatim;
        "signalLevel" => f64 = signal_level;
        "timestamp" => i64 = timestamp;
        "sysTimestamp" => i64 = sys_timestamp;
        "receiverId" => u64 = receiver_id;
        "msgtype" => i32 = msgtype;
        "msgbits" => i32 = msgbits;
        "score" => i32 = score;
        "receiverCountMlat" => i32 = receiver_count_mlat;
        "mlatEPU" => i32 = mlat_epu;
        "correctedbits" => i32 = correctedbits;
        "decodeResult" => DecodeResult = decode_result;
        "crc" => u32 = crc;
        "addr" => u32 = addr;
        "maybe_addr" => u32 = maybe_addr;
        "addrtype" => AddrType = addrtype;
        "remote" => i8 = remote;
        "sbs_in" => i8 = sbs_in;
        "address_reliable" => i8 = address_reliable;
        "sbsMsgType" => i8 = sbs_msg_type;
        "reduce_forward" => i8 = reduce_forward;
        "garbage" => i8 = garbage;
        "duplicate" => i8 = duplicate;
        "duplicate_checked" => i8 = duplicate_checked;
        "pos_bad" => i8 = pos_bad;
        "pos_ignore" => i8 = pos_ignore;
        "pos_old" => i8 = pos_old;
        "pos_receiver_range_exceeded" => i8 = pos_receiver_range_exceeded;
        "trackUnreliable" => i8 = track_unreliable;
        "speedUnreliable" => i8 = speed_unreliable;
        "in_disc_cache" => i8 = in_disc_cache;
        "jsonPositionOutputEmit" => i8 = json_position_output_emit;
        "source" => DataSource = source;
    }
}

/// The raw protocol fields leaves, as `(C name, is C zero)`.
fn raw_leaves(m: &ModesMessage) -> Vec<(&'static str, bool)> {
    leaves! { m;
        "IID" => u32 = iid;
        "AA" => u32 = aa;
        "AC" => u32 = ac;
        "CA" => u32 = ca;
        "CC" => u32 = cc;
        "CF" => u32 = cf;
        "DR" => u32 = dr;
        "FS" => u32 = fs;
        "ID" => u32 = id;
        "KE" => u32 = ke;
        "ND" => u32 = nd;
        "RI" => u32 = ri;
        "SL" => u32 = sl;
        "UM" => u32 = um;
        "VS" => u32 = vs;
        "metype" => u32 = metype;
        "mesub" => u32 = mesub;
        "MB" => [u8; 7] = mb;
        "MD" => [u8; 10] = md;
        "ME" => [u8; 7] = me;
        "MV" => [u8; 7] = mv;
    }
}

/// The decoded validity flags leaves, as `(C name, is C zero)`.
fn flag_leaves(m: &ModesMessage) -> Vec<(&'static str, bool)> {
    leaves! { m;
        "baro_alt_valid" => bool = baro_alt_valid;
        "geom_alt_valid" => bool = geom_alt_valid;
        "track_valid" => bool = track_valid;
        "track_rate_valid" => bool = track_rate_valid;
        "heading_valid" => bool = heading_valid;
        "roll_valid" => bool = roll_valid;
        "gs_valid" => bool = gs_valid;
        "ias_valid" => bool = ias_valid;
        "tas_valid" => bool = tas_valid;
        "mach_valid" => bool = mach_valid;
        "baro_rate_valid" => bool = baro_rate_valid;
        "geom_rate_valid" => bool = geom_rate_valid;
        "squawk_valid" => bool = squawk_valid;
        "callsign_valid" => bool = callsign_valid;
        "cpr_valid" => bool = cpr_valid;
        "cpr_odd" => bool = cpr_odd;
        "cpr_decoded" => bool = cpr_decoded;
        "cpr_relative" => bool = cpr_relative;
        "category_valid" => bool = category_valid;
        "geom_delta_valid" => bool = geom_delta_valid;
        "from_mlat" => bool = from_mlat;
        "from_tisb" => bool = from_tisb;
        "spi_valid" => bool = spi_valid;
        "spi" => bool = spi;
        "alert_valid" => bool = alert_valid;
        "alert" => bool = alert;
        "emergency_valid" => bool = emergency_valid;
        "sbs_pos_valid" => bool = sbs_pos_valid;
        "alt_q_bit" => bool = alt_q_bit;
        "acas_ra_valid" => bool = acas_ra_valid;
        "geom_alt_derived" => bool = geom_alt_derived;
        "wind_valid" => bool = wind_valid;
        "oat_valid" => bool = oat_valid;
        "static_pressure_valid" => bool = static_pressure_valid;
        "turbulence_valid" => bool = turbulence_valid;
        "humidity_valid" => bool = humidity_valid;
        "met_source_valid" => bool = met_source_valid;
        "squawk_emergency_valid" => bool = squawk_emergency_valid;
        "squawk_emergency" => bool = squawk_emergency;
    }
}

/// The decoded values leaves, as `(C name, is C zero)`.
fn value_leaves(m: &ModesMessage) -> Vec<(&'static str, bool)> {
    leaves! { m;
        "baro_alt" => i32 = baro_alt;
        "baro_alt_unit" => AltitudeUnit = baro_alt_unit;
        "geom_alt" => i32 = geom_alt;
        "geom_alt_unit" => AltitudeUnit = geom_alt_unit;
        "geom_delta" => i32 = geom_delta;
        "heading" => f32 = heading;
        "heading_type" => HeadingType = heading_type;
        "track_rate" => f32 = track_rate;
        "roll" => f32 = roll;
        "gs.v0" => f32 = gs.v0;
        "gs.v2" => f32 = gs.v2;
        "gs.selected" => f32 = gs.selected;
        "ias" => u32 = ias;
        "tas" => u32 = tas;
        "mach" => f64 = mach;
        "baro_rate" => i32 = baro_rate;
        "geom_rate" => i32 = geom_rate;
        "callsign" => [u8; 16] = callsign;
        "squawkHex" => u32 = squawk_hex;
        "squawkDec" => u32 = squawk_dec;
        "category" => u32 = category;
        "emergency" => Emergency = emergency;
        "cpr_type" => CprType = cpr_type;
        "cpr_lat" => u32 = cpr_lat;
        "cpr_lon" => u32 = cpr_lon;
        "cpr_nucp" => u32 = cpr_nucp;
        "airground" => AirGround = airground;
        "decoded_lat" => f64 = decoded_lat;
        "decoded_lon" => f64 = decoded_lon;
        "decoded_nic" => u32 = decoded_nic;
        "decoded_rc" => u32 = decoded_rc;
        "distance_traveled" => f64 = distance_traveled;
        "receiver_distance" => f64 = receiver_distance;
        "calculated_track" => f32 = calculated_track;
        "wind_speed" => f32 = wind_speed;
        "wind_direction" => f32 = wind_direction;
        "oat" => f32 = oat;
        "static_pressure" => i32 = static_pressure;
        "turbulence" => i32 = turbulence;
        "humidity" => f32 = humidity;
        "met_source" => i32 = met_source;
        "commb_format" => CommBFormat = commb_format;
    }
}

/// The nested accuracy, opstatus, and nav leaves, as `(C name, is C zero)`.
fn nested_leaves(m: &ModesMessage) -> Vec<(&'static str, bool)> {
    leaves! { m;
        "accuracy.nic_a_valid" => bool = accuracy.nic_a_valid;
        "accuracy.nic_b_valid" => bool = accuracy.nic_b_valid;
        "accuracy.nic_c_valid" => bool = accuracy.nic_c_valid;
        "accuracy.nic_baro_valid" => bool = accuracy.nic_baro_valid;
        "accuracy.nac_p_valid" => bool = accuracy.nac_p_valid;
        "accuracy.nac_v_valid" => bool = accuracy.nac_v_valid;
        "accuracy.gva_valid" => bool = accuracy.gva_valid;
        "accuracy.sda_valid" => bool = accuracy.sda_valid;
        "accuracy.nic_a" => bool = accuracy.nic_a;
        "accuracy.nic_b" => bool = accuracy.nic_b;
        "accuracy.nic_c" => bool = accuracy.nic_c;
        "accuracy.nic_baro" => bool = accuracy.nic_baro;
        "accuracy.nac_p" => u32 = accuracy.nac_p;
        "accuracy.nac_v" => u32 = accuracy.nac_v;
        "accuracy.sil" => u32 = accuracy.sil;
        "accuracy.gva" => u32 = accuracy.gva;
        "accuracy.sda" => u32 = accuracy.sda;
        "accuracy.sil_type" => SilType = accuracy.sil_type;
        "opstatus.sil_type" => SilType = opstatus.sil_type;
        "opstatus.tah" => HeadingType = opstatus.tah;
        "opstatus.hrd" => HeadingType = opstatus.hrd;
        "opstatus.track_angle" => TrackAngle = opstatus.track_angle;
        "opstatus.cc_lw" => u32 = opstatus.cc_lw;
        "opstatus.cc_antenna_offset" => u32 = opstatus.cc_antenna_offset;
        "opstatus.valid" => bool = opstatus.valid;
        "opstatus.version" => u8 = opstatus.version;
        "opstatus.om_acas_ra" => bool = opstatus.om_acas_ra;
        "opstatus.om_ident" => bool = opstatus.om_ident;
        "opstatus.om_atc" => bool = opstatus.om_atc;
        "opstatus.om_saf" => bool = opstatus.om_saf;
        "opstatus.cc_acas" => bool = opstatus.cc_acas;
        "opstatus.cc_cdti" => bool = opstatus.cc_cdti;
        "opstatus.cc_1090_in" => bool = opstatus.cc_1090_in;
        "opstatus.cc_arv" => bool = opstatus.cc_arv;
        "opstatus.cc_ts" => bool = opstatus.cc_ts;
        "opstatus.cc_tc" => u8 = opstatus.cc_tc;
        "opstatus.cc_uat_in" => bool = opstatus.cc_uat_in;
        "opstatus.cc_poa" => bool = opstatus.cc_poa;
        "opstatus.cc_b2_low" => bool = opstatus.cc_b2_low;
        "opstatus.cc_lw_valid" => bool = opstatus.cc_lw_valid;
        "nav.fms_altitude" => u32 = nav.fms_altitude;
        "nav.mcp_altitude" => u32 = nav.mcp_altitude;
        "nav.qnh" => f32 = nav.qnh;
        "nav.heading" => f32 = nav.heading;
        "nav.heading_valid" => bool = nav.heading_valid;
        "nav.fms_altitude_valid" => bool = nav.fms_altitude_valid;
        "nav.mcp_altitude_valid" => bool = nav.mcp_altitude_valid;
        "nav.qnh_valid" => bool = nav.qnh_valid;
        "nav.modes_valid" => bool = nav.modes_valid;
        "nav.heading_type" => HeadingType = nav.heading_type;
        "nav.altitude_source" => NavAltitudeSource = nav.altitude_source;
        "nav.modes" => NavModes = nav.modes;
    }
}

/// Every C leaf in `struct modesMessage` order, as `(C name, is C zero)`.
fn leaves_of(m: &ModesMessage) -> Vec<(&'static str, bool)> {
    [
        transport_leaves(m),
        raw_leaves(m),
        flag_leaves(m),
        value_leaves(m),
        nested_leaves(m),
    ]
    .concat()
}

/// The leaf names `decode_dump.c`'s `dump_message` prints, in order.
fn harness_leaves() -> Option<Vec<String>> {
    let (_, rest) = DECODE_DUMP_C.split_once("static void dump_message")?;
    let (body, _) = rest.split_once(
        "
}
",
    )?;

    let mut names = Vec::new();
    for token in body.split_whitespace() {
        if let Some(inner) = token
            .strip_prefix("F(")
            .or_else(|| token.strip_prefix("H("))
            .and_then(|rest| rest.strip_suffix(')'))
        {
            names.push(inner.to_owned());
        } else if token.starts_with("dump_cstr(\"callsign\"") {
            names.push("callsign".to_owned());
        }
    }
    Some(names)
}

/// The C names of the leaves that do not hold C's zero.
fn non_zero_leaves(m: &ModesMessage) -> Vec<&'static str> {
    leaves_of(m)
        .into_iter()
        .filter(|&(_, is_zero)| !is_zero)
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn has_every_leaf_of_struct_modes_message() {
    let names: Vec<&str> = leaves_of(&ModesMessage::default())
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names.len(), 188);
    let harness = harness_leaves().expect("dump_message in decode_dump.c");
    assert_eq!(names, harness);
}

#[test]
fn default_is_c_zeroed_struct() {
    assert_eq!(
        non_zero_leaves(&ModesMessage::default()),
        Vec::<&str>::new()
    );
}

#[test]
fn default_addrtype_is_the_zero_enumerator() {
    // netGetMM (net_io.c:6950-6955) memsets the struct to zero, and the
    // decode harness does the same, so a message that decode rejects as all
    // zeros (mode_s.c:452) still holds ADDR_ADSB_ICAO. decodeModesMessage
    // assigns ADDR_UNKNOWN only at mode_s.c:469.
    let m = ModesMessage::default();
    assert_eq!(m.addrtype, AddrType::AdsbIcao);
    assert_eq!(m.addrtype.as_c(), 0);
}

#[test]
fn default_enum_members_are_the_c_invalid_values() {
    // The zero enumerators decode relies on (the audit's "zero-initialisation
    // is load-bearing" list).
    let m = ModesMessage::default();
    assert_eq!(m.airground, AirGround::Invalid);
    assert_eq!(m.nav.altitude_source, NavAltitudeSource::Invalid);
    assert_eq!(m.accuracy.sil_type, SilType::Invalid);
    assert_eq!(m.source, DataSource::Invalid);
    assert_eq!(m.decode_result, DecodeResult::Accepted);
    assert_eq!(m.commb_format, CommBFormat::Unknown);
}

#[test]
fn field_sizes_are_the_c_array_sizes() {
    // MODES_LONG_MSG_BYTES is 14 (readsb.h:127); the others are literal in
    // struct modesMessage (readsb.h:1062-1065, 1138).
    let m = ModesMessage::default();
    assert_eq!(m.msg.len(), 14);
    assert_eq!(m.verbatim.len(), 14);
    assert_eq!(m.mb.len(), 7);
    assert_eq!(m.md.len(), 10);
    assert_eq!(m.me.len(), 7);
    assert_eq!(m.mv.len(), 7);
    assert_eq!(m.callsign.len(), 16);
}

#[test]
fn a_changed_field_is_reported_non_zero() {
    // Guards the zero check itself against passing vacuously.
    let mut m = ModesMessage::default();
    m.nav.qnh = 1013.25;
    m.opstatus.cc_tc = 3;
    m.gs.selected = -0.0;
    m.decode_result = DecodeResult::Bad;
    assert_eq!(
        non_zero_leaves(&m),
        ["decodeResult", "gs.selected", "opstatus.cc_tc", "nav.qnh"]
    );
}
