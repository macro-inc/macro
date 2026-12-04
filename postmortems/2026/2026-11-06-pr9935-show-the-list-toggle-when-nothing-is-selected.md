---
pr: 9935
title: "fix(notifications-inbox): show the list toggle when nothing is selected"
date: 2026-11-06
area: "notifications-inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/notifications-inbox/views/notifications-none-selected.test.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-none-selected.tsx"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
severity: user-facing
source: backfilled
---

# fix(notifications-inbox): show the list toggle when nothing is selected

[#9935](https://github.com/macro-inc/macro/pull/9935), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

In the unified Notifications view, collapsing the list with nothing selected left a dead end. The preview pane showed only "No notification selected", with no control to bring the list back; only the keyboard shortcut did. Other views with an inner side panel show the shared **Show navigation** toggle in that spot.

## Fix

- `notifications-none-selected.tsx`: the empty preview now shows the shared `ViewShell.TopBar` with the view title while the list is collapsed or overlaid, as Home's idle pane (`HomeChatStart`) does. The top bar brings the shared toggle with it: same icon, tooltip, shortcut, and the persisted collapse state the view already saves. With a notification open, `PreviewPanel` already rendered this bar, so only the empty state changes.
- `notifications-view.tsx` only swaps its inline empty state for the new component, which keeps it clear of the Unread work in progress in the same file.
- Phone layout is unchanged: it has no side list.

Proof: built app with synthetic data, before and after, with recordings of collapse and reopen (click and Ctrl+.), a reload while collapsed, light and dark, and phone; plus a test that fails without the fix.

Created with Claude Opus 5.5 in Claude Code; reviewed with sol-loop: 1 round with gpt-6.1-sol. Sol verdict: approved.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/views/notifications-none-selected.test.tsx`

## Prior art

_not recorded_
