// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's mode_s.c (`decodeModesMessage` and the `decode_return` macro), which carries:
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

//! The decoder: the owner of the CRC tables and the ICAO filter, and the
//! frame-level decode and scoring entry points.

use std::ops::ControlFlow;

use oxide1090_bits::getbits;
use oxide1090_crc::{
    CrcTables, ErrorCorrection, ErrorInfo, MessageBits, fix_bit_errors, modes_checksum,
};
use oxide1090_icao_filter::{IcaoFilter, Membership};
use oxide1090_modes_message::{AddrType, DataSource, DecodeResult, ModesMessage};

use crate::config::{DecodeAll, DecodeConfig, GarbagePorts, NetIngest, NetVerbatim};
use crate::df::{
    decode_fields, downlink_format, fix_df17_msgtype, message_bits, message_bits_as_int,
};
use crate::score::score_message;
use crate::stats::DecodeStats;

/// `HEX_UNKNOWN` (readsb.h:148): the non-zero default address.
const HEX_UNKNOWN: u32 = 0xDEAD_BEEF;

/// `BADDR` (readsb.h:301): the invalid address `Modes.show_only` defaults to,
/// which start-up adds to the ICAO filter.
const BADDR: u32 = 0xff12_3456;

/// `MAGIC_MLAT_TIMESTAMP` (readsb.h:356): the timestamp MLAT results carry.
const MAGIC_MLAT_TIMESTAMP: i64 = 0xFF00_4D4C_4154;

/// The first address of the DF18 range from which bogus hexes are ignored
/// when garbage ports are in use.
const BOGUS_DF18_FIRST: u32 = 0x0089_9000;

/// One past the last address of that range.
const BOGUS_DF18_END: u32 = 0x0089_9200;

/// The Mode S frame decoder (`decodeModesMessage` and `scoreModesMessage`).
///
/// It owns what C keeps in globals: the CRC error-correction tables
/// (`modesChecksumInit`) and the ICAO address filter (`icaoFilterInit`), plus
/// the [`DecodeConfig`]. Decode reads nothing else: no aircraft table, no
/// receiver state, and no clock. Its only side effects are on the message, the
/// ICAO filter, and the [`DecodeStats`] passed in.
#[derive(Debug, Clone)]
pub struct Decoder {
    crc: CrcTables,
    icao: IcaoFilter,
    config: DecodeConfig,
}

impl Decoder {
    /// Builds a decoder as readsb's `modesInit` leaves the decode state:
    /// the CRC tables for `correction` (`modesChecksumInit(Modes.nfix_crc)`),
    /// built eagerly, and an empty ICAO filter holding the address
    /// `Modes.show_only` has by default (`icaoFilterInit` then
    /// `icaoFilterAdd(Modes.show_only)`).
    ///
    /// That default is `BADDR`, `0xff12_3456`. It is wider than any 24-bit
    /// address, so it never matches a frame, but it is an entry: it counts
    /// toward the filter's occupancy, so it moves the point where the filter
    /// grows. `--show-only` replaces it in C. This constructor always seeds
    /// `BADDR`; the binary's wiring of `--show-only` (Task 05) must account
    /// for that.
    #[must_use]
    pub fn new(correction: ErrorCorrection, config: DecodeConfig) -> Self {
        let mut icao = IcaoFilter::new();
        icao.add(BADDR);
        Self {
            crc: CrcTables::new(correction),
            icao,
            config,
        }
    }

    /// The ICAO address filter, for the caller to add addresses to
    /// (`icaoFilterAdd`) and to age (`icaoFilterExpire`).
    pub const fn icao_filter_mut(&mut self) -> &mut IcaoFilter {
        &mut self.icao
    }

    /// The configuration decode runs with.
    #[must_use]
    pub const fn config(&self) -> &DecodeConfig {
        &self.config
    }

    /// The configuration, for the caller to change between frames, as C
    /// changes the `Modes.*` settings between calls to `decodeModesMessage`.
    ///
    /// Changing it does not touch the ICAO filter, which a new [`Decoder`]
    /// would start empty. The CRC error-correction level is not part of the
    /// configuration: it sizes the CRC tables and is fixed at construction.
    pub const fn config_mut(&mut self) -> &mut DecodeConfig {
        &mut self.config
    }

    /// Scores how plausible a frame looks (`scoreModesMessage`): see
    /// [`score_message`](crate::score) for the values.
    ///
    /// `validbits` is the number of valid bits in `msg`. C may flip a bit of
    /// the frame while it scores and restores it; this takes a shared
    /// reference and leaves `msg` untouched.
    #[must_use]
    pub fn score(&self, msg: &[u8; 14], validbits: u32) -> i32 {
        score_message(&self.crc, &self.icao, self.config.fix_df, msg, validbits)
    }

    /// Decodes the frame in `mm.msg` into the rest of `mm`
    /// (`decodeModesMessage`), and returns and stores the
    /// [`DecodeResult`].
    ///
    /// The caller sets up `mm` as `netGetMM` and the input path do: a zeroed
    /// [`ModesMessage`], with `msg` (zero-padded to 14 bytes), `msgbits`,
    /// `remote`, and `timestamp` filled in. Decode then sets the fields the
    /// frame carries, and may repair `msg` in place and add the sender to the
    /// ICAO filter.
    ///
    /// With [`DecodeAll::Disabled`] decode returns at the first rejection and
    /// the later fields stay as they were; with [`DecodeAll::Enabled`] it
    /// carries on decoding, and the result is the last rejection's.
    ///
    /// `stats` is for the extended squitter decoder, which counts the airborne
    /// positions the CPR filter drops; nothing else in decode touches it.
    pub fn decode(&mut self, mm: &mut ModesMessage, stats: &mut DecodeStats) -> DecodeResult {
        match self.decode_frame(mm, stats) {
            ControlFlow::Break(result) => result,
            ControlFlow::Continue(()) => mm.decode_result,
        }
    }

