---
pr: 5039
title: "fix(channels): estimate virtual height"
date: 2026-07-20
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/tests/e2e/helpers/scroll-presentation.ts"
  - "apps/web/tests/e2e/local-channel-scroll.spec.ts"
  - "tooling/seed_cli/seed/local_e2e/channel_messages.sql"
severity: user-facing
source: backfilled
---

# fix(channels): estimate virtual height

[#5039](https://github.com/macro-inc/macro/pull/5039), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

itemSize={96} gives Virtua a conservative initial estimate above the ~64px minimum, reducing pre-measurement over-mounting while actual heights are still measured dynamically. bufferSize={500} provides one maximum-size message worth of overscan in the scroll direction, reducing blank gaps during fast scrolling.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/e2e/helpers/scroll-presentation.ts`
- `apps/web/tests/e2e/local-channel-scroll.spec.ts`

## Prior art

_not recorded_
