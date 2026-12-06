---
pr: 14282
title: "fix(agent-session): stop polling a session the viewer is refused"
date: 2026-12-06
area: "agent-session"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/access-requests/requests.test.ts"
  - "apps/web/src/lib/queries/access-requests/requests.ts"
  - "apps/web/src/lib/queries/agent-session/session.test.ts"
  - "apps/web/src/lib/queries/agent-session/session.ts"
severity: user-facing
source: written
---

# fix(agent-session): stop polling a session the viewer is refused

[#14282](https://github.com/macro-inc/macro/pull/14282).

## Symptom

A Magic Chip in a channel message whose session the viewer had no access to
sent a request every 5 seconds for 10 minutes after the channel opened, each
answered 401. One tab made 88 failed requests in 8 minutes, and the 401s fed
an error alert.

## Root cause

The status poll in `queries/agent-session/session.ts` polls while the session
is starting and reads "no data" as starting. A refused session never has
data, so it was polled until the 120-attempt cap. With cookie auth,
`fetchWithToken` also takes each 401 for an expired token, refreshes it and
replays the request, so every poll was two requests.

## Fix

`refetchInterval` returns false once the query fails with `UNAUTHORIZED` or
`FORBIDDEN`. An approved access request reads the session again and resumes
the poll, first cancelling a read still in flight: with nothing cached, the
refetch would join it, and its refusal from before the grant would stop the
poll again. A remount or gateway reconnect reads it again too. A 404 (a
session read before its create commits) and transient failures keep polling,
so a session that is starting is still followed until it is ready.

## How it was found

A production error alert on the agent harness's 401s; its traces showed one
tab re-reading the same session in a fixed cycle after opening a channel.

## Prevention

`queries/agent-session/session.test.ts` reads a refused session once and again
after a grant, keeps polling a session granted while a refused read is still in
flight, and polls a not-yet-created or briefly failing session until it is
ready. It fails without the guard (13 reads in a minute instead of 1) and
without the cancel (the late refusal leaves nothing cached).
`queries/access-requests/requests.test.ts` checks that a grant reads the
session again.

## Prior art

- #8409 stopped the harness list poll on a 401 the same way; this poll was
  added before it and kept the old pattern.
- #6023 bounded the Cursor external-url poll by counting failed fetches, the
  cap this poll also has; a cap limits a refused poll but does not stop it.
