---
pr: 10727
title: "fix(calls): don't store a recording for an egress that wrote no file"
date: 2026-11-13
area: "calls"
crates:
  - "call"
paths:
  - "crates/call/src/outbound/livekit_rtc_client.rs"
  - "crates/call/src/outbound/livekit_rtc_client/test.rs"
severity: user-facing
source: backfilled
---

# fix(calls): don't store a recording for an egress that wrote no file

[#10727](https://github.com/macro-inc/macro/pull/10727), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

When a LiveKit egress fails or aborts (for example, a call that ends within a second or two), its `egress_ended` webhook still lists the planned file location. We stored that location as the call's recording. The call page then offered a player for a file that was never uploaded (the CDN returns 403) and showed "This recording couldn't be played".

## Fix

- `receive_webhook` takes the egress file location only when the status is `EGRESS_COMPLETE` or `EGRESS_LIMIT_REACHED` and the file size is nonzero. Otherwise it logs a warning with the status, size and error, and returns no file URL. The existing `egress_ended` handling already skips events without one, so the call has no recording.
- Only `egress_ended` is judged: earlier egress events list the planned file before anything is uploaded, and the file URL is only read for `egress_ended`.
- A failed egress is dropped even if it uploaded a partial file; such a file is left unreferenced in storage. This is deliberate, since a failed egress's output isn't trusted to be playable.
- Tests cover completed, limit-reached, failed, aborted and zero-size egress results.

Calls already stored with a missing file keep their broken recording link; this change only stops new ones.

Macro agent session: https://macro.com/app/agent/39df77bd-3a88-5df0-9b9a-c44ddf62a8ce

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
