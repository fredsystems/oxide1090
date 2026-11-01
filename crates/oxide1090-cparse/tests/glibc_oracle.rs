// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Differential test: every parsing function against the C library, through
//! the `cparse_oracle` program built from `harness/cparse_oracle.c`.
//!
//! About 25,000 deterministic inputs (hand-picked edge cases, then a seeded
//! grammar of whitespace, signs, prefixes, digits, exponents, `inf` / `nan`
//! spellings, huge and tiny magnitudes, and garbage suffixes) go to one
//! oracle process. Each response line is compared with the line the Rust
//! result formats to: value, bytes consumed, and `errno`. Doubles are
//! formatted as C's `%a`, so the comparison is bit-exact, NaN sign
//! included.
//!
//! Skipped, not failed, when `OXIDE1090_READSB_HARNESS` is unset, so
//! `cargo test` outside the Nix dev shell still passes. Like the other
//! environment-dependent tests, the skip is reported with `eprintln!`:
//! test code may print, `oxide1090-log` remains the only production output
//! path.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::time::Duration;

use oxide1090_cparse::{Parsed, Range, atof, atoi, strtod, strtol, strtoll, strtoul};
use oxide1090_difftest::{Harness, Invocation, run};

const RANDOM_CASES: usize = 24_000;
const SEED: u64 = 0x0123_4567_89ab_cdef;
const TIMEOUT: Duration = Duration::from_secs(120);

/// Digits of a fraction `0.d1d2...`, enough to hold every subnormal exactly
/// and to push a one-unit nudge past the 800 significant digits the parser
/// keeps.
const FRACTION_PLACES: usize = 1300;

/// A deterministic xorshift64 generator.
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

    fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound).unwrap_or(1).max(1);
        usize::try_from(self.next() % bound).unwrap_or(0)
    }

    fn chance(&mut self, numerator: usize, denominator: usize) -> bool {
        self.below(denominator) < numerator
    }

    fn pick<T: Copy + Default>(&mut self, items: &[T]) -> T {
        items
            .get(self.below(items.len()))
            .copied()
            .unwrap_or_default()
    }
}

struct Case {
    func: &'static str,
    base: u32,
    input: Vec<u8>,
}

const WHITESPACE: &[u8] = b" \t\n\x0b\x0c\r";

const GARBAGE: &[&[u8]] = &[
    b" ",
    b"x",
    b"g",
    b"z",
    b".5",
    b"e3",
    b"-",
    b"+",
    b"#",
    b"0x1",
    b"p1",
    b"_",
    b"\n",
    b" 12",
    b"\xc3\xa9",
    b"\xff",
    b"e",
    b"p",
    b"..",
    b"1e",
    b"0x",
];

const INTEGER_BOUNDARIES: &[&str] = &[
    "9223372036854775807",
    "9223372036854775808",
    "9223372036854775809",
    "18446744073709551615",
    "18446744073709551616",
    "4294967295",
    "4294967296",
    "2147483647",
    "2147483648",
    "7fffffffffffffff",
    "8000000000000000",
    "ffffffffffffffff",
    "10000000000000000",
    "777777777777777777777",
    "1777777777777777777777",
    "2000000000000000000000",
    "1y2p0ij32e8e7",
    "1y2p0ij32e8e8",
    "3w5e11264sgsf",
    "3w5e11264sgsg",
    "zzzzzzzzzzzzz",
    "1111111111111111111111111111111111111111111111111111111111111111",
    "10000000000000000000000000000000000000000000000000000000000000000",
];

const INTEGER_PREFIXES: &[&str] = &[
    "0x", "0X", "0b", "0B", "0", "00", "0x0", "0xg", "0b2", "0X0b",
];

