---
pr: 4958
title: "fix(channels): open threads at the bottom without jank"
date: 2026-07-17
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/tests/e2e/helpers/scroll-presentation.ts"
  - "apps/web/tests/e2e/local-channel-scroll.spec.ts"
  - "tooling/seed_cli/seed/local_e2e/channel_messages.sql"
  - "tooling/seed_cli/src/entity/scenario/mod.rs"
severity: user-facing
source: backfilled
---

# fix(channels): open threads at the bottom without jank

[#4958](https://github.com/macro-inc/macro/pull/4958), merged 2026-07-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- initialize newly opened channel threads at the bottom before the first visible paint
- avoid the mount-time animated/corrective scroll that caused visible jumps
- add a deterministic seeded channel scenario and Playwright regression test

The thread list initially rendered away from its final bottom position and corrected its scroll position after mount. Depending on query and layout timing, users could see that intermediate position or a visible scroll adjustment when opening a channel.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/tests/e2e/helpers/scroll-presentation.ts`
- `apps/web/tests/e2e/local-channel-scroll.spec.ts`

## Prior art

_not recorded_
