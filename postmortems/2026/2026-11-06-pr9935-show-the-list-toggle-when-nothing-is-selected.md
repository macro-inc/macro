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
source: enriched
---

# fix(notifications-inbox): show the list toggle when nothing is selected

[#9935](https://github.com/macro-inc/macro/pull/9935), merged 2026-11-06.

## Symptom

Collapsing the Notifications list with nothing selected left no on-screen button to reopen navigation.

## Root cause

`notifications-view.tsx` rendered a standalone empty message without the shared top bar that appears when a preview is selected.

## Fix

`notifications-none-selected.tsx` renders `ViewShell.TopBar` while desktop navigation is collapsed or overlaid. The empty pane now uses the existing navigation toggle and persisted collapse state.

## How it was found

A built browser fixture reproduced the collapsed empty state and verified reopening by click and shortcut.

## Prevention

`apps/web/src/features/notifications-inbox/views/notifications-none-selected.test.tsx` adds regression coverage for the empty preview.

## Prior art

None found.
