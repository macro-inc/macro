---
pr: 12494
title: "fix(settings): keep integration names readable in a narrow split"
date: 2026-11-30
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/browser-test/integrations-list/fixture.tsx"
  - "apps/web/src/features/settings/browser-test/integrations-list/index.html"
  - "apps/web/src/features/settings/browser-test/integrations-list/integrations-list.browser.e2e.ts"
  - "apps/web/src/features/settings/browser-test/integrations-list/playwright.config.ts"
  - "apps/web/src/features/settings/browser-test/integrations-list/vite.config.ts"
  - "apps/web/src/features/settings/connections/integrations-list.tsx"
  - "apps/web/src/features/settings/connections/integrations-view.tsx"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(settings): keep integration names readable in a narrow split

[#12494](https://github.com/macro-inc/macro/pull/12494), merged 2026-11-30.

## Symptom

Integration names in a narrow split could shrink to a letter or two, and badges could crowd them out on phones.

## Root cause

The list added three fixed-width columns at 640 pixels and kept badges beside the name even when space was tight.

## Fix

Defer the Category column until 860 pixels in `integrations-list.tsx` and wrap badges below the name when it would otherwise have less than six rem. Keep the table wrapper tied to the list width.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/browser-test/integrations-list/integrations-list.browser.e2e.ts` checks readable names and column alignment at split and phone widths.

## Prior art

None found.
