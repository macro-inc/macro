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
source: enriched
---

# fix(calls): don't store a recording for an egress that wrote no file

[#10727](https://github.com/macro-inc/macro/pull/10727), merged 2026-11-13.

## Symptom

A call page could offer a recording that returned HTTP 403 and could not play.

## Root cause

`receive_webhook` stored the planned output location from LiveKit even when egress failed or wrote no data.

## Fix

Only accept completed or limit-reached `egress_ended` files with nonzero size in `livekit_rtc_client.rs`. Omit unusable recording locations and log the failure details.

## How it was found

_not recorded_

## Prevention

`crates/call/src/outbound/livekit_rtc_client/test.rs` checks valid, failed, and not-yet-finished egress files.

## Prior art

None found.
