---
pr: 14335
title: "fix(desktop): mark an email done offline without a notifications warning"
date: 2026-12-06
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts"
  - "postmortems/2026/2026-12-06-pr14335-mark-an-email-done-offline-without-a-notifications-warning.md"
severity: user-facing
source: written
---

# fix(desktop): mark an email done offline without a notifications warning

[#14335](https://github.com/macro-inc/macro/pull/14335), merged 2026-12-06.

## Symptom

Marking an email done while offline hid the row but showed the warning "Marked
1 item as done, but its notifications couldn't be cleared." every time, even
though the archive was queued to sync.

## Root cause

`createGraphqlDoneOperation` falls back to queueing the known notification IDs
when the entity-wide notification clear can't reach the server. An email with
no notification known to the client had nothing to queue, so its attempt was
marked `failed`, and `markDoneToastMessage` picked the partial-failure warning.

## Fix

`rejectInitial` now treats that case (unreachable, no known notification IDs,
no rows of its own) as a no-op: the email's done is its archive, which is
queued, and the client knows of nothing else to clear. Other rejections still
fail as before.

## How it was found

A Desktop Factory exploration of the Linux desktop build under the native E2E
harness, reproduced with the exploration's offline mark-done step and a unit
test.

## Prevention

`graphql-done-operation.test.ts` covers an email marked done offline with no
known notifications: no failure, one completed row, and Undo unarchives it.

## Prior art

- [#10859](https://github.com/macro-inc/macro/pull/10859): queued the known
  notification IDs when the entity-wide clear is unreachable; this covers the
  case with none known.
- [#12599](https://github.com/macro-inc/macro/pull/12599): same files, redo
  toast and Undo ordering; unaffected here.
