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
source: backfilled
---

# fix(shortcuts): keep Tab on the view's tabs after choosing a sidebar destination with the mouse

[#11936](https://github.com/macro-inc/macro/pull/11936), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Since Tab moved to the tabs at the top of the pane (#11752), clicking a folder in a view's sidebar, such as Inbox in Mail, stopped the next Tab from switching Focus, Signal and Noise. Chromium leaves focus on the clicked sidebar button. The Tab guard only accepts the pane, the split or nothing focused, so Tab walked the sidebar's links until focus reached the list. The press also counted the sidebar as the last place the keyboard went, which blocked the same keys where a click focuses no button (WebKit) and after the app rail handed focus back to the split.

## Fix

A primary pointer press on a destination now counts as choosing what the pane shows. A destination is either a `ViewSidebar.Item` inside a sidebar's `ViewSidebar.Nav` (folders, views, scopes, accounts, projects) or a view on the app rail. The press clears the guard's last place. The destination it leaves focus on, or the one the rail's press keeps or hands the split back to, counts as nothing focused. This lasts until focus moves elsewhere within the page. Nothing moves DOM focus.

These choose nothing:
- right clicks;
- plain buttons in a nav;
- fields;
- controls that open or disclose something (`aria-haspopup`, `aria-expanded`, `ViewSidebar.Control`).

If the press opens a menu or dialog that takes focus, the choice ends, so focus handed back to the trigger when it closes stays normal focus order. A sidebar reached with the keyboard keeps normal focus order too. Focus coming back from another window keeps the choice.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/browser-test/view-tabs.browser.e2e.ts`
- `apps/web/src/components/view-shell/browser-test/view-tabs.tsx`
- `apps/web/src/components/view-shell/use-view-tab-hotkeys.test.ts`

## Prior art

_not recorded_
