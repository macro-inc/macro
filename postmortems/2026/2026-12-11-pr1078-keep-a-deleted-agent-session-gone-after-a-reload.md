---
pr: 1078
title: "fix(agents): keep a deleted agent session gone after a reload"
date: 2026-12-11
area: "agents"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/entity/queries/dss.test.tsx"
  - "apps/web/src/features/entity/queries/dss.ts"
  - "apps/web/src/lib/queries/agent-session/entity-mutations.test.ts"
  - "apps/web/src/lib/queries/agent-session/entity-mutations.ts"
  - "apps/web/src/lib/queries/soup/graphql/entity-input.ts"
  - "postmortems/2026/2026-12-11-pr1078-keep-a-deleted-agent-session-gone-after-a-reload.md"
severity: user-facing
source: written
---

# fix(agents): keep a deleted agent session gone after a reload

[#1078](https://github.com/macro-inc/macro-internal/pull/1078).

## Symptom

Deleting an agent session from the phone's Agents list removed the row, but
after a reload on the same device the session was listed again. Opening it
showed "Unable to load this agent session", and deleting it again failed.

## Root cause

The session delete is a REST call to the agent harness that returns no cache
tombstone, unlike the document delete, whose GraphQL mutation returns one. The
device's persisted `GraphqlSoupAgentSession` record was removed only by the
realtime deletion, which reaches only connected clients. The bulk delete's
list recovery had an agent-session branch, but its filter checked REST request
bodies and never matched a GraphQL list input, so nothing else removed the
record. The session-local deletion overlay hid the row until the reload
cleared it, and the phone list, which projects cached sessions, listed the
record again. The harness also refuses to delete a session it no longer has,
so the leftover row could not be deleted.

## Fix

`deleteAgentSession` drops this device's record after the server confirms,
through `forgetMissingEntity`, without blocking the delete dialog; the
overlay waits on the drop. A refused delete reads the session once and, if
this account can no longer read it, drops the record as well. The dead
recovery branch is removed.

## How it was found

A user report, reproduced on dev by dropping the realtime deletion frame on
the deleting phone: the row came back after a reload. The same steps on the
fixed build kept it gone, on phone and desktop.

## Prevention

Unit tests in `agent-session/entity-mutations.test.ts` assert the record is
dropped after a confirmed delete, kept when the delete fails or the session is
still readable, and dropped when a refused delete finds the session gone. A
`dss.test.tsx` case checks the overlay holds until the drop finishes, without
another list read.

## Prior art

- #12519 (public repo): added the agent-session list recovery with a
  REST-shaped filter that never matched GraphQL list inputs, and left agent
  sessions without an acknowledgement.
- #432: added `forgetMissingEntity` for documents the server no longer has,
  the helper this fix reuses.
- #13775 (public repo): bounded a project delete's wait on `deleteRecords`
  because an opening cache has no deadline; why this delete does not wait on
  the drop.
