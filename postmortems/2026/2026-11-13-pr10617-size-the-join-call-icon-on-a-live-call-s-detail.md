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
source: backfilled
---

# fix(calls): size the Join call icon on a live call's detail page

[#10617](https://github.com/macro-inc/macro/pull/10617), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

The phone glyph in a live call's **Join call** button had no size. System icons fill their container, so while a call read as live (for example from a cached record before the refetch said it had ended), the icon rendered as large as the pane.

## Fix

Give the icon an explicit `size-5`, matching other `xl` button glyphs.


Macro agent session: https://macro.com/app/agent/58d3b362-c337-540d-9a23-7b8c2d2a05b0

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
