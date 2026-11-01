// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The field dump of the C harnesses, rendered from a [`ModesMessage`].
//!
//! `harness/decode_dump.c` and `harness/commb_dump.c` print every leaf of
//! `struct modesMessage` as one `name=value` line. [`render_fields`] produces
//! exactly those lines from the Rust message, so a differential test can
//! compare the two byte for byte.
//!
//! The format is the harness's:
//!
//! - integers (including `bool`s and enums, as their C values) in decimal,
//!   with the signedness of the C member;
//! - `float` (promoted to `double` first, as the C variadic call does) and
//!   `double` as a glibc `%a` hex float, see [`format_hex_float`];
//! - `msg`, `verbatim`, `MB`, `MD`, `ME`, and `MV` as lowercase hex;
//! - `callsign` as the text up to the first NUL, at most 8 bytes, between
//!   double quotes, bytes 0x20-0x7e literal except `"` and `\` and everything
//!   else as `\xHH`.
//!
//! This module exists only behind the `c-dump` cargo feature, which is off by
//! default and is enabled through dev-dependencies by the crates that run a
//! differential test.

use std::fmt::Write as _;

use crate::ModesMessage;

/// Formats a `double` exactly as glibc's `printf("%a", value)` does.
///
/// - zero is `0x0p+0` (`-0x0p+0` for negative zero);
/// - a normal number is `0x1.<fraction>p<exponent>` with the fraction in
///   lowercase hex and trailing zero digits dropped (the point goes too when
///   nothing is left), e.g. `0x1.4p+2` and `0x1p-1`;
/// - a subnormal is `0x0.<fraction>p-1022`;
/// - infinities are `inf` and `-inf`, and NaNs are `nan` and `-nan` by their
///   sign bit (the payload is not printed).
///
/// # Examples
///
/// ```
/// use oxide1090_modes_message::c_dump::format_hex_float;
///
/// assert_eq!(format_hex_float(10.0), "0x1.4p+3");
/// assert_eq!(format_hex_float(-0.0), "-0x0p+0");
/// ```
#[must_use]
pub fn format_hex_float(value: f64) -> String {
    const FRACTION_BITS: u32 = 52;
    const FRACTION_MASK: u64 = (1 << FRACTION_BITS) - 1;
    const EXPONENT_BIAS: i32 = 1023;
    const EXPONENT_SPECIAL: u64 = 0x7ff;

    let bits = value.to_bits();
    let sign = if bits >> 63 == 1 { "-" } else { "" };
    let exponent = (bits >> FRACTION_BITS) & EXPONENT_SPECIAL;
    let fraction = bits & FRACTION_MASK;

    if exponent == EXPONENT_SPECIAL {
        return if fraction == 0 {
            format!("{sign}inf")
        } else {
            format!("{sign}nan")
        };
    }

    // 52 fraction bits are 13 hex digits; glibc drops the trailing zeros.
    let digits = format!("{fraction:013x}");
    let digits = digits.trim_end_matches('0');
    let point = if digits.is_empty() { "" } else { "." };

    if exponent == 0 {
        if fraction == 0 {
            return format!("{sign}0x0p+0");
        }
        return format!("{sign}0x0{point}{digits}p-1022");
    }

    // `exponent` is below 0x7ff here, so it always fits an `i32`.
    let unbiased = i32::try_from(exponent).map_or(0, |e| e - EXPONENT_BIAS);
    format!("{sign}0x1{point}{digits}p{unbiased:+}")
}

/// The output buffer with one method per C value format of the harness dump.
struct Dump<'a> {
    out: &'a mut Vec<u8>,
}

