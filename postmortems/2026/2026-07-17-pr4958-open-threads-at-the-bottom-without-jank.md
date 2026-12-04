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
source: enriched
---

# fix(channels): open threads at the bottom without jank

[#4958](https://github.com/macro-inc/macro/pull/4958), merged 2026-07-17.

## Symptom

Opening a long channel could briefly show the thread list above the bottom before scrolling into position.

## Root cause

`ThreadList.tsx` corrected the bottom scroll position after mount, allowing an intermediate position to be painted.

## Fix

`ThreadList` pins a bottom-targeted list before initial paint and keeps it pinned while virtualized content is measured. The local E2E seed adds enough variable-height messages to exercise the overflowing list.

## How it was found

_not recorded_

## Prevention

`apps/web/tests/e2e/local-channel-scroll.spec.ts` verifies that the list first appears at the bottom even with delayed measurement. `apps/web/tests/e2e/helpers/scroll-presentation.ts` provides the measurement delay helper.

## Prior art

None found.
