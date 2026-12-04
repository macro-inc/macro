---
pr: 9092
title: "fix(chat): keep the sidebar view name from collapsing"
date: 2026-10-29
area: "chat"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/sidebar-next/view-switcher.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/browser-test/playwright.config.ts"
  - "apps/web/src/components/view-shell/browser-test/sidebar-title.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/sidebar-title.html"
  - "apps/web/src/components/view-shell/browser-test/sidebar-title.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(chat): keep the sidebar view name from collapsing

[#9092](https://github.com/macro-inc/macro/pull/9092), merged 2026-10-29.

## Symptom

The Chat sidebar title collapsed to a single letter and ellipsis even at a width with room for the full title.

## Root cause

The `ViewSwitcher` percentage-based max-width resolved against an indefinite title slot, leaving a cap of half a rem.

## Fix

Size the switcher to its text with `w-max min-w-0 max-w-full`. Give the `ViewSidebar` header's title slot the leftover width so only constrained names truncate.

## How it was found

_not recorded_

## Prevention

`sidebar-title.browser.e2e.ts` checks the real switcher in a 280-pixel sidebar fixture.

## Prior art

None found.
