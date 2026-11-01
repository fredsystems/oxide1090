// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! Whether a decoder writes its result.

/// Whether a BDS decoder writes its result into the message (C's `bool
/// store`).
///
/// Every decoder runs once with [`Store::No`] to produce a score, and the
/// winner runs again with [`Store::Yes`]. A named enum rather than a `bool`,
/// so a call site reads `decode(mm, Store::No)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Store {
    /// Score only; leave the message untouched.
    No,
    /// Score, and also write the decoded fields and `commb_format`.
    Yes,
}

impl Store {
    /// Whether this is [`Store::Yes`].
    pub(crate) const fn is_yes(self) -> bool {
        matches!(self, Self::Yes)
    }
}

#[cfg(test)]
mod tests {
    use super::Store;

    #[test]
    fn only_yes_stores() {
        assert!(Store::Yes.is_yes());
        assert!(!Store::No.is_yes());
    }
}
