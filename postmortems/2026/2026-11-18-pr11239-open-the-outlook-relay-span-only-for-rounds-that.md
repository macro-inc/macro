---
pr: 11239
title: "fix(calendar): open the Outlook relay span only for rounds that publish"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/src/domain/outlook.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): open the Outlook relay span only for rounds that publish

[#11239](https://github.com/macro-inc/macro/pull/11239), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Since #11206, `CalendarProjectionRelay::run_once` opened its `calendar.projection_relay` root span before claiming. Every idle two-second poll was therefore a trace of its own: on dev, 5 relay spans every 10 seconds with nothing published. `services/calendar_service/AGENTS.md` says only worker rounds that do work get a root span.

Now the claim runs without a span, and an empty claim returns at once. Only a batch with revisions reaches `publish_batch`, which opens `calendar.projection_relay` with `claimed`, `failed` and `refreshes`. Behavior is otherwise unchanged; a claim error still reaches the service loop's warning.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
