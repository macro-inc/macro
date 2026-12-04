---
pr: 5517
title: "fix(soup): don't show ask ai input when controller"
date: 2026-08-09
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): don't show ask ai input when controller

[#5517](https://github.com/macro-inc/macro/pull/5517), merged 2026-08-09.

## Symptom

The Ask AI bar could cover content in a constrained Soup preview-controller split.

## Root cause

`SoupView` had an AI bar visibility exception for the board but did not check the
panel's controller role.

## Fix

`apps/web/src/features/next-soup/soup-view/soup-view.tsx` checks
`panel.handle.isControllerSplit()` before rendering the bar. The preview controller now
has the full available content area.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