impl Dump<'_> {
    /// `dump_i64`: a signed C integer.
    fn int(&mut self, name: &str, value: i64) {
        self.out
            .extend_from_slice(format!("{name}={value}\n").as_bytes());
    }

    /// `dump_u64`: an unsigned C integer.
    fn uint(&mut self, name: &str, value: u64) {
        self.out
            .extend_from_slice(format!("{name}={value}\n").as_bytes());
    }

    /// A C `bool` or one-bit field: 0 or 1.
    fn flag(&mut self, name: &str, value: bool) {
        self.int(name, i64::from(value));
    }

    /// `dump_float`: a `double`, or a `float` promoted to one.
    fn double(&mut self, name: &str, value: f64) {
        self.out
            .extend_from_slice(format!("{name}={}\n", format_hex_float(value)).as_bytes());
    }

    /// `dump_float` for a C `float` member.
    fn single(&mut self, name: &str, value: f32) {
        self.double(name, f64::from(value));
    }

    /// `dump_hex`: every byte as two lowercase hex digits.
    fn hex(&mut self, name: &str, data: &[u8]) {
        let mut line = format!("{name}=");
        for byte in data {
            let _ = write!(line, "{byte:02x}");
        }
        line.push('\n');
        self.out.extend_from_slice(line.as_bytes());
    }

    /// `dump_cstr`: the text up to the first NUL, at most `max` bytes.
    fn cstr(&mut self, name: &str, data: &[u8], max: usize) {
        let mut line = format!("{name}=\"");
        for &byte in data.iter().take(max).take_while(|&&byte| byte != 0) {
            if (0x20..=0x7e).contains(&byte) && byte != b'"' && byte != b'\\' {
                line.push(char::from(byte));
            } else {
                let _ = write!(line, "\\x{byte:02x}");
            }
        }
        line.push_str("\"\n");
        self.out.extend_from_slice(line.as_bytes());
    }
}

/// Appends the harness's field dump of `m` to `out`: one `name=value\n` line
/// for every leaf of `struct modesMessage` except the three pointer members,
/// in C declaration order, with no trailing blank line.
pub fn render_fields(m: &ModesMessage, out: &mut Vec<u8>) {
    let mut dump = Dump { out };
    generic(&mut dump, m);
    raw_fields(&mut dump, m);
    valid_flags(&mut dump, m);
    decoded_values(&mut dump, m);
    positions_and_meteorology(&mut dump, m);
    accuracy_and_opstatus(&mut dump, m);
    nav(&mut dump, m);
}

/// `msg` through `source`.
fn generic(d: &mut Dump<'_>, m: &ModesMessage) {
    d.hex("msg", &m.msg);
    d.hex("verbatim", &m.verbatim);
    d.double("signalLevel", m.signal_level);
    d.int("timestamp", m.timestamp);
    d.int("sysTimestamp", m.sys_timestamp);
    d.uint("receiverId", m.receiver_id);
    d.int("msgtype", i64::from(m.msgtype));
    d.int("msgbits", i64::from(m.msgbits));
    d.int("score", i64::from(m.score));
    d.int("receiverCountMlat", i64::from(m.receiver_count_mlat));
    d.int("mlatEPU", i64::from(m.mlat_epu));
    d.int("correctedbits", i64::from(m.correctedbits));
    d.int("decodeResult", i64::from(m.decode_result.as_c()));
    d.uint("crc", u64::from(m.crc));
    d.uint("addr", u64::from(m.addr));
    d.uint("maybe_addr", u64::from(m.maybe_addr));
    d.int("addrtype", i64::from(m.addrtype.as_c()));
    d.int("remote", i64::from(m.remote));
    d.int("sbs_in", i64::from(m.sbs_in));
    d.int("address_reliable", i64::from(m.address_reliable));
    d.int("sbsMsgType", i64::from(m.sbs_msg_type));
    d.int("reduce_forward", i64::from(m.reduce_forward));
    d.int("garbage", i64::from(m.garbage));
    d.int("duplicate", i64::from(m.duplicate));
    d.int("duplicate_checked", i64::from(m.duplicate_checked));
    d.int("pos_bad", i64::from(m.pos_bad));
    d.int("pos_ignore", i64::from(m.pos_ignore));
    d.int("pos_old", i64::from(m.pos_old));
    d.int(
        "pos_receiver_range_exceeded",
        i64::from(m.pos_receiver_range_exceeded),
    );
    d.int("trackUnreliable", i64::from(m.track_unreliable));
    d.int("speedUnreliable", i64::from(m.speed_unreliable));
    d.int("in_disc_cache", i64::from(m.in_disc_cache));
    d.int(
        "jsonPositionOutputEmit",
        i64::from(m.json_position_output_emit),
    );
    d.int("source", i64::from(m.source.as_c()));
}

