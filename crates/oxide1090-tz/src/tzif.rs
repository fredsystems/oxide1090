// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! `TZif` (RFC 8536) binary parser: versions 1, 2, and 3.
//!
//! Per RFC 8536 §3.2: "The type corresponding to a transition time
//! specifies local time for timestamps starting at the given transition
//! time and continuing up to, but not including, the next transition
//! time. Local time for timestamps before the first transition is
//! specified by the first time type (time type 0). Local time for
//! timestamps on or after the last transition is specified by the TZ
//! string in the footer (Section 3.3) if present and nonempty; otherwise,
//! it is unspecified. If there are no transitions, local time for all
//! timestamps is specified by the TZ string in the footer if present and
//! nonempty; otherwise, it is specified by time type 0."
//!
//! This module only parses a file into [`ParsedTzif`]; applying those
//! rules to a given instant is `crate::zone::TimeZone::local`'s job. This
//! crate resolves "unspecified" (no footer, times at/after the last
//! transition) by keeping the last transition's type in effect, which
//! matches how `zdump`-class readers that ignore the footer behave.
//!
//! Leap-second records are read -- so the cursor stays aligned with what
//! follows them -- and then discarded. glibc's `localtime_r` ignores
//! them too, for every zone except the separate `right/` zoneinfo tree
//! (whose files fold leap seconds into every later offset instead of
//! listing them separately); oxide1090 does not resolve `right/` zones.

use oxide1090_conv::ConvUtil as _;

use crate::error::TzError;
use crate::posix::{self, PosixRule};
use crate::reader::Reader;

const MAGIC: &[u8] = b"TZif";

/// One local time type record (`TZif`'s `ttinfo`): a UT offset, a
/// DST flag, and the designation string in effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LocalTimeType {
    pub(crate) utc_offset_seconds: i32,
    pub(crate) is_dst: bool,
    pub(crate) abbreviation: String,
}

/// One transition: the instant it takes effect, and which
/// [`LocalTimeType`] (by index) applies from then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Transition {
    pub(crate) unix_time: i64,
    pub(crate) type_index: usize,
}

/// The result of parsing a `TZif` file: its local time types, its
/// transitions (ascending, using the 64-bit block when the file is
/// version 2 or 3), and its footer POSIX `TZ` string, if any.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParsedTzif {
    pub(crate) types: Vec<LocalTimeType>,
    pub(crate) transitions: Vec<Transition>,
    pub(crate) footer: Option<PosixRule>,
}

/// Whether a data block's transition times are the 32-bit (version 1) or
/// 64-bit (version 2+) form.
#[derive(Clone, Copy)]
enum TimeSize {
    Four,
    Eight,
}

impl TimeSize {
    const fn byte_len(self) -> usize {
        match self {
            Self::Four => 4,
            Self::Eight => 8,
        }
    }
}

struct Header {
    version: u8,
    isutcnt: usize,
    isstdcnt: usize,
    leapcnt: usize,
    timecnt: usize,
    typecnt: usize,
    charcnt: usize,
}

fn count_to_usize(value: u32, field: &'static str) -> Result<usize, TzError> {
    value
        .value_as::<usize>()
        .map_err(|_err| TzError::InvalidCount { field })
}

fn parse_header(reader: &mut Reader<'_>) -> Result<Header, TzError> {
    let magic = reader.read_bytes(4)?;
    if magic != MAGIC {
        return Err(TzError::BadMagic);
    }
    let version = reader.read_u8()?;
    if version != 0 && version != b'2' && version != b'3' {
        return Err(TzError::UnsupportedVersion(version));
    }
    reader.skip(15)?; // reserved

    let isutcnt = count_to_usize(reader.read_u32_be()?, "isutcnt")?;
    let isstdcnt = count_to_usize(reader.read_u32_be()?, "isstdcnt")?;
    let leapcnt = count_to_usize(reader.read_u32_be()?, "leapcnt")?;
    let timecnt = count_to_usize(reader.read_u32_be()?, "timecnt")?;
    let typecnt = count_to_usize(reader.read_u32_be()?, "typecnt")?;
    let charcnt = count_to_usize(reader.read_u32_be()?, "charcnt")?;

    if typecnt == 0 {
        return Err(TzError::InvalidCount { field: "typecnt" });
    }
    if charcnt == 0 {
        return Err(TzError::InvalidCount { field: "charcnt" });
    }

    Ok(Header {
        version,
        isutcnt,
        isstdcnt,
        leapcnt,
        timecnt,
        typecnt,
        charcnt,
    })
}

