---
pr: 11936
title: "fix(shortcuts): keep Tab on the view's tabs after choosing a sidebar destination with the mouse"
date: 2026-11-23
area: "shortcuts"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/sidebar-next/sidebar-rail.tsx"
  - "apps/web/src/components/view-shell/ViewSidebar.tsx"
  - "apps/web/src/components/view-shell/browser-test/view-tabs.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/view-tabs.tsx"
  - "apps/web/src/components/view-shell/chosen-destination.ts"
  - "apps/web/src/components/view-shell/use-view-tab-hotkeys.test.ts"
  - "apps/web/src/components/view-shell/use-view-tab-hotkeys.ts"
  - "apps/web/src/lib/core/dom-selectors.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(shortcuts): keep Tab on the view's tabs after choosing a sidebar destination with the mouse

[#11936](https://github.com/macro-inc/macro/pull/11936), merged 2026-11-23.

## Symptom

After clicking a folder in a view sidebar, Tab could walk sidebar links instead of
switching the pane's tabs.

## Root cause

The tab guard treated pointer-selected sidebar focus and the recorded last keyboard
location as being outside the pane context.

## Fix

`apps/web/src/components/view-shell/chosen-destination.ts` tracks a destination chosen
by primary pointer input. `use-view-tab-hotkeys.ts` lets that focus state use pane tab
shortcuts, with keyboard navigation and non-destination controls retaining their usual
behavior.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/use-view-tab-hotkeys.test.ts` and
`browser-test/view-tabs.browser.e2e.ts` cover pointer-chosen sidebar and rail
destinations.

## Prior art

- [#11752](https://github.com/macro-inc/macro/pull/11752): Moves Tab navigation to the tabs at the top of the pane.