/// `IID` through `MV`: the raw Annex 4 fields.
fn raw_fields(d: &mut Dump<'_>, m: &ModesMessage) {
    d.uint("IID", u64::from(m.iid));
    d.uint("AA", u64::from(m.aa));
    d.uint("AC", u64::from(m.ac));
    d.uint("CA", u64::from(m.ca));
    d.uint("CC", u64::from(m.cc));
    d.uint("CF", u64::from(m.cf));
    d.uint("DR", u64::from(m.dr));
    d.uint("FS", u64::from(m.fs));
    d.uint("ID", u64::from(m.id));
    d.uint("KE", u64::from(m.ke));
    d.uint("ND", u64::from(m.nd));
    d.uint("RI", u64::from(m.ri));
    d.uint("SL", u64::from(m.sl));
    d.uint("UM", u64::from(m.um));
    d.uint("VS", u64::from(m.vs));
    d.uint("metype", u64::from(m.metype));
    d.uint("mesub", u64::from(m.mesub));
    d.hex("MB", &m.mb);
    d.hex("MD", &m.md);
    d.hex("ME", &m.me);
    d.hex("MV", &m.mv);
}

/// `baro_alt_valid` through `squawk_emergency`: every `_valid` flag.
fn valid_flags(d: &mut Dump<'_>, m: &ModesMessage) {
    d.flag("baro_alt_valid", m.baro_alt_valid);
    d.flag("geom_alt_valid", m.geom_alt_valid);
    d.flag("track_valid", m.track_valid);
    d.flag("track_rate_valid", m.track_rate_valid);
    d.flag("heading_valid", m.heading_valid);
    d.flag("roll_valid", m.roll_valid);
    d.flag("gs_valid", m.gs_valid);
    d.flag("ias_valid", m.ias_valid);
    d.flag("tas_valid", m.tas_valid);
    d.flag("mach_valid", m.mach_valid);
    d.flag("baro_rate_valid", m.baro_rate_valid);
    d.flag("geom_rate_valid", m.geom_rate_valid);
    d.flag("squawk_valid", m.squawk_valid);
    d.flag("callsign_valid", m.callsign_valid);
    d.flag("cpr_valid", m.cpr_valid);
    d.flag("cpr_odd", m.cpr_odd);
    d.flag("cpr_decoded", m.cpr_decoded);
    d.flag("cpr_relative", m.cpr_relative);
    d.flag("category_valid", m.category_valid);
    d.flag("geom_delta_valid", m.geom_delta_valid);
    d.flag("from_mlat", m.from_mlat);
    d.flag("from_tisb", m.from_tisb);
    d.flag("spi_valid", m.spi_valid);
    d.flag("spi", m.spi);
    d.flag("alert_valid", m.alert_valid);
    d.flag("alert", m.alert);
    d.flag("emergency_valid", m.emergency_valid);
    d.flag("sbs_pos_valid", m.sbs_pos_valid);
    d.flag("alt_q_bit", m.alt_q_bit);
    d.flag("acas_ra_valid", m.acas_ra_valid);
    d.flag("geom_alt_derived", m.geom_alt_derived);
    d.flag("wind_valid", m.wind_valid);
    d.flag("oat_valid", m.oat_valid);
    d.flag("static_pressure_valid", m.static_pressure_valid);
    d.flag("turbulence_valid", m.turbulence_valid);
    d.flag("humidity_valid", m.humidity_valid);
    d.flag("met_source_valid", m.met_source_valid);
    d.flag("squawk_emergency_valid", m.squawk_emergency_valid);
    d.flag("squawk_emergency", m.squawk_emergency);
}

