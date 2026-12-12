---
pr: 1235
title: "fix(muppet): back off presence reconnects when a socket drops right after opening"
date: 2026-12-12
area: "muppet"
crates:
  - "muppet"
  - "teammate"
paths:
  - "packages/muppet/utilities/macro/index.ts"
  - "packages/muppet/utilities/macro/test/presence.test.ts"
  - "packages/teammate/behavior/capabilities/chat/presence.ts"
  - "packages/teammate/behavior/capabilities/chat/test/presence.test.ts"
severity: user-facing
source: written
---

# fix(muppet): back off presence reconnects when a socket drops right after opening

[#1235](https://github.com/macro-inc/macro-internal/pull/1235).

## Symptom

When the connection gateway accepted an agent's presence socket and closed it
at once (auth refused after the upgrade, a rolling deploy), the agent
reconnected every second forever, re-reading its key and announcing presence
each time.

## Root cause

`stayOnline` (muppet, and the teammate's copy) reset its doubling wait to 1s
in the socket's `open` handler, so any connection that opened, however
briefly, undid the backoff.

## Fix

Record when the socket opened; on close, start the wait over only if the
connection lasted at least 60s, otherwise keep doubling up to the minute cap.

## How it was found

Code reading of the reconnect loop, after the same flapping was fixed in
macrod.

## Prevention

Tests in both packages drive connections that close right after opening and
assert waits of 1s, 2s, 4s…, and a reset after a connection that lasted a
minute. `schedule` and `now` are injected so the waits are observable.

## Prior art

- #1178: macrod's runtime counts a connection healthy only after it lasted 60s; the same lesson for presence.
