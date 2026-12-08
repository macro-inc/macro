---
pr: 4883
title: "fix(soup): unable to select text in preview panel"
date: 2026-07-15
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): unable to select text in preview panel

[#4883](https://github.com/macro-inc/macro/pull/4883), merged 2026-07-15.

## Symptom

Users could not select text inside the preview panel.

## Root cause

The `no-select-children` class was on an outer container in `soup-view.tsx` that also enclosed the preview.

## Fix

The class moves to the unified list container. The restriction still applies to list rows while the adjacent preview allows text selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
