// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Scripted sweeps: sequences that walk one field through its whole range.
//!
//! The surface movement scale, every 12-bit altitude code, every identity
//! code, every velocity heading and airspeed, the target state fields, the
//! operational status layouts, every one of the 65536 Mode A/C codes, and a
//! dense grid of ground velocity components for the `sqrtf` / `atan2f`
//! arithmetic. The grid is every seventh raw component of 0..1023 on both
//! axes, with the first few and last few values, all four sign combinations,
//! for the subsonic and supersonic subtypes: that includes both axes, the
//! diagonal, and the largest magnitudes, and is denser than a 64 x 64 stride
//! grid. It is split into chunks so no more than one chunk's input is held
//! at a time.

use std::fmt::Write as _;

use super::generator::{Rng, es_frame, put};
use super::runner::{Sequence, Spec};

/// A scripted sequence: `header`, then each frame in turn (upper case on
/// every third, so both spellings are read).
fn scripted(name: &str, header: &[&str], frames: &[Vec<u8>]) -> Sequence {
    let mut input = String::new();
    for directive in header {
        input.push_str(directive);
        input.push('\n');
    }
    for (index, frame) in frames.iter().enumerate() {
        let mut hex = String::new();
        for byte in frame {
            write!(hex, "{byte:02x}").expect("writing to a String");
        }
        if index % 3 == 0 {
            hex.make_ascii_uppercase();
        }
        input.push_str(&hex);
        input.push('\n');
    }
    Sequence {
        name: name.to_owned(),
        input,
    }
}

// ----- scripted sweeps

/// DF17 with capability 5, the airborne value.
const DF17_AIRBORNE: u8 = 0x8d;
/// DF17 with capability 4, the ground value.
const DF17_GROUND: u8 = 0x8c;
/// DF18 with control field 2 (fine TIS-B).
const DF18_TISB: u8 = 0x92;
/// DF18 with control field 6 (ADS-R).
const DF18_ADSR: u8 = 0x96;

/// The sender of every sweep frame.
const SWEEP_ADDRESS: u32 = 0x0048_40d6;

/// Every type code under every DF17 capability and DF18 control field,
/// with ME fields of zeros, ones, alternating bits, and two random ones.
fn sweep_type_codes() -> Sequence {
    let mut rng = Rng(0x7c_0001);
    let mut frames = Vec::new();
    for first in (0x80..0x88).chain(0x90..0x98) {
        for tc in 0..32_u64 {
            for fill in [
                0,
                !0,
                0x2a_aaaa_aaaa_aaaa,
                0x15_5555_5555_5555,
                rng.me(),
                rng.me(),
            ] {
                let mut me = fill;
                put(&mut me, 1, 5, tc);
                frames.push(es_frame(first, SWEEP_ADDRESS, me));
            }
        }
    }
    scripted(
        "sweep: type codes x capability / control field",
        &[],
        &frames,
    )
}

/// The surface movement scale and headings, for DF17 and for both
/// DF18 forms that look for an IMF.
fn sweep_surface() -> Sequence {
    let mut rng = Rng(0x7c_0002);
    let mut frames = Vec::new();
    for first in [DF17_GROUND, DF17_AIRBORNE, DF18_TISB, DF18_ADSR] {
        for movement in 0..128_u64 {
            for (imf, status) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 5 + movement % 4);
                put(&mut me, 6, 12, movement);
                put(&mut me, 13, 13, status);
                put(&mut me, 14, 20, (movement * 7) % 128);
                put(&mut me, 21, 21, imf);
                frames.push(es_frame(first, SWEEP_ADDRESS, me));
            }
        }
        for heading in 0..128_u64 {
            let mut me = rng.me();
            put(&mut me, 1, 5, 5 + heading % 4);
            put(&mut me, 6, 12, 1 + heading % 124);
            put(&mut me, 13, 13, 1);
            put(&mut me, 14, 20, heading);
            frames.push(es_frame(first, SWEEP_ADDRESS, me));
        }
    }
    scripted("sweep: surface movement and heading", &[], &frames)
}

