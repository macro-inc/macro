---
pr: 14337
title: "fix(web): say when a Done queued offline is refused after reconnect"
date: 2026-12-06
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.test.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/queued-done-refusal.ts"
  - "apps/web/src/lib/service-clients/service-storage/queued-done-refusal.test.ts"
severity: user-facing
source: written
---

# fix(web): say when a Done queued offline is refused after reconnect

[#14337](https://github.com/macro-inc/macro/pull/14337), merged 2026-12-06.

## Symptom

An email marked done while offline left the Inbox and the queued write was
replayed after reconnect. When the server refused it, the row came back about
7 s later with no toast; online, the same refusal shows "Failed to mark as done".

## Root cause

The mark-done caller got a `queued` disposition and finished as a success. The
retry after reconnect is a replay with no caller, so the runner's rollback of a
refused replay (`settleAttempt`, outcome `rolled-back`) only logged
`graphql.mutation_queue.rolled_back` and revalidated; nothing reached the UI.

## Fix

The runner marks replayed attempts and reports their rollback through a new
`onQueuedMutationRolledBack` exchange option. The soup client shows
`entityActions.toastMarkDoneFailed` when the rolled-back write was a Done
(`SetEmailThread(s)Archived` with `archived: true`, `UpdateNotifications`
`MARK_DONE`). Other writes are left alone: calendar, mail restore, drafts and
others already observe their own settlement and report refusals.

## How it was found

Desktop Factory exploration of the Linux native app: take the fixture API
offline, press `e` on a row, bring the API back, and watch toasts for 30 s.

## Prevention

Runner tests: a refused replay is reported, a refused live write is left to
its caller. `queued-done-refusal.test.ts` pins which writes count as a Done.

## Prior art

- #13464: calendar delete had the same silent rollback; fixed per feature with
  `observeQueuedAnswer`/`onRefused`, noting other queued writes share the gap.
- #13733 (`2026-12-04-pr13733-...`): a refused queued calendar create now
  surfaces through `onRefused`.
- #13026: mail's queued Undo restore reports its own refusal
  (`observeRestoreRefusal`).
- #8793 (`2026-10-30-pr8793-...`): treating a queued write as complete misleads
  the user.
