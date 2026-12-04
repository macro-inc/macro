---
pr: 4044
title: "fix(soup): group header styling when highlighted and icon for not set group"
date: 2026-06-12
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): group header styling when highlighted and icon for not set group

[#4044](https://github.com/macro-inc/macro/pull/4044), merged 2026-06-12.

## Symptom

Highlighted Soup group headers lacked distinct styling, and groups with no value lacked an appropriate icon.

## Root cause

`SoupSectionHeader` did not expose its highlighted state to the styling rules, and the group renderer shared the property-icon branch for absent values.

## Fix

`soup-view.tsx` adds `data-highlighted` and uses it for group header ring and background styles. The no-value branch shows a dashed circle and the group label.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
