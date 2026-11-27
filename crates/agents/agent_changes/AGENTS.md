# agent_changes

## What it is

Part of agent sessions: after each turn, reviews the GitHub pull request
linked to a coding-agent session and captures per-file diff facts, the
patch, and a summary, so the harness and its UI can show what changed
without re-reading the repo.

## Start here

- `core/src/service.rs`: capture flow — reads the PR through a port,
  derives file facts, stores the patch (S3) and summary (Postgres).
- `core/src/ports.rs`: `PullRequestReader` and the storage ports the
  service depends on.
- `inbound/src/`: HTTP handlers taking session access receipts.
- `outbound/src/`: S3 patch storage, Postgres summary storage, GitHub token
  adapter.

## Scope

- Owns: deriving and storing a session's PR change summary and patch.
- Not here: whether the caller may see the session or repo — checked by the
  owning GitHub token service before this crate is reached.

## Boundaries

- Depends on: `agent_session_core`, `agent_fold_core`, `entity_access_core`,
  `git_patch`, and `github_pull_requests_core`. HTTP access extraction lives
  in `entity_access_inbound`.
- Used by: `agent_harness_service` (full), `document_storage_service`
  (`outbound` only, for the capture-after-turn path).

## Recipes

- Add a derived file fact: `core/src/service.rs` (derivation) →
  `core/src/model.rs` (shape) → Postgres summary schema in
  `outbound/src/` migrations.

## Checks

- `cargo test -p agent_changes_core --lib` for capture policy and change derivation.
- `cargo test -p agent_changes_inbound --lib` for the response DTOs.
- `cargo test -p agent_changes_outbound --lib` requires an owned test Postgres.

## Related

- Rules: `.agents/rules/rust/architecture.md`