    /// The body of `decodeModesMessage`. `Break` is a `decode_return` that
    /// returned; `Continue` is the end of the function.
    fn decode_frame(
        &mut self,
        mm: &mut ModesMessage,
        stats: &mut DecodeStats,
    ) -> ControlFlow<DecodeResult> {
        if self.config.net_verbatim == NetVerbatim::Enabled {
            // Preserve the original uncorrected copy for later forwarding
            mm.verbatim = mm.msg;
        }
        mm.decode_result = DecodeResult::Accepted;

        // discard messages which have only zeros in the first short msg bytes
        if mm.msg.iter().take(7).all(|&byte| byte == 0) {
            self.decode_return(mm, DecodeResult::Bad)?;
        }

        // Get the message type ASAP as other operations depend on this
        let mut df = downlink_format(&mm.msg);
        mm.correctedbits = 0;

        // try and fix possible bit errors in DF type that could be DF17
        if fix_df17_msgtype(&mut mm.msg, &mut df, self.config.fix_df, &self.crc).is_some() {
            mm.correctedbits = 1;
        }
        mm.msgtype = i32::from(df);

        let msgbits = message_bits(df);
        mm.msgbits = message_bits_as_int(msgbits);
        mm.crc = modes_checksum(&mm.msg, msgbits);
        mm.addr = HEX_UNKNOWN; // set non zero default address
        mm.maybe_addr = HEX_UNKNOWN; // set non zero default address
        mm.addrtype = AddrType::Unknown;

        // Do checksum work and set fields that depend on the CRC
        self.check_crc(mm, df, msgbits)?;

        // decode the bulk of the message
        decode_fields(mm, stats);

        if mm.decode_result == DecodeResult::Accepted
            && mm.correctedbits == 0
            && (df == 17 || (df == 11 && mm.iid == 0))
        {
            // No CRC errors seen, and either it was an DF17 extended squitter
            // or a DF11 acquisition squitter with II = 0. We probably have the right address.

            // Don't do this for DF18, as a DF18 transmitter doesn't necessarily have a
            // Mode S transponder.

            // NB this is the only place that adds addresses!
            self.icao.add(mm.addr);
        }

        self.apply_source_policy(mm);

        // all done
        ControlFlow::Continue(())
    }

    /// C's `decode_return(X)`: records the result and, unless
    /// [`DecodeAll::Enabled`], stops decoding.
    const fn decode_return(
        &self,
        mm: &mut ModesMessage,
        result: DecodeResult,
    ) -> ControlFlow<DecodeResult> {
        mm.decode_result = result;
        match self.config.decode_all {
            DecodeAll::Disabled => ControlFlow::Break(mm.decode_result),
            DecodeAll::Enabled => ControlFlow::Continue(()),
        }
    }

    /// Whether `addr` is in the ICAO filter.
    fn knows(&self, addr: u32) -> bool {
        self.icao.test(addr) == Membership::Present
    }

    /// The checksum work of `decodeModesMessage`, per downlink format: what
    /// the CRC syndrome means, whether to accept the frame, and the address,
    /// address type, and source that follow from it.
    fn check_crc(
        &self,
        mm: &mut ModesMessage,
        df: u8,
        msgbits: MessageBits,
    ) -> ControlFlow<DecodeResult> {
        match df {
            // short air-air surveillance, surveillance altitude and identity
            // replies, long air-air surveillance, and Comm-D (ELM)
            0 | 4 | 5 | 16 | 24..=31 => {
                // These message types use Address/Parity, i.e. our CRC syndrome is the sender's ICAO address.
                // We can't tell if the CRC is correct or not as we don't know the correct address.
                // Accept the message if it appears to be from a previously-seen aircraft
                mm.maybe_addr = mm.crc;
                if !self.knows(mm.crc) {
                    self.decode_return(mm, DecodeResult::UnknownAddress)?;
                }
                mm.source = DataSource::ModeS;
                mm.addr = mm.crc;
                mm.addrtype = AddrType::ModeS;
            }

            // All-call reply
            11 => {
                // This message type uses Parity/Interrogator, i.e. our CRC syndrome is CL + IC from the uplink message
                // which we can't see. So we don't know if the CRC is correct or not.
                //
                // however! CL + IC only occupy the lower 7 bits of the CRC. So if we ignore those bits when testing
                // the CRC we can still try to detect/correct errors.
                mm.iid = mm.crc & 0x7f;
                mm.maybe_addr = getbits::<9, 32, 14>(&mm.msg);
                if mm.crc & 0x00ff_ff80 != 0 {
                    self.correct_all_call(mm, msgbits)?;
                }
                mm.source = DataSource::ModeSChecked;
                mm.addrtype = AddrType::ModeS;
            }

            // Extended squitter, and extended squitter/non-transponder
            17 | 18 => {
                // These message types use Parity/Interrogator, but are specified to set II=0
                if mm.crc != 0 {
                    self.correct_extended_squitter(mm, msgbits)?;
                }

                mm.addrtype = AddrType::AdsbIcao;
                mm.source = DataSource::Adsb; // TIS-B decoding will override this if needed
            }

            // Comm-B, altitude reply and identity reply
            20 | 21 => {
                // These message types either use Address/Parity (see DF0 etc)
                // or Data Parity where the requested BDS is also xored into the top byte.
                // So not only do we not know whether the CRC is right, we also don't know if
                // the ICAO is right! Ow.
                mm.maybe_addr = mm.crc;
                // Try an exact match
                if self.knows(mm.crc) {
                    // OK.
                    mm.addrtype = AddrType::ModeS;
                    mm.source = DataSource::ModeS;
                    mm.addr = mm.crc;
                } else {
                    // BDS / overlay control just doesn't work out.
                    self.decode_return(mm, DecodeResult::UnknownAddress)?; // no good
                }
            }

            // All other message types, we don't know how to handle their CRCs, give up
            _ => self.decode_return(mm, DecodeResult::Bad)?,
        }

        ControlFlow::Continue(())
    }

    /// The DF11 branch for a syndrome with bits above the IID set: try to
    /// repair the frame.
    fn correct_all_call(
        &self,
        mm: &mut ModesMessage,
        msgbits: MessageBits,
    ) -> ControlFlow<DecodeResult> {
        // Try to diagnose based on the _full_ CRC
        // i.e. under the assumption that IID = 0
        let Some(ei) = self.diagnose(mm.crc, msgbits) else {
            return self.decode_return(mm, DecodeResult::Bad); // couldn't fix it
        };

        // see crc.c comments: we do not attempt to fix
        // more than single-bit errors, as two-bit
        // errors are ambiguous in DF11.
        if ei.errors > 1 {
            return self.decode_return(mm, DecodeResult::Bad); // can't correct errors
        }

        mm.correctedbits = i32::from(ei.errors);
        mm.iid = 0;
        fix_bit_errors(&mut mm.msg, &ei);

        // check whether the corrected message looks sensible
        // we are conservative here: only accept corrected messages that
        // match an existing aircraft.
        let addr = getbits::<9, 32, 14>(&mm.msg);
        mm.maybe_addr = addr;
        if !self.knows(addr) {
            return self.decode_return(mm, DecodeResult::UnknownAddress);
        }
        ControlFlow::Continue(())
    }

