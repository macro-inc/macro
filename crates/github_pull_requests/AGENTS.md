# github_pull_requests

## What it is

Backs the GitHub integration's pull request surface (agent session
changesets and PR review): the PR model, stored as `foreign_entity` records,
the rules for merging refreshed GitHub data, and the service that writes and
lists visible PRs.

## Start here

- `src/domain/service.rs`: submodules `index` (write/list/refresh) and
  `changes` (`GithubPullRequestChangesServiceImpl` — the diff/changeset path
  agent sessions use).
- `src/domain/models.rs`: the PR model and merge rules for refreshed data.
- `src/domain/models/merge_options.rs`: exported GitHub merge method/settings and the live native auto-merge/queue API models; GitHub owns all configuration and state, so there is no PR table for these fields.
- `src/broker.rs`: event broker wiring for PR update events.
- `src/outbound/pg_github_pull_request_repo.rs`: the typed-column Postgres
  adapter over `foreign_entity`'s generic storage.
- `src/outbound/s3_patch_store.rs`: diff/patch storage in S3 (`s3` feature).

## Scope

- Owns: the PR domain model, merge-on-refresh semantics, PR listing/filtering,
  and the changeset/diff path.
- Code-review stacks use provider-neutral models and snapshots in `github_pull_request.code_review_stack`. Repository-scoped advisory transaction locks cover provider reads on a separate five-connection pool with bounded acquisition and lock waits; writes encode at most 100 snapshots per SQL statement inside one atomic transaction, preserve omitted rows, and refresh supplied members after commit, including unchanged snapshots when a source gains records. Stack batch reads use the unique repository-ID/PR-number index and verify repository names case-insensitively before returning stored spellings. Writes lock and verify exact-key rows, then update stable keys and publish all case-variant source copies through the dedicated lowercase-key index; repository identity is never inferred from casing. Detail and Soup reads resolve verified case-variant source keys, then attach source-authorized Macro record IDs from `stack_pr_ids`, never provider IDs. Native facts stay outside shared metadata, and derived discovery stays absent until branch-chain indexes exist.
- Not here: GitHub App auth, webhook receipt, and account linking →
  `crates/github`, which depends on this crate, not the reverse.

## Boundaries

- Depends on: `foreign_entity` (ports/outbound), `git_patch` (diff parsing/schema).
- Used by: `github` (re-exports this crate's models), `soup`, `soup_realtime`,
  `agent_changes`, `ai_tools`, `memory`, `document_storage_service`,
  `document_cognition_service`, `authentication_service`, `mcp_service`,
  `agent_harness_service`.

## Recipes

- Add a typed PR column: `src/domain/models.rs` → `src/outbound/pg_github_pull_request_repo.rs`
  → the merge rule in `src/domain/models.rs` that decides how it's refreshed.
- Hydrate review and stored stack metadata from shared typed columns only after listing pagination, in batches of at most 100 keys; cache member-ID maps by stack/source across the page, and hide stacks from viewers outside the source. Preserve the listing's existing access and cursor behavior.
- Route exact ID-only listing filters through the private ID-driven query, not the general listing scan. Keep source authorization, typed filters, sort, cursor, and per-record IDs intact; measure generic and stale-statistics plans before changing this query.
- Keep merge/close actors and times in foreign-entity metadata; sparse refreshes retain status and attribution, and only confirmed open status clears attribution, without a backfill or extra columns.
- Add a changeset/diff capability: `src/domain/service.rs` (`changes` module)
  → `src/outbound/s3_patch_store.rs` → `git_patch` if the diff shape changes.
- PR typed rows also store nullable GitHub opening time and default branch, plus
  requested reviewer users alongside indexed reviewer ids. Sparse updates retain
  omitted values; supplied empty reviewer lists clear requests. Older rows fill on sync.
- Keep review-thread snapshots authoritative in the typed PR row; null means unknown and an empty array means a complete empty read. Ordinary metadata writes cannot overwrite known thread state. Serialize live reconciliation by verified repository ID and PR number, publish committed source IDs, and hydrate `reviewThreads` through the existing source-access checks.
- Detail reads return `linkedMacroUsers` from current GitHub links, never stored
  metadata. Resolve author, assignees, reviewers, and numeric comment authors in
  one lookup scoped to the record's source. Shared outsiders receive no team
  identities; personal records resolve only their owner. Prefer the viewer when
  several members link one GitHub account, otherwise the lowest Macro id.
- The people lookup (`src/outbound/pg_github_pull_request_repo/linked_macro_users.sql`)
  resolves viewer links first and materializes link-derived users before filtering
  team membership, preventing stale statistics from scanning the whole team.
  Its span records only asked/linked counts, never Macro ids.

## Checks

- `cargo test -p github_pull_requests --all-features` (`SQLX_OFFLINE` unset).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
