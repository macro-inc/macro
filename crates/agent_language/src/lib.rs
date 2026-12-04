//! The SDK program language: a strict subset of TypeScript in which a static
//! analysis lists every SDK method a program may call before it runs.
//!
//! The language is defined by `docs/design/agent-language.md`. This crate is
//! pure: text in, a typed tree or diagnostics out. No I/O, no `unsafe`, and no
//! input makes it panic.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

pub mod analyze;
pub mod ast;
pub mod diagnostic;
pub mod kinds;
pub mod table;

pub use analyze::{Analysis, CallSite, Outcome, SiteKind, analyze_module};
pub use ast::Module;
pub use diagnostic::{Diagnostic, ErrorCode, LineIndex, Span};
pub use kinds::{Kind, Receiver};
pub use table::{Hint, KindTable, Lookup, TableError};
