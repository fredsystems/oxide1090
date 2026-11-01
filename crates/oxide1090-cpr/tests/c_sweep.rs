// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Compares the three decoders against readsb's `decodeCPRairborne`,
//! `decodeCPRsurface`, and `decodeCPRrelative` over a million deterministic
//! inputs, using the harness's `cpr_sweep` program (see `harness/README.md`).
//!
//! One `cpr_sweep` process reads every request from stdin. Doubles go in as
//! `%a` hex floats (formatted here exactly as glibc does, so the C side parses
//! the very bits Rust holds) and the response, `<rc> <lat> <lon>` with the
//! doubles as `%a`, is compared with the response Rust's result renders to,
//! as text. The comparison is therefore on the return code and on the exact
//! bits of both coordinates (the payload of a NaN is not printed, only its
//! sign). On an error C leaves the output parameters at the harness's initial
//! `0.0`, which is what an `Err` renders as.
//!
//! The inputs come from an in-test xorshift64 with a fixed seed, spread over
//! the three functions and over these shapes:
//!
//! - uniform 17-bit fields;
//! - the 17-bit extremes (0, 1, 65535, 65536, 131070, 131071);
//! - pairs encoded from a real position, many of them within a few hundredths
//!   of a degree of an `NL` zone boundary, so both parities straddle it;
//! - fields wider than 17 bits, including the ones C sees as negative `int`s;
//! - reference positions anywhere on the globe, on the poles, the equator,
//!   at ±180, ±45 and the quadrant boundaries (and their neighbouring
//!   doubles), far out of range, and NaN and infinite.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so
//! `cargo test` outside the Nix dev shell still passes. The skip is reported
//! with `eprintln!`; an integration test under `tests/` is test code end to
//! end, so `clippy.toml`'s `allow-print-in-tests` applies.

use std::fs;
use std::time::Duration;

use oxide1090_cpr::{decode_cpr_airborne, decode_cpr_relative, decode_cpr_surface};
use oxide1090_difftest::{Harness, Invocation, run};

use support::{Case, REPORTED_MISMATCHES, TOTAL_CASES, all_cases};

/// Case generation and rendering. Helpers live in a `cfg(test)` module so the
/// test-code allowances of `clippy.toml` (`expect`, indexing) apply to them.
#[cfg(test)]
mod support {
    use std::f64::consts::PI;
    use std::fmt::Write as _;

    use oxide1090_conv::{ConvUtil as _, RoundDown};
    use oxide1090_cpr::{CprKind, CprParity};

    /// How many requests the sweep makes.
    pub(crate) const TOTAL_CASES: usize = 1_000_000;

    /// How many mismatching cases to describe before stopping the report.
    pub(crate) const REPORTED_MISMATCHES: usize = 5;

    /// The 17-bit field range.
    const SCALE: f64 = 131_072.0;

    /// xorshift64: deterministic, seeded, good enough for test input.
    struct Rng(u64);

    impl Rng {
        const fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        /// Uniform in `0..n` (`n > 0`).
        fn below(&mut self, n: u32) -> u32 {
            u32::try_from(self.next() % u64::from(n)).expect("below n fits u32")
        }

        /// True with probability `percent`/100.
        fn chance(&mut self, percent: u32) -> bool {
            self.below(100) < percent
        }

        /// Uniform in `[0, 1)`.
        fn unit(&mut self) -> f64 {
            f64::from(u32::try_from(self.next() >> 32).expect("32 bits")) / 4_294_967_296.0
        }

        /// Uniform in `[low, high)`.
        fn between(&mut self, low: f64, high: f64) -> f64 {
            (high - low).mul_add(self.unit(), low)
        }

        fn pick<T: Copy>(&mut self, values: &[T]) -> T {
            let index = self.below(u32::try_from(values.len()).expect("small"));
            values[usize::try_from(index).expect("small")]
        }

        fn parity(&mut self) -> CprParity {
            if self.chance(50) {
                CprParity::Odd
            } else {
                CprParity::Even
            }
        }
    }

    /// The `i32` that C's `int` parameter holds for a `u32` field.
    const fn c_int(value: u32) -> i32 {
        i32::from_ne_bytes(value.to_ne_bytes())
    }