fn read_transition_time(reader: &mut Reader<'_>, time_size: TimeSize) -> Result<i64, TzError> {
    match time_size {
        TimeSize::Four => Ok(i64::from(reader.read_i32_be()?)),
        TimeSize::Eight => reader.read_i64_be(),
    }
}

/// One raw (not-yet-resolved-to-a-designation-string) local time type
/// record, as read directly off the wire.
struct RawType {
    utc_offset_seconds: i32,
    is_dst: bool,
    designation_idx: usize,
}

fn read_nul_terminated(designations: &[u8], start: usize) -> Result<String, TzError> {
    let remaining = designations
        .get(start..)
        .ok_or(TzError::InvalidLocalTimeType)?;
    let len = remaining
        .iter()
        .position(|&byte| byte == 0)
        .ok_or(TzError::InvalidLocalTimeType)?;
    let bytes = remaining.get(..len).ok_or(TzError::InvalidLocalTimeType)?;
    core::str::from_utf8(bytes)
        .map(ToOwned::to_owned)
        .map_err(|_err| TzError::InvalidLocalTimeType)
}

fn parse_data_block(
    reader: &mut Reader<'_>,
    header: &Header,
    time_size: TimeSize,
) -> Result<(Vec<LocalTimeType>, Vec<Transition>), TzError> {
    let mut transition_times = Vec::with_capacity(header.timecnt);
    for _ in 0..header.timecnt {
        transition_times.push(read_transition_time(reader, time_size)?);
    }

    let mut transition_type_indices = Vec::with_capacity(header.timecnt);
    for _ in 0..header.timecnt {
        let index = usize::from(reader.read_u8()?);
        if index >= header.typecnt {
            return Err(TzError::InvalidTypeIndex);
        }
        transition_type_indices.push(index);
    }

    let mut raw_types = Vec::with_capacity(header.typecnt);
    for _ in 0..header.typecnt {
        let utc_offset_seconds = reader.read_i32_be()?;
        if utc_offset_seconds == i32::MIN {
            // RFC 8536 §3.2: utoff MUST NOT be -2^31.
            return Err(TzError::InvalidLocalTimeType);
        }
        let is_dst = match reader.read_u8()? {
            0 => false,
            1 => true,
            _ => return Err(TzError::InvalidLocalTimeType),
        };
        let designation_idx = usize::from(reader.read_u8()?);
        if designation_idx >= header.charcnt {
            return Err(TzError::InvalidLocalTimeType);
        }
        raw_types.push(RawType {
            utc_offset_seconds,
            is_dst,
            designation_idx,
        });
    }

    let designations = reader.read_bytes(header.charcnt)?;
    let mut types = Vec::with_capacity(raw_types.len());
    for raw in raw_types {
        let abbreviation = read_nul_terminated(designations, raw.designation_idx)?;
        types.push(LocalTimeType {
            utc_offset_seconds: raw.utc_offset_seconds,
            is_dst: raw.is_dst,
            abbreviation,
        });
    }

    let leap_record_len = time_size
        .byte_len()
        .checked_add(4)
        .ok_or(TzError::Truncated)?;
    for _ in 0..header.leapcnt {
        reader.skip(leap_record_len)?;
    }

    reader.skip(header.isstdcnt)?;
    reader.skip(header.isutcnt)?;

    let transitions: Vec<Transition> = transition_times
        .into_iter()
        .zip(transition_type_indices)
        .map(|(unix_time, type_index)| Transition {
            unix_time,
            type_index,
        })
        .collect();

    for pair in transitions.windows(2) {
        if let [a, b] = pair
            && b.unix_time <= a.unix_time
        {
            return Err(TzError::InvalidTransitionOrder);
        }
    }

    Ok((types, transitions))
}

