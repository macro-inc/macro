---
pr: 5637
title: "fix(calendar): request only the Google Calendar scopes Macro uses"
date: 2026-08-13
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/src/domain/models.rs"
  - "crates/calendar_events/src/domain/service/test.rs"
  - "infra/stacks/fusionauth-instance/index.ts"
severity: user-facing
source: enriched
---

# fix(calendar): request only the Google Calendar scopes Macro uses

[#5637](https://github.com/macro-inc/macro/pull/5637), merged 2026-08-13.

## Symptom

The calendar connection requested the broad calendar OAuth permission.

## Root cause

The calendar domain and authentication infrastructure both configured the full calendar scope.

## Fix

In `calendar_events/src/domain/models.rs` and `infra/stacks/fusionauth-instance/index.ts`, request event access and read-only calendar-list access. Align scope validation with the new pair.

## How it was found

_not recorded_

## Prevention

Update scope coverage in `crates/calendar_events/src/domain/service/test.rs`.

## Prior art

None found.