/// Every 12-bit altitude code in a barometric and a geometric type code,
/// for an airborne and for a grounded aircraft.
fn sweep_altitude(name: &str, first: u8, tc: u64, step: usize) -> Sequence {
    let mut rng = Rng(0x7c_0003 + tc);
    let mut frames = Vec::new();
    for altitude in (0..0x1000_u64).step_by(step) {
        let mut me = rng.me();
        put(&mut me, 1, 5, tc);
        put(&mut me, 9, 20, altitude);
        put(&mut me, 22, 22, altitude & 1);
        frames.push(es_frame(first, SWEEP_ADDRESS, me));
    }
    scripted(name, &[], &frames)
}

/// Airborne positions around the CPR filter's zero pattern, for the
/// DF17 and DF18 forms.
fn sweep_cpr_filter() -> Sequence {
    let mut frames = Vec::new();
    for first in [DF17_AIRBORNE, DF17_GROUND, DF18_TISB, DF18_ADSR, 0x90] {
        for tc in [0_u64, 9, 14, 15, 16, 18, 20, 21, 22] {
            for altitude in [0_u64, 0x10, 0xc38] {
                for lon in [0_u64, 1, 0x1ffff] {
                    for lat in [0_u64, 0x1000, 0x1f000, 0x1f001, 0xfff, 0x10000, 0x1ffff] {
                        for odd in [0_u64, 1] {
                            let mut me = 0;
                            put(&mut me, 1, 5, tc);
                            put(&mut me, 9, 20, altitude);
                            put(&mut me, 22, 22, odd);
                            put(&mut me, 23, 39, lat);
                            put(&mut me, 40, 56, lon);
                            frames.push(es_frame(first, SWEEP_ADDRESS, me));
                        }
                    }
                }
            }
        }
    }
    scripted("sweep: CPR filter pattern", &[], &frames)
}

/// The raw ground velocity components worth walking: the ends, the
/// first few, and every `step`th.
fn components(step: usize) -> Vec<u64> {
    let mut values: Vec<u64> = (0..1024).step_by(step).collect();
    values.extend([1, 2, 3, 4, 5, 1021, 1022, 1023]);
    values.sort_unstable();
    values.dedup();
    values
}

/// A dense grid of ground velocity components of one subtype for the
/// east-west values in `ew_range`, against every north-south value, with
/// all four sign combinations.
fn sweep_velocity_grid(name: &str, subtype: u64, ew_values: &[u64], ns_values: &[u64]) -> Sequence {
    let mut rng = Rng(0x7c_0004 + subtype);
    let mut frames = Vec::new();
    for &ew in ew_values {
        for &ns in ns_values {
            for signs in 0..4_u64 {
                let mut me = rng.me();
                put(&mut me, 1, 5, 19);
                put(&mut me, 6, 8, subtype);
                put(&mut me, 14, 14, signs & 1);
                put(&mut me, 15, 24, ew);
                put(&mut me, 25, 25, signs >> 1);
                put(&mut me, 26, 35, ns);
                frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
            }
        }
    }
    scripted(name, &[], &frames)
}

/// Random pairs of components, up to the ends of the range.
fn sweep_velocity_random(name: &str, subtype: u64, seed: u64) -> Sequence {
    let mut rng = Rng(seed);
    let mut frames = Vec::new();
    for _ in 0..12_000 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 19);
        put(&mut me, 6, 8, subtype);
        // Weighted to the large values, where the sums pass 2^24.
        for (first, last) in [(15, 24), (26, 35)] {
            let value = match rng.below(3) {
                0 => 1023 - u64::from(rng.below(64)),
                _ => u64::from(rng.below(1024)),
            };
            put(&mut me, first, last, value);
        }
        frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
    }
    scripted(name, &[], &frames)
}