fn parse_footer(reader: &mut Reader<'_>) -> Result<Option<PosixRule>, TzError> {
    let leading = reader.read_u8()?;
    if leading != b'\n' {
        return Err(TzError::InvalidPosixTz {
            reason: "footer does not start with a newline",
        });
    }
    let remaining = reader.remaining();
    let newline_at = remaining
        .iter()
        .position(|&byte| byte == b'\n')
        .ok_or(TzError::Truncated)?;
    let tz_bytes = remaining.get(..newline_at).ok_or(TzError::Truncated)?;
    let advance = newline_at.checked_add(1).ok_or(TzError::Truncated)?;
    reader.skip(advance)?;

    if tz_bytes.is_empty() {
        return Ok(None);
    }

    let tz_str = core::str::from_utf8(tz_bytes).map_err(|_err| TzError::InvalidPosixTz {
        reason: "footer TZ string is not valid UTF-8",
    })?;
    posix::parse(tz_str).map(Some)
}

/// Parse a complete `TZif` file (version 1, 2, or 3) from `data`.
///
/// # Errors
///
/// Returns [`TzError`] if `data` is not a well-formed `TZif` file.
pub(crate) fn parse(data: &[u8]) -> Result<ParsedTzif, TzError> {
    let mut reader = Reader::new(data);
    let v1_header = parse_header(&mut reader)?;
    let (v1_types, v1_transitions) = parse_data_block(&mut reader, &v1_header, TimeSize::Four)?;

    if v1_header.version == 0 {
        return Ok(ParsedTzif {
            types: v1_types,
            transitions: v1_transitions,
            footer: None,
        });
    }

    // Version 2 or 3: RFC 8536 §4 says implementations "SHOULD ignore
    // the version 1 header and data block except for the purpose of
    // skipping over them" -- the 64-bit block parsed below is what this
    // crate actually uses; `v1_types`/`v1_transitions` above exist only
    // to advance the cursor correctly.
    let v2_header = parse_header(&mut reader)?;
    let (types, transitions) = parse_data_block(&mut reader, &v2_header, TimeSize::Eight)?;
    let footer = parse_footer(&mut reader)?;

    Ok(ParsedTzif {
        types,
        transitions,
        footer,
    })
}

#[cfg(test)]
pub(crate) mod test_fixtures {
    //! Hand-built `TZif` byte buffers for the parser's unit tests, and the
    //! real-world files embedded from `tests/fixtures/`.

    /// A minimal, valid version-1-only `TZif` file: fixed `CET` (UTC+1),
    /// no transitions, no footer (v1 files never have one). Exercises
    /// both "version 1 only" and "no transitions, no footer -> time
    /// type 0" in one fixture.
    pub(crate) fn v1_only_fixed_cet() -> Vec<u8> {
        TzifBuilder::new(0).type_record(3600, false, "CET").build()
    }

    /// Builds a well-formed `TZif` buffer by hand, for fixtures that
    /// exercise one specific feature (or malformed variants of the same
    /// skeleton, built via `corrupt_*` helpers below).
    pub(crate) struct TzifBuilder {
        version: u8,
        transitions: Vec<(i64, u8)>,
        types: Vec<(i32, bool, &'static str)>,
        footer: Option<&'static str>,
    }

    impl TzifBuilder {
        pub(crate) fn new(version: u8) -> Self {
            Self {
                version,
                transitions: Vec::new(),
                types: Vec::new(),
                footer: None,
            }
        }

        pub(crate) fn type_record(
            mut self,
            utc_offset_seconds: i32,
            is_dst: bool,
            abbreviation: &'static str,
        ) -> Self {
            self.types.push((utc_offset_seconds, is_dst, abbreviation));
            self
        }

        pub(crate) fn transition(mut self, unix_time: i64, type_index: u8) -> Self {
            self.transitions.push((unix_time, type_index));
            self
        }

        pub(crate) fn footer(mut self, tz: &'static str) -> Self {
            self.footer = Some(tz);
            self
        }

