---
pr: 14785
title: "fix(email): index lifecycle outbox prerequisites and bound claim timeout"
date: 2026-12-08
area: "email"
crates:
  - "email_outbound"
  - "macro_db_client"
paths:
  - ".sqlx/query-30b03c56f7b298c467b4df68ac4eb865bc06a0b94a98c6013a42c686e194bf80.json"
  - ".sqlx/query-509b53efd1fa36db3b5b27bac497a45488ad69e4f5a8f8e7cf86886e228dbc56.json"
  - ".sqlx/query-bf3b2199ff8cc4821c61726c7cb048719f40e573342e0af1ba748df495efb888.json"
  - ".sqlx/query-c6c7a8efd65507fce316c6d0ef60efb686c8c5e749f42b43ce905f88bc86dcc7.json"
  - "crates/email/email/outbound/src/mailbox_pg.rs"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle.rs"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle/claim_effect.sql"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle/ready_for_delete.sql"
  - "crates/email/email/outbound/src/mailbox_pg/lifecycle/test.rs"
  - "crates/macro_db/macro_db_client/migrations/20261208134146_email_mailbox_lifecycle_outbox_prerequisite_links_index.sql"
  - "crates/macro_db/macro_db_client/migrations/20261208134150_drop_email_mailbox_lifecycle_outbox_prerequisites_index.sql"
  - "docs/design/outlook-email-support.md"
severity: user-facing
source: written
---

# fix(email): index lifecycle outbox prerequisites and bound claim timeout

[#14785](https://github.com/macro-inc/macro/pull/14785), merged 2026-12-08.

## Symptom

When a large Gmail history sync queued tens of thousands of `gmail_history` rows in `email_mailbox_lifecycle_outbox`, the primary database pegged CPU for over 11 minutes and no lifecycle jobs were claimed, stalling Gmail sync for every account.

## Root cause

PRs #13939 and #12264 widened the prerequisite `NOT EXISTS` subquery in `claim_effect` and `ready_for_delete` (`crates/email/email/outbound/src/mailbox_pg/lifecycle.rs`) to include `disconnect_imap` and `OR NOT payload ->> 'kind' = ANY($2::text[])`, without updating `email_mailbox_lifecycle_outbox_prerequisites` (`WHERE (payload ->> 'kind') IN ('cleanup_microsoft_watches', 'revoke_microsoft_grant')`). The partial index stopped matching, so every claim scanned the whole outbox—spilling materialized tuples to temp files under fresh statistics and running an O(N^2) `Hash Anti Join` + `Sort` over a single `link_id` bucket when pooled connections reused a generic plan cached while the table held ~20 rows. `claim_effect` also ran without a `statement_timeout`, allowing degraded claims to outlive their 3-minute lease.

## Fix

Added a concurrent partial index `email_mailbox_lifecycle_outbox_prerequisite_links` on `(link_id) WHERE ((payload ->> 'kind') = 'gmail_history') IS FALSE AND (payload ->> 'kind') NOT IN ('delete_mailbox', 'gmail_backfill', 'access_removed')`, dropped the superseded `email_mailbox_lifecycle_outbox_prerequisites` index, repeated the predicate in `claim_effect.sql` and `ready_for_delete.sql` (using `IS FALSE` so Postgres reuses `email_mailbox_lifecycle_outbox_claim`'s expression statistics), and ran both queries inside bounded-timeout transactions (`5s` `lock_timeout`, `15s` `statement_timeout`) via `PgMailboxSync::begin_claim` / `begin_claim_tx`.

## How it was found

Primary database CPU saturation and slow-query telemetry pointed to `claim_effect` spending minutes on CPU and temp-file reads (`BufFileRead`) after a 72,857-row Gmail history commit; `EXPLAIN` confirmed the prerequisite subquery fell back to a sequential scan after #13939.

## Prevention

Added regression tests in `crates/email/email/outbound/src/mailbox_pg/lifecycle/test.rs` asserting via `EXPLAIN (ANALYZE, BUFFERS, FORMAT JSON)` that both `claim_effect` and `ready_for_delete` use `email_mailbox_lifecycle_outbox_prerequisite_links` with zero sequential scans under both stale and fresh statistics (custom and generic plans), asserting `disconnect_imap` and non-blocking prerequisite ordering, and asserting that `claim_effect` enforces the 15 s statement timeout and 5 s lock timeout, leaves timed-out rows unleased on SQLSTATE `57014`, and keeps the lease and attempts increment on payload decode failures.

## Prior art

- [#8376](https://github.com/macro-inc/macro/pull/8376): introduced `email_mailbox_lifecycle_outbox_claim` and the original partial `email_mailbox_lifecycle_outbox_prerequisites` index to avoid sequential scans during Gmail history backlogs.
- [#11492](https://github.com/macro-inc/macro/pull/11492) `postmortems/2026/2026-11-20-pr11492-time-out-mailbox-writes-that-wait-on-a-row-lock.md`: standardized bounded `lock_timeout` transactions across `mailbox_pg` (leaving `claim_effect` directly on `&self.db`).
- [#13939](https://github.com/macro-inc/macro/pull/13939) and [#12264](https://github.com/macro-inc/macro/pull/12264): added unknown-kind and `disconnect_imap` prerequisite checks without updating the partial index predicate.