/// Velocity subtypes 3 and 4 (every heading and airspeed), and the
/// vertical rate and GNSS-baro difference of all subtypes.
fn sweep_velocity_other() -> Sequence {
    let mut rng = Rng(0x7c_0006);
    let mut frames = Vec::new();
    for subtype in [3_u64, 4] {
        for heading in 0..1024_u64 {
            for status in [0_u64, 1] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 19);
                put(&mut me, 6, 8, subtype);
                put(&mut me, 14, 14, status);
                put(&mut me, 15, 24, heading);
                frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
            }
        }
        for airspeed in 0..1024_u64 {
            for kind in [0_u64, 1] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 19);
                put(&mut me, 6, 8, subtype);
                put(&mut me, 25, 25, kind);
                put(&mut me, 26, 35, airspeed);
                frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
            }
        }
    }
    for subtype in 1..=4_u64 {
        for rate in 0..512_u64 {
            for (source, sign) in [(0_u64, 0_u64), (0, 1), (1, 0), (1, 1)] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 19);
                put(&mut me, 6, 8, subtype);
                put(&mut me, 36, 36, source);
                put(&mut me, 37, 37, sign);
                put(&mut me, 38, 46, rate);
                frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
            }
        }
        for delta in 0..128_u64 {
            for sign in [0_u64, 1] {
                let mut me = rng.me();
                put(&mut me, 1, 5, 19);
                put(&mut me, 6, 8, subtype);
                put(&mut me, 49, 49, sign);
                put(&mut me, 50, 56, delta);
                frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
            }
        }
    }
    scripted(
        "sweep: velocity subtypes 3, 4, vertical rate, delta",
        &[],
        &frames,
    )
}

/// Identification: every character code in every position of every type
/// code, and every category.
fn sweep_identification() -> Sequence {
    let mut rng = Rng(0x7c_0007);
    let mut frames = Vec::new();
    for tc in 1..=4_u64 {
        for position in 0..8_u32 {
            for code in 0..64_u64 {
                let mut me = 0;
                put(&mut me, 1, 5, tc);
                put(&mut me, 6, 8, code % 8);
                for slot in 0..8_u32 {
                    let filler = if slot == position {
                        code
                    } else {
                        1 + u64::from(slot) * 3
                    };
                    put(&mut me, 9 + 6 * slot, 14 + 6 * slot, filler);
                }
                frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
            }
        }
    }
    for first in [DF17_AIRBORNE, DF18_TISB] {
        for tc in 1..=4_u64 {
            for subtype in 0..8_u64 {
                let mut me = rng.me();
                put(&mut me, 1, 5, tc);
                put(&mut me, 6, 8, subtype);
                frames.push(es_frame(first, SWEEP_ADDRESS, me));
            }
        }
    }
    scripted("sweep: identification", &[], &frames)
}

/// The test message and aircraft status: every identity code, every
/// subtype and emergency state.
fn sweep_status() -> Sequence {
    let mut rng = Rng(0x7c_0008);
    let mut frames = Vec::new();
    for id13 in 0..0x2000_u64 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 23);
        put(&mut me, 6, 8, 7);
        put(&mut me, 9, 21, id13);
        frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));

        let mut me = rng.me();
        put(&mut me, 1, 5, 28);
        put(&mut me, 6, 8, 1);
        put(&mut me, 9, 11, id13 % 8);
        put(&mut me, 12, 24, id13);
        frames.push(es_frame(
            if id13 % 5 == 0 {
                DF18_ADSR
            } else {
                DF17_AIRBORNE
            },
            SWEEP_ADDRESS,
            me,
        ));
    }
    for tc in [23_u64, 28] {
        for subtype in 0..8_u64 {
            for emergency in 0..8_u64 {
                for last in [0_u64, 1] {
                    let mut me = rng.me();
                    put(&mut me, 1, 5, tc);
                    put(&mut me, 6, 8, subtype);
                    put(&mut me, 9, 11, emergency);
                    put(&mut me, 56, 56, last);
                    for first in [DF17_AIRBORNE, DF18_TISB, DF18_ADSR] {
                        frames.push(es_frame(first, SWEEP_ADDRESS, me));
                    }
                }
            }
        }
    }
    scripted("sweep: test message and aircraft status", &[], &frames)
}

