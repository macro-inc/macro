---
pr: 3464
title: "fix(ai): automations empty state"
date: 2026-05-21
area: "ai"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/empty-states.tsx"
severity: user-facing
source: enriched
---

# fix(ai): automations empty state

[#3464](https://github.com/macro-inc/macro/pull/3464), merged 2026-05-21.

## Symptom

The Automations tab lacked an automation-specific empty message.

## Root cause

`EmptyState` in `empty-states.tsx` did not distinguish the Automations tab of the Agents view.

## Fix

It adds a branch for the Agents view with the Automations tab active. That branch renders “No automations to show.”

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
