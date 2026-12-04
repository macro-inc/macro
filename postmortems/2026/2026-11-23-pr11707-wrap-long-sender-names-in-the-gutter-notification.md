---
pr: 11707
title: "fix(channels): wrap long sender names in the gutter notification list"
date: 2026-11-23
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel-notification-stacks/AGENTS.md"
  - "apps/web/src/features/channel-notification-stacks/browser-test/gutter.browser.e2e.ts"
  - "apps/web/src/features/channel-notification-stacks/browser-test/gutter.tsx"
  - "apps/web/src/features/channel-notification-stacks/components/stack-list.tsx"
  - "apps/web/src/features/channel-notification-stacks/views/notification-list.tsx"
severity: user-facing
source: enriched
---

# fix(channels): wrap long sender names in the gutter notification list

[#11707](https://github.com/macro-inc/macro/pull/11707), merged 2026-11-23.

## Symptom

Long sender labels were clipped at the edge of gutter notification rows in docked and popover views.

## Root cause

The label had no wrapping rule, so the unbroken text grew wider than the scroller.

## Fix

Use `wrap-anywhere` and a two-line clamp in `components/stack-list.tsx`. Show the full label in a tooltip when the clamp hides part of it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