/// Target state and status: every value of the altitude, pressure,
/// heading, and mode fields, in both versions.
fn sweep_target() -> Sequence {
    let mut rng = Rng(0x7c_0009);
    let mut frames = Vec::new();
    let push = |frames: &mut Vec<Vec<u8>>, me: u64, imf: u64| {
        let mut me = me;
        put(&mut me, 51, 51, imf);
        for first in [DF17_AIRBORNE, DF18_TISB] {
            frames.push(es_frame(first, SWEEP_ADDRESS, me));
        }
    };
    // Version 1: the whole altitude and heading ranges, and every
    // combination of the source and mode fields.
    for altitude in 0..1024_u64 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 29);
        put(&mut me, 6, 7, 0);
        put(&mut me, 11, 11, 0);
        put(&mut me, 8, 9, altitude % 4);
        put(&mut me, 14, 15, (altitude / 4) % 4);
        put(&mut me, 16, 25, altitude);
        push(&mut frames, me, altitude % 2);
    }
    for heading in 0..512_u64 {
        for (h_source, track) in [(0_u64, 0_u64), (1, 0), (2, 1), (3, 1)] {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 0);
            put(&mut me, 11, 11, 0);
            put(&mut me, 26, 27, h_source);
            put(&mut me, 28, 36, heading);
            put(&mut me, 37, 37, track);
            push(&mut frames, me, 0);
        }
    }
    for combination in 0..1024_u64 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 29);
        put(&mut me, 6, 7, 0);
        put(&mut me, 11, 11, 0);
        put(&mut me, 8, 9, combination % 4);
        put(&mut me, 14, 15, (combination / 4) % 4);
        put(&mut me, 26, 27, (combination / 16) % 4);
        put(&mut me, 38, 39, (combination / 64) % 4);
        put(&mut me, 52, 53, combination / 256);
        put(&mut me, 54, 56, combination % 8);
        push(&mut frames, me, 0);
    }
    // Subtypes 0 with the compatibility bit set, 2, and 3.
    for subtype in [0_u64, 2, 3] {
        let mut me = rng.me();
        put(&mut me, 1, 5, 29);
        put(&mut me, 6, 7, subtype);
        put(&mut me, 11, 11, 1);
        push(&mut frames, me, 1);
    }
    // Version 2.
    for altitude in 0..2048_u64 {
        for is_fms in [0_u64, 1] {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 1);
            put(&mut me, 9, 9, is_fms);
            put(&mut me, 10, 20, altitude);
            push(&mut frames, me, 0);
        }
    }
    for pressure in 0..512_u64 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 29);
        put(&mut me, 6, 7, 1);
        put(&mut me, 21, 29, pressure);
        push(&mut frames, me, 1);
    }
    for heading in 0..512_u64 {
        for status in [0_u64, 1] {
            let mut me = rng.me();
            put(&mut me, 1, 5, 29);
            put(&mut me, 6, 7, 1);
            put(&mut me, 30, 30, status);
            put(&mut me, 31, 39, heading);
            push(&mut frames, me, 0);
        }
    }
    for modes in 0..256_u64 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 29);
        put(&mut me, 6, 7, 1);
        put(&mut me, 47, 47, modes / 128);
        put(&mut me, 48, 54, modes % 128);
        push(&mut frames, me, 0);
    }
    scripted("sweep: target state and status", &[], &frames)
}

