#![deny(missing_docs)]
//! Widens a crate-private item for the adapter crates' tests only.
//!
//! A core crate whose adapters' database tests drive its internals marks
//! each such restricted-visibility item with [`test_visible!`] and declares a `test-utils` feature.
//! The `cfg` is evaluated in the calling crate, so the item stays
//! `pub(crate)` unless that crate is built for its own tests or with its
//! `test-utils` feature on.

/// Keeps an item's restricted visibility (`pub(crate)`, `pub(super)`,
/// `pub(in path)`), or makes it `#[doc(hidden)] pub` under
/// `cfg(any(test, feature = "test-utils"))` of the calling crate.
///
/// ```ignore
/// test_visibility::test_visible! {
///     /// Rows a plan writes.
///     pub(crate) fn rows() -> Vec<Row> { Vec::new() }
/// }
/// ```
#[macro_export]
macro_rules! test_visible {
    ($(#[$attr:meta])* pub($($restriction:tt)+) $($item:tt)*) => {
        #[cfg(not(any(test, feature = "test-utils")))]
        $(#[$attr])*
        pub($($restriction)+) $($item)*

        #[cfg(any(test, feature = "test-utils"))]
        $(#[$attr])*
        #[doc(hidden)]
        pub $($item)*
    };
}
