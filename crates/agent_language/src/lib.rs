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

pub mod ast;
pub mod diagnostic;
#[cfg(feature = "generate")]
pub mod generate;
pub mod kinds;
mod parser;
mod rules;
pub mod table;
pub mod ts_tree;

pub use ast::Module;
pub use diagnostic::{Diagnostic, ErrorCode, LineIndex, Span};
pub use kinds::{Kind, Receiver};
pub use table::{Hint, KindTable, Lookup, TableError};

pub use parser::{BINARY_LEVELS, MAX_DEPTH, PRODUCTIONS};

/// Parses a program: the grammar of section 2 and its static rules (G1-G8,
/// S1-S5). Returns the tree, or the diagnostics that refuse the program
/// (the first error; all missing semicolons together).
pub fn parse(src: &str) -> Result<Module, Vec<Diagnostic>> {
    let module = parser::parse_tree(src).map_err(|diagnostic| vec![diagnostic])?;
    rules::check(&module, src).map_err(|diagnostic| vec![diagnostic])?;
    Ok(module)
}
