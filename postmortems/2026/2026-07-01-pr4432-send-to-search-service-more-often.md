---
pr: 4432
title: "fix(sync service): send to search service more often"
date: 2026-07-01
area: "sync service"
crates: []
paths:
  - "rust/sync-service/src/durable_object.rs"
severity: user-facing
source: backfilled
---

# fix(sync service): send to search service more often

[#4432](https://github.com/macro-inc/macro/pull/4432), merged 2026-07-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

tldr: we do not send a change notification to search service when you create a doc, only when everyone "leaves." and that doesn't happen if nobody has entered, such as when you make a task that you never open

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
