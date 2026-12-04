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
source: backfilled
---

# fix(notifications): keep focus on the split that has the item open

[#12717](https://github.com/macro-inc/macro/pull/12717), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a Notifications row whose document or project is already open in another split showed "Content already open", but the row's press had already put focus in the Notifications list, so the split focus tracker made Notifications the active split again about 40 ms later (when the other split was already active, activating it changed nothing the tracker could see). The shared preview guard can now also hand keyboard focus to the pane it yields to (desktop only, as Cmd+K does for an already-open item), and Notifications asks for that on a row's click or Enter, for documents and for projects. Previews that follow the arrow keys still only activate the other split and keep focus in the list, so the next key never lands in that split's editor; a test over the real split manager and focus tracker covers both.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.focus.test.tsx`
- `apps/web/src/components/app/createPreviewSelectionGuard.test.tsx`

## Prior art

_not recorded_
