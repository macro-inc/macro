---
pr: 8061
title: "fix(sharing): open list-item share dialogs in app context"
date: 2026-10-14
area: "sharing"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/lib/core/component/TopBar/shareModal.test.tsx"
  - "apps/web/src/routes/shells.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(sharing): open list-item share dialogs in app context

[#8061](https://github.com/macro-inc/macro/pull/8061), merged 2026-10-14.

## Symptom

Choosing Share from a list item's context menu could crash before the dialog opened.

## Root cause

The imperative dialog host lived in `RootFrame` outside `GlobalAppStateProvider`, which the recipient composer required.

## Fix

Mount `ImperativeDialogHost` inside `AppProviders` for app dialogs. Keep local hosts in `routes/shells.tsx` for standalone auth, focused pages, and meetings.

## How it was found

The missing-app-context error was reproduced in the browser.

## Prevention

`core/component/TopBar/shareModal.test.tsx` covers inherited app context, menu disposal, app teardown, and reopening.

## Prior art

None found.
