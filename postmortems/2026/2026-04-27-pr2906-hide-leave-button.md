---
pr: 2906
title: "fix(teams): hide leave button"
date: 2026-04-27
area: "teams"
crates: []
paths:
  - "js/app/packages/app/component/settings/Team.tsx"
severity: user-facing
source: enriched
---

# fix(teams): hide leave button

[#2906](https://github.com/macro-inc/macro/pull/2906), merged 2026-04-27.

## Symptom

Team settings exposed a Leave action.

## Root cause

The team component rendered the action and included local state and a confirmation modal for it.

## Fix

In `app/component/settings/Team.tsx`, the diff removes the Leave button and its confirmation flow. The settings panel no longer exposes team exit from that screen.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
