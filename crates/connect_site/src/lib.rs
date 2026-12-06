//! Macro Connect's public site: the one page layout every Connect page uses,
//! the homepage, policies and catalog page, and the security headers every
//! response carries.

#![deny(missing_docs)]

pub mod inbound;
pub mod render;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
