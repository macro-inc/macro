---
pr: 5442
title: "fix(channel): task mode switch morph broken"
date: 2026-08-05
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/TaskModeChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/task-mode.test.tsx"
severity: user-facing
source: backfilled
---

# fix(channel): task mode switch morph broken

[#5442](https://github.com/macro-inc/macro/pull/5442), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Broken temporarily by #5433 because of the lazy load

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/tests/task-mode.test.tsx`

## Prior art

_not recorded_
