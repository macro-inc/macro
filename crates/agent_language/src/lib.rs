//! The SDK program language: a strict subset of TypeScript in which a static
//! analysis lists every SDK method a program may call before it runs.
//!
//! The language is defined by `docs/design/agent-language.md`. This crate is pure: text in, a typed tree or diagnostics out.
//! No I/O, no `unsafe`, and no input makes it panic.
#![forbid(unsafe_code)]
