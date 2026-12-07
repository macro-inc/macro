---
pr: 4538
title: "fix(calls): apply mobile content inset to call recording body"
date: 2026-07-07
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx"
severity: user-facing
source: enriched
---

# fix(calls): apply mobile content inset to call recording body

[#4538](https://github.com/macro-inc/macro/pull/4538), merged 2026-07-07.

## Symptom

The call recording title could be clipped behind the floating header on mobile.

## Root cause

The content container in `CallRecordingBody.tsx` used fixed top and bottom padding without the mobile content insets.

## Fix

The body applies the mobile top and bottom inset variables. The added padding keeps recording content clear of the floating controls.

## How it was found

The PR body identifies an existing bug report found during a sweep.

## Prevention

No new regression test added.

## Prior art

None found.
