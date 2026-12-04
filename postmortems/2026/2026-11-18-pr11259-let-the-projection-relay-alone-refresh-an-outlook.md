---
pr: 11259
title: "fix(calendar): let the projection relay alone refresh an Outlook copy's viewers"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/mutations.rs"
  - "crates/calendar_events/src/domain/mutations/copy_writes.rs"
  - "crates/calendar_events/src/domain/mutations/replacement.rs"
  - "crates/calendar_events/src/domain/mutations/test.rs"
  - "services/calendar_service/AGENTS.md"
  - "services/calendar_service/src/config.rs"
  - "services/calendar_service/src/config/test.rs"
  - "services/calendar_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(calendar): let the projection relay alone refresh an Outlook copy's viewers

[#11259](https://github.com/macro-inc/macro/pull/11259), merged 2026-11-18.

## Symptom

One Outlook event edit caused open calendar views to reload twice.

## Root cause

The mutation sent its own refresh after saving, and the same write queued a second refresh through the projection outbox.

## Fix

The calendar mutation paths leave Outlook refreshes to the projection relay. `mutations.rs` and its copy and replacement paths carry the provider through notification handling.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/domain/mutations/test.rs` covers the provider-specific notification path.

## Prior art

None found.
