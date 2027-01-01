// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Derived from readsb's `readsb.c` (`parse_opt`) at the parity commit
// a20dff7f031edd18586d47d5995aeb13865e5b87. The notices of the original follow.
//
//
// Part of readsb, a Mode-S/ADSB/TIS message decoder.
//
// readsb.c: main program & miscellany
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
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are
// met:
//
//  *  Redistributions of source code must retain the above copyright
//     notice, this list of conditions and the following disclaimer.
//
//  *  Redistributions in binary form must reproduce the above copyright
//     notice, this list of conditions and the following disclaimer in the
//     documentation and/or other materials provided with the distribution.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
// "AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
// LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
// A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
// HOLDER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
// SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
// LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
// DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
// THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

//! `--uuid` and `--uuid-file` (`readsb.c:2137-2156`): the receiver UUID, a 48-byte buffer that readsb
//! reads as a C string.
//!
//! `--uuid` copies the argument with `snprintf`, so it is cut at 47 bytes and the NUL goes right
//! after the copied bytes; the rest of the buffer keeps whatever an earlier value left there, and
//! byte 47 is then forced to NUL: 47 usable bytes at most. (Before readsb `a20dff7` the copy was
//! `strncpy`, which zeroed the rest of the buffer instead of leaving the earlier tail.)
//!
//! `--uuid-file` opens the file and does exactly one `read` of up to 48 bytes straight into the
//! buffer, so a short file replaces only the first bytes and leaves the tail of an earlier value
//! where it was, and a trailing newline is kept. Byte 47 is forced to NUL whether or not the file
//! could be read. A file that cannot be opened or read is reported on stderr and never stops the
//! run. The two messages keep readsb's spelling (`ERRROR`) and, as in C, have no newline.

use std::fs::File;
use std::io::Read;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use crate::config::Config;
use crate::console::Console;
use crate::key::OptionKey;

/// The size of readsb's `uuid` buffer.
const UUID_SIZE: usize = 48;

/// Applies `--uuid` or `--uuid-file`. Returns `false` when `key` is neither.
pub(super) fn parse(
    key: OptionKey,
    arg: &[u8],
    config: &mut Config,
    console: &mut dyn Console,
) -> bool {
    match key {
        OptionKey::Uuid => set_uuid(arg, &mut config.net.uuid),
        OptionKey::UuidFile => read_uuid_file(arg, &mut config.net.uuid, console),
        _ => return false,
    }
    true
}

/// `snprintf(Modes.uuid, 48, "%s", arg)` then `Modes.uuid[47] = '\0'`.
fn set_uuid(arg: &[u8], uuid: &mut [u8; UUID_SIZE]) {
    // snprintf copies at most 47 bytes of `arg`, writes its NUL right after
    // them, and leaves the rest of the buffer as it was.
    let copied = arg.len().min(UUID_SIZE - 1);
    for (slot, byte) in uuid.iter_mut().zip(arg).take(copied) {
        *slot = *byte;
    }
    if let Some(slot) = uuid.get_mut(copied) {
        *slot = 0;
    }
    terminate(uuid);
}

/// `Modes.uuid[sizeof(Modes.uuid) - 1] = '\0'`.
const fn terminate(uuid: &mut [u8; UUID_SIZE]) {
    if let Some(last) = uuid.last_mut() {
        *last = 0;
    }
}

/// `open`, one `read`, `close`, and the terminating NUL.
fn read_uuid_file(path: &[u8], uuid: &mut [u8; UUID_SIZE], console: &mut dyn Console) {
    match File::open(Path::new(std::ffi::OsStr::from_bytes(path))) {
        Err(error) => console.err(&failure(b"opened", &error)),
        Ok(mut file) => {
            let mut buffer = [0_u8; UUID_SIZE];
            match file.read(&mut buffer) {
                Err(error) => console.err(&failure(b"read", &error)),
                Ok(count) => {
                    for (slot, byte) in uuid.iter_mut().zip(buffer).take(count) {
                        *slot = byte;
                    }
                }
            }
        }
    }
    terminate(uuid);
}

/// `ERRROR: --uuid-file could not be <what>! (<strerror>)`, without a newline.
fn failure(what: &[u8], error: &std::io::Error) -> Vec<u8> {
    let mut message = b"ERRROR: --uuid-file could not be ".to_vec();
    message.extend_from_slice(what);
    message.extend_from_slice(b"! (");
    message.extend_from_slice(strerror(error).as_bytes());
    message.push(b')');
    message
}

