---
pr: 12013
title: "fix(calendar): keep the controls in view while Search is open on its own row"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): keep the controls in view while Search is open on its own row

[#12013](https://github.com/macro-inc/macro/pull/12013), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a20cc8-e851-719c-b9a7-309057e47cee (Macro agent session: https://macro.com/app/agent/23844067-fb0c-5889-8c42-ec64a72281f5)

## Fix

Follow-up to #12011: in a narrow Calendar header, opening Search once it has wrapped onto its own row no longer hides the controls above it (they're hidden only when Search shares their row), and the native E2E now opens Search at 360px and 320px.

## How it was found

_not recorded_

## Prevention

`native:e2e:smoke` passes with the new open-Search checks at 360px and 320px (the header check now also finds a header by its field's placeholder and skips `sr-only` labels). Calendar view unit tests and `just check` pass. Screenshots from that run (desktop app):

| | |
| --- | --- |
| 360px, Search open: controls stay in view |  |
| 320px, Search open |  |
| 800px, one row, Search open over the controls as before |  |

## Prior art

_not recorded_