/// `baro_alt` through `emergency`: the decoded values.
fn decoded_values(d: &mut Dump<'_>, m: &ModesMessage) {
    d.int("baro_alt", i64::from(m.baro_alt));
    d.int("baro_alt_unit", i64::from(m.baro_alt_unit.as_c()));
    d.int("geom_alt", i64::from(m.geom_alt));
    d.int("geom_alt_unit", i64::from(m.geom_alt_unit.as_c()));
    d.int("geom_delta", i64::from(m.geom_delta));
    d.single("heading", m.heading);
    d.int("heading_type", i64::from(m.heading_type.as_c()));
    d.single("track_rate", m.track_rate);
    d.single("roll", m.roll);
    d.single("gs.v0", m.gs.v0);
    d.single("gs.v2", m.gs.v2);
    d.single("gs.selected", m.gs.selected);
    d.uint("ias", u64::from(m.ias));
    d.uint("tas", u64::from(m.tas));
    d.double("mach", m.mach);
    d.int("baro_rate", i64::from(m.baro_rate));
    d.int("geom_rate", i64::from(m.geom_rate));
    d.cstr("callsign", &m.callsign, 8);
    d.uint("squawkHex", u64::from(m.squawk_hex));
    d.uint("squawkDec", u64::from(m.squawk_dec));
    d.uint("category", u64::from(m.category));
    d.int("emergency", i64::from(m.emergency.as_c()));
}

/// `cpr_type` through `commb_format`.
fn positions_and_meteorology(d: &mut Dump<'_>, m: &ModesMessage) {
    d.int("cpr_type", i64::from(m.cpr_type.as_c()));
    d.uint("cpr_lat", u64::from(m.cpr_lat));
    d.uint("cpr_lon", u64::from(m.cpr_lon));
    d.uint("cpr_nucp", u64::from(m.cpr_nucp));
    d.int("airground", i64::from(m.airground.as_c()));
    d.double("decoded_lat", m.decoded_lat);
    d.double("decoded_lon", m.decoded_lon);
    d.uint("decoded_nic", u64::from(m.decoded_nic));
    d.uint("decoded_rc", u64::from(m.decoded_rc));
    d.double("distance_traveled", m.distance_traveled);
    d.double("receiver_distance", m.receiver_distance);
    d.single("calculated_track", m.calculated_track);
    d.single("wind_speed", m.wind_speed);
    d.single("wind_direction", m.wind_direction);
    d.single("oat", m.oat);
    d.int("static_pressure", i64::from(m.static_pressure));
    d.int("turbulence", i64::from(m.turbulence));
    d.single("humidity", m.humidity);
    d.int("met_source", i64::from(m.met_source));
    d.int("commb_format", i64::from(m.commb_format.as_c()));
}

/// `accuracy.*` and `opstatus.*`.
fn accuracy_and_opstatus(d: &mut Dump<'_>, m: &ModesMessage) {
    let a = &m.accuracy;
    d.flag("accuracy.nic_a_valid", a.nic_a_valid);
    d.flag("accuracy.nic_b_valid", a.nic_b_valid);
    d.flag("accuracy.nic_c_valid", a.nic_c_valid);
    d.flag("accuracy.nic_baro_valid", a.nic_baro_valid);
    d.flag("accuracy.nac_p_valid", a.nac_p_valid);
    d.flag("accuracy.nac_v_valid", a.nac_v_valid);
    d.flag("accuracy.gva_valid", a.gva_valid);
    d.flag("accuracy.sda_valid", a.sda_valid);
    d.flag("accuracy.nic_a", a.nic_a);
    d.flag("accuracy.nic_b", a.nic_b);
    d.flag("accuracy.nic_c", a.nic_c);
    d.flag("accuracy.nic_baro", a.nic_baro);
    d.uint("accuracy.nac_p", u64::from(a.nac_p));
    d.uint("accuracy.nac_v", u64::from(a.nac_v));
    d.uint("accuracy.sil", u64::from(a.sil));
    d.uint("accuracy.gva", u64::from(a.gva));
    d.uint("accuracy.sda", u64::from(a.sda));
    d.int("accuracy.sil_type", i64::from(a.sil_type.as_c()));

    let o = &m.opstatus;
    d.int("opstatus.sil_type", i64::from(o.sil_type.as_c()));
    d.int("opstatus.tah", i64::from(o.tah.as_c()));
    d.int("opstatus.hrd", i64::from(o.hrd.as_c()));
    d.int("opstatus.track_angle", i64::from(o.track_angle.as_c()));
    d.uint("opstatus.cc_lw", u64::from(o.cc_lw));
    d.uint("opstatus.cc_antenna_offset", u64::from(o.cc_antenna_offset));
    d.flag("opstatus.valid", o.valid);
    d.uint("opstatus.version", u64::from(o.version));
    d.flag("opstatus.om_acas_ra", o.om_acas_ra);
    d.flag("opstatus.om_ident", o.om_ident);
    d.flag("opstatus.om_atc", o.om_atc);
    d.flag("opstatus.om_saf", o.om_saf);
    d.flag("opstatus.cc_acas", o.cc_acas);
    d.flag("opstatus.cc_cdti", o.cc_cdti);
    d.flag("opstatus.cc_1090_in", o.cc_1090_in);
    d.flag("opstatus.cc_arv", o.cc_arv);
    d.flag("opstatus.cc_ts", o.cc_ts);
    d.uint("opstatus.cc_tc", u64::from(o.cc_tc));
    d.flag("opstatus.cc_uat_in", o.cc_uat_in);
    d.flag("opstatus.cc_poa", o.cc_poa);
    d.flag("opstatus.cc_b2_low", o.cc_b2_low);
    d.flag("opstatus.cc_lw_valid", o.cc_lw_valid);
}

