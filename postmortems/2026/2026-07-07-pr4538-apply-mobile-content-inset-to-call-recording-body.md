---
pr: 4538
title: "fix(calls): apply mobile content inset to call recording body"
date: 2026-07-07
area: "calls"
crates: []
paths:
  - "js/app/packages/block-call/component/CallRecording/CallRecordingBody.tsx"
severity: user-facing
source: backfilled
---

# fix(calls): apply mobile content inset to call recording body

[#4538](https://github.com/macro-inc/macro/pull/4538), merged 2026-07-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The call recording detail view (`CallRecordingBody.tsx`) didn't account for the mobile floating header/nav chrome, so the call title text ended up clipped/obscured behind it on mobile.

Adds the same `mobile:pt-(--mobile-content-inset-top) mobile:pb-(--mobile-content-inset-bottom)` padding that every other mobile-aware surface already uses (e.g. `Chat.tsx`, `Email.tsx`, `Block.tsx`, `HtmlPreview.tsx`, `Settings.tsx`) to keep content clear of that chrome.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