const FLOAT_BOUNDARIES: &[&str] = &[
    "1e308",
    "1.7976931348623157e308",
    "1.7976931348623158e308",
    "1.7976931348623159e308",
    "1e-330",
    "1e-323",
    "4.9e-324",
    "2.4703282292062327e-324",
    "2.4703282292062328e-324",
    "2.2250738585072014e-308",
    "2.2250738585072011e-308",
    "2.2250738585072012e-308",
    "2.225073858507201e-308",
    "0x1p-1074",
    "0x1p-1075",
    "0x1.8p-1074",
    "0x1p-1022",
    "0x1.fffffffffffff8p-1023",
    "0x1.fffffffffffff7p-1023",
    "0x1.fffffffffffff8000001p-1023",
    "0x1.fffffffffffff7ffffffp-1023",
    "0x1p1023",
    "0x1p1024",
    "0x1.fffffffffffff8p1023",
    "0x1.fffffffffffffp1023",
    "0x0.fffffffffffffp-1022",
    "0x0.fffffffffffff8p-1022",
    "0x0.00000000000008p-1022",
    "0x0.00000000000004p-1022",
    "0x0.00000000000008000001p-1022",
    "0x1.00000000000008p-1022",
    "0x1.00000000000008p0",
    "0x1.00000000000018p0",
    "0x1.000000000000081p0",
    "9007199254740993",
    "9007199254740992.5",
    "0.1",
    "0.3",
    "123456789012345678901234567890",
    "0.000000000000000000000000000000000000001",
    "-0",
    "-0x0",
    "-1e-400",
    "-0x1p-1100",
];

const SPECIALS: &[&str] = &[
    "inf",
    "INF",
    "Inf",
    "iNf",
    "infinity",
    "INFINITY",
    "InFiNiTy",
    "infin",
    concat!("infin", "it"),
    "infinityx",
    "nan",
    "NAN",
    "NaN",
    "nan(abc)",
    "nan(",
    "nan()",
    "NAN(a_1)",
    "nan(a b)",
    "nan(a-)",
    "nan(#)",
    "nan(abc",
    "nan(0x12)",
    "nan)",
    "na",
    "in",
    "i",
];

const EXPONENTS: &[&str] = &[
    "0",
    "5",
    "22",
    "23",
    "300",
    "307",
    "308",
    "309",
    "310",
    "311",
    "320",
    "322",
    "323",
    "324",
    "325",
    "326",
    "330",
    "340",
    "400",
    "1000",
    "5000",
    "99999999999999999999",
    "00007",
    "-0",
];

const HEX_EXPONENTS: &[&str] = &[
    "0",
    "1",
    "52",
    "1022",
    "1023",
    "1024",
    "1025",
    "1073",
    "1074",
    "1075",
    "1076",
    "1100",
    "2000",
    "99999999999999999999",
];

fn digit_char(rng: &mut Rng, radix: u32) -> u8 {
    let digit = if rng.chance(1, 6) {
        u32::try_from(rng.below(36)).unwrap_or(0)
    } else if rng.chance(1, 3) {
        radix.saturating_sub(1)
    } else {
        u32::try_from(rng.below(usize::try_from(radix).unwrap_or(10))).unwrap_or(0)
    };
    let ch = char::from_digit(digit, 36).unwrap_or('0');
    let ch = if rng.chance(1, 2) {
        ch.to_ascii_uppercase()
    } else {
        ch
    };
    u8::try_from(ch).unwrap_or(b'0')
}

fn push_digits(rng: &mut Rng, out: &mut Vec<u8>, count: usize, radix: u32) {
    for _ in 0..count {
        let byte = if radix == 10 && rng.chance(5, 6) {
            b'0' + u8::try_from(rng.below(10)).unwrap_or(0)
        } else {
            digit_char(rng, radix)
        };
        out.push(byte);
    }
}

fn push_whitespace(rng: &mut Rng, out: &mut Vec<u8>) {
    if rng.chance(1, 3) {
        for _ in 0..=rng.below(3) {
            out.push(rng.pick(WHITESPACE));
        }
    }
}

fn push_sign(rng: &mut Rng, out: &mut Vec<u8>) {
    match rng.below(4) {
        0 => out.push(b'+'),
        1 => out.push(b'-'),
        _ => {}
    }
}

fn push_garbage(rng: &mut Rng, out: &mut Vec<u8>) {
    if rng.chance(1, 3) {
        out.extend_from_slice(rng.pick(GARBAGE));
    }
}

