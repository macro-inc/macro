---
pr: 6404
title: "fix(calls): preserve session identity during recovery"
date: 2026-09-17
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/LivekitJsCallController.ts"
severity: user-facing
source: enriched
---

# fix(calls): preserve session identity during recovery

[#6404](https://github.com/macro-inc/macro/pull/6404), merged 2026-09-17.

## Symptom

After late call recovery, audio could resume while the channel still displayed a Join button.

## Root cause

A room recovery could restore connected state after a terminal disconnect had cleared the call and channel IDs. Obsolete rooms could also dispatch events after replacement.

## Fix

In `LivekitJsCallController.ts`, batch restoration of the current room's identity with its connection state. Guard old room events and deferred work and reuse a room only if both IDs match.

## How it was found

The behavior was reproduced in Chrome with simulated room recovery and an audio track.

## Prevention

The PR body records five regression cases for recovery and stale room handling. The patch excerpt shows the controller change.

## Prior art

None found.