        /// Appends one header + data block (RFC 8536 §3.1/§3.2) to `out`,
        /// using 32-bit transition times when `time_size_is_four` and
        /// 64-bit otherwise.
        fn write_block(&self, out: &mut Vec<u8>, time_size_is_four: bool) {
            let mut designations = Vec::new();
            let mut designation_indices = Vec::with_capacity(self.types.len());
            for (_, _, abbreviation) in &self.types {
                designation_indices.push(designations.len());
                designations.extend_from_slice(abbreviation.as_bytes());
                designations.push(0);
            }

            out.extend_from_slice(b"TZif");
            out.push(self.version);
            out.extend_from_slice(&[0u8; 15]);
            out.extend_from_slice(&0u32.to_be_bytes()); // isutcnt
            out.extend_from_slice(&0u32.to_be_bytes()); // isstdcnt
            out.extend_from_slice(&0u32.to_be_bytes()); // leapcnt
            out.extend_from_slice(
                &u32::try_from(self.transitions.len())
                    .expect("fits")
                    .to_be_bytes(),
            );
            out.extend_from_slice(&u32::try_from(self.types.len()).expect("fits").to_be_bytes());
            out.extend_from_slice(
                &u32::try_from(designations.len())
                    .expect("fits")
                    .to_be_bytes(),
            );

            for &(unix_time, _) in &self.transitions {
                if time_size_is_four {
                    out.extend_from_slice(&i32::try_from(unix_time).expect("fits").to_be_bytes());
                } else {
                    out.extend_from_slice(&unix_time.to_be_bytes());
                }
            }
            for &(_, type_index) in &self.transitions {
                out.push(type_index);
            }
            for (index, &(utc_offset_seconds, is_dst, _)) in self.types.iter().enumerate() {
                out.extend_from_slice(&utc_offset_seconds.to_be_bytes());
                out.push(u8::from(is_dst));
                out.push(u8::try_from(designation_indices[index]).expect("fits"));
            }
            out.extend_from_slice(&designations);
        }