fn integer_input(rng: &mut Rng, base: u32) -> Vec<u8> {
    let mut out = Vec::new();
    push_whitespace(rng, &mut out);
    push_sign(rng, &mut out);
    if rng.chance(1, 6) {
        out.extend_from_slice(rng.pick(INTEGER_BOUNDARIES).as_bytes());
    } else {
        if rng.chance(1, 3) {
            out.extend_from_slice(rng.pick(INTEGER_PREFIXES).as_bytes());
        }
        let radix = match base {
            0 => rng.pick(&[2, 8, 10, 10, 16]),
            2..=36 => base,
            _ => 10,
        };
        let count = rng.pick(&[0, 1, 1, 2, 3, 5, 8, 12, 16, 17, 18, 19, 20, 21, 22, 25, 40]);
        push_digits(rng, &mut out, count, radix);
    }
    push_garbage(rng, &mut out);
    out
}

fn push_decimal(rng: &mut Rng, out: &mut Vec<u8>) {
    let long = rng.chance(1, 40);
    let integer_len = if long {
        300 + rng.below(900)
    } else {
        rng.pick(&[0, 1, 1, 2, 3, 5, 10, 17, 18, 20, 25])
    };
    push_digits(rng, out, integer_len, 10);
    if long && rng.chance(1, 2) {
        out.splice(0..0, std::iter::repeat_n(b'0', rng.below(400)));
    }
    if rng.chance(1, 2) {
        out.push(b'.');
        let fraction_len = rng.pick(&[0, 1, 3, 10, 17, 20, 30]);
        if rng.chance(1, 8) {
            out.extend(std::iter::repeat_n(b'0', rng.below(340)));
        }
        push_digits(rng, out, fraction_len, 10);
    }
    if rng.chance(2, 3) {
        out.push(rng.pick(b"eE"));
        match rng.below(3) {
            0 => out.push(b'+'),
            1 => out.push(b'-'),
            _ => {}
        }
        if rng.chance(3, 4) {
            out.extend_from_slice(rng.pick(EXPONENTS).as_bytes());
        } else {
            let count = rng.below(4);
            push_digits(rng, out, count, 10);
        }
    }
}

fn push_hex_float(rng: &mut Rng, out: &mut Vec<u8>) {
    out.extend_from_slice(rng.pick(&["0x", "0X", "0x", "0x", "0"]).as_bytes());
    let integer_len = rng.pick(&[0, 1, 1, 1, 2, 4, 13, 15, 16, 17, 18, 25]);
    push_digits(rng, out, integer_len, 16);
    if rng.chance(2, 3) {
        out.push(b'.');
        let fraction_len = rng.pick(&[0, 1, 2, 13, 14, 15, 16, 17, 20, 40]);
        if rng.chance(1, 8) {
            out.extend(std::iter::repeat_n(b'0', rng.below(300)));
        }
        push_digits(rng, out, fraction_len, 16);
    }
    if rng.chance(3, 4) {
        out.push(rng.pick(b"pP"));
        match rng.below(3) {
            0 => out.push(b'+'),
            1 => out.push(b'-'),
            _ => {}
        }
        if rng.chance(3, 4) {
            out.extend_from_slice(rng.pick(HEX_EXPONENTS).as_bytes());
        } else {
            let count = rng.below(4);
            push_digits(rng, out, count, 10);
        }
    }
}

fn float_input(rng: &mut Rng) -> Vec<u8> {
    let mut out = Vec::new();
    push_whitespace(rng, &mut out);
    push_sign(rng, &mut out);
    match rng.below(20) {
        0..=8 => push_decimal(rng, &mut out),
        9..=13 => push_hex_float(rng, &mut out),
        14..=15 => out.extend_from_slice(rng.pick(SPECIALS).as_bytes()),
        16..=18 => out.extend_from_slice(rng.pick(FLOAT_BOUNDARIES).as_bytes()),
        _ => {}
    }
    push_garbage(rng, &mut out);
    out
}

/// The exact digits after the point of `value`, to `FRACTION_PLACES` places.
fn fraction_digits(value: f64) -> Vec<u8> {
    let text = format!("{value:.FRACTION_PLACES$}");
    text.split_once('.')
        .map(|(_, fraction)| fraction.bytes().map(|b| b - b'0').collect())
        .unwrap_or_default()
}