/// Operational status: every subtype and version, with every combination
/// of the reserved bits that gate the capability fields, and random
/// values in the rest.
fn sweep_opstatus() -> Sequence {
    let mut rng = Rng(0x7c_000a);
    let mut frames = Vec::new();
    for subtype in 0..8_u64 {
        for version in 0..8_u64 {
            for gates in 0..64_u64 {
                let mut me = rng.me();
                put(&mut me, 1, 5, 31);
                put(&mut me, 6, 8, subtype);
                put(&mut me, 41, 43, version);
                put(&mut me, 9, 10, gates % 4);
                put(&mut me, 13, 14, (gates / 4) % 4);
                put(&mut me, 25, 26, gates / 16);
                let first = [DF17_AIRBORNE, DF17_GROUND, DF18_TISB, DF18_ADSR]
                    [usize::try_from(gates % 4).expect("small")];
                frames.push(es_frame(first, SWEEP_ADDRESS, me));
            }
        }
    }
    for _ in 0..2000 {
        let mut me = rng.me();
        put(&mut me, 1, 5, 31);
        put(&mut me, 6, 8, rng.pick(&[0, 1]));
        put(&mut me, 41, 43, rng.pick(&[0, 1, 2]));
        for (first, last) in [(9, 10), (13, 14), (25, 26)] {
            put(&mut me, first, last, 0);
        }
        frames.push(es_frame(DF17_AIRBORNE, SWEEP_ADDRESS, me));
    }
    scripted("sweep: operational status", &[], &frames)
}

/// Mode A/C: 16-bit codes `from..to`, one 2-byte line each.
fn sweep_mode_a(name: &str, from: u32, to: u32) -> Sequence {
    let mut input = String::new();
    for value in from..to {
        writeln!(input, "{value:04x}").expect("writing to a String");
    }
    Sequence {
        name: name.to_owned(),
        input,
    }
}

/// The spacing of the raw ground velocity components in the dense grid;
/// the grid also holds the ends and the first few values. A step of 7 is
/// the grid of every seventh value of -1023..1023 on both axes.
const VELOCITY_GRID_STEP: usize = 7;

/// How many east-west components one grid scenario holds.
const VELOCITY_GRID_CHUNK: usize = 6;

/// A sequence waiting to be built: a name and how to build it.
fn spec(build: impl Fn() -> Sequence + Send + Sync + 'static) -> Spec {
    Box::new(build)
}

/// The scripted sweeps of one field at a time.
fn field_sweeps() -> Vec<Spec> {
    vec![
        spec(sweep_type_codes),
        spec(sweep_surface),
        spec(|| sweep_altitude("sweep: altitude, TC 11, airborne", DF17_AIRBORNE, 11, 1)),
        spec(|| sweep_altitude("sweep: altitude, TC 21, airborne", DF17_AIRBORNE, 21, 1)),
        spec(|| sweep_altitude("sweep: altitude, TC 16, on the ground", DF17_GROUND, 16, 3)),
        spec(sweep_cpr_filter),
        spec(sweep_velocity_other),
        spec(sweep_identification),
        spec(sweep_status),
        spec(sweep_target),
        spec(sweep_opstatus),
        spec(|| sweep_velocity_random("sweep: velocity, subtype 1, random", 1, 0x7c_0101)),
        spec(|| sweep_velocity_random("sweep: velocity, subtype 2, random", 2, 0x7c_0102)),
    ]
}

/// The dense ground velocity grids: every raw component of the grid against
/// every other, four sign combinations, split by the east-west value.
fn velocity_grids() -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    let values = components(VELOCITY_GRID_STEP);
    for (subtype, name) in [
        (1_u64, "sweep: velocity grid, subtype 1"),
        (2, "sweep: velocity grid, subtype 2"),
    ] {
        for chunk in values.chunks(VELOCITY_GRID_CHUNK) {
            let chunk = chunk.to_vec();
            let all = values.clone();
            specs.push(spec(move || {
                sweep_velocity_grid(name, subtype, &chunk, &all)
            }));
        }
    }
    specs
}

/// Every Mode A/C code, in eight chunks.
fn mode_a_sweeps() -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    for index in 0..8_u32 {
        let from = index * 0x2000;
        let name = format!("sweep: Mode A/C {index}");
        specs.push(spec(move || sweep_mode_a(&name, from, from + 0x2000)));
    }
    specs
}

/// Every sweep, in a fixed order.
pub(crate) fn specs() -> Vec<Spec> {
    let mut specs = field_sweeps();
    specs.extend(velocity_grids());
    specs.extend(mode_a_sweeps());
    specs
}
