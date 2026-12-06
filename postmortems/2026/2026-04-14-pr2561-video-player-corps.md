---
pr: 2561
title: "fix(call): video player CORPS"
date: 2026-04-14
area: "call"
crates: []
paths:
  - "js/app/packages/block-call/component/CallBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix(call): video player CORPS

[#2561](https://github.com/macro-inc/macro/pull/2561), merged 2026-04-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Set `crossorigin="anonymous"` on the recording video element in `CallBlockAdapter.tsx`. The browser requests cross-origin media without cross-origin credentials.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
