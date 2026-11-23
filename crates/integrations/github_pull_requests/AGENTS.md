# github_pull_requests

## What it is

Backs the GitHub integration's pull request surface (agent session
changesets and PR review): the PR model, stored as `foreign_entity` records,
the rules for merging refreshed GitHub data, and the service that writes and
lists visible PRs.

## Start here

- `core/src/service.rs`: submodules `index` (write/list/refresh) and
  `changes` (`GithubPullRequestChangesServiceImpl` — the diff/changeset path
  agent sessions use).
- `core/src/models.rs`: the PR model and merge rules for refreshed data.
- `core/src/broker.rs`: event envelopes and a publisher generic over the
  broker port; the facade preserves `github_pull_requests::broker`.
- `outbound/src/pg_github_pull_request_repo.rs`: the typed-column Postgres
  adapter over `foreign_entity`'s generic storage.
- `outbound/src/s3_patch_store.rs`: diff/patch storage in S3 (`s3` feature).

## Scope

- Owns: the PR domain model, merge-on-refresh semantics, PR listing/filtering,
  and the changeset/diff path.
- Not here: GitHub App auth, webhook receipt, and account linking →
  `crates/integrations/github`, which depends on this crate, not the reverse.

## Boundaries

- Core depends on: `entity_access_core`, `macro_event_broker_core`,
  `foreign_entity_core` ports, `item_filters` AST without native defaults, and
  `git_patch` (diff parsing/schema). SQL/native filters stay in outbound.
- Used by: `github` (re-exports this crate's models), `soup`, `soup_realtime_inbound`,
  `agent_changes`, `agent_tools`, `memory`, `document_storage_service`,
  `document_cognition_service`, `authentication_service`, `mcp_service`,
  `agent_harness_service`.

## Recipes

- Add a typed PR column: `core/src/models.rs` → `outbound/src/pg_github_pull_request_repo.rs`
  → the merge rule in `core/src/models.rs` that decides how it's refreshed.
- Add a changeset/diff capability: `core/src/service.rs` (`changes` module)
  → `outbound/src/s3_patch_store.rs` → `git_patch` if the diff shape changes.

## Checks

- `cargo test -p github_pull_requests --all-features` (`SQLX_OFFLINE` unset).
- `cargo test -p github_pull_requests_core --all-features` for domain behavior.
- `cargo test -p github_pull_requests_outbound --all-features` for database
  integration (`SQLX_OFFLINE` unset; requires a dedicated migrated database).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