fn halve(digits: &mut [u8]) {
    let mut carry = 0;
    for digit in digits {
        let current = carry * 10 + *digit;
        *digit = current / 2;
        carry = current % 2;
    }
}

fn add(left: &mut [u8], right: &[u8]) {
    let mut carry = 0;
    for (l, r) in left.iter_mut().zip(right).rev() {
        let sum = *l + *r + carry;
        *l = sum % 10;
        carry = sum / 10;
    }
}

fn subtract(left: &mut [u8], right: &[u8]) {
    let mut borrow = 0;
    for (l, r) in left.iter_mut().zip(right).rev() {
        let (diff, next) = if *l >= *r + borrow {
            (*l - *r - borrow, 0)
        } else {
            (*l + 10 - *r - borrow, 1)
        };
        *l = diff;
        borrow = next;
    }
}

/// Adds (`up`) or subtracts one unit at 0-based fraction place `place`.
fn nudge(digits: &mut [u8], place: usize, up: bool) {
    let mut one = vec![0; digits.len()];
    if let Some(slot) = one.get_mut(place) {
        *slot = 1;
    }
    if up {
        add(digits, &one);
    } else {
        subtract(digits, &one);
    }
}

fn render(digits: &[u8]) -> String {
    let mut text = String::from("0.");
    text.extend(digits.iter().map(|&d| char::from(b'0' + d)));
    text
}

/// Decimal strings sitting exactly on, and one unit either side of, the
/// points where rounding and underflow detection change: subnormals, the
/// midpoints between them, 2^-1022, and 2^-1022 - 2^-1076 (the largest value
/// still tiny after 53-bit rounding). The nudges come at two places: one the
/// parser keeps exactly, one beyond the digits it keeps.
fn tricky_decimals() -> Vec<String> {
    let mut texts = Vec::new();
    let min_subnormal = fraction_digits(f64::from_bits(1));
    let mut sixteenth_of_ulp = min_subnormal;
    halve(&mut sixteenth_of_ulp);
    halve(&mut sixteenth_of_ulp);

    let mut anchors: Vec<Vec<u8>> = Vec::new();
    for mantissa in [
        0_u64,
        1,
        2,
        3,
        100,
        (1 << 51) + 1,
        (1 << 52) - 2,
        (1 << 52) - 1,
    ] {
        let lower = fraction_digits(f64::from_bits(mantissa));
        let upper = fraction_digits(f64::from_bits(mantissa + 1));
        let mut midpoint = lower.clone();
        add(&mut midpoint, &upper);
        halve(&mut midpoint);
        anchors.push(lower);
        anchors.push(midpoint);
    }
    anchors.push(fraction_digits(f64::MIN_POSITIVE));
    let mut threshold = fraction_digits(f64::MIN_POSITIVE);
    subtract(&mut threshold, &sixteenth_of_ulp);
    anchors.push(threshold);

    for anchor in anchors {
        for place in [FRACTION_PLACES - 1, 1099] {
            for step in [None, Some(true), Some(false)] {
                let mut digits = anchor.clone();
                if let Some(up) = step {
                    nudge(&mut digits, place, up);
                }
                texts.push(render(&digits));
            }
        }
    }
    texts
}

fn edge_inputs() -> Vec<Vec<u8>> {
    let mut inputs: Vec<Vec<u8>> = Vec::new();
    for text in INTEGER_BOUNDARIES
        .iter()
        .chain(FLOAT_BOUNDARIES)
        .chain(SPECIALS)
    {
        inputs.push(text.as_bytes().to_vec());
        inputs.push(format!("-{text}").into_bytes());
        inputs.push(format!("  +{text}x").into_bytes());
    }
    for text in [
        "",
        " ",
        "+",
        "-",
        ".",
        "-.",
        "0",
        "0x",
        "0X",
        "0b",
        "0xg",
        "0x.",
        "0x.p1",
        "0xp1",
        "0x-1",
        "0x 1",
        "0b2",
        "00x1",
        "08",
        "0 8",
        "1e",
        "1e+",
        "1e-",
        "1e+-3",
        "1.e1",
        ".e1",
        "1_0",
        "1 e5",
        "- 1",
        "+-1",
        "--1",
        " \t\n\x0b\x0c\r42",
        "\x0b",
        "0x1p",
        "0x1p+",
        "0x1.p1",
        "0x.8",
        "0x1p-1074.5",
        "0X1P3",
        "0.0e5",
        "0e999999999999",
        "0x0p99999",
        "00000000000000000000001",
        "-9223372036854775808",
        "-9223372036854775809",
        "-0x8000000000000000",
        "-zzzzzzzzzzzzzzz",
        "99999999999999999999999999999",
        "-99999999999999999999999999999",
        "\u{e9}",
        "5\u{e9}",
    ] {
        inputs.push(text.as_bytes().to_vec());
    }
    inputs.extend(tricky_decimals().into_iter().map(String::into_bytes));
    inputs
}

