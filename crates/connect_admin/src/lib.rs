//! Macro Connect's operator side: the read-only `/admin` page, its sign-in,
//! and the two factors (an operator key and a TOTP code) every operator
//! request proves.

#![deny(missing_docs)]

pub mod domain;
#[cfg(feature = "inbound")]
pub mod inbound;
#[cfg(feature = "test-support")]
pub mod test_support;
