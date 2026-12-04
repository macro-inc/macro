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
source: backfilled
---

# fix(settings): keep integration names readable in a narrow split

[#12494](https://github.com/macro-inc/macro/pull/12494), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Settings → Integrations switched to its four columns once the list was 640px wide, where the fixed Category, Status and action columns left the name a few dozen pixels, so in a half-screen split every name showed as a letter or two. Category now joins only from an 860px list, with Name, Status and actions in between, and a name's badges wrap under it whenever it would otherwise show less than 6rem, which also brings back the phone sheet's Gmail name that its badge and two actions had squeezed out. The list's table wrapper moves beside its column rules so a new backend-free browser suite (`src/features/settings/browser-test/integrations-list`) can check that names stay readable and cells stay under their headers at split and phone widths; it fails on main at the half-screen split, an 800px pane and the phone.

| | Before | After |
| --- | --- | --- |
| Half-screen split (700px page) |  |  |
| Same, dark |  |  |
| 800px page |  |  |
| Full width (1200px page) |  |  |
| Phone sheet |  |  |
| Phone sheet, dark |  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/settings/browser-test/integrations-list/fixture.tsx`
- `apps/web/src/features/settings/browser-test/integrations-list/index.html`
- `apps/web/src/features/settings/browser-test/integrations-list/integrations-list.browser.e2e.ts`
- `apps/web/src/features/settings/browser-test/integrations-list/playwright.config.ts`
- `apps/web/src/features/settings/browser-test/integrations-list/vite.config.ts`

## Prior art

_not recorded_
