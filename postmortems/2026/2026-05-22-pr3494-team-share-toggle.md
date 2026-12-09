---
pr: 3494
title: "fix(calls): team share toggle)"
date: 2026-05-22
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx"
severity: user-facing
source: enriched
---

# fix(calls): team share toggle)

[#3494](https://github.com/macro-inc/macro/pull/3494), merged 2026-05-22.

## Symptom

The team-sharing toggle in a call recording block could be disabled even when no sharing
request was running.

## Root cause

`CallRecordingShareWithTeam` gated the toggle on `useCanEdit`, but call blocks did not
hydrate document edit permissions.

## Fix

`js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx` disables the
toggle only while a share mutation is pending. The mutation endpoints enforce access.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