/// The C library's `strerror` text for an operating-system error: the standard library renders it
/// as `<strerror> (os error <n>)`, so the suffix is dropped.
fn strerror(error: &std::io::Error) -> String {
    let text = error.to_string();
    let suffix = error
        .raw_os_error()
        .map(|code| format!(" (os error {code})"))
        .unwrap_or_default();
    text.strip_suffix(&suffix).unwrap_or(&text).to_owned()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::{UUID_SIZE, parse, read_uuid_file, set_uuid, strerror};
    use crate::config::Config;
    use crate::console::BufferConsole;
    use crate::host::HostLimits;
    use crate::key::OptionKey;
    use crate::personality::Personality;

    fn scratch(name: &str, content: &[u8]) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "oxide1090-cli-uuid-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    fn text(uuid: &[u8; UUID_SIZE]) -> Vec<u8> {
        uuid.iter().copied().take_while(|byte| *byte != 0).collect()
    }

    #[test]
    fn uuid_is_cut_at_47_bytes_and_leaves_the_earlier_tail() {
        let mut uuid = [b'x'; UUID_SIZE];
        set_uuid(b"abc", &mut uuid);
        assert_eq!(text(&uuid), b"abc");
        // snprintf's NUL, then the earlier bytes, then the forced byte 47.
        assert_eq!(uuid.get(3), Some(&0));
        assert!(
            uuid.get(4..47)
                .is_some_and(|tail| tail.iter().all(|byte| *byte == b'x'))
        );
        assert_eq!(uuid.last(), Some(&0));
        set_uuid(&[b'z'; 60], &mut uuid);
        assert_eq!(text(&uuid).len(), 47);
        assert_eq!(uuid.last(), Some(&0));
    }

    #[test]
    fn a_short_file_leaves_the_earlier_tail() {
        let path = scratch("u", b"xyz");
        let mut uuid = [0_u8; UUID_SIZE];
        set_uuid(b"ABCDEF", &mut uuid);
        let mut console = BufferConsole::default();
        read_uuid_file(path.as_os_str().as_encoded_bytes(), &mut uuid, &mut console);
        assert_eq!(text(&uuid), b"xyzDEF");
        assert_eq!(console.err, b"");
    }

    #[test]
    fn a_long_file_gives_47_bytes_and_keeps_its_newline() {
        let mut content = vec![b'a'; 46];
        content.push(b'\n');
        content.extend_from_slice(b"tail");
        let path = scratch("u", &content);
        let mut uuid = [0_u8; UUID_SIZE];
        let mut console = BufferConsole::default();
        read_uuid_file(path.as_os_str().as_encoded_bytes(), &mut uuid, &mut console);
        assert_eq!(text(&uuid).len(), 47);
        assert_eq!(uuid.get(46), Some(&b'\n'));
    }

    #[test]
    fn a_missing_file_is_reported_without_a_newline_and_still_terminates() {
        let mut uuid = [b'q'; UUID_SIZE];
        let mut console = BufferConsole::default();
        read_uuid_file(b"/nonexistent/oxide1090-uuid", &mut uuid, &mut console);
        assert_eq!(
            console.err,
            b"ERRROR: --uuid-file could not be opened! (No such file or directory)"
        );
        assert_eq!(uuid.last(), Some(&0));
        assert_eq!(uuid.first(), Some(&b'q'));
    }

    #[test]
    fn a_directory_opens_but_cannot_be_read() {
        let path = scratch("u", b"");
        let dir = path.parent().unwrap();
        let mut uuid = [0_u8; UUID_SIZE];
        let mut console = BufferConsole::default();
        read_uuid_file(dir.as_os_str().as_encoded_bytes(), &mut uuid, &mut console);
        assert_eq!(
            console.err,
            b"ERRROR: --uuid-file could not be read! (Is a directory)"
        );
    }

    #[test]
    fn strerror_drops_the_os_error_suffix() {
        let error = std::io::Error::from_raw_os_error(2);
        assert_eq!(strerror(&error), "No such file or directory");
    }

    #[test]
    fn only_the_two_uuid_keys_are_taken() {
        let mut console = BufferConsole::default();
        let mut config = Config::defaults(Personality::Readsb, &HostLimits::detect(), &mut console);
        assert!(!parse(OptionKey::Net, b"x", &mut config, &mut console));
        assert!(parse(OptionKey::Uuid, b"id", &mut config, &mut console));
        assert_eq!(text(&config.net.uuid), b"id");
    }
}
