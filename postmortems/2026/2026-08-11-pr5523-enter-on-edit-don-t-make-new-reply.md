---
pr: 5523
title: "fix(channels): enter on edit don't make new reply"
date: 2026-08-11
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-channel-hotkeys.ts"
  - "apps/web/src/features/channel/Channel/tests/create-channel-hotkeys.test.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-hotkeys.ts"
  - "apps/web/src/lib/core/hotkey/utils.ts"
  - "apps/web/tests/e2e/local-channel-edit.spec.ts"
severity: user-facing
source: backfilled
---

# fix(channels): enter on edit don't make new reply

[#5523](https://github.com/macro-inc/macro/pull/5523), merged 2026-08-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **fix(channels): enter on edit new reply**
- **fix(channels): enter on edit new reply**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/create-channel-hotkeys.test.tsx`
- `apps/web/tests/e2e/local-channel-edit.spec.ts`

## Prior art

_not recorded_
