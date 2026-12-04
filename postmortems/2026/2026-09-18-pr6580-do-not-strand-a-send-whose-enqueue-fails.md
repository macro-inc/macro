---
pr: 6580
title: "fix(email): do not strand a send whose enqueue fails"
date: 2026-09-18
area: "email"
crates:
  - "email"
  - "email_scheduled_handler"
paths:
  - ".sqlx/query-06883296c03b75a3130924d987eb0e15e34380c20568181d32b849f4a5a22d2b.json"
  - ".sqlx/query-2386c156456dbaea33ec5071907677174bdfc3048719f1be818c11b6dd7ada01.json"
  - ".sqlx/query-585c7d795c18a43ddb4a3f21007730169d11c72d236658452ab0d3b326d47351.json"
  - ".sqlx/query-be019f365e38f63fd21442137aa0e9c9a034fc115120f37c18145a43ca1598fe.json"
  - ".sqlx/query-c54f9aedb2f87d706edc410248f8879e136513efae3979d59eb795ca3459d538.json"
  - "crates/email/src/domain/ports.rs"
  - "crates/email/src/domain/service/send.rs"
  - "crates/email/src/outbound/email_pg_repo.rs"
  - "crates/email/src/outbound/email_pg_repo/draft.rs"
  - "crates/email/src/outbound/email_pg_repo/test.rs"
  - "crates/email/src/outbound/email_pg_repo/test/send.rs"
  - "services/email_scheduled_handler/src/handler.rs"
  - "services/email_scheduled_handler/src/test.rs"
  - "services/email_scheduled_handler/src/test/fixtures/fetch_pending_scheduled_messages.sql"
severity: user-facing
source: backfilled
---

# fix(email): do not strand a send whose enqueue fails

[#6580](https://github.com/macro-inc/macro/pull/6580), merged 2026-09-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Both halves, because they cover different failures and only one of them can be made honest.

**Revert on enqueue failure** (`crates/email/src/domain/service/send.rs`) is the primary fix, mirroring `thread_labels.rs`, which already reverts its DB writes and returns `EmailErr::EnqueueErr` when its enqueue fails. The new `revert_sent_message_to_draft` repo method puts the message back to an unsent draft, drops the pending scheduled row, and recomputes the thread's denormalized metadata (drafts count toward `inbox_visible` and the latest-message timestamps, the same recompute `delete_draft_message` does). The whole revert is guarded on `is_sent = false`, so a message the worker already delivered is left untouched, message row and scheduled row both — losing a queue message must never be able to un-send mail Gmail accepted.

The revert takes the scheduled row `FOR UPDATE` first rather than testing `processing` inside the `UPDATE`. A worker's claim is one committed statement, so an unlocked read only proves nothing had claimed the row at that instant — a claim landing afterwards would still block the revert on the `DELETE`'s row lock, and once it committed the `DELETE` would remove the row that claim had just taken, leaving the worker to send from the data it already holds and a live draft behind it. With the lock a concurrent claim waits, then finds no row and skips, and a claim that got there first is visible to the check. `revert_waits_for_a_claim_racing_it` fails against the unlocked read.

It reverts to a draft rather than deleting the row, which matters for the agent path: `SendEmail` always sends with `db_id: None`, so a rollback that deleted would throw away a body the user never gets to see again. As a draft it survives in the drafts list and the caller can retry. `EnqueueErr` falls through `send_router`'s catch-all to a 500, same status as the `RepoErr` it replaces.

**Widen the sweep** (`services/email_scheduled_handler/src/handler.rs`) is the backstop for what the revert cannot cover: a crash between the insert commit and the enqueue, or a revert that itself fails because the DB is unreachable. In both cases nobody is left to clean up, and the row is exactly the one the old query could not see. The widened branch is deliberately narrow:

- `em.is_sent = FALSE` — now a top-level predicate, so a delivered message with a stale unsent scheduled row can never be re-enqueued. This also tightens the existing draft branch, where such a row would previously have been re-sent.
- `esm.processing = FALSE` — the row is not already claimed by a worker.
- `esm.send_time < now() - 5 minutes` — the anti-double-send guard. A healthy undo-window send is delivered seconds after its `send_time` (10s undo delay, 12s SQS delay), and a failing one is redelivered by SQS up to five times at a 30s visibility timeout, so roughly 162s of legitimate in-flight time. Five minutes clears that whole cycle, so a rescue cannot race a delivery still coming. The draft branch ke

_Truncated; see [the PR](https://github.com/macro-inc/macro/pull/6580)._

## How it was found

_not recorded_

## Prevention

`crates/email/src/outbound/email_pg_repo/test/send.rs` runs the domain service over the real repo with an enqueuer that fails the way an unconfigured queue does: the existing draft survives as an unsent draft with no scheduled row, a brand-new agent-style send keeps its body as a draft, the happy path still commits as outgoing with a scheduled row, the revert recomputes thread metadata, and it no-ops on an already-delivered message, on one a worker has claimed, on one a worker claims while the revert is running, and on an unknown id.

`services/email_scheduled_handler/src/test.rs` covers the new branch against the fixture: a stranded non-draft send is picked up and flagged, one inside the grace period is not, one being processed is not, and delivered messages stay excluded. `fetch_pending_excludes_non_drafts` is renamed to `fetch_pending_excludes_delivered_messages` — its fixture row was excluded for being `is_sent = true`, not for being a non-draft, and that is now the predicate doing the work.

## Prior art

_not recorded_