    /// Formats a `double` exactly as glibc's `printf("%a", value)` does.
    pub(crate) fn hex_float(value: f64) -> String {
        const FRACTION_MASK: u64 = (1 << 52) - 1;
        const SPECIAL: u64 = 0x7ff;

        let bits = value.to_bits();
        let sign = if bits >> 63 == 1 { "-" } else { "" };
        let exponent = (bits >> 52) & SPECIAL;
        let fraction = bits & FRACTION_MASK;
        if exponent == SPECIAL {
            return format!("{sign}{}", if fraction == 0 { "inf" } else { "nan" });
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
        let unbiased = i32::try_from(exponent).expect("below 0x7ff") - 1023;
        format!("{sign}0x1{point}{digits}p{unbiased:+}")
    }

    /// One request.
    #[derive(Clone, Copy, Debug)]
    pub(crate) enum Case {
        Airborne {
            even: (u32, u32),
            odd: (u32, u32),
            latest: CprParity,
        },
        Surface {
            reference: (f64, f64),
            even: (u32, u32),
            odd: (u32, u32),
            latest: CprParity,
        },
        Relative {
            reference: (f64, f64),
            field: (u32, u32),
            parity: CprParity,
            kind: CprKind,
        },
    }

    impl Case {
        /// The request line for `cpr_sweep`.
        pub(crate) fn line(&self) -> String {
            let mut line = String::new();
            match *self {
                Self::Airborne { even, odd, latest } => write!(
                    line,
                    "airborne {} {} {} {} {}",
                    c_int(even.0),
                    c_int(even.1),
                    c_int(odd.0),
                    c_int(odd.1),
                    latest.as_c()
                ),
                Self::Surface {
                    reference,
                    even,
                    odd,
                    latest,
                } => write!(
                    line,
                    "surface {} {} {} {} {} {} {}",
                    hex_float(reference.0),
                    hex_float(reference.1),
                    c_int(even.0),
                    c_int(even.1),
                    c_int(odd.0),
                    c_int(odd.1),
                    latest.as_c()
                ),
                Self::Relative {
                    reference,
                    field,
                    parity,
                    kind,
                } => write!(
                    line,
                    "relative {} {} {} {} {} {}",
                    hex_float(reference.0),
                    hex_float(reference.1),
                    c_int(field.0),
                    c_int(field.1),
                    parity.as_c(),
                    kind.as_c()
                ),
            }
            .expect("writing to a String");
            line
        }
    }

    /// The 17-bit field a latitude `lat` encodes to in zones `dlat` degrees tall.
    fn lat_field(lat: f64, dlat: f64) -> u32 {
        let cell = lat.rem_euclid(dlat) / dlat;
        let field = SCALE
            .mul_add(cell, 0.5)
            .approx_as_by::<u32, RoundDown>()
            .expect("in range");
        field & 0x1_ffff
    }

    /// The latitude at which `NL` drops from `zones` to `zones - 1`, from
    /// the closed form (only a generator of interesting inputs: the decoder
    /// under test uses C's table).
    fn zone_boundary(zones: u32) -> f64 {
        let zones = f64::from(zones);
        let ratio = (1.0 - (PI / 30.0).cos()) / (1.0 - (2.0 * PI / zones).cos());
        ratio.sqrt().acos().to_degrees()
    }

    /// A 17-bit field: mostly uniform, sometimes an extreme.
    fn field17(rng: &mut Rng) -> u32 {
        const EDGES: [u32; 8] = [0, 1, 32_768, 65_535, 65_536, 98_304, 131_070, 131_071];
        if rng.chance(20) {
            rng.pick(&EDGES)
        } else {
            rng.below(1 << 17)
        }
    }

    /// A field that may be wider than 17 bits, including the ones C reads as
    /// negative `int`s.
    fn wild_field(rng: &mut Rng) -> u32 {
        const WILD: [u32; 8] = [
            0x1_ffff,
            0x2_0000,
            0x3_ffff,
            0x7fff_ffff,
            0x8000_0000,
            0x8000_0001,
            0xffff_fffe,
            u32::MAX,
        ];
        match rng.below(3) {
            0 => rng.pick(&WILD),
            1 => u32::try_from(rng.next() >> 32).expect("32 bits"),
            _ => rng.below(1 << 20),
        }
    }

    /// A reference latitude (or any latitude-like double).
    fn reference_lat(rng: &mut Rng) -> f64 {
        let edges = [
            0.0,
            -0.0,
            90.0,
            -90.0,
            45.0,
            -45.0,
            45.0_f64.next_up(),
            45.0_f64.next_down(),
            -45.0_f64.next_up(),
            -45.0_f64.next_down(),
            7.0,
            8.0,
            -7.0,
            -8.0,
            89.9999,
            -89.9999,
            90.0_f64.next_up(),
            90.0_f64.next_down(),
            270.0,
            300.0,
            87.0,
            87.0_f64.next_down(),
        ];
        match rng.below(100) {
            0..55 => rng.between(-90.0, 90.0),
            55..75 => rng.pick(&edges),
            75..85 => rng.between(-720.0, 720.0),
            85..93 => rng.pick(&[
                1e10,
                -1e10,
                1e300,
                -1e300,
                12_884_901_888.0,
                -12_884_901_888.0,
            ]),
            _ => rng.pick(&[
                f64::NAN,
                -f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::MAX,
                f64::MIN_POSITIVE,
            ]),
        }
    }

    /// A reference longitude (or any longitude-like double).
    fn reference_lon(rng: &mut Rng) -> f64 {
        let edges = [
            0.0,
            -0.0,
            180.0,
            -180.0,
            180.0_f64.next_up(),
            180.0_f64.next_down(),
            -180.0_f64.next_up(),
            -180.0_f64.next_down(),
            45.0,
            -45.0,
            135.0,
            -135.0,
            45.0_f64.next_up(),
            45.0_f64.next_down(),
            135.0_f64.next_up(),
            135.0_f64.next_down(),
            -45.0_f64.next_up(),
            -135.0_f64.next_down(),
            90.0,
            -90.0,
            359.999,
            360.0,
            -360.0,
            720.0,
        ];
        match rng.below(100) {
            0..55 => rng.between(-180.0, 180.0),
            55..75 => rng.pick(&edges),
            75..85 => rng.between(-720.0, 720.0),
            85..93 => rng.pick(&[
                1e10,
                -1e10,
                1e300,
                -1e300,
                773_094_113_280.0,
                -773_094_113_280.0,
            ]),
            _ => rng.pick(&[
                f64::NAN,
                -f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::MAX,
                f64::MIN_POSITIVE,
            ]),
        }
    }

    /// A true latitude for an encoded pair: uniform, or just either side of an
    /// `NL` boundary.
    fn true_lat(rng: &mut Rng, span: f64) -> f64 {
        if rng.chance(50) {
            let boundary = zone_boundary(2 + rng.below(58));
            let scale = rng.pick(&[1e-2, 1e-3, 1e-4, 1e-5, 1e-6]);
            let lat = rng.between(-1.0, 1.0).mul_add(scale, boundary);
            if rng.chance(50) { -lat } else { lat }
        } else {
            rng.between(-span, span)
        }
    }

    /// An even/odd pair of latitude and longitude fields for a position, with
    /// random longitude fields (the zone check depends on the latitudes only).
    fn encoded_pair(
        rng: &mut Rng,
        dlat0: f64,
        dlat1: f64,
        span: f64,
    ) -> (f64, (u32, u32), (u32, u32)) {
        let lat = true_lat(rng, span);
        // Jitter one of the fields now and then, as a real pair may be stale.
        let mut even_lat = lat_field(lat, dlat0);
        let mut odd_lat = lat_field(lat, dlat1);
        if rng.chance(20) {
            even_lat = (even_lat + rng.below(64)) & 0x1_ffff;
        }
        if rng.chance(20) {
            odd_lat = (odd_lat + rng.below(64)) & 0x1_ffff;
        }
        (
            lat,
            (even_lat, rng.below(1 << 17)),
            (odd_lat, rng.below(1 << 17)),
        )
    }

    fn airborne_case(rng: &mut Rng) -> Case {
        let latest = rng.parity();
        let (even, odd) = match rng.below(100) {
            0..35 => (
                (rng.below(1 << 17), rng.below(1 << 17)),
                (rng.below(1 << 17), rng.below(1 << 17)),
            ),
            35..80 => {
                let (_, even, odd) = encoded_pair(rng, 360.0 / 60.0, 360.0 / 59.0, 90.0);
                (even, odd)
            }
            80..93 => ((field17(rng), field17(rng)), (field17(rng), field17(rng))),
            _ => (
                (wild_field(rng), wild_field(rng)),
                (wild_field(rng), wild_field(rng)),
            ),
        };
        Case::Airborne { even, odd, latest }
    }

    fn surface_case(rng: &mut Rng) -> Case {
        let latest = rng.parity();
        let mut true_lat = 0.0;
        let (even, odd) = match rng.below(100) {
            0..35 => (
                (rng.below(1 << 17), rng.below(1 << 17)),
                (rng.below(1 << 17), rng.below(1 << 17)),
            ),
            35..80 => {
                let (lat, even, odd) = encoded_pair(rng, 90.0 / 60.0, 90.0 / 59.0, 90.0);
                true_lat = lat;
                (even, odd)
            }
            80..93 => ((field17(rng), field17(rng)), (field17(rng), field17(rng))),
            _ => (
                (wild_field(rng), wild_field(rng)),
                (wild_field(rng), wild_field(rng)),
            ),
        };
        let reference = if rng.chance(30) {
            // Near the true position, so the quadrant selection has to choose.
            (true_lat + rng.between(-60.0, 60.0), reference_lon(rng))
        } else {
            (reference_lat(rng), reference_lon(rng))
        };
        Case::Surface {
            reference,
            even,
            odd,
            latest,
        }
    }

    fn relative_case(rng: &mut Rng) -> Case {
        let field = match rng.below(100) {
            0..60 => (rng.below(1 << 17), rng.below(1 << 17)),
            60..90 => (field17(rng), field17(rng)),
            _ => (wild_field(rng), wild_field(rng)),
        };
        let kind = if rng.chance(50) {
            CprKind::Surface
        } else {
            CprKind::Airborne
        };
        Case::Relative {
            reference: (reference_lat(rng), reference_lon(rng)),
            field,
            parity: rng.parity(),
            kind,
        }
    }

    /// Every request, in order: the three functions interleaved.
    pub(crate) fn all_cases() -> Vec<Case> {
        let mut rng = Rng(0x2545_f491_4f6c_dd1d);
        (0..TOTAL_CASES)
            .map(|index| match index % 3 {
                0 => airborne_case(&mut rng),
                1 => surface_case(&mut rng),
                _ => relative_case(&mut rng),
            })
            .collect()
    }
}

/// The response line Rust's decode renders to, in `cpr_sweep`'s format.
fn render(case: &Case) -> String {
    let result = match *case {
        Case::Airborne { even, odd, latest } => {
            decode_cpr_airborne(even.0, even.1, odd.0, odd.1, latest)
        }
        Case::Surface {
            reference,
            even,
            odd,
            latest,
        } => decode_cpr_surface(
            reference.0,
            reference.1,
            even.0,
            even.1,
            odd.0,
            odd.1,
            latest,
        ),
        Case::Relative {
            reference,
            field,
            parity,
            kind,
        } => decode_cpr_relative(reference.0, reference.1, field.0, field.1, parity, kind),
    };
    match result {
        Ok((lat, lon)) => format!("0 {} {}", support::hex_float(lat), support::hex_float(lon)),
        Err(err) => format!("{} 0x0p+0 0x0p+0", err.as_c()),
    }
}

#[test]
fn decoders_match_the_c_reference() {
    let harness = match Harness::from_env() {
        Ok(harness) => harness,
        Err(err) => {
            eprintln!(
                "skipping: OXIDE1090_READSB_HARNESS is not usable ({err}); \
                 enter the Nix dev shell (`direnv allow` / `nix develop`) to run this test"
            );
            return;
        }
    };
    let program = harness.program("cpr_sweep").expect("locating cpr_sweep");

    let cases = all_cases();
    assert_eq!(cases.len(), TOTAL_CASES);
    let mut input = String::new();
    for case in &cases {
        input.push_str(&case.line());
        input.push('\n');
    }

    let workdir =
        std::env::temp_dir().join(format!("oxide1090-cpr-c-sweep-{}", std::process::id()));
    fs::create_dir_all(&workdir).expect("creating a scratch workdir for cpr_sweep");
    let mut invocation = Invocation::new(Vec::new(), workdir.clone());
    invocation.stdin = Some(input.into_bytes());
    invocation.timeout = Duration::from_secs(600);
    let capture = run(&program, &invocation).expect("running cpr_sweep");
    fs::remove_dir_all(&workdir).expect("removing the scratch workdir");

    assert!(
        capture.exit_status.success(),
        "cpr_sweep exit status: {:?}",
        capture.exit_status
    );
    assert!(
        capture.stderr.is_empty(),
        "cpr_sweep wrote to stderr: {}",
        String::from_utf8_lossy(&capture.stderr)
    );
    let output = String::from_utf8(capture.stdout).expect("cpr_sweep prints ASCII");
    let responses: Vec<&str> = output.lines().collect();
    assert_eq!(responses.len(), cases.len(), "one response per request");

    // Outcomes per function: ok, retry (-1), bad data (-2).
    let mut outcomes = [[0_usize; 3]; 3];
    let mut mismatches = 0_usize;
    for (case, c_line) in cases.iter().zip(&responses) {
        let rust_line = render(case);
        let function = match case {
            Case::Airborne { .. } => 0,
            Case::Surface { .. } => 1,
            Case::Relative { .. } => 2,
        };
        let outcome = match c_line.split(' ').next() {
            Some("0") => 0,
            Some("-1") => 1,
            _ => 2,
        };
        if let Some(count) = outcomes
            .get_mut(function)
            .and_then(|counts| counts.get_mut(outcome))
        {
            *count += 1;
        }
        if rust_line != *c_line {
            mismatches += 1;
            if mismatches <= REPORTED_MISMATCHES {
                eprintln!(
                    "MISMATCH for request {:?}:\n  C:    {c_line}\n  Rust: {rust_line}",
                    case.line()
                );
            }
        }
    }

    eprintln!(
        "c_sweep: {} requests, {mismatches} mismatches; outcomes [ok, -1, -2] for \
         airborne/surface/relative: {outcomes:?}",
        cases.len(),
    );
    assert_eq!(mismatches, 0, "every response must match C bit for bit");
}
