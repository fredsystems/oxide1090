// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! A [`fmt::Write`] adapter that formats into a 1&nbsp;KiB stack buffer,
//! spilling to a heap-allocated `String` only if a line grows past that.
//!
//! Every log line and every `out::line` call is built through this type
//! instead of `format!`, so the common case (a line under 1&nbsp;KiB)
//! never allocates. A plain struct with an `Option<String>` spill field,
//! rather than an enum of a 1&nbsp;KiB stack variant and a small heap
//! variant, so the type has one fixed size instead of triggering
//! `clippy::large_enum_variant`.

use std::fmt;

const STACK_CAPACITY: usize = 1024;

/// A growable line buffer: writes land in a fixed-size stack array up to
/// [`STACK_CAPACITY`] bytes; once a write would overflow that, every byte
/// written so far (and everything after) moves to a heap `String`.
#[derive(Debug)]
pub(crate) struct LineBuffer {
    stack: [u8; STACK_CAPACITY],
    stack_len: usize,
    /// `Some` once a write has overflowed `stack`; from then on every
    /// write lands here instead.
    heap: Option<String>,
}

impl LineBuffer {
    pub(crate) const fn new() -> Self {
        Self {
            stack: [0; STACK_CAPACITY],
            stack_len: 0,
            heap: None,
        }
    }

    /// The bytes written so far.
    pub(crate) fn as_bytes(&self) -> &[u8] {
        self.heap.as_ref().map_or_else(
            || self.stack.get(..self.stack_len).unwrap_or(&[]),
            |string| string.as_bytes(),
        )
    }
}

impl fmt::Write for LineBuffer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if let Some(heap) = &mut self.heap {
            heap.push_str(s);
            return Ok(());
        }

        let end = self.stack_len.checked_add(s.len()).ok_or(fmt::Error)?;
        if let Some(dst) = self.stack.get_mut(self.stack_len..end) {
            dst.copy_from_slice(s.as_bytes());
            self.stack_len = end;
            return Ok(());
        }

        let existing = self.stack.get(..self.stack_len).ok_or(fmt::Error)?;
        let existing = std::str::from_utf8(existing).map_err(|_err| fmt::Error)?;
        let mut heap = String::with_capacity(end);
        heap.push_str(existing);
        heap.push_str(s);
        self.heap = Some(heap);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{LineBuffer, STACK_CAPACITY};
    use std::fmt::Write as _;

    #[test]
    fn short_writes_stay_on_the_stack() {
        let mut buf = LineBuffer::new();
        write!(buf, "hello {}", 42).expect("fits on the stack");
        assert_eq!(buf.as_bytes(), b"hello 42");
        assert!(buf.heap.is_none());
    }

    #[test]
    fn a_write_past_capacity_spills_to_the_heap_without_losing_data() {
        let mut buf = LineBuffer::new();
        let first = "a".repeat(STACK_CAPACITY - 1);
        write!(buf, "{first}").expect("exactly fills the stack buffer");
        assert!(buf.heap.is_none());

        write!(buf, "bb").expect("spills to the heap");
        assert!(buf.heap.is_some());
        let expected = format!("{first}bb");
        assert_eq!(buf.as_bytes(), expected.as_bytes());
    }

    #[test]
    fn writes_after_spilling_keep_appending_on_the_heap() {
        let mut buf = LineBuffer::new();
        let first = "a".repeat(STACK_CAPACITY + 10);
        write!(buf, "{first}").expect("spills immediately");
        write!(buf, "more").expect("heap writes never fail");
        let expected = format!("{first}more");
        assert_eq!(buf.as_bytes(), expected.as_bytes());
    }

    #[test]
    fn empty_buffer_is_empty() {
        let buf = LineBuffer::new();
        assert_eq!(buf.as_bytes(), b"");
    }
}
