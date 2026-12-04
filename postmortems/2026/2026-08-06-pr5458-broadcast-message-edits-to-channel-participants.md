---
pr: 5458
title: "fix(channels): broadcast message edits to channel participants"
date: 2026-08-06
area: "channels"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
severity: user-facing
source: enriched
---

# fix(channels): broadcast message edits to channel participants

[#5458](https://github.com/macro-inc/macro/pull/5458), merged 2026-08-06.

## Symptom

Passive channel members could continue seeing stale thread content after a message edit.

## Root cause

The patch flow in `channels/src/domain/service.rs` used thread participants as the realtime audience for threaded edits.

## Fix

Broadcast top-level and threaded edits to active channel members. Keep thread participation scoped to notification targeting.

## How it was found

_not recorded_

## Prevention

Updated the passive-member coverage in `channels/src/domain/service/test.rs`.

## Prior art

- [#5453](https://github.com/macro-inc/macro/pull/5453): Changed channel bot response targeting in the related message path.