fn generate_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for input in edge_inputs() {
        for base in [0, 2, 8, 10, 16, 36, 1, 37] {
            cases.push(Case {
                func: "strtol",
                base,
                input: input.clone(),
            });
        }
        for base in [0, 10, 16, 36] {
            cases.push(Case {
                func: "strtoll",
                base,
                input: input.clone(),
            });
            cases.push(Case {
                func: "strtoul",
                base,
                input: input.clone(),
            });
        }
        for func in ["strtod", "atoi", "atof"] {
            cases.push(Case {
                func,
                base: 10,
                input: input.clone(),
            });
        }
    }

    let mut rng = Rng(SEED);
    for index in 0..RANDOM_CASES {
        let base = rng.pick(&[0, 0, 8, 10, 10, 16, 16, 36, 2, 3, 7, 1, 37, 100]);
        let case = match index % 12 {
            0 | 1 => Case {
                func: "strtol",
                base,
                input: integer_input(&mut rng, base),
            },
            2 => Case {
                func: "strtoll",
                base,
                input: integer_input(&mut rng, base),
            },
            3 => Case {
                func: "strtoul",
                base,
                input: integer_input(&mut rng, base),
            },
            4..=8 => Case {
                func: "strtod",
                base: 10,
                input: float_input(&mut rng),
            },
            9 => Case {
                func: "atoi",
                base: 10,
                input: integer_input(&mut rng, 0),
            },
            _ => Case {
                func: "atof",
                base: 10,
                input: float_input(&mut rng),
            },
        };
        cases.push(case);
    }
    cases
}

