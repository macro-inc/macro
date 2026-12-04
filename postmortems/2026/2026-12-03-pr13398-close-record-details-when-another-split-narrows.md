---
pr: 13398
title: "fix(crm): close record details when another split narrows the pane"
date: 2026-12-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/side-panel/SidePanel.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/record-actions.browser.e2e.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): close record details when another split narrows the pane

[#13398](https://github.com/macro-inc/macro/pull/13398), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

On a pane at least 960px wide, a company's or person's details panel opens beside the record. When another split then narrowed that pane below 960px, the panel stayed open as an overlay on top of the record. The split (non-floating) side panel already steps aside in a narrow pane and keeps its wide state for when there is room again.

## Fix

- `SidePanel.Layout` panels with `besideWhenWide` watch whether their pane is wide enough to sit beside the content (the pane width comes from the resize zone's ResizeObserver). Going narrow while open closes the panel and marks it to reopen; going wide reopens a marked panel.
- The wrapper that pads the content for a panel beside it now wraps only `besideWhenWide` panels, so every other side panel renders its content as before #9468 added it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/record-actions.browser.e2e.ts`

## Prior art

_not recorded_
