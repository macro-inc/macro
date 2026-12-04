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
- `core/src/models/merge_options.rs`: exported GitHub merge method/settings and the live native auto-merge/queue API models; GitHub owns all configuration and state, so there is no PR table for these fields.
- `core/src/broker.rs`: event envelopes and a publisher generic over the
  broker port.
- `outbound/src/pg_github_pull_request_repo.rs`: the typed-column Postgres
  adapter over `foreign_entity`'s generic storage.
- `outbound/src/s3_patch_store.rs`: diff/patch storage in S3 (`s3` feature).

## Scope

- Owns: the PR domain model, merge-on-refresh semantics, PR listing/filtering,
  and the changeset/diff path.
- Code-review stacks use provider-neutral models and snapshots in `github_pull_request.code_review_stack`. Repository-scoped advisory transaction locks cover provider reads on a separate five-connection pool with bounded acquisition and lock waits; writes encode at most 100 snapshots per SQL statement inside one atomic transaction, preserve omitted rows, and refresh supplied members after commit, including unchanged snapshots when a source gains records. Stack batch reads use the unique repository-ID/PR-number index and verify repository names case-insensitively before returning stored spellings. Writes lock and verify exact-key rows, then update stable keys and publish all case-variant source copies through the dedicated lowercase-key index; repository identity is never inferred from casing. Detail and Soup reads resolve verified case-variant source keys, then attach source-authorized Macro record IDs from `stack_pr_ids`, never provider IDs. Native facts stay outside shared metadata, and derived discovery stays absent until branch-chain indexes exist.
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
- Hydrate review and stored stack metadata from shared typed columns only after listing pagination, in batches of at most 100 keys; cache member-ID maps by stack/source across the page, and hide stacks from viewers outside the source. Preserve the listing's existing access and cursor behavior.
- Route exact ID-only listing filters through the private ID-driven query, not the general listing scan. Keep source authorization, typed filters, sort, cursor, and per-record IDs intact; measure generic and stale-statistics plans before changing this query.
- Keep merge/close actors and times in foreign-entity metadata; sparse refreshes retain status and attribution, and only confirmed open status clears attribution, without a backfill or extra columns.
- Add a changeset/diff capability: `core/src/service.rs` (`changes` module)
  → `outbound/src/s3_patch_store.rs` → `git_patch` if the diff shape changes.
- PR typed rows also store nullable GitHub opening time and default branch, plus
  requested reviewer users alongside indexed reviewer ids. Sparse updates retain
  omitted values; supplied empty reviewer lists clear requests. Older rows fill on sync.
- Detail reads return `linkedMacroUsers` from current GitHub links, never stored
  metadata. Resolve author, assignees, reviewers, and numeric comment authors in
  one lookup scoped to the record's source. Shared outsiders receive no team
  identities; personal records resolve only their owner. Prefer the viewer when
  several members link one GitHub account, otherwise the lowest Macro id.
- The people lookup (`outbound/src/pg_github_pull_request_repo/linked_macro_users.sql`)
  resolves viewer links first and materializes link-derived users before filtering
  team membership, preventing stale statistics from scanning the whole team.
  Its span records only asked/linked counts, never Macro ids.

## Checks

- `cargo test -p github_pull_requests_core -p github_pull_requests_inbound -p github_pull_requests_outbound --all-features` (`SQLX_OFFLINE` unset).
- `cargo test -p github_pull_requests_core --all-features` for domain behavior.
- `cargo test -p github_pull_requests_outbound --all-features` for database
  integration (`SQLX_OFFLINE` unset; requires a dedicated migrated database).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
