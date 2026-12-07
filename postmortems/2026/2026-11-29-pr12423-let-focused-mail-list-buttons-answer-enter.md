---
pr: 12423
title: "fix(desktop): let focused Mail list buttons answer Enter"
date: 2026-11-29
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-list-activation.test.ts"
  - "apps/web/src/features/email-view/email-list-activation.ts"
severity: user-facing
source: enriched
---

# fix(desktop): let focused Mail list buttons answer Enter

[#12423](https://github.com/macro-inc/macro/pull/12423), merged 2026-11-29.

## Symptom

Pressing Enter on a focused Mail header button or row action could open the highlighted thread instead of activating the control.

## Root cause

`EmailList` passed Enter to list navigation unless focus was on a reminder action.

## Fix

`emailListHandlesKeyEvent` lets focused buttons and links handle Enter. A row selection checkbox still preserves list activation behavior.

## How it was found

Native desktop testing reproduced Enter opening the wrong target.

## Prevention

`apps/web/src/features/email-view/email-list-activation.test.ts` covers the focused-control cases.

## Prior art

None found.
