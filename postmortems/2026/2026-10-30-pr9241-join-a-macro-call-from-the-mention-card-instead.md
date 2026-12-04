---
pr: 9241
title: "fix(calendar): join a Macro call from the mention card instead of its raw link"
date: 2026-10-30
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-notes/meeting-reference.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.test.tsx"
  - "apps/web/src/lib/core/component/DocumentPreview.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): join a Macro call from the mention card instead of its raw link

[#9241](https://github.com/macro-inc/macro/pull/9241), merged 2026-10-30.

## Symptom

A calendar mention printed the same generated call link in both its description and location.

## Root cause

The mention details rendered stored calendar fields containing generated meeting text without applying the event-details cleanup helpers.

## Fix

Strip the generated text and location in `DocumentPreview.tsx` and show one join action for viewers who hold the meeting. Close the surrounding sheet or dialog on join.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/DocumentPreview.test.tsx` covers the single join row, channel-only shares, typed locations, other providers, and closing the sheet.

## Prior art

None found.
