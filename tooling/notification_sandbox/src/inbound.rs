//! Inbound CLI grammar, operator confirmation, interactive wizard, and session loop.

pub(crate) mod checkers;
pub(crate) mod cli;
pub(crate) mod confirm;
pub(crate) mod session;
pub(crate) mod wizard;

#[cfg(test)]
mod test;
