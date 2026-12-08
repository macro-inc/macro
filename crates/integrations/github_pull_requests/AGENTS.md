# github_pull_requests

The pull request model behind agent session changesets and PR review, stored as
`foreign_entity` records: merge rules for refreshed GitHub data, listing, and the
changeset/diff path (`changes`). GitHub App auth, webhooks and account linking →
`crates/integrations/github`, which depends on this crate. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Recipes

- Typed PR column: `core/src/models.rs` → `outbound/src/pg_github_pull_request_repo.rs`
  → the merge rule in `models.rs` that decides how a refresh treats it.
- Changeset/diff capability: `changes` in `core/src/service.rs` →
  `outbound/src/s3_patch_store.rs` → `git_patch` if the diff shape changes.

## Checks

- `cargo test -p 'github_pull_requests_*' --all-features` (`SQLX_OFFLINE` unset).

## Gotchas

- Sparse refreshes keep omitted values (opening time, default branch, requested
  reviewers); a supplied empty reviewer list clears requests, and only a confirmed open
  status clears merge/close attribution, which lives in foreign-entity metadata. Merge
  settings, auto-merge and the queue are live GitHub reads, never stored.
- Preserve omitted checks only for matching or unknown incoming heads; a known new head clears omitted checks even when the stored head is absent. Supplied checks replace old runs, and comments merge independently.
- Code-review stacks are snapshots in `github_pull_request.code_review_stack`. Provider
  reads hold repository-scoped advisory transaction locks on a separate five-connection
  pool with bounded acquisition and lock waits.
- Stack writes put at most 100 snapshots per statement in one atomic transaction, keep
  omitted rows, and refresh supplied members after commit, unchanged ones included when
  a source gains records.
- Stack reads use the unique repository-id/PR-number index and verify repository names
  case-insensitively; writes lock exact-key rows, then publish every case-variant copy
  through the lowercase-key index. Identity is never inferred from casing. Detail and
  Soup reads attach source-authorized Macro record ids from `stack_pr_ids`, never
  provider ids. Native facts stay out of shared metadata.
- Listing hydrates review and stack metadata only after pagination, in batches of at most
  100, caching member-id maps per stack and source across the page; stacks are hidden
  from viewers outside the source. Keep access and cursor behavior intact.
- Exact id-only filters take the private id-driven query, not the general scan; measure
  generic and stale-statistics plans before changing it.
- The general scan reads every visible record on each page and matches Soup's PR literals,
  search included, as a per-row jsonpath over typed columns; it runs under a 15 s
  `statement_timeout` because the read replica's pool sets none.
- `linkedMacroUsers` comes from current GitHub links in one lookup scoped to the record's
  source (`linked_macro_users.sql`, fenced against stale statistics). Outsiders get no
  team identities, personal records only their owner; the viewer wins a shared GitHub
  account, else the lowest Macro id. Spans record counts, never Macro ids.

Rules: `.agents/rules/rust/db.md`.
