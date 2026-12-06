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
source: enriched
---

# fix(calendar): open the Outlook relay span only for rounds that publish

[#11239](https://github.com/macro-inc/macro/pull/11239), merged 2026-11-18.

## Symptom

The Outlook calendar projection relay emitted a root trace on every idle two-second poll.

## Root cause

In `calendar_events/src/domain/outlook.rs`, `run_once` opened its span before claiming any revisions.

## Fix

The claim runs before instrumentation and returns immediately when empty. `publish_batch` opens the span only for a batch with work.

## How it was found

Development telemetry showed five idle relay spans every ten seconds.

## Prevention

No new regression test added.

## Prior art

- [#11206](https://github.com/macro-inc/macro/pull/11206): Added the broad relay span.