        pub(crate) fn build(self) -> Vec<u8> {
            let mut out = Vec::new();

            // Every TZif file (v1, v2, v3) starts with the v1 (32-bit)
            // header and data block (RFC 8536 §3). A v1-only file ends
            // here; a v2/v3 file follows with a second, 64-bit block and
            // a footer.
            self.write_block(&mut out, true);

            if self.version != 0 {
                self.write_block(&mut out, false);
                let footer_text = self.footer.unwrap_or("");
                out.push(b'\n');
                out.extend_from_slice(footer_text.as_bytes());
                out.push(b'\n');
            }

            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;
    use super::test_fixtures::{TzifBuilder, v1_only_fixed_cet};
    use crate::error::TzError;

    const BERLIN: &[u8] = include_bytes!("../tests/fixtures/europe_berlin.tzif");
    const NEW_YORK: &[u8] = include_bytes!("../tests/fixtures/america_new_york.tzif");
    const LORD_HOWE: &[u8] = include_bytes!("../tests/fixtures/australia_lord_howe.tzif");
    const UTC: &[u8] = include_bytes!("../tests/fixtures/utc.tzif");

    #[test]
    fn parses_v1_only_fixture() {
        let parsed = parse(&v1_only_fixed_cet()).expect("valid v1 file");
        assert_eq!(parsed.types.len(), 1);
        assert_eq!(parsed.types[0].utc_offset_seconds, 3600);
        assert!(!parsed.types[0].is_dst);
        assert_eq!(parsed.types[0].abbreviation, "CET");
        assert_eq!(parsed.transitions.len(), 0);
        assert!(parsed.footer.is_none());
    }

    #[test]
    fn parses_real_europe_berlin() {
        let parsed = parse(BERLIN).expect("valid system TZif file");
        assert_ne!(parsed.types.len(), 0);
        assert!(parsed.transitions.len() > 100);
        let rule = parsed.footer.expect("version 2 file has a footer");
        assert_eq!(rule.std_name, "CET");
        assert_eq!(rule.std_offset_seconds, 3600);
        let dst = rule.dst.as_ref().expect("Europe/Berlin observes DST");
        assert_eq!(dst.name, "CEST");
        assert_eq!(dst.offset_seconds, 7200);
    }

    #[test]
    fn parses_real_america_new_york() {
        let parsed = parse(NEW_YORK).expect("valid system TZif file");
        let rule = parsed.footer.expect("version 2 file has a footer");
        assert_eq!(rule.std_name, "EST");
        assert_eq!(rule.std_offset_seconds, -18_000);
        let dst = rule.dst.as_ref().expect("America/New_York observes DST");
        assert_eq!(dst.name, "EDT");
        assert_eq!(dst.offset_seconds, -14_400);
    }

    #[test]
    fn parses_real_australia_lord_howe_30_minute_dst() {
        let parsed = parse(LORD_HOWE).expect("valid system TZif file");
        let offsets: Vec<i32> = parsed.types.iter().map(|t| t.utc_offset_seconds).collect();
        assert!(offsets.contains(&37_800)); // +10:30
        assert!(offsets.contains(&39_600)); // +11:00
    }

    #[test]
    fn parses_real_utc() {
        let parsed = parse(UTC).expect("valid system TZif file");
        assert_eq!(parsed.types.len(), 1);
        assert_eq!(parsed.types[0].utc_offset_seconds, 0);
        assert_eq!(parsed.types[0].abbreviation, "UTC");
        assert_eq!(parsed.transitions.len(), 0);
    }

    #[test]
    fn rejects_bad_magic() {
        let mut bytes = v1_only_fixed_cet();
        bytes[0] = b'X';
        assert_eq!(parse(&bytes), Err(TzError::BadMagic));
    }

    #[test]
    fn rejects_unsupported_version() {
        let mut bytes = v1_only_fixed_cet();
        bytes[4] = b'9';
        assert_eq!(parse(&bytes), Err(TzError::UnsupportedVersion(b'9')));
    }

    #[test]
    fn rejects_truncated_data() {
        let bytes = v1_only_fixed_cet();
        let truncated = bytes.get(..bytes.len() - 2).expect("non-empty");
        assert_eq!(parse(truncated), Err(TzError::Truncated));
    }

    #[test]
    fn rejects_zero_typecnt() {
        // typecnt lives at header offset 4 (magic) + 1 (version) + 15
        // (reserved) + 4*4 (isutcnt, isstdcnt, leapcnt, timecnt) = 36.
        let mut bytes = v1_only_fixed_cet();
        for byte in bytes.get_mut(36..40).expect("header present") {
            *byte = 0;
        }
        assert_eq!(
            parse(&bytes),
            Err(TzError::InvalidCount { field: "typecnt" })
        );
    }

    #[test]
    fn rejects_unsorted_transitions() {
        let bytes = TzifBuilder::new(b'2')
            .type_record(3600, false, "CET")
            .type_record(7200, true, "CEST")
            .transition(100, 1)
            .transition(50, 0)
            .footer("CET-1CEST,M3.5.0,M10.5.0/3")
            .build();
        assert_eq!(parse(&bytes), Err(TzError::InvalidTransitionOrder));
    }

    #[test]
    fn rejects_out_of_range_transition_type_index() {
        let bytes = TzifBuilder::new(0)
            .type_record(0, false, "UTC")
            .transition(0, 5)
            .build();
        assert_eq!(parse(&bytes), Err(TzError::InvalidTypeIndex));
    }

    #[test]
    fn prefers_the_64_bit_block_over_v1_for_version_2() {
        let bytes = TzifBuilder::new(b'2')
            .type_record(0, false, "UTC")
            .type_record(3600, false, "CET")
            .transition(1_000_000_000, 1)
            .footer("CET-1")
            .build();
        let parsed = parse(&bytes).expect("valid v2 file");
        assert_eq!(parsed.transitions.len(), 1);
        assert_eq!(parsed.transitions[0].unix_time, 1_000_000_000);
    }

    #[test]
    fn empty_footer_string_is_none() {
        let bytes = TzifBuilder::new(b'2').type_record(0, false, "UTC").build();
        let parsed = parse(&bytes).expect("valid v2 file, empty footer");
        assert!(parsed.footer.is_none());
    }
}
