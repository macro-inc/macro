//! The headers `POST /internal/admin` reads, shared by the route and its
//! callers.

/// The operator key (`TEAMMATES_OPERATOR_KEY`): the only credential the
/// route accepts.
pub const OPERATOR_KEY_HEADER: &str = "x-teammates-operator-key";

/// The GitHub Actions run sending the command (`GITHUB_RUN_ID`); absent for
/// an operator's terminal.
pub const GITHUB_RUN_HEADER: &str = "x-teammates-github-run";
