---
pr: 10617
title: "fix(calls): size the Join call icon on a live call's detail page"
date: 2026-11-13
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-call/component/CallRecording/CallRecordingBody.tsx"
severity: user-facing
source: enriched
---

# fix(calls): size the Join call icon on a live call's detail page

[#10617](https://github.com/macro-inc/macro/pull/10617), merged 2026-11-13.

## Symptom

The phone icon in a live call's Join call button could grow as large as the pane.

## Root cause

`CallRecordingBody.tsx` rendered `PhoneCallIcon` without an explicit size, allowing the system glyph to fill its container.

## Fix

The component adds `size-5 shrink-0` to the icon. The glyph now matches the size of other extra-large button icons.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
