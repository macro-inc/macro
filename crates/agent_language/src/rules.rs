//! The static rules of 2.6 and the whole-program grammar rules, checked on
//! the tree after parsing: G3 (assignments are statements), G4 (angle
//! brackets), G5 (`main`'s shape), G6 (early errors that need scopes), S1
//! (names resolve statically, with block scoping and hoisted function
//! declarations), S2 (built-in names only in their forms), S3 (no rebinding),
//! S4 (only `let` is assigned), S5 (`await` only directly inside `async`),
//! and the shape of a callee (E-CALLEE).

mod angles;
mod builtins;
mod context;
mod scopes;

use crate::ast::Module;
use crate::diagnostic::Diagnostic;

/// Checks every static rule; returns the first violation.
pub(crate) fn check(module: &Module, src: &str) -> Result<(), Diagnostic> {
    context::check_main(module)?;
    angles::check(module, src)?;
    scopes::check(module)
}
