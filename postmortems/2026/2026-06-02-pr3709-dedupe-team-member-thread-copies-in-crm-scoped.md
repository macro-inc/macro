---
pr: 3709
title: "fix(email): dedupe team-member thread copies in CRM-scoped queries"
date: 2026-06-02
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_dedupe.sql"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_dedupe_divergent.sql"
  - "rust/cloud-storage/email/fixtures/email_dynamic_query_crm_dedupe_shared.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/crm_scope_dynamic_query.rs"
severity: user-facing
source: backfilled
---

# fix(email): dedupe team-member thread copies in CRM-scoped queries

[#3709](https://github.com/macro-inc/macro/pull/3709), merged 2026-06-02.

## Symptom

Team-scoped CRM email queries (`ecd` / `eca` on `/items/soup/ast`) widen the candidate set to every team member's mailbox. When two or more teammates are on the same email, each has their own `email_threads` row (different `link_id`), so the same conversation shows up once per member — a noisy, confusing CRM activity list.

## Root cause

_not recorded_

## Fix

Gated entirely on `team_id.is_some()` in the dynamic query builder — the per-mailbox path emits byte-identical SQL to before.

- **Dedupe key**: the root message's `email_messages.global_id` (RFC-822 `Message-ID` — stable across mailboxes, unlike provider thread ids). Root = earliest non-draft message with a non-null `global_id`; drafts are excluded because synced drafts carry mailbox-local Message-IDs. Threads with no usable `global_id` fall back to `t.id::text` and never dedupe.
- **Representative selection**: `SELECT DISTINCT ON (dedupe_key) … ORDER BY dedupe_key, is_own_link DESC, effective_ts DESC, id DESC` — the caller's own copy wins even when a teammate's copy has newer activity; ties break deterministically.
- **Cursor placement**: the cursor predicate moves *outside* the dedupe wrapper and compares the representative's `(effective_ts, id)`. Filtering before `DISTINCT ON` would let a copy excluded by the cursor on page N hand the conversation back to its duplicate on page N+1 (covered by a limit-1 page-walk test that fails against the naive shape).
- **Shared branch**: the `Owned UNION Shared` candidate set sits inside the dedupe wrapper, so a copy shared from outside the team (`entity_access`) collapses into the caller's own copy too.

No new indexes needed: the root-message probe rides `idx_email_messages_thread_id_internal_date_asc`, and the candidate set is already bounded by the `matching_threads` CTE, which was computed per page before this change.

## How it was found

_not recorded_

## Prevention

- SQL-shape tests: dedupe wrapper structure, key predicates (`is_draft = FALSE`, deterministic tiebreak), cursor placement, union wrapping, and a guard that the non-team path has zero dedupe machinery.
- Live DB tests (3 new fixtures): own-copy preference in both directions, caller-relative results, teammate-only conversations, draft skipping, externally-shared collapse, mid-thread-join divergence, and cursor-page stability.

## Prior art

_not recorded_
