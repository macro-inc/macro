---
pr: 11756
title: "fix(desktop): move rail apps that don't fit into More"
date: 2026-11-21
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/sidebar-next/create-button.tsx"
  - "apps/web/src/components/app/sidebar-next/more-menu.tsx"
  - "apps/web/src/components/app/sidebar-next/rail-fit.test.ts"
  - "apps/web/src/components/app/sidebar-next/rail-fit.ts"
  - "apps/web/src/components/app/sidebar-next/search-bar-button.tsx"
  - "apps/web/src/components/app/sidebar-next/sidebar-rail.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(desktop): move rail apps that don't fit into More

[#11756](https://github.com/macro-inc/macro/pull/11756), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-25: Sidebar rail cuts a nav icon in half at window heights under about 800px, with no scrollbar or overflow cue

## Fix

The rail's nav was a scroll container with hidden scrollbars, so short windows clipped one app button to a live sliver and hid the rest; More listed only apps hidden in preferences. The rail now measures its free height, renders only the whole buttons that fit, and lists the rest first in More in rail order (like hidden apps, they show no unread dot or active state there).

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-25/evidence/after.log`: at every height from 1000 down to 600 and back to 900, the rail shows only whole buttons and every app is on the rail or in More (RAIL RESULT: PASS).
- **Checks:** `just check`, `bun run test src/components/app/sidebar-next` (54 tests, including the new `rail-fit.test.ts`), `bun run type-check`

## Prior art

_not recorded_
