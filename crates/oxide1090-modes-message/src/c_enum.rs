// Copyright (C) 2026 Fred Clausen
// SPDX-License-Identifier: GPL-3.0-or-later

//! The one private macro that declares a C enum with explicit discriminants.

/// Declares a fieldless enum whose discriminants are the C enumerator values,
/// plus `as_c`, which returns that value.
///
/// The discriminants are written once, as the literal the C header assigns,
/// and `as_c` is generated from the same tokens, so the two cannot drift
/// apart. `as_c` is a `match` rather than an `as` cast because `as` is denied
/// workspace-wide. Attributes (docs, derives, `#[default]`) pass through.
macro_rules! c_enum {
    (
        $(#[$meta:meta])*
        $vis:vis enum $name:ident {
            $( $(#[$vmeta:meta])* $variant:ident = $value:literal ),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[repr(i32)]
        $vis enum $name {
            $( $(#[$vmeta])* $variant = $value ),+
        }

        impl $name {
            /// The C integer value of this enumerator.
            #[must_use]
            pub const fn as_c(self) -> i32 {
                match self {
                    $( Self::$variant => $value ),+
                }
            }
        }
    };
}

pub(crate) use c_enum;
