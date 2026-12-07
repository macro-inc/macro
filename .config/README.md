# Workspace Tool Configuration

This directory holds Cargo tool configuration shared across the Rust workspace.

## Files

- **`hakari.toml`** — Configuration for `cargo hakari` (`workspace-hack`), managed through `cargo x deps` (`tooling/xtask/crates/xtask_deps`). Unifies dependency features across `x86_64-unknown-linux-gnu` (CI) and `aarch64-apple-darwin` (local dev) while keeping dev-only `xtask` crates and WASM-safe browser crates excluded via `[traversal-excludes]` (with `cargo x deps` expanding `[xtask].traversal-exclude-globs`, which standalone `cargo hakari` ignores).
- **`nextest.toml`** — Configuration for `cargo nextest` profiles and test groups:
  - `default` — Standard workspace test run. Excludes the `email_e2e` package and `connectors_e2e` integration tests (keeping `connectors_e2e` unit tests), and serializes `opensearch_client`'s `content_search` binary via `test-groups.opensearch-content-search`.
  - `email-e2e` (`just email-e2e`) — End-to-end email suite with JUnit XML output (`junit.xml`), single retry, serial groups (`max-threads = 1`) for shared search and Focus scenarios, and `max-threads = 6` for the remaining `email-e2e` group.
  - `connectors-e2e` (`just connectors-e2e`) — End-to-end connector scenarios (`crates/testing/connectors_e2e/AGENTS.md`) run serially (`max-threads = 1`) with JUnit XML output.
