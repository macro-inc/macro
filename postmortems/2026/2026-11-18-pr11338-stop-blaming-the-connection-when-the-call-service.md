---
pr: 11338
title: "fix(call): stop blaming the connection when the call service fails"
date: 2026-11-18
area: "call"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/call-lifecycle.ts"
  - "apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts"
severity: user-facing
source: backfilled
---

# fix(call): stop blaming the connection when the call service fails

[#11338](https://github.com/macro-inc/macro/pull/11338), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When the call service answered a Start or Join with a server error (5xx),
the call tab said "Unable to join the call. Please check your connection.",
which sent users to check a network that was working.

## Fix

- `call-lifecycle.ts` `joinFailureMessage` now classifies on the typed error.
  A `ThrownResultError` the server answered (anything but response-free
  `NETWORK_ERROR`, via the existing `isResponseFreeNetworkError`) shows
  "Couldn't start the call. Try again." for Start, or "Couldn't join the
  call. Try again." for Join, above the existing Try again button.
- Fetch rejections, timeouts and media connection failures keep the
  connection copy. Conflict, ended-call and microphone messages are unchanged.
- Tests in `call-lifecycle.test.ts` cover a 500 on Join, a 500 on Start and a
  typed network error.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/call-lifecycle.test.ts`

## Prior art

_not recorded_
