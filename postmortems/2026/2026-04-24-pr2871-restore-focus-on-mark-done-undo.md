---
pr: 2871
title: "fix(soup): restore focus on mark-done undo"
date: 2026-04-24
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/actions/make-mark-done-action.ts"
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-actions.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
severity: user-facing
source: backfilled
---

# fix(soup): restore focus on mark-done undo

[#2871](https://github.com/macro-inc/macro/pull/2871), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Mark-done via the soup hotkey (`e`) now captures the focused entity id before the mutation and restores it through the undo lifecycle, so both soup state focus and DOM focus snap back to the original item whether the user clicks the toast Undo or hits `cmd+z`.
- Mark-done on a notification stack inside an entity row now threads the parent entityId to the undo handler and, on undo, updates both the soup state's `focusedId` (which drives the orange highlight) and DOM focus so the entity re-highlights even if focus had moved elsewhere in the meantime.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
