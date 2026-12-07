---
pr: 1494
title: "fix(soup): query filters not saved and restored, notifications opening in new split"
date: 2026-02-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
  - "js/app/packages/notifications/notification-navigation.ts"
severity: user-facing
source: enriched
---

# fix(soup): query filters not saved and restored, notifications opening in new split

[#1494](https://github.com/macro-inc/macro/pull/1494), merged 2026-02-12.

## Symptom

Returning to a filtered Soup view could fetch all items even though the view looked restored. Opening a notification always preferred a new split.

## Root cause

Soup view state omitted the query filters, and notification navigation hardcoded the new-split preference.

## Fix

The Soup context exposes query filters, and `soup-view.tsx` saves and restores them with the view state. Notification stack clicks now pass the Shift modifier to `notification-navigation.ts`, which defaults to the current split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1458](https://github.com/macro-inc/macro/pull/1458): Addressed Soup filters failing to restore during navigation.
