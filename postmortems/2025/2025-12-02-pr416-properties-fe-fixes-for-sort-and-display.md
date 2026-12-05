---
pr: 416
title: "fix [properties-fe] - fixes for sort and display properties components"
date: 2025-12-02
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/PropertyDisplayControl.tsx"
  - "js/app/packages/macro-entity/src/components/Sort.tsx"
severity: user-facing
source: enriched
---

# fix [properties-fe] - fixes for sort and display properties components

[#416](https://github.com/macro-inc/macro/pull/416), merged 2025-12-02.

## Symptom

The display-properties control let individual selections exceed its four-property limit and reported a limit of six.

## Root cause

`PropertyDisplayControl` hardcoded six in the individual-add guard and in both limit messages.

## Fix

Both selection paths in `PropertyDisplayControl.tsx` enforce `MAX_DISPLAY_PROPERTIES` and report a maximum of four. The display and sort controls also add magnifying-glass icons and adjust the search input layout.

## How it was found

_not recorded_

## Prevention

Both selection paths in `PropertyDisplayControl.tsx` now share the same selection-limit constant.

## Prior art

None found.