/// `input` for a failure message, cut to a readable length.
fn shown(input: &[u8]) -> String {
    let text = String::from_utf8_lossy(input);
    let head: String = text.chars().take(160).collect();
    if text.chars().count() > 160 {
        format!("{head}... ({} bytes)", input.len())
    } else {
        head
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// `value` as C's `printf("%a")` writes it.
fn format_a(value: f64) -> String {
    let bits = value.to_bits();
    let sign = if bits >> 63 == 1 { "-" } else { "" };
    let exponent_field = (bits >> 52) & 0x7ff;
    let fraction = bits & ((1 << 52) - 1);
    if exponent_field == 0x7ff {
        return format!("{sign}{}", if fraction == 0 { "inf" } else { "nan" });
    }
    if exponent_field == 0 && fraction == 0 {
        return format!("{sign}0x0p+0");
    }
    let (lead, exponent) = if exponent_field == 0 {
        (0, -1022)
    } else {
        (1, i64::try_from(exponent_field).unwrap_or(0) - 1023)
    };
    let fraction_text = format!("{fraction:013x}");
    let fraction_text = fraction_text.trim_end_matches('0');
    let point = if fraction_text.is_empty() { "" } else { "." };
    format!("{sign}0x{lead}{point}{fraction_text}p{exponent:+}")
}

const fn errno(range: Range) -> i32 {
    match range {
        Range::InRange => 0,
        Range::Overflow | Range::Underflow => 34,
        Range::InvalidBase => 22,
    }
}

fn integer_line<T: std::fmt::Display>(parsed: &Parsed<T>) -> String {
    format!(
        "{} {} {}",
        parsed.value,
        parsed.consumed,
        errno(parsed.range)
    )
}

/// The line the oracle prints for `case`, as computed by the Rust parsers.
fn expected_line(case: &Case) -> String {
    let input = &case.input;
    match case.func {
        "strtol" => integer_line(&strtol(input, case.base)),
        "strtoll" => integer_line(&strtoll(input, case.base)),
        "strtoul" => integer_line(&strtoul(input, case.base)),
        "strtod" => {
            let parsed = strtod(input);
            format!(
                "{} {} {}",
                format_a(parsed.value),
                parsed.consumed,
                errno(parsed.range)
            )
        }
        "atoi" => atoi(input).to_string(),
        "atof" => format_a(atof(input)),
        other => format!("unknown function {other}"),
    }
}

#[test]
fn format_a_matches_glibc_spellings() {
    assert_eq!(format_a(0.0), "0x0p+0");
    assert_eq!(format_a(-0.0), "-0x0p+0");
    assert_eq!(format_a(1.0), "0x1p+0");
    assert_eq!(format_a(16.5), "0x1.08p+4");
    assert_eq!(format_a(0.5), "0x1p-1");
    assert_eq!(format_a(f64::from_bits(1)), "0x0.0000000000001p-1022");
    assert_eq!(format_a(f64::MAX), "0x1.fffffffffffffp+1023");
    assert_eq!(format_a(f64::INFINITY), "inf");
    assert_eq!(format_a(f64::NEG_INFINITY), "-inf");
    assert_eq!(format_a(f64::NAN), "nan");
    assert_eq!(format_a(f64::from_bits(0xfff8_0000_0000_0000)), "-nan");
}

#[test]
fn generation_is_deterministic_and_large_enough() {
    let first = generate_cases();
    let second = generate_cases();
    assert!(first.len() >= 20_000, "{} cases", first.len());
    assert_eq!(first.len(), second.len());
    assert!(
        first
            .iter()
            .zip(&second)
            .all(|(a, b)| a.func == b.func && a.base == b.base && a.input == b.input)
    );
    assert!(first.iter().all(|case| !case.input.contains(&0)));
}

#[test]
fn matches_glibc_on_generated_inputs() {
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
    let oracle = harness
        .program("cparse_oracle")
        .expect("the harness provides cparse_oracle");

    let cases = generate_cases();
    let mut requests = String::new();
    for case in &cases {
        // Writing to a String cannot fail.
        let _ = writeln!(
            requests,
            "{} {} {}",
            case.func,
            case.base,
            hex_encode(&case.input)
        );
    }

    let workdir =
        std::env::temp_dir().join(format!("oxide1090-cparse-oracle-{}", std::process::id()));
    fs::create_dir_all(&workdir).expect("creating a scratch workdir for the oracle");
    let mut invocation = Invocation::new(Vec::new(), workdir.clone());
    invocation.stdin = Some(requests.into_bytes());
    invocation.timeout = TIMEOUT;
    let capture = run(&oracle, &invocation).expect("running cparse_oracle");
    let _ = fs::remove_dir_all(&workdir);

    assert!(
        capture.exit_status.success(),
        "cparse_oracle exited with {:?}",
        capture.exit_status
    );
    let stdout = String::from_utf8_lossy(&capture.stdout);
    let responses: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        responses.len(),
        cases.len(),
        "one response line per request"
    );

    let mut per_function: BTreeMap<&str, usize> = BTreeMap::new();
    let mut erange = 0_usize;
    let mut einval = 0_usize;
    let mut mismatches = Vec::new();
    for (case, response) in cases.iter().zip(&responses) {
        *per_function.entry(case.func).or_default() += 1;
        match response.rsplit(' ').next() {
            Some("34") => erange += 1,
            Some("22") => einval += 1,
            _ => {}
        }
        let ours = expected_line(case);
        if ours != *response {
            mismatches.push(format!(
                "{} base {} input {:?}\n    glibc: {response}\n    rust:  {ours}",
                case.func,
                case.base,
                shown(&case.input)
            ));
        }
    }

    eprintln!(
        "cparse oracle: compared {} cases, {} mismatches; glibc reported ERANGE {erange} times and \
         EINVAL {einval} times; per function: {per_function:?}",
        cases.len(),
        mismatches.len()
    );
    assert!(
        mismatches.is_empty(),
        "{} of {} cases differ from glibc; first {}:\n{}",
        mismatches.len(),
        cases.len(),
        mismatches.len().min(20),
        mismatches
            .iter()
            .take(20)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