/// `nav.*`.
fn nav(d: &mut Dump<'_>, m: &ModesMessage) {
    let n = &m.nav;
    d.uint("nav.fms_altitude", u64::from(n.fms_altitude));
    d.uint("nav.mcp_altitude", u64::from(n.mcp_altitude));
    d.single("nav.qnh", n.qnh);
    d.single("nav.heading", n.heading);
    d.flag("nav.heading_valid", n.heading_valid);
    d.flag("nav.fms_altitude_valid", n.fms_altitude_valid);
    d.flag("nav.mcp_altitude_valid", n.mcp_altitude_valid);
    d.flag("nav.qnh_valid", n.qnh_valid);
    d.flag("nav.modes_valid", n.modes_valid);
    d.int("nav.heading_type", i64::from(n.heading_type.as_c()));
    d.int("nav.altitude_source", i64::from(n.altitude_source.as_c()));
    d.uint("nav.modes", u64::from(n.modes.bits()));
}

#[cfg(test)]
mod tests {
    use super::{format_hex_float, render_fields};
    use crate::ModesMessage;

    /// The harness source: the authoritative list of dumped names, in order.
    const COMMB_DUMP_C: &str = include_str!("../../../harness/commb_dump.c");

    fn hex(bits: u64) -> String {
        format_hex_float(f64::from_bits(bits))
    }

    #[test]
    fn zeros_keep_their_sign() {
        assert_eq!(hex(0x0000_0000_0000_0000), "0x0p+0");
        assert_eq!(hex(0x8000_0000_0000_0000), "-0x0p+0");
    }

    #[test]
    fn normal_numbers_drop_trailing_zero_digits() {
        assert_eq!(format_hex_float(1.0), "0x1p+0");
        assert_eq!(format_hex_float(10.0), "0x1.4p+3");
        assert_eq!(format_hex_float(5.0), "0x1.4p+2");
        assert_eq!(format_hex_float(0.5), "0x1p-1");
        assert_eq!(format_hex_float(1.5), "0x1.8p+0");
        assert_eq!(format_hex_float(-0.1), "-0x1.999999999999ap-4");
        assert_eq!(format_hex_float(0.1), "0x1.999999999999ap-4");
        assert_eq!(format_hex_float(f64::from(0.1_f32)), "0x1.99999ap-4");
    }

    #[test]
    fn exponent_extremes() {
        assert_eq!(hex(0x7fef_ffff_ffff_ffff), "0x1.fffffffffffffp+1023");
        assert_eq!(hex(0x0010_0000_0000_0000), "0x1p-1022");
        assert_eq!(format_hex_float(f64::MAX), "0x1.fffffffffffffp+1023");
        assert_eq!(format_hex_float(f64::MIN_POSITIVE), "0x1p-1022");
    }

