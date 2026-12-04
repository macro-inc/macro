---
pr: 11267
title: "fix(calendar): let the projection relay alone publish an Outlook copy's changes"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/config.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): let the projection relay alone publish an Outlook copy's changes

[#11267](https://github.com/macro-inc/macro/pull/11267), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

A Macro write to an Outlook event published its change to the `macro.calendar` topic twice. The mutation path published right after the write, and the projection relay published the `calendar_projection_outbox` row that the same write queued a relay round later. The topic's consumer, search indexing, re-read and reindexed the event twice, and counts on the topic overstated Outlook edits.

The relay already announces every Outlook change to the topic and to viewers, whatever wrote it. The previous change stopped the mutation path's duplicate viewer refresh for Outlook copies; this one does the same for its topic event.

## Fix

```
before   write ──► persist ──► topic (mutation) + refresh (Google only)
                     └──► outbox row ──► relay ──► topic + refresh

after    write ──► persist ──► outbox row ──► relay ──► topic + refresh   (Outlook)
         write ──► persist ──► topic + refresh                            (Google, unchanged)
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
