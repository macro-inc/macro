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
source: enriched
---

# fix(desktop): move rail apps that don't fit into More

[#11756](https://github.com/macro-inc/macro/pull/11756), merged 2026-11-21.

## Symptom

In short desktop windows, the sidebar rail could cut a navigation icon in half and hide apps below it.

## Root cause

`sidebar-rail.tsx` put the buttons in a clipped scroll area with hidden scrollbars, and More listed only apps hidden by preference.

## Fix

`rail-fit.ts` calculates which whole buttons fit in the measured rail height. `more-menu.tsx` lists overflowed apps ahead of the preference-hidden ones in rail order.

## How it was found

A native fixture reproduced clipped buttons at heights from 600 to 750 pixels.

## Prevention

`apps/web/src/components/app/sidebar-next/rail-fit.test.ts` adds rail capacity coverage.

## Prior art

None found.
