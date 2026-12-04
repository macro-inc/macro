---
pr: 3559
title: "fix(calls): scrolling on calls"
date: 2026-05-26
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallBlockAdapter.tsx"
  - "js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx"
  - "js/app/packages/block-call/component/CallTranscript.tsx"
severity: user-facing
source: enriched
---

# fix(calls): scrolling on calls

[#3559](https://github.com/macro-inc/macro/pull/3559), merged 2026-05-26.

## Symptom

The call recording view had scrolling problems.

## Root cause

The call recording and transcript used nested sizing and overflow rules without consistently constraining their contents to the split.

## Fix

`CallBlockAdapter.tsx` constrains the recording wrapper to the split. `CallRecordingBody.tsx` gives its scrollable content a bounded inner container, and `CallTranscript.tsx` updates its own overflow layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
