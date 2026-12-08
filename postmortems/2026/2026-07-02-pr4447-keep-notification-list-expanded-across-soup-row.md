---
pr: 4447
title: "fix(notifications): keep notification list expanded across soup row remounts"
date: 2026-07-02
area: "notifications"
crates: []
paths:
  - "js/app/packages/entity/src/components/CollapsibleList.tsx"
  - "js/app/packages/entity/src/extractors-notification/mobile-notification-stacks.tsx"
  - "js/app/packages/entity/src/extractors-notification/notification-stacks.tsx"
severity: user-facing
source: enriched
---

# fix(notifications): keep notification list expanded across soup row remounts

[#4447](https://github.com/macro-inc/macro/pull/4447), merged 2026-07-02.

## Symptom

Expanded notification stacks collapsed when Soup refetched and remounted the row.

## Root cause

`CollapsibleList.tsx` kept the expanded state in a component-local signal, which was recreated on remount.

## Fix

The list accepts a persistence key and restores the last expansion state for that key. Both notification-stack variants key it by entity ID.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