    /// The DF17/18 branch for a non-zero syndrome: try to repair the frame.
    fn correct_extended_squitter(
        &self,
        mm: &mut ModesMessage,
        msgbits: MessageBits,
    ) -> ControlFlow<DecodeResult> {
        let Some(ei) = self.diagnose(mm.crc, msgbits) else {
            return self.decode_return(mm, DecodeResult::Bad); // couldn't fix it
        };

        let addr1 = getbits::<9, 32, 14>(&mm.msg);
        mm.correctedbits = i32::from(ei.errors);
        fix_bit_errors(&mut mm.msg, &ei);
        let addr2 = getbits::<9, 32, 14>(&mm.msg);

        mm.maybe_addr = addr2;
        // we are conservative here: only accept corrected messages that
        // match an existing aircraft.
        if addr1 != addr2 && !self.knows(addr2) {
            return self.decode_return(mm, DecodeResult::UnknownAddress);
        }
        ControlFlow::Continue(())
    }

    /// `modesChecksumDiagnose`: the repair for `syndrome`, if the tables have one.
    fn diagnose(&self, syndrome: u32, msgbits: MessageBits) -> Option<ErrorInfo> {
        self.crc.diagnose(syndrome, msgbits).copied()
    }

    /// The source policy at the end of `decodeModesMessage`: MLAT, garbage,
    /// and the DF18 range to ignore.
    fn apply_source_policy(&self, mm: &mut ModesMessage) {
        let remote = mm.remote != 0;

        // MLAT overrides all other sources
        if remote && mm.timestamp == MAGIC_MLAT_TIMESTAMP {
            mm.source = DataSource::Mlat;
            mm.addrtype = AddrType::Mlat;
        }

        let garbage_ports = self.config.garbage_ports == GarbagePorts::Configured;
        let net_ingest = self.config.net_ingest == NetIngest::Enabled;

        // these are messages of general bad quality, treat them as garbage when garbage_ports is in use.
        if (net_ingest || garbage_ports)
            && remote
            && mm.timestamp == 0
            && (mm.msgtype != 18 || mm.addrtype == AddrType::AdsbIcaoNt)
        {
            mm.garbage = 1;
            mm.source = DataSource::Sbs;
            if mm.addrtype >= AddrType::Other {
                mm.addrtype = AddrType::Other;
            }
        }

        // ignore DF18 from this hexrange, bogus hexes set
        // i'd like to not have such exceptions in this source but rather configure them some other way
        // for the time being still gonna do it this way
        if remote
            && mm.msgtype == 18
            && (BOGUS_DF18_FIRST..BOGUS_DF18_END).contains(&mm.addr)
            && garbage_ports
        {
            mm.garbage = 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use oxide1090_crc::{ErrorCorrection, MessageBits};
    use oxide1090_icao_filter::Membership;
    use oxide1090_modes_message::{
        AddrType, AirGround, AltitudeUnit, CommBFormat, DataSource, DecodeResult, ModesMessage,
    };

    use super::{Decoder, MAGIC_MLAT_TIMESTAMP};
    use crate::config::{DecodeAll, DecodeConfig, FixDf, GarbagePorts, NetIngest, NetVerbatim};
    use crate::frames::{flip, hex, message, pad, with_syndrome};
    use crate::stats::DecodeStats;

    const KLM1023: &str = "8d4840d6202cc371c32ce0576098";
    const KLM_ADDR: u32 = 0x0048_40d6;

    fn config_all() -> DecodeConfig {
        DecodeConfig {
            decode_all: DecodeAll::Enabled,
            ..DecodeConfig::default()
        }
    }

    fn decoder(correction: ErrorCorrection) -> Decoder {
        Decoder::new(correction, DecodeConfig::default())
    }

    fn known(decoder: &mut Decoder, addr: u32) {
        decoder.icao_filter_mut().add(addr);
    }

    fn knows(decoder: &Decoder, addr: u32) -> bool {
        decoder.icao.test(addr) == Membership::Present
    }

    fn bits_of(frame: &[u8; 14]) -> i32 {
        if frame[0] >> 3 >= 16 { 112 } else { 56 }
    }

    /// Decodes `frame` as the input path would present it.
    fn run(decoder: &mut Decoder, frame: [u8; 14]) -> ModesMessage {
        run_with(decoder, message(frame, bits_of(&frame)))
    }

    fn run_with(decoder: &mut Decoder, mut mm: ModesMessage) -> ModesMessage {
        let mut stats = DecodeStats::default();
        let result = decoder.decode(&mut mm, &mut stats);
        assert_eq!(result, mm.decode_result);
        assert_eq!(stats, DecodeStats::default(), "frame decode leaves stats");
        mm
    }

    /// A DF11 all-call reply from `addr` with capability 5 and the given
    /// parity/interrogator syndrome.
    fn df11(addr: u32, syndrome: u32) -> [u8; 14] {
        let [_, a, b, c] = addr.to_be_bytes();
        with_syndrome(&[0x5d, a, b, c], MessageBits::Short, syndrome)
    }

    /// A DF4 altitude reply from `addr` (the parity carries the address).
    fn df4(addr: u32, flight_status: u8, dr: u8, um: u8, ac: u16) -> [u8; 14] {
        let [ac_high, ac_low] = ac.to_be_bytes();
        let body = [
            0x20 | flight_status,
            dr << 3 | um >> 3,
            (um & 7) << 5 | ac_high,
            ac_low,
        ];
        with_syndrome(&body, MessageBits::Short, addr)
    }

    // ----- the all-zero frame and the control flow around it

    #[test]
    fn all_zero_frame_is_bad_and_leaves_the_message_alone() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, [0; 14]);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
        // Nothing past the early return is set, not even `addrtype`.
        let mut expected = message([0; 14], 56);
        expected.decode_result = DecodeResult::Bad;
        assert_eq!(mm, expected);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
    }

