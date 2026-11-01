// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! One `decode_dump` block, rendered from a decoded message.

use std::fmt::Write as _;

use oxide1090_modes::DecodeStats;
use oxide1090_modes_message::ModesMessage;
use oxide1090_modes_message::c_dump::render_fields;

/// Which header a block carries: a frame's score and result, or Mode A/C's
/// bare `modeac` line.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    ModeS { score: i32, result: i32 },
    ModeA,
}

/// One block in `decode_dump`'s format.
pub(crate) fn render_block(
    text: &str,
    kind: Kind,
    mm: &ModesMessage,
    stats: DecodeStats,
    out: &mut Vec<u8>,
) {
    let mut head = String::new();
    writeln!(head, "frame {}", text.to_ascii_lowercase()).expect("writing to a String");
    match kind {
        Kind::ModeS { score, result } => {
            writeln!(head, "score {score}\nresult {result}").expect("writing to a String");
        }
        Kind::ModeA => head.push_str("modeac\n"),
    }
    out.extend_from_slice(head.as_bytes());
    render_fields(mm, out);
    out.extend_from_slice(format!("cpr_filtered={}\n\n", stats.cpr_filtered).as_bytes());
}
