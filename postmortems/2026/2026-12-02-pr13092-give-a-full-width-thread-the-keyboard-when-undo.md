---
pr: 13092
title: "fix(mail): give a full-width thread the keyboard when Undo reopens it"
date: 2026-12-02
area: "mail"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/components/EmailReader.tsx"
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/reader-pane.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
severity: user-facing
source: backfilled
---

# fix(mail): give a full-width thread the keyboard when Undo reopens it

[#13092](https://github.com/macro-inc/macro/pull/13092), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A thread view only takes focus on mount when nothing else has it, and the notice's Undo button still has focus as the reopened thread mounts. Beside the list, Undo asks the reopened thread to take the keyboard through the reading pane. At full width there is no pane to carry that request.

The request ("this thread takes the keyboard once it is on screen") moves from the reading pane to the Email view context. That context outlives every thread view, at full width and beside the list.
- `openThread` takes a `takeKeyboard` option and records the request only when it actually navigates. A thread another split already shows (which that split is brought forward for) leaves no request behind.
- Undo of a done passes `takeKeyboard` in both layouts while its split is still the active one. Otherwise it passes `keepActive`, so a third split that shows the thread isn't brought forward either.
- A row opened beside the list asks through `takeKeyboard` as well, and the list's cursor cancels a request it moves past. The pane's `focusReader` is gone.
- The thread view takes the keyboard when its id is the one requested, then clears the request.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`

## Prior art

_not recorded_