    #[test]
    fn all_zero_short_frame_keeps_the_callers_msgbits() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run_with(&mut decoder, message([0; 14], 56));
        assert_eq!(mm.msgbits, 56);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
    }

    #[test]
    fn all_zero_frame_with_decode_all_goes_on_as_df0() {
        let mut decoder = Decoder::new(ErrorCorrection::OneBit, config_all());
        let mm = run(&mut decoder, [0; 14]);
        // DF0 is an address/parity format with syndrome 0, which is not in the
        // filter, so the last rejection is "unknown address".
        assert_eq!(mm.decode_result, DecodeResult::UnknownAddress);
        assert_eq!(mm.msgtype, 0);
        assert_eq!(mm.msgbits, 56);
        assert_eq!(mm.maybe_addr, 0);
        assert_eq!(mm.addr, 0);
        assert_eq!(mm.source, DataSource::ModeS);
        assert_eq!(mm.addrtype, AddrType::ModeS);
        assert_eq!(mm.airground, AirGround::Uncertain);
    }

    #[test]
    fn frame_with_only_a_zero_first_half_is_still_all_zero() {
        // Only the first 7 bytes are examined.
        let mut frame = [0; 14];
        frame[10] = 0x55;
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
        // Decode stopped before it set the format or the length.
        assert_eq!(mm.msgtype, 0);
        assert_eq!(mm.msgbits, 56);
    }

    // ----- DF17 and DF18

    #[test]
    fn df17_with_a_good_crc_is_accepted_and_adds_its_address() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        assert!(!knows(&decoder, KLM_ADDR));
        let mm = run(&mut decoder, hex(KLM1023));

        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.msgtype, 17);
        assert_eq!(mm.msgbits, 112);
        assert_eq!(mm.crc, 0);
        assert_eq!(mm.correctedbits, 0);
        assert_eq!(mm.aa, KLM_ADDR);
        assert_eq!(mm.addr, KLM_ADDR);
        assert_eq!(mm.maybe_addr, KLM_ADDR);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
        assert_eq!(mm.source, DataSource::Adsb);
        assert_eq!(mm.ca, 5);
        assert_eq!(mm.airground, AirGround::Airborne);
        assert_eq!(mm.me, [0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0]);
        assert_eq!(mm.metype, 4);
        assert!(knows(&decoder, KLM_ADDR));
    }

    #[test]
    fn df17_never_adds_when_the_frame_was_corrected_or_rejected() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mut frame = hex(KLM1023);
        flip(&mut frame, 70); // ME bit: the address is untouched
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.correctedbits, 1);
        assert_eq!(mm.msg, hex(KLM1023));
        assert!(!knows(&decoder, KLM_ADDR));
    }

    #[test]
    fn df17_one_bit_error_outside_the_address_is_accepted_for_an_unknown_sender() {
        // mode_s.c:560: the repair left the address bits alone, so the filter
        // is not consulted.
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mut frame = hex(KLM1023);
        flip(&mut frame, 100);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.correctedbits, 1);
        assert_eq!(mm.addr, KLM_ADDR);
        assert_eq!(mm.msg, hex(KLM1023));
        assert_eq!(mm.crc, {
            let mut damaged = hex(KLM1023);
            flip(&mut damaged, 100);
            oxide1090_crc::modes_checksum(&damaged, MessageBits::Long)
        });
    }

    #[test]
    fn df17_one_bit_error_in_the_address_needs_a_known_sender() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 20); // bit 21 of the message: inside AA

        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::UnknownAddress);
        assert_eq!(mm.correctedbits, 1);
        // The frame was repaired before the filter was consulted, and
        // returning stopped decode before the address type and source.
        assert_eq!(mm.msg, hex(KLM1023));
        assert_eq!(mm.maybe_addr, KLM_ADDR);
        assert_eq!(mm.addr, 0xdead_beef);
        assert_eq!(mm.addrtype, AddrType::Unknown);
        assert_eq!(mm.source, DataSource::Invalid);

        known(&mut decoder, KLM_ADDR);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.correctedbits, 1);
        assert_eq!(mm.addr, KLM_ADDR);
        assert_eq!(mm.source, DataSource::Adsb);
    }

    #[test]
    fn df17_two_bit_errors_need_two_bit_correction() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 70);
        flip(&mut frame, 90);

        for correction in [ErrorCorrection::Off, ErrorCorrection::OneBit] {
            let mm = run(&mut decoder(correction), frame);
            assert_eq!(mm.decode_result, DecodeResult::Bad, "{correction:?}");
        }

        let mm = run(&mut decoder(ErrorCorrection::TwoBit), frame);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.correctedbits, 2);
        assert_eq!(mm.msg, hex(KLM1023));
    }

    #[test]
    fn df17_with_correction_off_rejects_any_error() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 70);
        let mm = run(&mut decoder(ErrorCorrection::Off), frame);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
        assert_eq!(mm.correctedbits, 0);
        assert_eq!(mm.msg, frame);
        assert_eq!(mm.addrtype, AddrType::Unknown);
    }

    #[test]
    fn decode_all_carries_on_after_a_df17_rejection() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 70);
        let mut decoder = Decoder::new(ErrorCorrection::Off, config_all());
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
        assert_eq!(mm.source, DataSource::Adsb);
        assert_eq!(mm.aa, KLM_ADDR);
        // The result was not Accepted, so the address is not announced.
        assert_eq!(mm.addr, 0xdead_beef);
        assert_eq!(mm.maybe_addr, KLM_ADDR);
        assert_eq!(mm.metype, getbits_metype(&frame));
        assert!(!knows(&decoder, KLM_ADDR));
    }

    fn getbits_metype(frame: &[u8; 14]) -> u32 {
        u32::from(frame[4] >> 3)
    }

    #[test]
    fn df18_is_decoded_like_df17_but_never_added() {
        let mut body = vec![0x90, 0x48, 0x40, 0xd6];
        body.extend_from_slice(&[0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0]);
        let frame = with_syndrome(&body, MessageBits::Long, 0);
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.msgtype, 18);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.cf, 0);
        assert_eq!(mm.aa, KLM_ADDR);
        assert_eq!(mm.addr, KLM_ADDR);
        // Control field 0 is an ADS-B message from a non-transponder device.
        assert_eq!(mm.addrtype, AddrType::AdsbIcaoNt);
        assert_eq!(mm.source, DataSource::Nt);
        assert_eq!(mm.metype, 4);
        assert_eq!(mm.category, 0xa0);
        // CA is a DF11/DF17 field only.
        assert_eq!(mm.ca, 0);
        assert!(!knows(&decoder, KLM_ADDR));
    }

    #[test]
    fn seven_byte_buffer_carrying_df17_is_decoded_as_a_long_frame() {
        let full = hex(KLM1023);
        let short = pad(&full[..7]);
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run_with(&mut decoder, message(short, 56));
        assert_eq!(mm.msgtype, 17);
        assert_eq!(mm.msgbits, 112);
        // The zero padding makes the CRC meaningless.
        assert_ne!(mm.crc, 0);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
        assert_eq!(mm.msg, short);
    }

    // ----- fixDF17msgtype

    #[test]
    fn a_df17_with_one_bad_format_bit_is_repaired() {
        for bit in 0..5 {
            let mut decoder = decoder(ErrorCorrection::OneBit);
            let mut frame = hex(KLM1023);
            flip(&mut frame, bit);
            assert_ne!(frame, hex(KLM1023));
            let mm = run(&mut decoder, frame);
            assert_eq!(mm.decode_result, DecodeResult::Accepted, "bit {bit}");
            assert_eq!(mm.msgtype, 17);
            assert_eq!(mm.correctedbits, 1);
            assert_eq!(mm.crc, 0);
            assert_eq!(mm.msg, hex(KLM1023));
            assert_eq!(mm.addr, KLM_ADDR);
            // Corrected, so it does not add its address.
            assert!(!knows(&decoder, KLM_ADDR));
        }
    }

    #[test]
    fn fix_df_disabled_or_correction_off_leaves_the_format_bits_alone() {
        // DF16 is address/parity (unknown sender), DF19 is rejected outright.
        let cases = [
            (4, 16, DecodeResult::UnknownAddress),
            (3, 19, DecodeResult::Bad),
        ];
        for (bit, df, expected) in cases {
            let mut frame = hex(KLM1023);
            flip(&mut frame, bit);
            let disabled = DecodeConfig {
                fix_df: FixDf::Disabled,
                ..DecodeConfig::default()
            };
            for mut decoder in [
                Decoder::new(ErrorCorrection::OneBit, disabled),
                decoder(ErrorCorrection::Off),
            ] {
                let mm = run(&mut decoder, frame);
                assert_eq!(mm.msgtype, df);
                assert_eq!(mm.decode_result, expected);
                assert_eq!(mm.correctedbits, 0);
                assert_eq!(mm.msg, frame);
            }
        }
    }

    #[test]
    fn a_frame_two_format_bits_from_df17_is_not_repaired() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 0);
        flip(&mut frame, 1);
        let mm = run(&mut decoder(ErrorCorrection::OneBit), frame);
        assert_eq!(mm.msgtype, 0b1_0001 ^ 0b1_1000);
        assert_eq!(mm.correctedbits, 0);
    }

    // ----- DF11

    #[test]
    fn df11_with_iid_zero_is_accepted_and_adds_its_address() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, df11(0x00ab_cdef, 0));
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.msgtype, 11);
        assert_eq!(mm.msgbits, 56);
        assert_eq!(mm.iid, 0);
        assert_eq!(mm.aa, 0x00ab_cdef);
        assert_eq!(mm.addr, 0x00ab_cdef);
        assert_eq!(mm.ca, 5);
        assert_eq!(mm.airground, AirGround::Airborne);
        assert_eq!(mm.source, DataSource::ModeSChecked);
        assert_eq!(mm.addrtype, AddrType::ModeS);
        assert!(knows(&decoder, 0x00ab_cdef));
    }

    #[test]
    fn df11_with_a_nonzero_iid_is_accepted_but_adds_nothing() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, df11(0x00ab_cdef, 0x25));
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.iid, 0x25);
        assert_eq!(mm.crc, 0x25);
        assert_eq!(mm.correctedbits, 0);
        assert_eq!(mm.addr, 0x00ab_cdef);
        assert!(!knows(&decoder, 0x00ab_cdef));
    }

    #[test]
    fn df11_one_bit_error_is_repaired_for_a_known_sender_only() {
        let original = df11(0x00ab_cdef, 0);
        let mut damaged = original;
        flip(&mut damaged, 30); // inside the address

        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, damaged);
        assert_eq!(mm.decode_result, DecodeResult::UnknownAddress);
        assert_eq!(mm.correctedbits, 1);
        assert_eq!(mm.iid, 0);
        assert_eq!(mm.msg, original);
        assert_eq!(mm.maybe_addr, 0x00ab_cdef);
        assert_eq!(mm.source, DataSource::Invalid);

        known(&mut decoder, 0x00ab_cdef);
        let mm = run(&mut decoder, damaged);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.correctedbits, 1);
        assert_eq!(mm.addr, 0x00ab_cdef);
        assert_eq!(mm.source, DataSource::ModeSChecked);
    }

    #[test]
    fn df11_one_bit_error_in_the_iid_range_looks_like_a_nonzero_iid() {
        // Parity bits 25-31 of the syndrome are the IID: an error there is
        // indistinguishable from an interrogator code, and is not repaired.
        let mut frame = df11(0x00ab_cdef, 0);
        flip(&mut frame, 55);
        let mm = run(&mut decoder(ErrorCorrection::OneBit), frame);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.iid, 1);
        assert_eq!(mm.correctedbits, 0);
    }

    #[test]
    fn df11_two_bit_errors_are_never_repaired() {
        let mut frame = df11(0x00ab_cdef, 0);
        flip(&mut frame, 30);
        flip(&mut frame, 40);
        for correction in [ErrorCorrection::OneBit, ErrorCorrection::TwoBit] {
            let mut decoder = decoder(correction);
            known(&mut decoder, 0x00ab_cdef);
            let mm = run(&mut decoder, frame);
            assert_eq!(mm.decode_result, DecodeResult::Bad, "{correction:?}");
            assert_eq!(mm.correctedbits, 0);
            assert_eq!(mm.msg, frame);
        }
    }

    #[test]
    fn df11_with_an_unrepairable_syndrome_is_bad_and_decode_all_goes_on() {
        let mut frame = df11(0x00ab_cdef, 0);
        flip(&mut frame, 30);
        let mut decoder = decoder(ErrorCorrection::Off);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Bad);

        let mut decoder = Decoder::new(ErrorCorrection::Off, config_all());
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::Bad);
        assert_eq!(mm.source, DataSource::ModeSChecked);
        assert_eq!(mm.addrtype, AddrType::ModeS);
        assert_eq!(mm.ca, 5);
        // Not accepted, so the address stays unannounced and is not added.
        assert_eq!(mm.addr, 0xdead_beef);
        assert_eq!(mm.aa, mm.maybe_addr);
        assert!(!knows(&decoder, mm.aa));
    }

    // ----- address/parity formats: DF0, 4, 5, 16, 20, 21, 24-31

    #[test]
    fn df4_from_an_unknown_aircraft_is_rejected_before_its_fields() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, df4(0x00ab_cdef, 1, 0, 0, 0x0190));
        assert_eq!(mm.decode_result, DecodeResult::UnknownAddress);
        assert_eq!(mm.msgtype, 4);
        assert_eq!(mm.crc, 0x00ab_cdef);
        assert_eq!(mm.maybe_addr, 0x00ab_cdef);
        assert_eq!(mm.addr, 0xdead_beef);
        assert_eq!(mm.ac, 0);
        assert_eq!(mm.fs, 0);
        assert!(!mm.baro_alt_valid);
    }

    #[test]
    fn df4_from_a_known_aircraft_decodes_its_fields() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let mm = run(&mut decoder, df4(0x00ab_cdef, 3, 17, 0x2a, 0x0190));
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.addr, 0x00ab_cdef);
        assert_eq!(mm.addrtype, AddrType::ModeS);
        assert_eq!(mm.source, DataSource::ModeS);
        assert_eq!(mm.fs, 3);
        assert_eq!(mm.dr, 17);
        assert_eq!(mm.um, 0x2a);
        assert_eq!(mm.ac, 0x0190);
        assert!(mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, 1400);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::Feet);
        assert!(mm.alt_q_bit);
        assert!(mm.alert_valid && mm.spi_valid);
        assert!(mm.alert && !mm.spi);
        assert_eq!(mm.airground, AirGround::Ground);
        // DF4 carries no identity and does not add the sender.
        assert!(!mm.squawk_valid);
    }

    #[test]
    fn df4_with_a_zero_altitude_code_has_no_altitude() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let mm = run(&mut decoder, df4(0x00ab_cdef, 0, 0, 0, 0));
        assert!(!mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, 0);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::Feet);
    }

    #[test]
    fn df4_with_an_invalid_altitude_stores_the_marker_and_the_unit() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let mm = run(&mut decoder, df4(0x00ab_cdef, 0, 0, 0, 0x0050));
        assert!(!mm.baro_alt_valid);
        assert_eq!(mm.baro_alt, -9999);
        assert_eq!(mm.baro_alt_unit, AltitudeUnit::Meters);
        assert!(!mm.alt_q_bit);
    }

    #[test]
    fn flight_status_sets_alert_spi_and_air_ground() {
        // (FS, alert, spi, valid, airground)
        let table = [
            (0, false, false, true, AirGround::Uncertain),
            (1, false, false, true, AirGround::Ground),
            (2, true, false, true, AirGround::Uncertain),
            (3, true, false, true, AirGround::Ground),
            (4, true, true, true, AirGround::Uncertain),
            (5, false, true, true, AirGround::Uncertain),
            (6, false, false, false, AirGround::Invalid),
            (7, false, false, false, AirGround::Invalid),
        ];
        for (fs, alert, spi, valid, airground) in table {
            let mut decoder = decoder(ErrorCorrection::OneBit);
            known(&mut decoder, 0x00ab_cdef);
            let mm = run(&mut decoder, df4(0x00ab_cdef, fs, 0, 0, 0));
            assert_eq!(mm.fs, u32::from(fs));
            assert_eq!((mm.alert, mm.spi), (alert, spi), "FS {fs}");
            assert_eq!((mm.alert_valid, mm.spi_valid), (valid, valid), "FS {fs}");
            assert_eq!(mm.airground, airground, "FS {fs}");
        }
    }

    #[test]
    fn df5_decodes_the_squawk() {
        // A1 and C1 set in the identity field: squawk 1010.
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let frame = with_syndrome(&[0x28, 0x00, 0x18, 0x00], MessageBits::Short, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.msgtype, 5);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.id, 0x1800);
        assert!(mm.squawk_valid);
        assert_eq!(mm.squawk_hex, 0x1010);
        assert_eq!(mm.squawk_dec, 1010);
        // DF5 has no altitude.
        assert_eq!(mm.ac, 0);
        assert!(!mm.baro_alt_valid);

        // A zero identity is not a squawk.
        let frame = with_syndrome(&[0x28, 0, 0, 0], MessageBits::Short, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert!(!mm.squawk_valid);
    }

    #[test]
    fn df0_decodes_the_acas_fields() {
        // VS (bit 6), CC (bit 7), SL (bits 9-11), RI (bits 14-17), AC.
        let body = [0b0000_0110, 0b1010_0010, 0b1100_0001, 0x90];
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let frame = with_syndrome(&body, MessageBits::Short, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.msgtype, 0);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.vs, 1);
        assert_eq!(mm.cc, 1);
        assert_eq!(mm.sl, 0b101);
        assert_eq!(mm.ri, 0b0101);
        assert_eq!(mm.airground, AirGround::Ground);
        assert_eq!(mm.ac, 0x0190);
        assert_eq!(mm.baro_alt, 1400);
    }

    #[test]
    fn df0_vertical_status_clear_is_uncertain() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let frame = with_syndrome(&[0, 0, 0, 0x10], MessageBits::Short, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.vs, 0);
        assert_eq!(mm.airground, AirGround::Uncertain);
    }

    #[test]
    fn df16_decodes_the_acas_resolution_advisory() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let mut body = vec![0x80, 0, 0x01, 0x90];
        body.extend_from_slice(&[0x30, 1, 2, 3, 4, 5, 6]);
        let frame = with_syndrome(&body, MessageBits::Long, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.msgtype, 16);
        assert_eq!(mm.msgbits, 112);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.mv, [0x30, 1, 2, 3, 4, 5, 6]);
        assert!(mm.acas_ra_valid);
        assert_eq!(mm.baro_alt, 1400);

        body[4] = 0x31;
        let frame = with_syndrome(&body, MessageBits::Long, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert!(!mm.acas_ra_valid);
    }

    #[test]
    fn df20_decodes_altitude_and_comm_b() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        // BDS 2,0: the identification register, with "KLM1023 " in the MB.
        let mb = [0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0];
        let mut body = vec![0xa0, 0, 0x01, 0x90];
        body.extend_from_slice(&mb);
        let frame = with_syndrome(&body, MessageBits::Long, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.msgtype, 20);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.addr, 0x00ab_cdef);
        assert_eq!(mm.baro_alt, 1400);
        assert_eq!(mm.mb, mb);
        assert_eq!(mm.commb_format, CommBFormat::AircraftIdent);
        assert!(mm.callsign_valid);
        assert_eq!(&mm.callsign[..7], b"KLM1023");
    }

    #[test]
    fn df20_comm_b_is_skipped_when_dr_is_set() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let mb = [0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0];
        let mut body = vec![0xa0, 0x08, 0x01, 0x90];
        body.extend_from_slice(&mb);
        let frame = with_syndrome(&body, MessageBits::Long, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.dr, 1);
        assert_eq!(mm.commb_format, CommBFormat::Unknown);
    }

    #[test]
    fn df21_decodes_squawk_and_comm_b_and_an_unknown_sender_stops_early() {
        let mb = [0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0];
        let mut body = vec![0xa8, 0, 0x18, 0x00];
        body.extend_from_slice(&mb);
        let frame = with_syndrome(&body, MessageBits::Long, 0x00ab_cdef);

        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.decode_result, DecodeResult::UnknownAddress);
        assert_eq!(mm.maybe_addr, 0x00ab_cdef);
        assert_eq!(mm.mb, [0; 7]);
        assert!(!mm.squawk_valid);

        known(&mut decoder, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.msgtype, 21);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.squawk_dec, 1010);
        assert_eq!(mm.mb, mb);
        assert_eq!(mm.commb_format, CommBFormat::AircraftIdent);
    }

    #[test]
    fn df24_comm_d_is_address_parity_with_its_own_fields() {
        // DF24 and up start 11; bit 4 is KE and bits 5-8 are ND.
        let md = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let mut body = vec![0xc0 | 0x10 | 0x05];
        body.extend_from_slice(&md);
        let frame = with_syndrome(&body, MessageBits::Long, 0x00ab_cdef);

        let mut decoder = decoder(ErrorCorrection::OneBit);
        known(&mut decoder, 0x00ab_cdef);
        let mm = run(&mut decoder, frame);
        // KE is bit 4, which is also the second-lowest bit of the format.
        assert_eq!(mm.msgtype, 26);
        assert_eq!(mm.msgbits, 112);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.addr, 0x00ab_cdef);
        assert_eq!(mm.ke, 1);
        assert_eq!(mm.nd, 5);
        assert_eq!(mm.md, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
    }

    #[test]
    fn unhandled_formats_are_bad_and_decode_all_continues() {
        for df in [1_u8, 2, 3, 6, 7, 8, 9, 10, 12, 13, 14, 15, 19, 22, 23] {
            let frame = pad(&[
                df << 3,
                0x12,
                0x34,
                0x56,
                0x78,
                0x9a,
                0xbc,
                0xde,
                1,
                2,
                3,
                4,
                5,
                6,
            ]);
            let mm = run(&mut decoder(ErrorCorrection::OneBit), frame);
            assert_eq!(mm.decode_result, DecodeResult::Bad, "DF{df}");
            assert_eq!(mm.msgtype, i32::from(df));
            assert_eq!(mm.addrtype, AddrType::Unknown);

            let mut decoder = Decoder::new(ErrorCorrection::OneBit, config_all());
            let mm = run(&mut decoder, frame);
            assert_eq!(mm.decode_result, DecodeResult::Bad, "DF{df}");
            assert_eq!(mm.addrtype, AddrType::Unknown);
            assert_eq!(mm.source, DataSource::Invalid);
        }
    }

    // ----- verbatim, MLAT, and garbage

    #[test]
    fn verbatim_keeps_the_uncorrected_frame_only_when_enabled() {
        let mut frame = hex(KLM1023);
        flip(&mut frame, 70);

        let mm = run(&mut decoder(ErrorCorrection::OneBit), frame);
        assert_eq!(mm.verbatim, [0; 14]);

        let config = DecodeConfig {
            net_verbatim: NetVerbatim::Enabled,
            ..DecodeConfig::default()
        };
        let mut decoder = Decoder::new(ErrorCorrection::OneBit, config);
        let mm = run(&mut decoder, frame);
        assert_eq!(mm.verbatim, frame);
        assert_eq!(mm.msg, hex(KLM1023));

        // Even for a rejected all-zero frame.
        let mm = run(&mut decoder, [0; 14]);
        assert_eq!(mm.verbatim, [0; 14]);
    }

    fn remote_message(frame: [u8; 14], timestamp: i64) -> ModesMessage {
        ModesMessage {
            remote: 1,
            timestamp,
            ..message(frame, bits_of(&frame))
        }
    }

    #[test]
    fn mlat_timestamp_overrides_source_and_address_type() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run_with(
            &mut decoder,
            remote_message(hex(KLM1023), MAGIC_MLAT_TIMESTAMP),
        );
        assert_eq!(mm.source, DataSource::Mlat);
        assert_eq!(mm.addrtype, AddrType::Mlat);
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        assert_eq!(mm.garbage, 0);

        // A local message with the magic timestamp is not MLAT.
        let mut local = remote_message(hex(KLM1023), MAGIC_MLAT_TIMESTAMP);
        local.remote = 0;
        let mm = run_with(&mut decoder, local);
        assert_eq!(mm.source, DataSource::Adsb);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
    }

    #[test]
    fn rejected_messages_skip_the_mlat_override() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run_with(
            &mut decoder,
            remote_message(df4(0x00ab_cdef, 0, 0, 0, 0), MAGIC_MLAT_TIMESTAMP),
        );
        assert_eq!(mm.decode_result, DecodeResult::UnknownAddress);
        assert_eq!(mm.source, DataSource::Invalid);
        assert_eq!(mm.addrtype, AddrType::Unknown);
    }

    fn garbage_decoder(ingest: NetIngest, ports: GarbagePorts) -> Decoder {
        let config = DecodeConfig {
            net_ingest: ingest,
            garbage_ports: ports,
            ..DecodeConfig::default()
        };
        let mut decoder = Decoder::new(ErrorCorrection::OneBit, config);
        known(&mut decoder, 0x00ab_cdef);
        decoder
    }

    #[test]
    fn untimestamped_remote_messages_are_garbage_when_ingest_or_ports_are_set() {
        let frame = df4(0x00ab_cdef, 0, 0, 0, 0x0190);
        for (ingest, ports) in [
            (NetIngest::Enabled, GarbagePorts::Unset),
            (NetIngest::Disabled, GarbagePorts::Configured),
            (NetIngest::Enabled, GarbagePorts::Configured),
        ] {
            let mut decoder = garbage_decoder(ingest, ports);
            let mm = run_with(&mut decoder, remote_message(frame, 0));
            assert_eq!(mm.garbage, 1, "{ingest:?} {ports:?}");
            assert_eq!(mm.source, DataSource::Sbs);
            // Mode S is a lower-priority address type than Other: clamped.
            assert_eq!(mm.addrtype, AddrType::Other);
            assert_eq!(mm.decode_result, DecodeResult::Accepted);
        }
    }

    #[test]
    fn garbage_needs_remote_a_zero_timestamp_and_a_configured_source() {
        let frame = df4(0x00ab_cdef, 0, 0, 0, 0x0190);

        let mut decoder = garbage_decoder(NetIngest::Disabled, GarbagePorts::Unset);
        let mm = run_with(&mut decoder, remote_message(frame, 0));
        assert_eq!(mm.garbage, 0);
        assert_eq!(mm.source, DataSource::ModeS);

        let mut decoder = garbage_decoder(NetIngest::Enabled, GarbagePorts::Configured);
        let mm = run_with(&mut decoder, remote_message(frame, 1));
        assert_eq!(mm.garbage, 0);

        let mut local = remote_message(frame, 0);
        local.remote = 0;
        let mm = run_with(&mut decoder, local);
        assert_eq!(mm.garbage, 0);
        assert_eq!(mm.addrtype, AddrType::ModeS);
    }

    #[test]
    fn garbage_keeps_an_address_type_below_other() {
        let mut decoder = garbage_decoder(NetIngest::Enabled, GarbagePorts::Unset);
        let mm = run_with(&mut decoder, remote_message(hex(KLM1023), 0));
        assert_eq!(mm.garbage, 1);
        assert_eq!(mm.source, DataSource::Sbs);
        assert_eq!(mm.addrtype, AddrType::AdsbIcao);
    }

    #[test]
    fn df18_is_exempt_from_the_untimestamped_garbage_rule() {
        // DF18 is garbage here only when its address type is
        // `AdsbIcaoNt`, which the extended squitter decoder sets from control
        // field 0.
        for (control_field, garbage) in [(0_u8, 1), (1, 0), (2, 0), (3, 0), (5, 0), (6, 0), (7, 0)]
        {
            let mut body = vec![0x90 | control_field, 0x48, 0x40, 0xd6];
            body.extend_from_slice(&[0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0]);
            let frame = with_syndrome(&body, MessageBits::Long, 0);
            let mut decoder = garbage_decoder(NetIngest::Enabled, GarbagePorts::Unset);
            let mm = run_with(&mut decoder, remote_message(frame, 0));
            assert_eq!(mm.msgtype, 18);
            assert_eq!(mm.garbage, garbage, "control field {control_field}");
        }
    }

    #[test]
    fn df18_from_the_bogus_range_is_garbage_with_garbage_ports() {
        for (addr, garbage_ports, expected) in [
            (0x0089_9000_u32, GarbagePorts::Configured, 1),
            (0x0089_91ff, GarbagePorts::Configured, 1),
            (0x0089_8fff, GarbagePorts::Configured, 0),
            (0x0089_9200, GarbagePorts::Configured, 0),
            (0x0089_9100, GarbagePorts::Unset, 0),
        ] {
            let [_, a, b, c] = addr.to_be_bytes();
            let mut body = vec![0x90, a, b, c];
            body.extend_from_slice(&[0x20, 0x2c, 0xc3, 0x71, 0xc3, 0x2c, 0xe0]);
            let frame = with_syndrome(&body, MessageBits::Long, 0);
            let mut decoder = garbage_decoder(NetIngest::Disabled, garbage_ports);
            let mm = run_with(&mut decoder, remote_message(frame, 5));
            assert_eq!(mm.garbage, expected, "{addr:#08x} {garbage_ports:?}");
            assert_eq!(mm.source, DataSource::Nt);

            // Local messages are never flagged.
            let mut local = remote_message(frame, 5);
            local.remote = 0;
            assert_eq!(run_with(&mut decoder, local).garbage, 0);
        }
    }

    // ----- construction

    #[test]
    fn a_new_decoder_holds_only_the_start_up_seed() {
        let decoder = decoder(ErrorCorrection::OneBit);
        assert!(knows(&decoder, super::BADDR));
        assert!(!knows(&decoder, KLM_ADDR));
        assert!(!knows(&decoder, 0));
        assert_eq!(*decoder.config(), DecodeConfig::default());
    }

    #[test]
    fn the_default_config_is_readsbs() {
        let config = DecodeConfig::default();
        assert_eq!(config.fix_df, FixDf::Enabled);
        assert_eq!(config.decode_all, DecodeAll::Disabled);
        assert_eq!(config.net_verbatim, NetVerbatim::Disabled);
        assert_eq!(config.net_ingest, NetIngest::Disabled);
        assert_eq!(config.garbage_ports, GarbagePorts::Unset);
    }

    #[test]
    fn expiring_the_filter_forgets_addresses_after_two_generations() {
        let mut decoder = decoder(ErrorCorrection::OneBit);
        let mm = run(&mut decoder, hex(KLM1023));
        assert_eq!(mm.decode_result, DecodeResult::Accepted);
        decoder.icao_filter_mut().expire();
        assert!(knows(&decoder, KLM_ADDR));
        decoder.icao_filter_mut().expire();
        assert!(!knows(&decoder, KLM_ADDR));
    }
}