    #[test]
    fn subnormals_use_a_zero_leading_digit() {
        assert_eq!(hex(0x0000_0000_0000_0001), "0x0.0000000000001p-1022");
        assert_eq!(hex(0x0008_0000_0000_0000), "0x0.8p-1022");
        assert_eq!(hex(0x000f_ffff_ffff_ffff), "0x0.fffffffffffffp-1022");
        assert_eq!(hex(0x8000_0000_0000_0001), "-0x0.0000000000001p-1022");
    }

    #[test]
    fn infinities_and_nans() {
        assert_eq!(format_hex_float(f64::INFINITY), "inf");
        assert_eq!(format_hex_float(f64::NEG_INFINITY), "-inf");
        assert_eq!(hex(0x7ff8_0000_0000_0000), "nan");
        assert_eq!(hex(0xfff8_0000_0000_0000), "-nan");
        assert_eq!(hex(0x7ff0_0000_0000_0001), "nan");
    }

    #[test]
    fn default_message_matches_the_zeroed_c_dump() {
        let mut out = Vec::new();
        render_fields(&ModesMessage::default(), &mut out);
        let text = String::from_utf8(out).expect("the dump is ASCII");
        assert!(text.starts_with("msg=0000000000000000000000000000\n"));
        assert!(text.contains("\nsignalLevel=0x0p+0\n"));
        assert!(text.contains("\ncallsign=\"\"\n"));
        assert!(text.ends_with("nav.modes=0\n"));
    }

    #[test]
    fn callsign_is_cut_at_the_first_nul_and_at_eight_bytes() {
        let render = |callsign: [u8; 16]| {
            let mut out = Vec::new();
            let m = ModesMessage {
                callsign,
                ..ModesMessage::default()
            };
            render_fields(&m, &mut out);
            String::from_utf8(out)
                .expect("the dump is ASCII")
                .lines()
                .find(|line| line.starts_with("callsign="))
                .map(str::to_owned)
                .expect("a callsign line")
        };
        assert_eq!(render(*b"EXS2MF\0\0garbage\0"), "callsign=\"EXS2MF\"");
        assert_eq!(render(*b"ABCDEFGHIJKLMNOP"), "callsign=\"ABCDEFGH\"");
        assert_eq!(
            render(*b"a\"b\\c\x01\xffd\0\0\0\0\0\0\0\0"),
            "callsign=\"a\\x22b\\x5cc\\x01\\xffd\""
        );
    }

    /// The dumped names in `commb_dump.c`'s `dump_message`, in order: the
    /// `F(name)` and `H(name)` tokens and the `dump_cstr("name", ...)` call.
    fn harness_names() -> Vec<String> {
        let body = COMMB_DUMP_C
            .split_once("static void dump_message")
            .and_then(|(_, rest)| rest.split_once("#undef F"))
            .map(|(body, _)| body)
            .expect("dump_message in commb_dump.c");
        body.split_whitespace()
            .filter_map(|token| {
                if let Some(rest) = token.strip_prefix("dump_cstr(\"") {
                    return rest.split_once('"').map(|(name, _)| name.to_owned());
                }
                token
                    .strip_prefix("F(")
                    .or_else(|| token.strip_prefix("H("))
                    .and_then(|rest| rest.strip_suffix(')'))
                    .map(str::to_owned)
            })
            .collect()
    }

    #[test]
    fn rendered_names_are_the_harness_names_in_order() {
        let mut out = Vec::new();
        render_fields(&ModesMessage::default(), &mut out);
        let text = String::from_utf8(out).expect("the dump is ASCII");
        let rendered: Vec<&str> = text
            .lines()
            .map(|line| line.split_once('=').expect("name=value").0)
            .collect();
        let expected = harness_names();
        assert!(expected.len() > 150, "parsed only {} names", expected.len());
        assert_eq!(rendered, expected);
    }
}
