---
pr: 13345
title: "fix(soup): let Enter on a button beside the list press it"
date: 2026-12-03
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts"
  - "apps/web/src/components/list/browser-test/list-enter.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/member-access/soup-list-keys.tsx"
  - "apps/web/src/features/crm/components/crm-create-menu.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/components/pipeline-sidebar.tsx"
  - "apps/web/src/features/crm/components/record-visibility-filter.tsx"
  - "apps/web/src/features/crm/crm-merge.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/email-privacy.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(soup): let Enter on a button beside the list press it

[#13345](https://github.com/macro-inc/macro/pull/13345), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Lists on the Soup list view (Customers' Companies and People, Calls, Recent, Folders, Search, Projects) register Enter and Shift+Enter on the whole split, during capture. The hotkey stepped aside only for reminder buttons and buttons marked `data-owns-enter`. So Enter on any other focused button beside the list opened the highlighted row instead of pressing the button, for example Filter, Sort and Group, Search, or the selection toolbar's Actions and Clear.

## Fix

The Soup hotkey now follows the rule lists on the list controller already use (`listKeepsEnter` in `components/list/use-list-interactions.ts`). A focused button or link outside the element holding the list's rows answers Enter itself. Inside the rows, the list keeps Enter: a row's checkbox that a click left focused still opens the row. Reminder buttons and `data-owns-enter` buttons answer wherever they are, as before.

`useSoupViewHotkeys` takes a required `rows` accessor for this. The Soup view passes its `SoupList` element. While no rows are rendered (empty, error or loading), any focused button answers Enter.

The other half of that precedent comes with it. Soup's arrows, j/k, Home, End and Shift+Up/Down move only the highlight, so a click on Sort followed by ↓ and Enter would press Sort again. A key that moves the highlight now brings focus from a button beside the list back to the Soup view root (`createKeyboardReturn`), as the list controller's `bringKeyboardIn` does. A button in a region with its own hotkey scope keeps focus, and so does any button while the list shows no rows. The persistent j/k handlers reach the view only through a holder cleared on unmount, as they already did for the virtualizer.

The change stays in the Soup view's own hook. The shared hotkey engine and the list controller are untouched.

The list Enter browser suite's Soup pane gains a filter bar, a selection toolbar, and a row with a checkbox and a reminder button. Enter on Filter, Sort, Actions or Clear, Shift+Enter on Filter, and Home or End then Enter after a click on Sort, fail there without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/list/browser-test/list-enter.browser.e2e.ts`
- `apps/web/src/components/list/browser-test/list-enter.tsx`
- `apps/web/src/features/crm/browser-test/member-access/soup-list-keys.tsx`
- `apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts`
- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`

## Prior art

_not recorded_
