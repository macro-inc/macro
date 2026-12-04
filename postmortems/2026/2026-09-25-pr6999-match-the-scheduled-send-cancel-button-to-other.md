---
pr: 6999
title: "fix(email): match the scheduled-send Cancel button to other app buttons"
date: 2026-09-25
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/components/email-schedule-summary.tsx"
severity: user-facing
source: enriched
---

# fix(email): match the scheduled-send Cancel button to other app buttons

[#6999](https://github.com/macro-inc/macro/pull/6999), merged 2026-09-25.

## Symptom

The scheduled-send Cancel button used a smaller, accented style in both the bar and mobile schedule summary.

## Root cause

In `email-schedule-summary.tsx`, `ScheduleSummaryAction` selected the accent variant and extra-small size.

## Fix

Use the default variant and the small size. Both scheduled-send surfaces share the updated control.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#6708](https://github.com/macro-inc/macro/pull/6708): Introduced scheduled email submission and management controls.
