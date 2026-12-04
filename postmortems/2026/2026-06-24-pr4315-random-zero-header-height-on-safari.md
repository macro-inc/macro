---
pr: 4315
title: "fix(panel): random zero header height on safari"
date: 2026-06-24
area: "panel"
crates: []
paths:
  - "js/app/packages/ui/components/Panel.tsx"
severity: user-facing
source: enriched
---

# fix(panel): random zero header height on safari

[#4315](https://github.com/macro-inc/macro/pull/4315), merged 2026-06-24.

## Symptom

Safari could report zero height for a panel header.

## Root cause

`PanelHeader` in `js/app/packages/ui/components/Panel.tsx` set a minimum height without a full-height rule.

## Fix

The header adds `h-full` alongside its minimum height. The header can take the available height of its container.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
