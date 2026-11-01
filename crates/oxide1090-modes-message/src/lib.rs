// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The decoded Mode S message: readsb's `struct modesMessage`, every C enum it
//! uses, and the AIS character set.
//!
//! This crate is the shared vocabulary of the decode layer. The Mode S decoder
//! and the Comm-B decoder both write a [`ModesMessage`], so the type lives
//! below both of them. It holds data only: no decode logic, no display, and no
//! `*_to_string` tables.
//!
//! It is derived from `readsb.h` and `ais_charset.c`, carrying their original
//! copyright notices (see the headers of the source files in this crate).
//!
//! # Layout of the crate
//!
//! One concept per module, with a nested C struct living next to the enums it
//! uses:
//!
//! - `message`: [`ModesMessage`], [`GroundSpeed`], and [`MODES_LONG_MSG_BYTES`];
//! - `source`: [`DataSource`] and [`AddrType`] (where a message came from);
//! - `accuracy`: [`Accuracy`] and [`SilType`];
//! - `opstatus`: [`OpStatus`] and [`TrackAngle`];
//! - `nav`: [`Nav`], [`NavModes`], and [`NavAltitudeSource`];
//! - `altitude` ([`AltitudeUnit`], [`AirGround`]), `heading` ([`HeadingType`]),
//!   `cpr` ([`CprType`]), `emergency` ([`Emergency`]), `commb` ([`CommBFormat`]),
//!   and `decode_result` ([`DecodeResult`]): one enum each;
//! - `ais`: [`AIS_CHARSET`].
//!
//! # Fidelity to C
//!
//! - Every enum has the C discriminants, and `as_c` returns the C integer for
//!   dumps. The C zero enumerator is each enum's `Default`.
//! - Numeric members are C-exact (`float` is `f32`, `double` is `f64`, `int`
//!   is `i32`, `unsigned` is `u32`, `int8_t` is `i8`). The C `int8_t` flags
//!   stay `i8` rather than `bool` because they are not all 0/1: tracking
//!   stores -1/+1 in `trackUnreliable`/`speedUnreliable`, the SBS input stores
//!   a message type in `sbsMsgType`, and the Beast input stores its own
//!   `remote` argument.
//! - C `bool` members and one-bit `unsigned` bitfields are `bool`, and the
//!   wider bitfields (`opstatus.version:3`, `opstatus.cc_tc:2`) are `u8`. This
//!   is a deliberate exception to the usual preference for enums over `bool`
//!   (see `oxide1090-state-representation`): the struct is the decoded wire
//!   message, each of these members is a 1:1 mirror of a C bit or `bool` that
//!   the C harnesses dump as 0/1, and none of them has a second meaning to
//!   name.
//! - Members C never assigns (`track_valid`, `from_mlat`, `from_tisb`,
//!   `cpr_nucp`, `opstatus.track_angle`) are kept so the struct has every C
//!   leaf.

mod c_enum;

#[cfg(feature = "c-dump")]
pub mod c_dump;

mod accuracy;
mod ais;
mod altitude;
mod commb;
mod cpr;
mod decode_result;
mod emergency;
mod heading;
mod message;
mod nav;
mod opstatus;
mod source;

pub use accuracy::{Accuracy, SilType};
pub use ais::AIS_CHARSET;
pub use altitude::{AirGround, AltitudeUnit};
pub use commb::CommBFormat;
pub use cpr::CprType;
pub use decode_result::DecodeResult;
pub use emergency::Emergency;
pub use heading::HeadingType;
pub use message::{GroundSpeed, MODES_LONG_MSG_BYTES, ModesMessage};
pub use nav::{Nav, NavAltitudeSource, NavModes};
pub use opstatus::{OpStatus, TrackAngle};
pub use source::{AddrType, DataSource};
