---
pr: 12717
title: "fix(notifications): keep focus on the split that has the item open"
date: 2026-12-01
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/features/notifications-inbox/views/notifications-view.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(notifications): keep focus on the split that has the item open

[#12717](https://github.com/macro-inc/macro/pull/12717), merged 2026-12-01.

## Symptom

Clicking a Notifications row whose content was already open could briefly activate its split and then return focus to Notifications.

## Root cause

The duplicate-content guard activated the target pane without moving keyboard focus, so the split focus tracker subsequently selected the still-focused list.

## Fix

`createPreviewSelectionGuard.ts` can focus the existing pane on desktop. Notifications requests that for click and Enter while arrow previews retain list focus.

## How it was found

_not recorded_

## Prevention

`createPreviewSelectionGuard.focus.test.tsx` tests both paths with the split manager and focus tracker.

## Prior art

None found.
