#![deny(missing_docs)]

//! Run opt-in checks against a live Connect API: the default checks and
//! `--acceptance` against any Connect, `--live` reads for one user's real
//! connections, `--load`, and `--mock-stack` against a local stack of mock
//! vendors. The binary parses [`Args`] and hands them to [`run`].

mod acceptance;
mod checks;
mod cli;
mod live;
mod load;
mod mock_stack;
mod run;
#[cfg(test)]
mod test;

pub use cli::Args;
pub use run::run;
