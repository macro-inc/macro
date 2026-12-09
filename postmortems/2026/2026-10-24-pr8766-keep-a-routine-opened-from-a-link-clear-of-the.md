---
pr: 8766
title: "fix(agents): keep a routine opened from a link clear of the phone back button"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: enriched
---

# fix(agents): keep a routine opened from a link clear of the phone back button

[#8766](https://github.com/macro-inc/macro/pull/8766), merged 2026-10-24.

## Symptom

On a phone, a routine opened from a mention had its breadcrumb partly covered by the floating back button.

## Root cause

The main area in `AgentsView.tsx` reserved the status bar inset without reserving the floating header.

## Fix

Use the mobile content inset in the Agents workspace and fall back to the safe area. Reset the inset for children to prevent double spacing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
