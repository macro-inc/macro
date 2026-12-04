---
pr: 4888
title: "fix(crm): center no-team and CRM-disabled empty states"
date: 2026-07-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/empty-states.tsx"
severity: user-facing
source: backfilled
---

# fix(crm): center no-team and CRM-disabled empty states

[#4888](https://github.com/macro-inc/macro/pull/4888), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The empty states shown on the CRM/Companies tab when the user has no team ('Join a team to enable CRM') or when CRM is disabled ('CRM is disabled') were rendered with the default left-aligned `EmptyStatePanel` layout, which is designed for data empty states that stack with the chat input.

These two panels are settings CTAs rather than data empty states, so they now use the `centered` variant (like the search / no-filter-match panels), centering them on the page.

The 'No customers yet' state keeps the default layout to match the other list empty states.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
