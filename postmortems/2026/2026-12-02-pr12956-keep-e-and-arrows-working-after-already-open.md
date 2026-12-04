---
pr: 12956
title: "fix(notifications): keep e and arrows working after \"already open\""
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx"
  - "apps/web/src/features/notifications-inbox/browser-test/project-preview.browser.e2e.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep e and arrows working after "already open"

[#12956](https://github.com/macro-inc/macro/pull/12956), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

In desktop Notifications, when the preview moved by `j`/`k`, the arrows, `e` (moving on from a done) or Back onto an item another split already showed, "Content already open" made that split active while keyboard focus stayed in the Notifications list. The list's keys only work while its split is active, and the split layout switches the active split only when focus moves, so `e` and the arrows stopped. Clicking a row in the already focused list did not bring them back.

## Fix

`createPreviewSelectionGuard` yields to a pane that already shows the selection by activating it. It already distinguishes an explicit open (`{focus: true}`: activate and hand focus over) from a preview following the keyboard (activate, leave focus in the list). That second case is what leaves the list without its keys. The guard gains an opt-in yield option, `keepActive`, that skips bringing the other pane forward. The guard still says "Content already open", and a channel message still moves that split's channel to the message.

Notifications passes `keepActive` for every preview that isn't an explicit open: the debounced follow after a keyboard move, moving on from a done (rows, stack notifications, row actions) and the Back/Forward effect. A click or Enter on an already-open item still brings its split forward and focuses it.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/notifications-view.tsx`
- `apps/web/src/features/notifications-inbox/browser-test/project-preview.browser.e2e.ts`

## Prior art

_not recorded_
